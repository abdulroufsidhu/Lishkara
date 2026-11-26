// SPDX-License-Identifier: GPL-3.0-or-later
//! Just enough Markdown for model answers: **bold**, `code`, # headings and
//! bullet lists. Anything else is shown as typed. The whole answer is
//! re-rendered on every new piece, which is cheap at these lengths and keeps
//! half-finished markers (a lone `**`) from sticking.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Plain,
    Bold,
    Code,
    Heading,
}

/// Split text into styled spans.
pub fn spans(text: &str) -> Vec<(String, Style)> {
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut push = |s: &str, style: Style| {
        if s.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((last, st)) if *st == style => last.push_str(s),
            _ => out.push((s.to_string(), style)),
        }
    };
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            push("\n", Style::Plain);
        }
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            push(h, Style::Heading);
            continue;
        }
        let body = if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            push(indent, Style::Plain);
            push("• ", Style::Plain);
            rest
        } else {
            line
        };
        inline(body, &mut push);
    }
    out
}

fn inline(mut s: &str, push: &mut impl FnMut(&str, Style)) {
    while !s.is_empty() {
        let bold = s.find("**");
        let code = s.find('`');
        match (bold, code) {
            (Some(b), c) if c.is_none_or(|c| b < c) => {
                push(&s[..b], Style::Plain);
                let rest = &s[b + 2..];
                match rest.find("**") {
                    Some(end) => {
                        push(&rest[..end], Style::Bold);
                        s = &rest[end + 2..];
                    }
                    None => {
                        // Still streaming: show the rest bold, hide the marker.
                        push(rest, Style::Bold);
                        return;
                    }
                }
            }
            (_, Some(c)) => {
                push(&s[..c], Style::Plain);
                let rest = &s[c + 1..];
                match rest.find('`') {
                    Some(end) => {
                        push(&rest[..end], Style::Code);
                        s = &rest[end + 1..];
                    }
                    None => {
                        push(rest, Style::Code);
                        return;
                    }
                }
            }
            _ => {
                push(s, Style::Plain);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Style::*;

    #[test]
    fn bullets_bold_and_code() {
        assert_eq!(
            spans("- **Free** space with `df -h`"),
            vec![
                ("• ".into(), Plain),
                ("Free".into(), Bold),
                (" space with ".into(), Plain),
                ("df -h".into(), Code),
            ]
        );
    }

    #[test]
    fn unfinished_bold_while_streaming() {
        assert_eq!(
            spans("Run **sudo"),
            vec![("Run ".into(), Plain), ("sudo".into(), Bold)]
        );
    }

    #[test]
    fn headings_and_plain_lines() {
        assert_eq!(
            spans("## Fix\nok"),
            vec![("Fix".into(), Heading), ("\nok".into(), Plain)]
        );
    }
}
