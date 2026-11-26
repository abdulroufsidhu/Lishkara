// SPDX-License-Identifier: GPL-3.0-or-later
//! Live Text: select and copy text directly on an image.
//!
//! The words and their boxes come from `lishkara-assistd` (`OcrWords`). This
//! crate has the selection logic (plain functions, tested) and a libcosmic
//! widget that draws the image, highlights the selected words in the accent
//! color and lets you drag across them. Used by the clipboard history, and
//! meant for the screenshot tool and the image viewer.

mod widget;

pub use widget::{LiveText, live_text};

/// A recognized word and its box, in image pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Index of its line, in reading order.
    pub line: u32,
}

impl Word {
    /// From `lishkara-assistd`'s `OcrWords` tuple.
    pub fn from_tuple((text, x, y, w, h, line): (String, i32, i32, i32, i32, u32)) -> Self {
        Self {
            text,
            x: x as f32,
            y: y as f32,
            w: w as f32,
            h: h as f32,
            line,
        }
    }

    fn contains(&self, (px, py): (f32, f32), slack: f32) -> bool {
        px >= self.x - slack
            && px <= self.x + self.w + slack
            && py >= self.y - slack
            && py <= self.y + self.h + slack
    }

    fn center_y(&self) -> f32 {
        self.y + self.h / 2.0
    }

    /// Horizontal distance from a point to this word (0 if above or below).
    fn dx(&self, px: f32) -> f32 {
        if px < self.x {
            self.x - px
        } else if px > self.x + self.w {
            px - (self.x + self.w)
        } else {
            0.0
        }
    }
}

/// A selection: the word where the drag started and where it is now. Either
/// order; [`Selection::range`] sorts them.
pub type Selection = (usize, usize);

/// The word under a point (image pixels), allowing a little slack so thin
/// words are easy to hit. `None` if the point isn't on text.
pub fn word_at(words: &[Word], point: (f32, f32)) -> Option<usize> {
    let slack = |w: &Word| (w.h * 0.25).max(2.0);
    words.iter().position(|w| w.contains(point, slack(w)))
}

/// The word nearest to a point, for dragging: past the end of a line picks
/// that line's last word, between lines picks the closer line.
pub fn nearest_word(words: &[Word], (px, py): (f32, f32)) -> Option<usize> {
    // The line whose words are vertically closest...
    let line = words
        .iter()
        .min_by(|a, b| {
            let da = (a.center_y() - py).abs();
            let db = (b.center_y() - py).abs();
            da.total_cmp(&db)
        })?
        .line;
    // ...then the closest word on it.
    words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.line == line)
        .min_by(|(_, a), (_, b)| a.dx(px).total_cmp(&b.dx(px)))
        .map(|(i, _)| i)
}

/// First and last selected word, in reading order.
pub fn range((a, b): Selection) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// The selected text: words on a line joined by spaces, lines by newlines.
pub fn selected_text(words: &[Word], selection: Selection) -> String {
    let (first, last) = range(selection);
    let mut out = String::new();
    let mut prev_line = None;
    for w in words.iter().take(last + 1).skip(first) {
        match prev_line {
            Some(l) if l == w.line => out.push(' '),
            Some(_) => out.push('\n'),
            None => {}
        }
        out.push_str(&w.text);
        prev_line = Some(w.line);
    }
    out
}

/// Everything, as a selection (None if there are no words).
pub fn select_all(words: &[Word]) -> Option<Selection> {
    (!words.is_empty()).then(|| (0, words.len() - 1))
}

/// Width and height of a PNG, from its header (no decoding).
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two lines: "Total due: 42" and "Pay by Friday".
    fn words() -> Vec<Word> {
        let w = |text: &str, x: f32, y: f32, line| Word {
            text: text.into(),
            x,
            y,
            w: 10.0 * text.len() as f32,
            h: 20.0,
            line,
        };
        vec![
            w("Total", 10.0, 10.0, 0),
            w("due:", 70.0, 10.0, 0),
            w("42", 120.0, 10.0, 0),
            w("Pay", 10.0, 50.0, 1),
            w("by", 50.0, 50.0, 1),
            w("Friday", 80.0, 50.0, 1),
        ]
    }

    #[test]
    fn hit_testing() {
        let ws = words();
        assert_eq!(word_at(&ws, (15.0, 15.0)), Some(0));
        assert_eq!(word_at(&ws, (125.0, 20.0)), Some(2));
        // Between the lines and far right: not on text.
        assert_eq!(word_at(&ws, (300.0, 40.0)), None);
        // Dragging past the end of line 2 picks its last word.
        assert_eq!(nearest_word(&ws, (400.0, 58.0)), Some(5));
        // Closer to line 1 than line 2.
        assert_eq!(nearest_word(&ws, (75.0, 25.0)), Some(1));
    }

    #[test]
    fn text_of_a_selection() {
        let ws = words();
        assert_eq!(selected_text(&ws, (1, 1)), "due:");
        // Backwards drags work too, and lines are joined by newlines.
        assert_eq!(selected_text(&ws, (4, 1)), "due: 42\nPay by");
        let all = select_all(&ws).unwrap();
        assert_eq!(selected_text(&ws, all), "Total due: 42\nPay by Friday");
        assert_eq!(select_all(&[]), None);
    }

    #[test]
    fn png_header() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&1920u32.to_be_bytes());
        png.extend_from_slice(&1080u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((1920, 1080)));
        assert_eq!(png_size(b"GIF89a"), None);
    }
}
