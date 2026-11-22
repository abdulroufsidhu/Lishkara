// SPDX-License-Identifier: GPL-3.0-or-later
//! OCR engine backed by `ocrs`. See `docs/ocr.md`.

use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use rten::Model;

/// One recognized line: text and its bounding box in image pixels.
pub type Line = (String, i32, i32, i32, i32);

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
    pub fn recognize_png(&self, png: &[u8]) -> Result<(String, Vec<Line>)> {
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

        let mut lines: Vec<Line> = recognized
            .iter()
            .flatten()
            .filter_map(|line| {
                let text = line.to_string().trim().to_string();
                // Single characters are almost always detection noise.
                if text.chars().count() < 2 {
                    return None;
                }
                let r = line.bounding_rect();
                Some((text, r.left(), r.top(), r.width(), r.height()))
            })
            .collect();
        sort_reading_order(&mut lines);
        let text = lines
            .iter()
            .map(|l| l.0.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        tracing::info!(
            ms = t.elapsed().as_millis() as u64,
            lines = lines.len(),
            width = rgb.width(),
            height = rgb.height(),
            "OCR done"
        );
        Ok((text, lines))
    }
}

/// Screen regions are read top-to-bottom, left-to-right. ocrs orders lines
/// for multi-column documents, which scrambles dialogs whose lines have
/// different widths. Lines whose vertical centers are within half a line
/// height of each other form one row (e.g. "Cancel" and "Retry" buttons).
fn sort_reading_order(lines: &mut [Line]) {
    let center = |l: &Line| l.2 + l.4 / 2;
    lines.sort_by_key(center);
    let mut start = 0;
    while start < lines.len() {
        let row_center = center(&lines[start]);
        let tolerance = (lines[start].4 / 2).max(1);
        let mut end = start + 1;
        while end < lines.len() && center(&lines[end]) - row_center <= tolerance {
            end += 1;
        }
        lines[start..end].sort_by_key(|l| l.1);
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: i32, y: i32, w: i32, h: i32) -> Line {
        (text.into(), x, y, w, h)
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
        sort_reading_order(&mut lines);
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
