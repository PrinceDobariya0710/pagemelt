//! Fuzzy string matching with the semantics of rapidfuzz `fuzz.ratio` /
//! `fuzz.partial_ratio` and fuzzysearch `find_near_matches`.
//!
//! All similarities are in `0.0..=1.0`. Lengths and positions count `char`s,
//! like Python's `str`.

use std::collections::HashMap;

/// Bit-parallel longest-common-subsequence against a fixed needle.
struct Needle {
    len: usize,
    masks: HashMap<char, Vec<u64>>,
}

impl Needle {
    fn new(chars: &[char]) -> Self {
        let words = chars.len().div_ceil(64);
        let mut masks: HashMap<char, Vec<u64>> = HashMap::new();
        for (i, c) in chars.iter().enumerate() {
            masks.entry(*c).or_insert_with(|| vec![0; words])[i / 64] |= 1 << (i % 64);
        }
        Self {
            len: chars.len(),
            masks,
        }
    }

    /// Length of the longest common subsequence of the needle and `text`.
    fn lcs(&self, text: &[char]) -> usize {
        let words = self.len.div_ceil(64);
        let mut v = vec![u64::MAX; words];
        for c in text {
            let Some(mask) = self.masks.get(c) else {
                continue;
            };
            let mut carry = false;
            for (word, m) in v.iter_mut().zip(mask) {
                let u = *word & m;
                let (sum, c1) = word.overflowing_add(u);
                let (sum, c2) = sum.overflowing_add(u64::from(carry));
                carry = c1 || c2;
                *word = sum | (*word & !u);
            }
        }
        let zeros: usize = v
            .iter()
            .enumerate()
            .map(|(i, word)| {
                let bits = (self.len - i * 64).min(64);
                let live = if bits == 64 {
                    u64::MAX
                } else {
                    (1u64 << bits) - 1
                };
                (!word & live).count_ones() as usize
            })
            .sum();
        zeros
    }
}

fn similarity(lcs: usize, total: usize) -> f64 {
    if total == 0 {
        return 1.0;
    }
    // Same operation order as rapidfuzz so threshold comparisons agree.
    let indel = (total - 2 * lcs) as f64;
    ((1.0 - indel / total as f64) * 100.0) / 100.0
}

/// Normalised Indel similarity (rapidfuzz `fuzz.ratio`).
pub fn ratio(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    similarity(Needle::new(&a).lcs(&b), a.len() + b.len())
}

/// Best `ratio` of the shorter string against any window of the longer one
/// (rapidfuzz `fuzz.partial_ratio`, including the clipped end windows).
pub fn partial_ratio(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if short.is_empty() || long.is_empty() {
        return if short.len() == long.len() { 1.0 } else { 0.0 };
    }
    if long.windows(short.len()).any(|w| w == short.as_slice()) {
        return 1.0;
    }
    let needle = Needle::new(short);
    let n = short.len();
    let score = |window: &[char]| similarity(needle.lcs(window), n + window.len());
    let full = long.windows(n).map(score);
    let prefixes = (1..n).map(|i| score(&long[..i]));
    let suffixes = (1..n).map(|i| score(&long[long.len() - i..]));
    full.chain(prefixes).chain(suffixes).fold(0.0, f64::max)
}

/// Start positions of substrings of `text` within `max_edits` Levenshtein
/// edits of `needle` (the role of fuzzysearch `find_near_matches`).
///
/// Positions are comparable with each other within one call site only: byte
/// offsets when `max_edits == 0`, char offsets otherwise.
pub fn near_match_starts(needle: &str, text: &str, max_edits: usize) -> Vec<usize> {
    if max_edits == 0 {
        return text.match_indices(needle).map(|(i, _)| i).collect();
    }
    let needle: Vec<char> = needle.chars().collect();
    let m = needle.len();
    // Sellers' algorithm; each cell carries (edits, start of the match).
    let mut column: Vec<(usize, usize)> = (0..=m).map(|i| (i, 0)).collect();
    let mut starts = Vec::new();
    for (j, c) in text.chars().enumerate() {
        let mut next = Vec::with_capacity(m + 1);
        next.push((0, j + 1));
        for i in 1..=m {
            let diagonal = (
                column[i - 1].0 + usize::from(needle[i - 1] != c),
                column[i - 1].1,
            );
            let skip_text = (column[i].0 + 1, column[i].1);
            let skip_needle = (next[i - 1].0 + 1, next[i - 1].1);
            next.push(diagonal.min(skip_text).min(skip_needle));
        }
        if next[m].0 <= max_edits {
            starts.push(next[m].1);
        }
        column = next;
    }
    starts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_matches_rapidfuzz_examples() {
        assert_eq!(ratio("abc", "abc"), 1.0);
        assert!((ratio("abcd", "abce") - 0.75).abs() < 1e-12);
        assert_eq!(ratio("", ""), 1.0);
        assert_eq!(ratio("a", ""), 0.0);
    }

    #[test]
    fn partial_ratio_finds_window_and_tolerates_edits() {
        assert_eq!(partial_ratio("cat", "the cat sat"), 1.0);
        assert!(partial_ratio("hello wxrld", "say hello world now") > 0.9);
        assert!(partial_ratio("zzzzzz", "say hello world now") < 0.3);
    }

    #[test]
    fn long_needle_crosses_word_boundary() {
        let needle = "x".repeat(130);
        let hay = format!("ab{}cd", needle);
        assert_eq!(partial_ratio(&needle, &hay), 1.0);
        let hay = format!("ab{}cd", "x".repeat(129));
        assert!((ratio(&needle, &hay) - 0.9809).abs() < 1e-3);
    }

    #[test]
    fn near_matches_respect_edit_budget() {
        assert_eq!(near_match_starts("cat", "a cat", 0), vec![2]);
        assert!(!near_match_starts("cart", "a cat", 1).is_empty());
        assert!(near_match_starts("dog", "a cat", 1).is_empty());
    }
}
