// SPDX-License-Identifier: GPL-3.0-or-later
//! The clipboard history on disk:
//!
//! ```text
//! ~/.local/share/lishkara/clipboard/
//!   index.json        items, newest first (metadata, text previews, OCR text)
//!   lock              taken while the index is changed
//!   items/<id>.txt    full text of a text item
//!   items/<id>.png    an image item
//!   items/<id>.words.json  OCR words of an image: [text, x, y, w, h, line]
//! ```
//!
//! Every change takes the lock, reads the index, changes it and writes it
//! back atomically (write a temporary file, then rename), so the watcher,
//! the OCR step and the window can all change it safely. Readers don't need
//! the lock: they always see a complete index.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Characters of a text item kept in the index for previews and search.
const PREVIEW_CHARS: usize = 2000;
/// Larger copies are skipped: a history is for things people paste again.
pub const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Image,
}

/// Text recognition of an image item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ocr {
    /// Not an image, or OCR is turned off.
    #[default]
    None,
    Pending,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub kind: Kind,
    /// Unix seconds when it was (last) copied.
    pub time: u64,
    /// SHA-256 of the content, to spot copies of the same thing.
    pub hash: String,
    /// Start of the text (text items).
    #[serde(default)]
    pub preview: String,
    /// Length of the full text in characters (text items).
    #[serde(default)]
    pub chars: usize,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub ocr: Ocr,
    /// The text found in an image.
    #[serde(default)]
    pub ocr_text: String,
}

