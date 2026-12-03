// SPDX-License-Identifier: GPL-3.0-or-later
//! OCR engine backed by `ocrs`. See `docs/ocr.md`.

use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use rten::Model;

/// One recognized line: text and its bounding box in image pixels.
pub type Line = (String, i32, i32, i32, i32);

/// One recognized word: text, bounding box in image pixels, and the index
/// of its line (lines in reading order). For Live Text: selecting text on
/// the image.
pub type Word = (String, i32, i32, i32, i32, u32);

/// A line with its words.
struct Found {
    line: Line,
    words: Vec<(String, i32, i32, i32, i32)>,
}

/// Refuse absurd inputs before decoding (a 1080p screenshot PNG is ~1–4 MB).
const MAX_PNG_BYTES: usize = 64 * 1024 * 1024;
const MAX_PIXELS: u64 = 8192 * 8192;

pub struct Ocr {
    engine: OcrEngine,
}

impl Ocr {
    pub fn load(detection: &Path, recognition: &Path) -> Result<Self> {
        let t = Instant::now();
        let detection_model = Model::load_file(detection)
            .with_context(|| format!("cannot load detection model {}", detection.display()))?;
        let recognition_model = Model::load_file(recognition)
            .with_context(|| format!("cannot load recognition model {}", recognition.display()))?;
        let engine = OcrEngine::new(OcrEngineParams {
            detection_model: Some(detection_model),
            recognition_model: Some(recognition_model),
            ..Default::default()
        })?;
        tracing::info!(ms = t.elapsed().as_millis() as u64, "OCR engine loaded");
        Ok(Self { engine })
    }

    /// Recognize text in a PNG. Returns the full text (lines joined with
    /// newlines, in reading order) and per-line boxes.
    /// The text of a PNG image, and each line's box.
    pub fn recognize_png(&self, png: &[u8]) -> Result<(String, Vec<Line>)> {
        let found = self.recognize(png)?;
        Ok((join(&found), found.into_iter().map(|f| f.line).collect()))
    }

    /// The text of a PNG image, and each word's box and line.
    pub fn recognize_words(&self, png: &[u8]) -> Result<(String, Vec<Word>)> {
        let found = self.recognize(png)?;
        let text = join(&found);
        let words = found
            .into_iter()
            .enumerate()
            .flat_map(|(i, f)| {
                f.words
                    .into_iter()
                    .map(move |(t, x, y, w, h)| (t, x, y, w, h, i as u32))
            })
            .collect();
        Ok((text, words))
    }

    fn recognize(&self, png: &[u8]) -> Result<Vec<Found>> {
        if png.len() > MAX_PNG_BYTES {
            bail!("image too large ({} bytes)", png.len());
        }
        let t = Instant::now();
        let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
            .context("not a valid PNG image")?;
        if u64::from(img.width()) * u64::from(img.height()) > MAX_PIXELS {
            bail!("image too large ({}x{})", img.width(), img.height());
        }
        let rgb = img.into_rgb8();
        let source = ImageSource::from_bytes(rgb.as_raw(), rgb.dimensions())?;
        let input = self.engine.prepare_input(source)?;
        let words = self.engine.detect_words(&input)?;
        let line_rects = self.engine.find_text_lines(&input, &words);
        let recognized = self.engine.recognize_text(&input, &line_rects)?;

        let mut found: Vec<Found> = recognized
            .iter()
            .flatten()
            .filter_map(|line| {
                let words: Vec<_> = line
                    .words()
                    .map(|w| {
                        let r = w.bounding_rect();
                        (w.to_string(), r.left(), r.top(), r.width(), r.height())
                    })
                    .collect();
                let words = drop_icons(words);
                let text = words
                    .iter()
                    .map(|w| w.0.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                // Single characters are almost always detection noise.
                if text.chars().count() < 2 {
                    return None;
                }
                let left = words.iter().map(|w| w.1).min()?;
                let top = words.iter().map(|w| w.2).min()?;
                let right = words.iter().map(|w| w.1 + w.3).max()?;
                let bottom = words.iter().map(|w| w.2 + w.4).max()?;
                Some(Found {
                    line: (text, left, top, right - left, bottom - top),
                    words,
                })
            })
            .collect();
        sort_reading_order(&mut found, |f| &f.line);
        tracing::info!(
            ms = t.elapsed().as_millis() as u64,
            lines = found.len(),
            width = rgb.width(),
            height = rgb.height(),
            "OCR done"
        );
        Ok(found)
    }
}

/// Leave out "words" that are really icons. The text model reads any small
/// shape as letters: a panel's Wi-Fi, battery and sound icons come out as
/// `88D`, `$n` or `?`. They give themselves away: they're far wider than
/// their letters would be, have no letters or digits at all, or are a short
/// odd mix standing on their own, away from any other word.
fn drop_icons(words: Vec<(String, i32, i32, i32, i32)>) -> Vec<(String, i32, i32, i32, i32)> {
    let gap = |a: &(String, i32, i32, i32, i32), b: &(String, i32, i32, i32, i32)| {
        (b.1 - (a.1 + a.3)).max(a.1 - (b.1 + b.3))
    };
    let keep: Vec<bool> = words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let (text, _, _, width, height) = w;
            let chars = text.chars().count();
            let alnum: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).collect();
            if alnum.is_empty() {
                return false;
            }
            // Letters are at most about as wide as they are tall.
            if *width as f32 > 1.8 * *height as f32 * chars as f32 {
                return false;
            }
            let alone = words
                .iter()
                .enumerate()
                .all(|(j, other)| j == i || gap(w, other) > *height);
            if alone && chars <= 3 {
                // "US", "OK", "42", "5%" stand alone fine; "M", "$n", "8D" don't.
                let digits = alnum.iter().all(|c| c.is_numeric());
                let a_word = chars >= 2 && text.chars().all(char::is_alphabetic);
                return digits || a_word;
            }
            true
        })
        .collect();
    words
        .into_iter()
        .zip(keep)
        .filter_map(|(w, k)| k.then_some(w))
        .collect()
}

