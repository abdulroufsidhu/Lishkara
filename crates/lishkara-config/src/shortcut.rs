// SPDX-License-Identifier: GPL-3.0-or-later
//! The hotkeys Lishkara's programs have in COSMIC: read and change them in
//! COSMIC's own list of custom shortcuts, the file COSMIC Settings → Keyboard
//! → Custom shortcuts edits, so both always agree.
//!
//! The file is RON, one entry per shortcut:
//!
//! ```text
//! {
//!     (
//!         modifiers: [Super],
//!         key: "v",
//!         description: Some("Clipboard history"),
//!     ): Spawn("/usr/bin/lishkara-clipboard"),
//! }
//! ```
//!
//! Only the entry that starts the given program is touched; everything else
//! in the file stays as it is.

use std::path::PathBuf;

use anyhow::{Context, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    /// COSMIC's names: `Super`, `Ctrl`, `Alt`, `Shift`.
    pub modifiers: Vec<String>,
    /// As COSMIC writes it: `"v"`, `"Return"`, …
    pub key: String,
}

impl Shortcut {
    pub fn new(modifiers: &[&str], key: &str) -> Self {
        Shortcut {
            modifiers: modifiers.iter().map(|m| m.to_string()).collect(),
            key: key.to_string(),
        }
    }

    /// How people write it: `Super+Shift+V`.
    pub fn label(&self) -> String {
        let mut key = self.key.clone();
        if key.chars().count() == 1 {
            key = key.to_uppercase();
        }
        let mut parts = self.modifiers.clone();
        parts.push(key);
        parts.join("+")
    }
}

/// `~/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom`
pub fn file() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| "/".into())
                .join(".config")
        });
    config.join("cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom")
}

/// The shortcut that starts `program` (a name like `lishkara-clipboard`).
pub fn get(program: &str) -> Option<Shortcut> {
    let text = std::fs::read_to_string(file()).ok()?;
    let (start, end) = find(&text, program)?;
    parse(&text[start..end])
}

