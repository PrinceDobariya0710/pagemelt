//! CTC prefix beam search with a token n-gram language model (`indra_ocr/lm.py`,
//! Apache-2.0), and the reader for its `lm*.npz` tables.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;

const DEFAULT_BITS: u32 = 11;
/// A class under this probability at a step is not tried.
const CANDIDATE_FLOOR: f64 = 3e-3;
const BLANK_SKIP: f64 = 0.999;
const BEAM: usize = 8;
const TOP_K: usize = 8;
/// Entries remembered between lines.
const CACHE_MAX: usize = 1_000_000;
/// Largest table accepted from an archive, uncompressed.
const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;

/// A backoff table per history length: sorted keys and their log-probabilities.
#[derive(Debug)]
struct Level {
    keys: Vec<u64>,
    logp: Vec<f32>,
    history_keys: Vec<u64>,
    backoff: Vec<f32>,
}

#[derive(Debug)]
pub(super) struct NgramLm {
    bits: u32,
    vocab_size: f64,
    levels: Vec<Level>,
    max_logp: f64,
    cache: RefCell<HashMap<u64, f64>>,
}

/// The named `.npy` entries of an `.npz` (zip) archive: dtype and raw data.
struct Npz(HashMap<String, (String, Vec<u8>)>);

fn le(bytes: &[u8], at: usize, len: usize) -> Option<u64> {
    let field = bytes.get(at..at.checked_add(len)?)?;
    Some(field.iter().rev().fold(0, |v, &b| v << 8 | u64::from(b)))
}

impl Npz {
    fn read(zip: &[u8]) -> Option<Self> {
        let end = zip.windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let count = le(zip, end + 10, 2)?;
        let mut at = le(zip, end + 16, 4)? as usize;
        let mut entries = HashMap::new();
        for _ in 0..count {
            if zip.get(at..at + 4)? != b"PK\x01\x02" {
                return None;
            }
            let method = le(zip, at + 10, 2)?;
            let packed = le(zip, at + 20, 4)? as usize;
            let name_len = le(zip, at + 28, 2)? as usize;
            let skip = le(zip, at + 30, 2)? + le(zip, at + 32, 2)?;
            let local = le(zip, at + 42, 4)? as usize;
            let name = std::str::from_utf8(zip.get(at + 46..at + 46 + name_len)?).ok()?;
            let start = local + 30 + (le(zip, local + 26, 2)? + le(zip, local + 28, 2)?) as usize;
            let data = zip.get(start..start.checked_add(packed)?)?;
            let data = match method {
                0 => data.to_vec(),
                8 => {
                    let mut out = Vec::new();
                    flate2::read::DeflateDecoder::new(data)
                        .take(MAX_ENTRY_BYTES)
                        .read_to_end(&mut out)
                        .ok()?;
                    out
                }
                _ => return None,
            };
            entries.insert(name.trim_end_matches(".npy").to_owned(), npy(&data)?);
            at += 46 + name_len + skip as usize;
        }
        Some(Self(entries))
    }

    fn array<const N: usize, T>(
        &self,
        name: &str,
        dtype: &str,
        f: fn([u8; N]) -> T,
    ) -> Option<Vec<T>> {
        let (kind, data) = self.0.get(name)?;
        (kind == dtype).then(|| data.as_chunks::<N>().0.iter().map(|&c| f(c)).collect())
    }

    fn scalar(&self, name: &str) -> Option<i64> {
        self.array(name, "<i8", i64::from_le_bytes)?
            .first()
            .copied()
    }
}

/// The dtype and data of one `.npy` file (version 1).
fn npy(bytes: &[u8]) -> Option<(String, Vec<u8>)> {
    if bytes.get(..6)? != b"\x93NUMPY" || *bytes.get(6)? != 1 {
        return None;
    }
    let start = 10 + le(bytes, 8, 2)? as usize;
    let header = std::str::from_utf8(bytes.get(10..start)?).ok()?;
    let dtype = header.split("'descr':").nth(1)?.split('\'').nth(1)?;
    Some((dtype.to_owned(), bytes.get(start..)?.to_vec()))
}