impl Item {
    /// Text to search and to paste: the text, or what OCR read.
    pub fn text(&self) -> &str {
        match self.kind {
            Kind::Text => &self.preview,
            Kind::Image => &self.ocr_text,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Index {
    pub next_id: u64,
    /// Newest first.
    pub items: Vec<Item>,
}

/// What [`Store::add`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Added {
    New(u64),
    /// The same content was already there; it moved to the top.
    Again(u64),
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// `~/.local/share/lishkara/clipboard`
    pub fn default_location() -> Self {
        Self::new(lishkara_config::paths::data_dir().join("clipboard"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn index_path(&self) -> PathBuf {
        self.dir.join("index.json")
    }

    pub fn text_path(&self, id: u64) -> PathBuf {
        self.dir.join("items").join(format!("{id}.txt"))
    }

    pub fn image_path(&self, id: u64) -> PathBuf {
        self.dir.join("items").join(format!("{id}.png"))
    }

    pub fn words_path(&self, id: u64) -> PathBuf {
        self.dir.join("items").join(format!("{id}.words.json"))
    }

    /// The current index (no lock needed: writes are atomic).
    pub fn load(&self) -> Index {
        fs::read(self.index_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Change the index under the lock and save it.
    pub fn change<R>(&self, f: impl FnOnce(&mut Index, &Self) -> R) -> Result<R> {
        fs::create_dir_all(self.dir.join("items"))
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let lock = File::create(self.dir.join("lock"))?;
        lock.lock()?;
        let mut index = self.load();
        let result = f(&mut index, self);
        let tmp = self.dir.join("index.json.tmp");
        let mut file = File::create(&tmp)?;
        file.write_all(&serde_json::to_vec(&index)?)?;
        file.sync_all()?;
        fs::rename(&tmp, self.index_path())?;
        Ok(result)
    }

    /// Add copied text, or move it to the top if it's already there.
    pub fn add_text(&self, text: &str, max_items: usize) -> Result<Added> {
        let hash = hash(text.as_bytes());
        self.change(|index, store| {
            if let Some(id) = again(index, &hash) {
                return Ok(Added::Again(id));
            }
            let id = next_id(index);
            if text.chars().count() > PREVIEW_CHARS {
                fs::write(store.text_path(id), text)?;
            }
            index.items.insert(
                0,
                Item {
                    id,
                    kind: Kind::Text,
                    time: now(),
                    hash,
                    preview: text.chars().take(PREVIEW_CHARS).collect(),
                    chars: text.chars().count(),
                    pinned: false,
                    ocr: Ocr::None,
                    ocr_text: String::new(),
                },
            );
            prune(index, store, max_items);
            Ok(Added::New(id))
        })?
    }

    /// Add a copied PNG image, or move it to the top if it's already there.
    pub fn add_image(&self, png: &[u8], max_items: usize, ocr: bool) -> Result<Added> {
        let hash = hash(png);
        self.change(|index, store| {
            if let Some(id) = again(index, &hash) {
                return Ok(Added::Again(id));
            }
            let id = next_id(index);
            fs::write(store.image_path(id), png)?;
            index.items.insert(
                0,
                Item {
                    id,
                    kind: Kind::Image,
                    time: now(),
                    hash,
                    preview: String::new(),
                    chars: 0,
                    pinned: false,
                    ocr: if ocr { Ocr::Pending } else { Ocr::None },
                    ocr_text: String::new(),
                },
            );
            prune(index, store, max_items);
            Ok(Added::New(id))
        })?
    }

    /// Save what OCR read in an image.
    pub fn set_ocr(&self, id: u64, result: Result<(String, Vec<Word>), ()>) -> Result<()> {
        let words = match &result {
            Ok((_, words)) => Some(serde_json::to_vec(words)?),
            Err(()) => None,
        };
        self.change(|index, store| {
            let Some(item) = index.items.iter_mut().find(|i| i.id == id) else {
                return Ok(()); // deleted meanwhile
            };
            match result {
                Ok((text, _)) => {
                    item.ocr = Ocr::Done;
                    item.ocr_text = text.trim().to_string();
                    if let Some(words) = words {
                        fs::write(store.words_path(id), words)?;
                    }
                }
                Err(()) => item.ocr = Ocr::Failed,
            }
            anyhow::Ok(())
        })?
    }

    /// The full text of a text item.
    pub fn full_text(&self, item: &Item) -> String {
        if item.chars > item.preview.chars().count()
            && let Ok(t) = fs::read_to_string(self.text_path(item.id))
        {
            return t;
        }
        item.preview.clone()
    }

    /// OCR words of an image item, for Live Text.
    pub fn words(&self, id: u64) -> Vec<Word> {
        fs::read(self.words_path(id))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn remove(&self, id: u64) -> Result<()> {
        self.change(|index, store| {
            index.items.retain(|i| i.id != id);
            delete_files(store, id);
        })
    }

    pub fn set_pinned(&self, id: u64, pinned: bool) -> Result<()> {
        self.change(|index, _| {
            if let Some(item) = index.items.iter_mut().find(|i| i.id == id) {
                item.pinned = pinned;
            }
        })
    }

    /// Remove everything except pinned items.
    pub fn clear(&self) -> Result<()> {
        self.change(|index, store| {
            for item in index.items.iter().filter(|i| !i.pinned) {
                delete_files(store, item.id);
            }
            index.items.retain(|i| i.pinned);
        })
    }
}

/// An OCR word: text, x, y, width, height (image pixels), line number.
pub type Word = lishkara_client::Word;

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn next_id(index: &mut Index) -> u64 {
    index.next_id += 1;
    index.next_id
}

/// If this content is already in the history, move it to the top.
fn again(index: &mut Index, hash: &str) -> Option<u64> {
    let pos = index.items.iter().position(|i| i.hash == hash)?;
    let mut item = index.items.remove(pos);
    item.time = now();
    let id = item.id;
    index.items.insert(0, item);
    Some(id)
}

/// Keep at most `max_items` unpinned items; the oldest go first.
fn prune(index: &mut Index, store: &Store, max_items: usize) {
    let mut unpinned = 0;
    index.items.retain(|item| {
        if item.pinned {
            return true;
        }
        unpinned += 1;
        if unpinned > max_items {
            delete_files(store, item.id);
            return false;
        }
        true
    });
}

fn delete_files(store: &Store, id: u64) {
    for path in [
        store.text_path(id),
        store.image_path(id),
        store.words_path(id),
    ] {
        let _ = fs::remove_file(path);
    }
}

/// "just now", "5 min ago", "3 h ago", "2 days ago"
pub fn age(time: u64, now: u64) -> String {
    let s = now.saturating_sub(time);
    match s {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86400 => format!("{} h ago", s / 3600),
        86400..172800 => "yesterday".into(),
        _ => format!("{} days ago", s / 86400),
    }
}

/// Whether an item matches a search: every word appears, in any order,
/// ignoring case. Searches the text and the text found in images.
pub fn matches(item: &Item, query: &str) -> bool {
    let haystack = item.text().to_lowercase();
    query
        .split_whitespace()
        .all(|w| haystack.contains(&w.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "lishkara-clip-test-{}-{}",
            std::process::id(),
            rand_suffix()
        ));
        (Store::new(&dir), dir)
    }

    fn rand_suffix() -> u128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }

    #[test]
    fn adds_newest_first_and_dedupes() {
        let (s, dir) = store();
        assert_eq!(s.add_text("one", 10).unwrap(), Added::New(1));
        assert_eq!(s.add_text("two", 10).unwrap(), Added::New(2));
        // Copying "one" again moves it to the top instead of adding it.
        assert_eq!(s.add_text("one", 10).unwrap(), Added::Again(1));
        let ids: Vec<u64> = s.load().items.iter().map(|i| i.id).collect();
        assert_eq!(ids, [1, 2]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn prunes_oldest_but_keeps_pinned() {
        let (s, dir) = store();
        s.add_text("a", 2).unwrap();
        s.set_pinned(1, true).unwrap();
        s.add_text("b", 2).unwrap();
        s.add_text("c", 2).unwrap();
        s.add_text("d", 2).unwrap();
        let texts: Vec<String> = s.load().items.iter().map(|i| i.preview.clone()).collect();
        assert_eq!(texts, ["d", "c", "a"]);
        s.clear().unwrap();
        assert_eq!(s.load().items.len(), 1); // the pinned one stays
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn long_text_is_kept_in_full() {
        let (s, dir) = store();
        let long = "x".repeat(PREVIEW_CHARS + 10);
        s.add_text(&long, 10).unwrap();
        let item = s.load().items[0].clone();
        assert_eq!(item.preview.len(), PREVIEW_CHARS);
        assert_eq!(s.full_text(&item), long);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn images_get_ocr_text() {
        let (s, dir) = store();
        let png = b"\x89PNG fake";
        assert_eq!(s.add_image(png, 10, true).unwrap(), Added::New(1));
        assert_eq!(s.load().items[0].ocr, Ocr::Pending);
        let words = vec![
            ("Total:".into(), 1, 2, 3, 4, 0),
            ("42".into(), 5, 2, 3, 4, 0),
        ];
        s.set_ocr(1, Ok(("Total: 42\n".into(), words))).unwrap();
        let item = s.load().items[0].clone();
        assert_eq!((item.ocr, item.ocr_text.as_str()), (Ocr::Done, "Total: 42"));
        assert!(matches(&item, "total 42"));
        assert_eq!(s.words(1).len(), 2);
        s.remove(1).unwrap();
        assert!(!s.image_path(1).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn search_and_age() {
        let item = Item {
            id: 1,
            kind: Kind::Text,
            time: 0,
            hash: String::new(),
            preview: "Meeting at Noon, room 4".into(),
            chars: 23,
            pinned: false,
            ocr: Ocr::None,
            ocr_text: String::new(),
        };
        assert!(matches(&item, "room noon"));
        assert!(!matches(&item, "lunch"));
        assert_eq!(age(100, 130), "just now");
        assert_eq!(age(0, 7200), "2 h ago");
    }
}
