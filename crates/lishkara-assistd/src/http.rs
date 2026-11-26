// SPDX-License-Identifier: GPL-3.0-or-later
//! Minimal HTTP/1.1 client over a Unix socket, just enough to talk to
//! `llama-server`: one request per connection, chunked or sized bodies, and
//! server-sent events. Using a private socket instead of a TCP port means no
//! other user or website can reach the model server.

use std::path::Path;

use anyhow::{Context, Result, bail};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

pub struct Response {
    pub status: u16,
    reader: BufReader<UnixStream>,
    chunked: bool,
    /// Bytes left for a Content-Length body.
    remaining: Option<usize>,
    done: bool,
}

pub async fn request(
    socket: &Path,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
) -> Result<Response> {
    let mut stream = UnixStream::connect(socket)
        .await
        .with_context(|| format!("cannot connect to {}", socket.display()))?;
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    if let Some(body) = body {
        head.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    if let Some(body) = body {
        stream.write_all(body).await?;
    }

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    let status = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .with_context(|| format!("bad HTTP status line: {line:?}"))?;
    let (mut chunked, mut remaining) = (false, None);
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 {
            bail!("connection closed inside HTTP headers");
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
            if k == "transfer-encoding" && v.eq_ignore_ascii_case("chunked") {
                chunked = true;
            } else if k == "content-length" {
                remaining = v.parse().ok();
            }
        }
    }
    Ok(Response {
        status,
        reader,
        chunked,
        remaining,
        done: false,
    })
}

impl Response {
    /// Next piece of the body; None at the end.
    pub async fn chunk(&mut self) -> Result<Option<Vec<u8>>> {
        if self.done {
            return Ok(None);
        }
        if self.chunked {
            let mut line = String::new();
            self.reader.read_line(&mut line).await?;
            let size_hex = line.trim().split(';').next().unwrap_or("");
            let size = usize::from_str_radix(size_hex, 16)
                .with_context(|| format!("bad chunk size {line:?}"))?;
            if size == 0 {
                self.done = true;
                return Ok(None);
            }
            let mut buf = vec![0; size];
            self.reader.read_exact(&mut buf).await?;
            line.clear();
            self.reader.read_line(&mut line).await?; // CRLF after the chunk
            return Ok(Some(buf));
        }
        let want = self.remaining.unwrap_or(16 * 1024).min(16 * 1024);
        if want == 0 {
            self.done = true;
            return Ok(None);
        }
        let mut buf = vec![0; want];
        let n = self.reader.read(&mut buf).await?;
        if n == 0 {
            self.done = true;
            return Ok(None);
        }
        buf.truncate(n);
        if let Some(r) = &mut self.remaining {
            *r -= n;
        }
        Ok(Some(buf))
    }

    pub async fn text(mut self) -> Result<String> {
        let mut all = Vec::new();
        while let Some(c) = self.chunk().await? {
            all.extend_from_slice(&c);
        }
        Ok(String::from_utf8_lossy(&all).into_owned())
    }

    /// Turn the body into a stream of server-sent-event `data:` payloads.
    pub fn events(self) -> Events {
        Events {
            response: self,
            buf: Vec::new(),
        }
    }
}

pub struct Events {
    response: Response,
    buf: Vec<u8>,
}

impl Events {
    /// The next `data:` payload; None when the stream ends.
    pub async fn next(&mut self) -> Result<Option<String>> {
        loop {
            if let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=pos).collect();
                if let Some(data) = data_payload(&line) {
                    return Ok(Some(data));
                }
                continue;
            }
            match self.response.chunk().await? {
                Some(c) => self.buf.extend_from_slice(&c),
                None => {
                    let rest = std::mem::take(&mut self.buf);
                    return Ok(data_payload(&rest));
                }
            }
        }
    }
}

fn data_payload(line: &[u8]) -> Option<String> {
    let line = String::from_utf8_lossy(line);
    let data = line.trim_end_matches(['\r', '\n']).strip_prefix("data:")?;
    Some(data.trim_start().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_data_lines() {
        assert_eq!(
            data_payload(b"data: {\"a\":1}\r\n").as_deref(),
            Some("{\"a\":1}")
        );
        assert_eq!(data_payload(b"data:[DONE]\n").as_deref(), Some("[DONE]"));
        assert_eq!(data_payload(b"\r\n"), None);
        assert_eq!(data_payload(b": keep-alive\n"), None);
    }
}