fn log_add(a: f64, b: f64) -> f64 {
    if a == f64::NEG_INFINITY {
        return b;
    }
    if b == f64::NEG_INFINITY {
        return a;
    }
    let m = a.max(b);
    m + ((a - m).exp() + (b - m).exp()).ln()
}

impl NgramLm {
    /// `None` when `npz` is not a model table.
    pub fn parse(npz: &[u8]) -> Option<Self> {
        let z = Npz::read(npz)?;
        let order = u32::try_from(z.scalar("order")?).ok()?;
        let vocab_size = z.scalar("vocab_size")? as f64;
        let bits = match z.scalar("bits") {
            Some(b) => u32::try_from(b).ok()?,
            None => DEFAULT_BITS,
        };
        if order == 0 || bits == 0 || order.checked_mul(bits)? > 61 {
            return None;
        }
        let mut levels = Vec::new();
        for n in 0..order {
            let level = Level {
                keys: z.array(&format!("k{n}"), "<u8", u64::from_le_bytes)?,
                logp: z.array(&format!("v{n}"), "<f4", f32::from_le_bytes)?,
                history_keys: z.array(&format!("hk{n}"), "<u8", u64::from_le_bytes)?,
                backoff: z.array(&format!("hb{n}"), "<f4", f32::from_le_bytes)?,
            };
            if level.keys.len() != level.logp.len()
                || level.history_keys.len() != level.backoff.len()
            {
                return None;
            }
            levels.push(level);
        }
        let top = levels
            .iter()
            .flat_map(|l| &l.logp)
            .fold(-vocab_size.ln(), |m, &v| m.max(f64::from(v)));
        let backoffs: f64 = levels
            .iter()
            .filter_map(|l| l.backoff.iter().copied().reduce(f32::max))
            .map(|h| f64::from(h).max(0.0))
            .sum();
        Some(Self {
            bits,
            vocab_size,
            levels,
            max_logp: top + backoffs,
            cache: RefCell::default(),
        })
    }

    fn mask(&self, tokens: usize) -> u64 {
        (1u64 << (self.bits as usize * tokens)) - 1
    }

    /// Log-probability of `key`: the last `order - 1` tokens and then the token,
    /// packed `bits` each (0 = line start, `t + 1` = token `t`).
    fn logp(&self, key: u64) -> f64 {
        if let Some(&v) = self.cache.borrow().get(&key) {
            return v;
        }
        let token = key & self.mask(1);
        let history = key >> self.bits;
        let backoff = |n: usize| {
            let level = &self.levels[n];
            let h = history & self.mask(n);
            level
                .history_keys
                .binary_search(&h)
                .ok()
                .map(|i| f64::from(level.backoff[i]))
        };
        let mut seen = vec![backoff(0).unwrap_or(0.0)];
        for n in 1..self.levels.len() {
            match backoff(n) {
                Some(b) => seen.push(b),
                None => break,
            }
        }
        let mut acc = 0.0;
        let mut found = None;
        for n in (0..seen.len()).rev() {
            let level = &self.levels[n];
            let q = (history & self.mask(n)) << self.bits | token;
            if let Ok(i) = level.keys.binary_search(&q) {
                found = Some(acc + f64::from(level.logp[i]));
                break;
            }
            acc += seen[n];
        }
        let v = found.unwrap_or_else(|| acc - self.vocab_size.ln());
        let mut cache = self.cache.borrow_mut();
        if cache.len() < CACHE_MAX {
            cache.insert(key, v);
        }
        v
    }
}

/// The blank's log-probability and the likely classes of one step, best first.
#[derive(Debug, Default)]
pub(super) struct Step {
    blank: f64,
    classes: Vec<(usize, f64)>,
}