/// Make `shortcut` start `command` (a full path ending in the program's name),
/// replacing the shortcut that started it before, or adding one.
pub fn set(command: &str, description: &str, shortcut: &Shortcut) -> Result<()> {
    let path = file();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let program = command.rsplit('/').next().unwrap_or(command);
    let new = with(&text, program, command, description, shortcut);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    // Written next to it and moved into place, so COSMIC never reads half a file.
    let tmp = path.with_extension("lishkara-new");
    std::fs::write(&tmp, new).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

/// `text` with `program`'s shortcut changed to `shortcut`.
fn with(text: &str, program: &str, command: &str, description: &str, s: &Shortcut) -> String {
    let modifiers = format!("[{}]", s.modifiers.join(", "));
    let key = format!("\"{}\"", s.key.replace('"', ""));
    if let Some((start, end)) = find(text, program) {
        let mut entry = text[start..end].to_string();
        if let Some(r) = value_range(&entry, "modifiers") {
            entry.replace_range(r, &modifiers);
        }
        if let Some(r) = value_range(&entry, "key") {
            entry.replace_range(r, &key);
        }
        return format!("{}{}{}", &text[..start], entry, &text[end..]);
    }
    let entry = format!(
        "    (\n        modifiers: {modifiers},\n        key: {key},\n        description: Some(\"{}\"),\n    ): Spawn(\"{}\"),\n",
        description.replace('"', ""),
        command.replace('"', "")
    );
    match text.rfind('}') {
        Some(close) => {
            let before = text[..close].trim_end();
            let comma = if before.ends_with(',') || before.ends_with('{') {
                ""
            } else {
                ","
            };
            format!("{before}{comma}\n{entry}{}", &text[close..])
        }
        None => format!("{{\n{entry}}}\n"),
    }
}

/// What already uses `shortcut`, in COSMIC's own shortcuts or the custom
/// ones (other than `program`): `None` when it's free.
pub fn taken_by(shortcut: &Shortcut, program: &str) -> Option<String> {
    let system = std::path::Path::new("/usr/share/cosmic/com.system76.CosmicSettings.Shortcuts/v1");
    for path in [
        file(),
        system.join("defaults"),
        system.join("system_actions"),
    ] {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (s, action) in entries(&text) {
            if same(&s, shortcut)
                && !action.contains(&format!("/{program}\""))
                && !action.contains(&format!("\"{program}\""))
            {
                return Some(action);
            }
        }
    }
    None
}

/// Every shortcut in a COSMIC shortcuts file, with what it does (as written
/// there: `Spawn("…")`, `Focus(Left)`, …).
fn entries(text: &str) -> Vec<(Shortcut, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = text[i..].find("modifiers:") {
        let start = i + at;
        i = start + 10;
        let Some(close) = text[start..].find("):") else {
            break;
        };
        let Some(s) = parse(&text[start..start + close]) else {
            continue;
        };
        let rest = &text[start + close + 2..];
        let action = rest
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches(',');
        out.push((s, action.to_string()));
    }
    out
}

/// The same keys, whatever order the modifiers are written in.
fn same(a: &Shortcut, b: &Shortcut) -> bool {
    let mut x = a.modifiers.clone();
    let mut y = b.modifiers.clone();
    x.sort();
    y.sort();
    x == y && a.key.eq_ignore_ascii_case(&b.key)
}

/// Where the key of the entry that spawns `program` is: from its `(` to its
/// `)`, the part before `: Spawn(…)`.
fn find(text: &str, program: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(i) = text[from..].find("Spawn(\"") {
        let at = from + i;
        from = at + 7;
        let rest = &text[from..];
        let arg = &rest[..rest.find('"')?];
        let name = arg.split_whitespace().next().unwrap_or("");
        if name != program && !name.ends_with(&format!("/{program}")) {
            continue;
        }
        // Back over `: ` to the `)` that closes the key, then to its `(`.
        let head = text[..at].trim_end().strip_suffix(':')?.trim_end();
        if !head.ends_with(')') {
            continue;
        }
        let end = head.len();
        let mut depth = 0;
        let mut quoted = false;
        for (j, c) in head.char_indices().rev() {
            match c {
                '"' => quoted = !quoted,
                ')' if !quoted => depth += 1,
                '(' if !quoted => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((j, end));
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// The byte range of `name`'s value in an entry: `[Super, Shift]` or `"v"`.
fn value_range(entry: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let label = format!("{name}:");
    let mut i = 0;
    loop {
        let at = i + entry[i..].find(&label)?;
        // Whole word only (`key:` isn't the end of `hotkey:`).
        let prev = entry[..at].chars().last();
        i = at + label.len();
        if prev.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let start = i + entry[i..].len() - entry[i..].trim_start().len();
        let rest = &entry[start..];
        let len = match rest.chars().next()? {
            '[' => rest.find(']')? + 1,
            '"' => rest[1..].find('"')? + 2,
            _ => return None,
        };
        return Some(start..start + len);
    }
}

fn parse(entry: &str) -> Option<Shortcut> {
    let m = &entry[value_range(entry, "modifiers")?];
    let k = &entry[value_range(entry, "key")?];
    Some(Shortcut {
        modifiers: m
            .trim_matches(|c| c == '[' || c == ']')
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        key: k.trim_matches('"').to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "{\n    (\n        modifiers: [Super],\n        key: \"v\",\n        description: Some(\"Clipboard history (all)\"),\n    ): Spawn(\"/usr/bin/lishkara-clipboard\"),\n    (\n        modifiers: [Super, Shift],\n        key: \"a\",\n        description: Some(\"AI agent\"),\n    ): Spawn(\"/usr/bin/lishkara-agent\"),\n}\n";

    #[test]
    fn reads() {
        let (s, e) = find(FILE, "lishkara-clipboard").unwrap();
        assert_eq!(parse(&FILE[s..e]).unwrap().label(), "Super+V");
        let (s, e) = find(FILE, "lishkara-agent").unwrap();
        assert_eq!(parse(&FILE[s..e]).unwrap().label(), "Super+Shift+A");
        assert!(find(FILE, "clipboard").is_none());
    }

    #[test]
    fn changes_only_that_entry() {
        let s = Shortcut::new(&["Ctrl", "Alt"], "v");
        let out = with(
            FILE,
            "lishkara-clipboard",
            "/usr/bin/lishkara-clipboard",
            "x",
            &s,
        );
        assert_eq!(out, FILE.replacen("[Super],", "[Ctrl, Alt],", 1));
        let compact = "{(modifiers: [Super], key: \"v\"): Spawn(\"lishkara-clipboard\")}";
        let out = with(
            compact,
            "lishkara-clipboard",
            "/x/lishkara-clipboard",
            "x",
            &s,
        );
        assert_eq!(
            out,
            "{(modifiers: [Ctrl, Alt], key: \"v\"): Spawn(\"lishkara-clipboard\")}"
        );
    }

    #[test]
    fn finds_what_uses_a_shortcut() {
        let system = "{\n    (modifiers: [Super], key: \"h\"): Focus(Left),\n    (modifiers: [Super, Shift], key: \"h\"): Move(Left),\n}";
        let all = entries(system);
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].1, "Move(Left)");
        assert!(same(&all[1].0, &Shortcut::new(&["Shift", "Super"], "H")));
        let custom = entries(FILE);
        assert_eq!(custom[0].1, "Spawn(\"/usr/bin/lishkara-clipboard\")");
        assert_eq!(custom[1].0.label(), "Super+Shift+A");
    }

    #[test]
    fn adds_when_missing() {
        let s = Shortcut::new(&["Super"], "v");
        let out = with(
            "",
            "lishkara-clipboard",
            "/usr/bin/lishkara-clipboard",
            "Clipboard history",
            &s,
        );
        let (a, b) = find(&out, "lishkara-clipboard").unwrap();
        assert_eq!(parse(&out[a..b]).unwrap(), s);
        let only_agent = FILE
            .split("    (\n        modifiers: [Super],")
            .next()
            .unwrap()
            .to_string()
            + "    (\n        modifiers: [Super, Shift],\n        key: \"a\",\n        description: None,\n    ): Spawn(\"/usr/bin/lishkara-agent\")\n}\n";
        let out = with(
            &only_agent,
            "lishkara-clipboard",
            "/usr/bin/lishkara-clipboard",
            "Clipboard history",
            &s,
        );
        assert!(out.contains("Spawn(\"/usr/bin/lishkara-agent\"),\n    (\n"));
        assert!(find(&out, "lishkara-clipboard").is_some());
        assert!(find(&out, "lishkara-agent").is_some());
    }
}