fn join(found: &[Found]) -> String {
    found
        .iter()
        .map(|f| f.line.0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Screen regions are read top-to-bottom, left-to-right. ocrs orders lines
/// for multi-column documents, which scrambles dialogs whose lines have
/// different widths. Lines whose vertical centers are within half a line
/// height of each other form one row (e.g. "Cancel" and "Retry" buttons).
fn sort_reading_order<T>(lines: &mut [T], line: impl Fn(&T) -> &Line) {
    let center = |t: &T| {
        let l = line(t);
        l.2 + l.4 / 2
    };
    lines.sort_by_key(center);
    let mut start = 0;
    while start < lines.len() {
        let row_center = center(&lines[start]);
        let tolerance = (line(&lines[start]).4 / 2).max(1);
        let mut end = start + 1;
        while end < lines.len() && center(&lines[end]) - row_center <= tolerance {
            end += 1;
        }
        lines[start..end].sort_by_key(|t| line(t).1);
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: i32, y: i32, w: i32, h: i32) -> Line {
        (text.into(), x, y, w, h)
    }

    fn word(text: &str, x: i32, w: i32, h: i32) -> (String, i32, i32, i32, i32) {
        (text.into(), x, 10, w, h)
    }

    #[test]
    fn panel_icons_are_not_words() {
        // As read from a COSMIC panel screenshot: real labels, then icons.
        let words = vec![
            word("Workspaces", 9, 83, 16),
            word("Applications", 116, 80, 12),
            word("M", 221, 12, 14),
            word("us", 646, 17, 12),
            word("?", 682, 56, 17),
            word("$n", 792, 148, 16),
            word("88D", 680, 260, 18),
        ];
        let kept: Vec<String> = drop_icons(words).into_iter().map(|w| w.0).collect();
        assert_eq!(kept, ["Workspaces", "Applications", "us"]);
    }

    #[test]
    fn sentences_keep_their_short_words() {
        let words = vec![
            word("I", 0, 4, 14),
            word("am", 8, 20, 14),
            word("a", 32, 8, 14),
            word("cat:", 44, 28, 14),
            word("5%", 200, 20, 14),
        ];
        assert_eq!(drop_icons(words.clone()), words);
    }

    #[test]
    fn dialog_lines_are_read_top_to_bottom_and_buttons_left_to_right() {
        let mut lines = vec![
            line("Update failed", 395, 225, 190, 30),
            line("Free some space and try again.", 330, 372, 310, 24),
            line("Could not install package", 330, 302, 395, 24),
            line("Error: not enough free space", 330, 337, 490, 24),
            line("Retry", 827, 476, 57, 24),
            line("Cancel", 613, 478, 72, 22),
        ];
        sort_reading_order(&mut lines, |l| l);
        let order: Vec<&str> = lines.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(
            order,
            [
                "Update failed",
                "Could not install package",
                "Error: not enough free space",
                "Free some space and try again.",
                "Cancel",
                "Retry"
            ]
        );
    }
}
