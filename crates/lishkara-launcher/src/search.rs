// SPDX-License-Identifier: GPL-3.0-or-later
//! Ranking apps against what the user typed. Higher is better; None = hide.

/// `name`: the app's name. `extra`: generic name, keywords, description and
/// executable, which match with a lower score.
pub fn score(query: &str, name: &str, extra: &str) -> Option<u32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let name = name.to_lowercase();
    let extra = extra.to_lowercase();
    let words = |s: &str| {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let name_words = words(&name);
    if name.starts_with(&q) {
        return Some(100);
    }
    if name_words.iter().any(|w| w.starts_with(&q)) {
        return Some(80);
    }
    if name.contains(&q) {
        return Some(60);
    }
    // Every typed word starts some word of the app ("text ed" → Text Editor).
    let all_words: Vec<String> = name_words.into_iter().chain(words(&extra)).collect();
    if words(&q)
        .iter()
        .all(|qw| all_words.iter().any(|w| w.starts_with(qw.as_str())))
    {
        return Some(40);
    }
    if extra.contains(&q) {
        return Some(30);
    }
    // Letters in order, for quick sloppy typing ("chrm" → Chromium).
    let mut it = name.chars();
    if q.chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| it.any(|n| n == c))
    {
        return Some(10);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_beats_word_beats_contains() {
        let fi = score("fi", "Files", "").unwrap();
        let word = score("fi", "Disk Files", "").unwrap();
        let inside = score("il", "Files", "").unwrap();
        assert!(fi > word && word > inside);
    }

    #[test]
    fn keywords_and_fuzzy() {
        assert_eq!(
            score("browser", "Chromium", "web browser internet"),
            Some(40)
        );
        assert_eq!(score("chrm", "Chromium", ""), Some(10));
        assert_eq!(score("text ed", "Text Editor", ""), Some(100));
        assert_eq!(score("zzz", "Chromium", "web"), None);
    }

    #[test]
    fn empty_query_shows_everything() {
        assert_eq!(score("  ", "Anything", ""), Some(0));
    }
}
