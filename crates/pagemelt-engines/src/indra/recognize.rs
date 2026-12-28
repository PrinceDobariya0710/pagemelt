//! Line recognition: CTC decoding, the script and handwriting routers, and the
//! language models (`OrtOCR.recognize`, Apache-2.0).

use std::path::Path;

use serde_json::Value;

use super::crop::{PAD_X, crop_line, is_dark_line, pad_batch, width_batches};
use super::detect::Rect;
use super::img::{FImg, Gray};
use super::lines::{Line, Tok};
use super::lm::{NgramLm, beam_search, step};
use super::session::{Model, Result, err, floats, input, ints};
use super::text::Vocab;

/// A line under this confidence gets no text.
const MIN_CONF: f32 = 0.5;
/// Under this confidence the language model re-reads a line.
const LM_GATE: f64 = 0.9;
const LM_ALPHA: f64 = 0.5;
const LM_BETA: f64 = 1.5;
/// Below this probability the main recognizer reads a routed line as well.
const ROUTE_SURE: f32 = 0.95;
const HW_ROUTE_MIN: f64 = 0.5;

#[derive(Debug)]
struct Language {
    model: NgramLm,
    alpha: f64,
    beta: f64,
    gate: f64,
}

/// One recognizer and how to feed it.
#[derive(Debug)]
struct Reader {
    model: Model,
    height: usize,
    /// Line bands stacked above and below that the model also sees.
    window: usize,
    widen: f64,
    lm: Option<usize>,
}

#[derive(Debug)]
struct Group {
    name: String,
    reader: Reader,
    vocab: Vocab,
}

#[derive(Debug)]
pub(super) struct Recognizers {
    base: Reader,
    pub vocab: Vocab,
    groups: Vec<Group>,
    /// The script classifier and the group of each of its classes.
    script: Option<(Model, Vec<String>)>,
    /// The handwriting classifier, its threshold and the handwriting recognizer.
    handwriting: Option<(Model, f64, Reader)>,
    languages: Vec<Language>,
}

fn vocab(meta: &Value, key: &str) -> Result<Vocab> {
    // Each vocabulary is JSON nested in a string: {"blank": 0, "chars": [..]}.
    let nested: Option<Value> = meta[key]
        .as_str()
        .and_then(|s| serde_json::from_str(s).ok());
    let chars = nested
        .as_ref()
        .and_then(|v| v["chars"].as_array())
        .ok_or_else(|| err(format!("meta.json has no {key}")))?;
    Ok(Vocab::new(
        chars
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    ))
}

fn number(meta: &Value, key: &str) -> Result<usize> {
    meta[key]
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&v| v > 0 && v <= 8192)
        .ok_or_else(|| err(format!("meta.json has no usable {key}")))
}