/// A step's search input from its logits.
pub(super) fn step(logits: &[f32]) -> Step {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let sum: f32 = logits.iter().map(|v| (v - max).exp()).sum();
    let log_sum = sum.ln();
    let logp = |v: f32| f64::from(v - max - log_sum);
    let floor = CANDIDATE_FLOOR.ln();
    let mut classes: Vec<(usize, f64)> = logits
        .iter()
        .enumerate()
        .map(|(c, &v)| (c, logp(v)))
        .filter(|&(_, p)| p >= floor)
        .collect();
    classes.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    classes.truncate(TOP_K);
    classes.retain(|&(c, _)| c != 0);
    Step {
        blank: logits.first().map_or(f64::NEG_INFINITY, |&v| logp(v)),
        classes,
    }
}

#[derive(Clone, Copy)]
struct Beam {
    node: usize,
    blank: f64,
    non_blank: f64,
    lm: f64,
    /// Index into the emitted-step list, `usize::MAX` for none.
    steps: usize,
    history: u64,
}

impl Beam {
    fn total(&self) -> f64 {
        log_add(self.blank, self.non_blank)
    }
}

/// The best reading of a line: token classes and the step each was first seen at.
pub(super) fn beam_search(
    steps: &[Step],
    lm: &NgramLm,
    alpha: f64,
    beta: f64,
) -> Vec<(usize, usize)> {
    const NONE: usize = usize::MAX;
    let history_mask = lm.mask(lm.levels.len() - 1);
    // A prefix is a node of a token trie; node 0 is the empty prefix.
    let mut nodes: Vec<(usize, usize)> = vec![(NONE, NONE)]; // (parent, token)
    let mut trie: HashMap<(usize, usize), usize> = HashMap::new();
    let mut emitted: Vec<(usize, usize)> = Vec::new(); // (step, earlier)
    let mut beams = vec![Beam {
        node: 0,
        blank: 0.0,
        non_blank: f64::NEG_INFINITY,
        lm: 0.0,
        steps: NONE,
        history: 0,
    }];
    let reach = beta + alpha * lm.max_logp;
    for (t, step) in steps.iter().enumerate() {
        if step.blank > BLANK_SKIP.ln() {
            for b in &mut beams {
                b.blank = b.total() + step.blank;
                b.non_blank = f64::NEG_INFINITY;
            }
            continue;
        }
        // Every beam's own entries first: the blank, and a repeat that collapses.
        let mut next: Vec<Beam> = Vec::new();
        let mut index: HashMap<usize, usize> = HashMap::new();
        for b in &beams {
            let last = nodes[b.node].1;
            let repeat = step
                .classes
                .iter()
                .find(|c| c.0 == last)
                .map_or(f64::NEG_INFINITY, |c| b.non_blank + c.1);
            index.insert(b.node, next.len());
            next.push(Beam {
                blank: b.total() + step.blank,
                non_blank: repeat,
                ..*b
            });
        }
        let mut floor = f64::NEG_INFINITY;
        if beams.len() >= BEAM {
            floor = next
                .iter()
                .map(|b| b.total() + b.lm)
                .fold(f64::INFINITY, f64::min)
                - 1e-9;
        }
        let mut extensions = Vec::new();
        for b in &beams {
            let last = nodes[b.node].1;
            let total = b.total();
            for &(c, p) in &step.classes {
                // After a blank, the same class is a new token.
                let new = if c == last { b.blank + p } else { total + p };
                if new == f64::NEG_INFINITY {
                    continue;
                }
                match trie.get(&(b.node, c)).and_then(|q| index.get(q)) {
                    Some(&i) => next[i].non_blank = log_add(next[i].non_blank, new),
                    None if new + b.lm + reach >= floor => extensions.push((*b, c, new)),
                    None => {}
                }
            }
        }
        for (b, c, new) in extensions {
            let lmp = lm.logp(b.history << lm.bits | (c as u64 + 1));
            let node = *trie.entry((b.node, c)).or_insert_with(|| {
                nodes.push((b.node, c));
                nodes.len() - 1
            });
            emitted.push((t, b.steps));
            let beam = Beam {
                node,
                blank: f64::NEG_INFINITY,
                non_blank: new,
                lm: b.lm + alpha * lmp + beta,
                steps: emitted.len() - 1,
                history: (b.history << lm.bits | (c as u64 + 1)) & history_mask,
            };
            match index.get(&node) {
                Some(&i) => next[i] = beam,
                None => {
                    index.insert(node, next.len());
                    next.push(beam);
                }
            }
        }
        // Stable, so ties keep insertion order as in the reference.
        next.sort_by(|a, b| (b.total() + b.lm).total_cmp(&(a.total() + a.lm)));
        next.truncate(BEAM);
        beams = next;
    }
    let Some(best) = beams.iter().reduce(|a, b| {
        if b.total() + b.lm > a.total() + a.lm {
            b
        } else {
            a
        }
    }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let (mut node, mut at) = (best.node, best.steps);
    while node > 0 && at != NONE {
        out.push((nodes[node].1, emitted[at].0));
        node = nodes[node].0;
        at = emitted[at].1;
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// A one-archive npz with a unigram table over two classes that prefers class 2.
    fn npz() -> Vec<u8> {
        let array = |descr: &str, data: Vec<u8>| {
            let header = format!("{{'descr': '{descr}', 'fortran_order': False, 'shape': (), }}");
            let mut out = b"\x93NUMPY\x01\x00".to_vec();
            out.extend((header.len() as u16).to_le_bytes());
            out.extend(header.bytes());
            out.extend(data);
            out
        };
        let entries = [
            ("order", array("<i8", 1i64.to_le_bytes().to_vec())),
            ("vocab_size", array("<i8", 2i64.to_le_bytes().to_vec())),
            (
                "k0",
                array(
                    "<u8",
                    [2u64, 3].iter().flat_map(|v| v.to_le_bytes()).collect(),
                ),
            ),
            (
                "v0",
                array(
                    "<f4",
                    [-3.0f32, -0.05]
                        .iter()
                        .flat_map(|v| v.to_le_bytes())
                        .collect(),
                ),
            ),
            ("hk0", array("<u8", 0u64.to_le_bytes().to_vec())),
            ("hb0", array("<f4", 0f32.to_le_bytes().to_vec())),
        ];
        let (mut zip, mut directory) = (Vec::new(), Vec::new());
        for (name, data) in &entries {
            let name = format!("{name}.npy");
            let mut packer =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            packer.write_all(data).unwrap();
            let packed = packer.finish().unwrap();
            let mut central = b"PK\x01\x02".to_vec();
            central.resize(46, 0);
            central[10] = 8;
            central[20..24].copy_from_slice(&(packed.len() as u32).to_le_bytes());
            central[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            central[42..46].copy_from_slice(&(zip.len() as u32).to_le_bytes());
            central.extend(name.bytes());
            directory.extend(central);
            let mut local = b"PK\x03\x04".to_vec();
            local.resize(30, 0);
            local[26..28].copy_from_slice(&(name.len() as u16).to_le_bytes());
            zip.extend(local);
            zip.extend(name.bytes());
            zip.extend(packed);
        }
        let at = zip.len() as u32;
        zip.extend(directory);
        let mut end = b"PK\x05\x06".to_vec();
        end.resize(22, 0);
        end[10] = entries.len() as u8;
        end[16..20].copy_from_slice(&at.to_le_bytes());
        zip.extend(end);
        zip
    }

    #[test]
    fn the_language_model_breaks_a_close_call() {
        let lm = NgramLm::parse(&npz()).unwrap();
        // The recognizer slightly prefers class 1; the language model prefers class 2.
        let steps = [step(&[-9.0, 1.0, 0.9])];
        assert_eq!(beam_search(&steps, &lm, 0.5, 1.5), [(2, 0)]);
        assert_eq!(beam_search(&steps, &lm, 0.0, 1.5), [(1, 0)]);
        assert!(NgramLm::parse(b"not a zip").is_none());
    }
}
