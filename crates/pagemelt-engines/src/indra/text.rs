//! Recognizer vocabularies, right-to-left text (`indra_ocr/vocab.py`, `rtl.py`)
//! and the few Unicode classes Indra's rules need.

use unicode_bidi::{BidiClass, bidi_class};
use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// Class 0 is the CTC blank; class `i + 1` is `chars[i]`.
#[derive(Debug)]
pub(super) struct Vocab {
    chars: Vec<String>,
    jamo: bool,
    commands: bool,
}

impl Vocab {
    pub fn new(chars: Vec<String>) -> Self {
        let jamo = chars.iter().any(|c| c == "\u{1100}");
        let commands = chars.iter().any(|c| c.chars().count() > 1);
        Self {
            chars,
            jamo,
            commands,
        }
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    /// The token of class `id`; empty for the blank and unknown classes.
    pub fn token(&self, id: usize) -> &str {
        id.checked_sub(1)
            .and_then(|i| self.chars.get(i))
            .map_or("", String::as_str)
    }

    pub fn decode<'a>(&self, tokens: impl Iterator<Item = &'a str>) -> String {
        let tokens: Vec<&str> = tokens.collect();
        if self.jamo {
            return tokens.concat().nfc().collect();
        }
        if !self.commands {
            return tokens.concat();
        }
        let mut out = String::new();
        for (k, t) in tokens.iter().enumerate() {
            out.push_str(t);
            // "\alpha" + "x" must not read back as "\alphax".
            let command = t.len() > 2
                && t.strip_prefix('\\')
                    .is_some_and(|n| n.chars().all(char::is_alphabetic));
            let letter_next = tokens
                .get(k + 1)
                .and_then(|n| n.chars().next())
                .is_some_and(char::is_alphabetic);
            if command && letter_next {
                out.push(' ');
            }
        }
        out
    }
}

pub(super) fn is_rtl(c: char) -> bool {
    matches!(bidi_class(c), BidiClass::R | BidiClass::AL)
}

fn is_ltr(c: char) -> bool {
    matches!(bidi_class(c), BidiClass::L | BidiClass::EN | BidiClass::AN)
}

fn is_mark(c: char) -> bool {
    matches!(
        c.general_category(),
        GeneralCategory::NonspacingMark | GeneralCategory::EnclosingMark
    )
}

/// East Asian wide characters.
// shortcut: the main wide blocks, not the full East Asian Width table; only the
// order model's line-length feature reads this.
pub(super) fn is_wide(c: char) -> bool {
    matches!(u32::from(c),
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0xA4CF | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6
        | 0x20000..=0x3FFFD)
}

fn mirror(cluster: &str) -> String {
    const FROM: &str = "()[]{}<>«»‹›";
    const TO: &str = ")(][}{><»«›‹";
    let mut chars = cluster.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let swapped = FROM
        .chars()
        .position(|c| c == first)
        .and_then(|i| TO.chars().nth(i))
        .unwrap_or(first);
    std::iter::once(swapped).chain(chars).collect()
}

/// `[start, end)` spans from a `strong` cluster to the last one before a `stop` cluster.
fn runs(kinds: &[u8], strong: u8, stop: u8) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut open: Option<(usize, usize)> = None;
    for (i, &k) in kinds.iter().chain([&b'#']).enumerate() {
        if k == strong {
            open = Some((open.map_or(i, |(s, _)| s), i));
        } else if (k == stop || k == b'#')
            && let Some((start, last)) = open.take()
        {
            spans.push((start, last + 1));
        }
    }
    spans
}

/// Logical order to visual order and back (a small subset of UAX #9, its own
/// inverse). `base_rtl`: the paragraph direction when known.
pub(super) fn flip(text: &str, base_rtl: Option<bool>) -> String {
    if !text.chars().any(is_rtl) {
        return text.to_owned();
    }
    let mut clusters: Vec<String> = Vec::new();
    for c in text.chars() {
        match clusters.last_mut() {
            Some(last) if is_mark(c) => last.push(c),
            _ => clusters.push(c.to_string()),
        }
    }
    let kinds: Vec<u8> = clusters
        .iter()
        .map(|cl| match cl.chars().next() {
            Some(c) if is_rtl(c) => b'R',
            Some(c) if is_ltr(c) => b'L',
            _ => b'N',
        })
        .collect();
    let rtl = base_rtl.unwrap_or_else(|| {
        let r = text.chars().filter(|&c| is_rtl(c)).count();
        let l = text
            .chars()
            .filter(|&c| bidi_class(c) == BidiClass::L)
            .count();
        r > l
    });
    if rtl {
        // LTR runs are kept whole, every other cluster stands alone; reverse the units.
        let mut units: Vec<String> = Vec::new();
        let mut i = 0;
        let n = clusters.len();
        for (a, b) in runs(&kinds, b'L', b'R').into_iter().chain([(n, n)]) {
            units.extend(clusters[i..a].iter().map(|c| mirror(c)));
            if a < b {
                units.push(clusters[a..b].concat());
            }
            i = b;
        }
        units.into_iter().rev().collect()
    } else {
        for (a, b) in runs(&kinds, b'R', b'L') {
            let reversed: Vec<String> = clusters[a..b].iter().rev().map(|c| mirror(c)).collect();
            clusters.splice(a..b, reversed);
        }
        clusters.concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtl_lines_come_out_in_logical_order() {
        assert_eq!(flip("abc 123", None), "abc 123");
        assert_eq!(flip("םולש", None), "שלום");
        assert_eq!(
            flip(&flip("שלום (abc) עולם", None), None),
            "שלום (abc) עולם"
        );
        assert_eq!(flip("see םולש now", None), "see שלום now");
    }

    #[test]
    fn a_latex_command_keeps_its_space() {
        let v = Vocab::new(vec!["\\alpha".into(), "x".into()]);
        assert_eq!(
            v.decode([v.token(1), v.token(2), v.token(0)].into_iter()),
            "\\alpha x"
        );
    }
}