impl Recognizers {
    /// Loads what `dir` holds: the tiny set has only the main recognizer.
    pub fn load(dir: &Path, meta: &Value) -> Result<Self> {
        let height = number(meta, "rec_height")?;
        let window = number(meta, "rec_window").unwrap_or(1);
        let mut languages = Vec::new();
        let mut language = |name: &str| -> Result<Option<usize>> {
            let file = dir.join(match name {
                "base" => "lm.npz".to_owned(),
                g => format!("lm_{g}.npz"),
            });
            if !file.is_file() {
                return Ok(None);
            }
            let bytes = std::fs::read(&file).map_err(err)?;
            let model = NgramLm::parse(&bytes)
                .ok_or_else(|| err(format!("{} is damaged", file.display())))?;
            let params = &meta["lm_params"][name];
            languages.push(Language {
                model,
                alpha: params["alpha"].as_f64().unwrap_or(LM_ALPHA),
                beta: params["beta"].as_f64().unwrap_or(LM_BETA),
                gate: params["gate"].as_f64().unwrap_or(LM_GATE),
            });
            Ok(Some(languages.len() - 1))
        };
        let base = Reader {
            model: Model::load(&dir.join("rec.onnx"))?,
            height,
            window,
            widen: 1.0,
            lm: language("base")?,
        };
        let optional = |name: &str| -> Result<Option<Model>> {
            let path = dir.join(name);
            path.is_file().then(|| Model::load(&path)).transpose()
        };
        let mut groups = Vec::new();
        for name in ["cjk", "rtl", "world"] {
            let Some(model) = optional(&format!("rec_{name}.onnx"))? else {
                continue;
            };
            groups.push(Group {
                name: name.to_owned(),
                vocab: vocab(meta, &format!("vocab_{name}"))?,
                reader: Reader {
                    model,
                    height,
                    window: 1,
                    widen: meta[format!("rec_xscale_{name}")].as_f64().unwrap_or(1.0),
                    lm: language(name)?,
                },
            });
        }
        let script = if groups.is_empty() {
            None
        } else {
            optional("script.onnx")?.map(|model| {
                let names = meta["script_groups"].as_array().map_or_else(
                    || ["base", "cjk", "rtl", "other"].map(str::to_owned).to_vec(),
                    |a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    },
                );
                (model, names)
            })
        };
        let handwriting = match (optional("rec_hw.onnx")?, optional("hw.onnx")?) {
            (Some(model), Some(classifier)) => Some((
                classifier,
                meta["hw_route_min"].as_f64().unwrap_or(HW_ROUTE_MIN),
                Reader {
                    model,
                    height: number(meta, "rec_hw_height").unwrap_or(height),
                    window: number(meta, "rec_hw_window").unwrap_or(window),
                    widen: 1.0,
                    lm: base.lm,
                },
            )),
            _ => None,
        };
        Ok(Self {
            base,
            vocab: vocab(meta, "vocab")?,
            groups,
            script,
            handwriting,
            languages,
        })
    }

    /// Runs a classifier over line crops; `each` gets a line's output row.
    fn classify(model: &Model, crops: &[FImg], mut each: impl FnMut(usize, &[f32])) -> Result<()> {
        let widths: Vec<usize> = crops.iter().map(|c| c.w).collect();
        for batch in width_batches(&widths) {
            let lines: Vec<&FImg> = batch.iter().map(|&i| &crops[i]).collect();
            let (data, h, w, lengths) = pad_batch(&lines);
            let inputs = vec![
                input("x", vec![batch.len(), 1, h, w], data)?,
                input("widths", vec![batch.len()], lengths)?,
            ];
            model.run(inputs, |out| {
                let (_, p) = floats(out, 0)?;
                let per_line = p.len() / batch.len();
                if per_line == 0 {
                    return Err(err("empty classifier output"));
                }
                for (row, &i) in p.chunks(per_line).zip(&batch) {
                    each(i, row);
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Reads the `selected` lines with one recognizer, keeping a reading when it
    /// is surer than the one a line already has.
    #[allow(clippy::too_many_arguments)] // the page's lines, crops and readings, side by side
    fn read_with(
        &self,
        reader: &Reader,
        group: Option<&Vocab>,
        lines: &[Rect],
        // One-band crops, which set batching and the x scale, and what the model sees.
        (crops, source): (&[FImg], &[FImg]),
        selected: &[usize],
        best: &mut [f32],
        out: &mut [Line],
    ) -> Result<()> {
        if selected.is_empty() {
            return Ok(());
        }
        let vocabulary = group.unwrap_or(&self.vocab);
        let widths: Vec<usize> = selected.iter().map(|&j| crops[j].w).collect();
        for batch in width_batches(&widths) {
            let ids: Vec<usize> = batch.iter().map(|&i| selected[i]).collect();
            let widened: Vec<FImg> = if reader.widen == 1.0 {
                Vec::new()
            } else {
                ids.iter()
                    .map(|&j| {
                        let w = (source[j].w as f64 * reader.widen).round_ties_even() as usize;
                        source[j].widen(w.max(8))
                    })
                    .collect()
            };
            let images: Vec<&FImg> = if widened.is_empty() {
                ids.iter().map(|&j| &source[j]).collect()
            } else {
                widened.iter().collect()
            };
            let (data, h, w, lengths) = pad_batch(&images);
            let inputs = vec![
                input("x", vec![ids.len(), 1, h, w], data)?,
                input("widths", vec![ids.len()], lengths)?,
            ];
            reader.model.run(inputs, |outputs| {
                let (shape, seq) = ints(outputs, 0)?;
                let (_, used) = ints(outputs, 1)?;
                let (logit_shape, logits) = floats(outputs, 2)?;
                let (&[b, t], &[_, _, classes]) = (shape.as_slice(), logit_shape.as_slice()) else {
                    return Err(err("unexpected recognizer output"));
                };
                if b != ids.len()
                    || used.len() != b
                    || logits.len() != b * t * classes
                    || classes == 0
                {
                    return Err(err("unexpected recognizer output"));
                }
                if classes <= vocabulary.len() {
                    return Err(err("the recognizer and meta.json do not match"));
                }
                let stride = w as f64 / t.max(1) as f64;
                for (k, &j) in ids.iter().enumerate() {
                    let n = usize::try_from(used[k]).unwrap_or(0).min(t);
                    let row = &seq[k * t..k * t + n];
                    let frame =
                        |i: usize| &logits[(k * t + i) * classes..(k * t + i + 1) * classes];
                    let kept: Vec<usize> = (0..n)
                        .filter(|&i| row[i] != 0 && (i == 0 || row[i] != row[i - 1]))
                        .collect();
                    let conf = if kept.is_empty() {
                        0.0
                    } else {
                        kept.iter().map(|&i| peak(frame(i))).sum::<f32>() / kept.len() as f32
                    };
                    let mut chosen: Vec<(usize, usize)> = kept
                        .iter()
                        .map(|&i| (usize::try_from(row[i]).unwrap_or(0), i))
                        .collect();
                    if let Some(lm) = reader.lm.map(|i| &self.languages[i])
                        && conf >= MIN_CONF
                        && f64::from(conf) < lm.gate
                    {
                        let steps: Vec<_> = (0..n).map(|i| step(frame(i))).collect();
                        chosen = beam_search(&steps, &lm.model, lm.alpha, lm.beta);
                    }
                    if conf <= best[j] {
                        continue;
                    }
                    best[j] = conf;
                    let [x0, y0, x1, y1] = lines[j].map(f64::from);
                    let h = (y1 - y0).max(1.0);
                    let left = (x0 - PAD_X * h).floor();
                    let width = (x1 + PAD_X * h).ceil() - left;
                    let f = width / (crops[j].w as f64 * reader.widen);
                    let toks: Vec<Tok> = if conf >= MIN_CONF {
                        chosen
                            .iter()
                            .map(|&(id, at)| Tok {
                                s: vocabulary.token(id).to_owned(),
                                x: (left + (at as f64 + 0.5) * stride * f) as f32,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    out[j] = Line {
                        bbox: lines[j],
                        text: vocabulary.decode(toks.iter().map(|t| t.s.as_str())),
                        conf,
                        toks,
                        chars: group.is_some(),
                    };
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Reads every line box. `vertical`: the page was set in vertical columns, so
    /// every line goes to the CJK recognizer.
    pub fn read(&self, gray: &Gray, boxes: &[Rect], vertical: bool) -> Result<Vec<Line>> {
        let dark: Vec<bool> = boxes.iter().map(|b| is_dark_line(gray, b)).collect();
        let crop = |reader: &Reader, window: usize| -> Vec<FImg> {
            boxes
                .iter()
                .zip(&dark)
                .map(|(b, &d)| crop_line(gray, b, reader.height, window, d))
                .collect()
        };
        // Line bands for the classifiers and group recognizers; the main one sees more.
        let bands = crop(&self.base, 1);
        let tall = (self.base.window > 1).then(|| crop(&self.base, self.base.window));
        let mut out: Vec<Line> = boxes
            .iter()
            .map(|&bbox| Line {
                bbox,
                text: String::new(),
                conf: 0.0,
                toks: Vec::new(),
                chars: false,
            })
            .collect();
        let mut best = vec![-1.0f32; boxes.len()];
        let mut base: Vec<usize> = (0..boxes.len()).collect();
        let mut routed: Vec<(&Group, Vec<usize>)> = Vec::new();
        let cjk = self.groups.iter().find(|g| g.name == "cjk");
        if let Some(cjk) = cjk.filter(|_| vertical) {
            routed.push((cjk, std::mem::take(&mut base)));
        } else if let Some((model, names)) = &self.script {
            let mut route = vec![(None, true); boxes.len()];
            Self::classify(model, &bands, |i, p| {
                let mut k = 0;
                for c in 1..p.len() {
                    if p[c] > p[k] {
                        k = c;
                    }
                }
                let group = names
                    .get(k)
                    .and_then(|n| self.groups.iter().position(|g| &g.name == n));
                route[i] = (group, p[k] > ROUTE_SURE);
            })?;
            // A line the router is unsure of is read by the main recognizer as well.
            base.retain(|&i| route[i].0.is_none() || !route[i].1);
            for (g, group) in self.groups.iter().enumerate() {
                let lines = (0..boxes.len())
                    .filter(|&i| route[i].0 == Some(g))
                    .collect();
                routed.push((group, lines));
            }
        }
        let mut handwriting = None;
        if let Some((classifier, threshold, reader)) = &self.handwriting
            && !vertical
        {
            let mut is_hw = vec![false; boxes.len()];
            Self::classify(classifier, &bands, |i, p| {
                is_hw[i] = p.first().is_some_and(|&v| f64::from(v) >= *threshold);
            })?;
            let lines: Vec<usize> = base.iter().copied().filter(|&i| is_hw[i]).collect();
            base.retain(|&i| !is_hw[i]);
            let crop = |window| {
                let mut crops = vec![FImg::default(); boxes.len()];
                for &i in &lines {
                    crops[i] = crop_line(gray, &boxes[i], reader.height, window, dark[i]);
                }
                crops
            };
            handwriting = Some((reader, crop(1), crop(reader.window), lines));
        }
        let main = tall.as_ref().unwrap_or(&bands);
        self.read_with(
            &self.base,
            None,
            boxes,
            (&bands, main),
            &base,
            &mut best,
            &mut out,
        )?;
        for (group, lines) in &routed {
            let vocab = Some(&group.vocab);
            self.read_with(
                &group.reader,
                vocab,
                boxes,
                (&bands, &bands),
                lines,
                &mut best,
                &mut out,
            )?;
        }
        if let Some((reader, crops, tall, lines)) = handwriting {
            self.read_with(
                reader,
                None,
                boxes,
                (&crops, &tall),
                &lines,
                &mut best,
                &mut out,
            )?;
        }
        Ok(out)
    }
}

/// The probability of the likeliest class of one step.
fn peak(logits: &[f32]) -> f32 {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    1.0 / logits.iter().map(|v| (v - max).exp()).sum::<f32>()
}
