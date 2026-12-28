//! Indra OCR by Datalab (github.com/datalab-to/indra), ported to Rust from
//! `indra_ocr` 1.3.1. The ported pre-processing, decoding and layout code is
//! Copyright Datalab, Apache License 2.0; see THIRD_PARTY_NOTICES.md.
//! The model weights are downloaded on the user's request, never bundled.
//!
//! This is upstream's `conv.ocr(image)` with `math=False`: page turn and skew,
//! line detection, recognition (script and handwriting routers, language
//! models), reading order, layout and tables. Not ported: math reading, reading
//! the PDF text layer (Pagemelt's router does that), and the opt-in extras.

mod crop;
mod detect;
mod img;
pub(crate) mod layout;
mod lines;
mod lm;
mod order;
mod recognize;
mod session;
mod table;
mod text;
mod turn;
mod verify;

use std::collections::HashMap;
use std::path::Path;

use pagemelt_core::document::{BBox, Block, BlockKind, Engine, INDRA_NAME};
use pagemelt_core::engine::{EngineError, OcrEngine, PageImage};
use pagemelt_core::indra::{self, Variant};
use pagemelt_core::limits;
use serde_json::Value;
use unicode_properties::UnicodeGeneralCategory;

use detect::Rect;
use img::{Gray, Interp};
use layout::{Grid, Part, split_blocks};
use lines::{CELL_GAP, Decoder, Line, SPLIT_GAP};
use order::{CLASSES, Square, class_of};
use recognize::Recognizers;
use session::{Model, Result, err, floats, input};
use turn::{Upright, VERTICAL};

/// The resolution upstream renders PDFs at.
pub(crate) const DPI: f32 = 200.0;
/// A turn is applied only above this probability.
const ORIENT_MIN: f32 = 0.95;
/// Probability of "runs top to bottom" at which lines are read each way.
const SIDEWAYS_MASS: f32 = 0.8;
/// Lines read per candidate turn.
const SIDEWAYS_LINES: usize = 8;
const THUMB_CONTEXT: f32 = 0.25;

struct Order {
    model: Model,
    thumb: (usize, usize),
    interp: Interp,
}

pub(crate) struct IndraOcr {
    det: Model,
    long_side: usize,
    rec: Recognizers,
    orient: Option<Model>,
    order: Order,
    tables: Option<table::TableModel>,
    verifier: Option<verify::Verifier>,
}

impl std::fmt::Debug for IndraOcr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IndraOcr").finish_non_exhaustive()
    }
}

/// Order, classes and same-block logits of a page's lines.
struct Layout {
    order: Vec<usize>,
    cls: Vec<f32>,
    same: Square,
}

/// Mirrors a box on a right-to-left page, so the first column is the right one.
fn mirror(b: Rect, width: f32, rtl: bool) -> Rect {
    if rtl {
        [width - b[2], b[1], width - b[0], b[3]]
    } else {
        b
    }
}

impl IndraOcr {
    pub(crate) fn load(dir: &Path, variant: Variant) -> Result<Self> {
        if !indra::installed(dir, variant) {
            return Err(err(indra::NOT_DOWNLOADED));
        }
        let read = |name: &str| std::fs::read(dir.join(name)).map_err(err);
        let meta: Value = serde_json::from_slice(&read("meta.json")?).map_err(err)?;
        let optional = |name: &str| -> Result<Option<Model>> {
            let path = dir.join(name);
            path.is_file().then(|| Model::load(&path)).transpose()
        };
        let order = Model::load(&dir.join("order.onnx"))?;
        let thumb = match order.input_shape("thumbs").as_deref() {
            Some(&[.., h, w]) if h > 0 && w > 0 && h <= 64 && w <= 256 => (h as usize, w as usize),
            _ => return Err(err("the order model takes no line thumbnails")),
        };
        let interp = if meta["order_thumbs_interp"] == "linear" {
            Interp::Linear
        } else {
            Interp::Area
        };
        let tables = match optional("tsr_rel.onnx")? {
            Some(rel) => Some(table::TableModel {
                rel,
                split: optional("tsr_split.onnx")?,
                refine: optional("tsr_refine.onnx")?,
                spans: meta["tsr_rel_span"].as_str().unwrap_or("geo").to_owned(),
            }),
            None => None,
        };
        let verifier = match read("table_verify.json") {
            Ok(json) => Some(
                verify::Verifier::parse(&json)
                    .ok_or_else(|| err("table_verify.json is damaged"))?,
            ),
            Err(_) => None,
        };
        Ok(Self {
            det: Model::load(&dir.join("det.onnx"))?,
            long_side: meta["det_long_side"]
                .as_u64()
                .filter(|&v| (32..=4096).contains(&v))
                .ok_or_else(|| err("meta.json has no usable det_long_side"))?
                as usize,
            rec: Recognizers::load(dir, &meta)?,
            orient: optional("orient.onnx")?,
            order: Order {
                model: order,
                thumb,
                interp,
            },
            tables,
            verifier,
        })
    }

    fn orientation_probabilities(&self, gray: &Gray) -> Result<Option<Vec<f32>>> {
        let Some(model) = &self.orient else {
            return Ok(None);
        };
        let side = turn::ORIENT_SIDE;
        let x = input("x", vec![1, 1, side, side], turn::orient_input(gray))?;
        model.run(vec![x], |out| Ok(Some(floats(out, 0)?.1.to_vec())))
    }

    /// The longest lines of a page, for trying a turn.
    fn longest(&self, gray: &Gray) -> Result<Vec<Rect>> {
        let (mut boxes, _) = detect::detect(&self.det, gray, self.long_side)?;
        boxes.sort_by(|a, b| (b[2] - b[0]).total_cmp(&(a[2] - a[0])));
        boxes.truncate(SIDEWAYS_LINES);
        Ok(boxes)
    }

    /// Mean confidence of the recognizers on `boxes`.
    fn confidence(&self, gray: &Gray, boxes: &[Rect]) -> Result<f32> {
        if boxes.is_empty() {
            return Ok(0.0);
        }
        let lines = self.rec.read(gray, boxes, false)?;
        Ok(lines.iter().map(|l| l.conf).sum::<f32>() / lines.len() as f32)
    }

    /// The turn of a page the orientation model sees as likely sideways: read
    /// lines as it stands and turned each way, and keep the surest reading.
    fn read_turn(&self, gray: &Gray, skew: f64, small: &Gray, p: &[f32]) -> Result<usize> {
        let up = turn::turn(gray, 0, skew, small).gray;
        let ccw = turn::turn(gray, 3, skew, small).gray;
        let selected = self.longest(&ccw)?;
        let (w, h) = (ccw.w as f32, ccw.h as f32);
        let cw = ccw.rot90(2);
        let flipped: Vec<Rect> = selected
            .iter()
            .map(|b| [w - b[2], h - b[3], w - b[0], h - b[1]])
            .collect();
        let side = if p.len() > VERTICAL && p[VERTICAL] > p[3] {
            VERTICAL
        } else {
            3
        };
        let scores = [
            (0, self.confidence(&up, &self.longest(&up)?)?),
            (1, self.confidence(&cw, &flipped)?),
            (side, self.confidence(&ccw, &selected)?),
        ];
        let best = scores
            .into_iter()
            .fold((0, 0.0), |best, x| if x.1 > best.1 { x } else { best });
        Ok(best.0)
    }

    /// Half a turn when lines read surer turned than as the page stands.
    fn read_half_turn(&self, gray: &Gray, skew: f64, small: &Gray) -> Result<usize> {
        let up = turn::turn(gray, 0, skew, small).gray;
        let down = turn::turn(gray, 2, skew, small).gray;
        let straight = self.confidence(&up, &self.longest(&up)?)?;
        let turned = self.confidence(&down, &self.longest(&down)?)?;
        Ok(if turned > straight { 2 } else { 0 })
    }

    fn upright(&self, gray: &Gray) -> Result<Upright> {
        let small = turn::preview(gray);
        let skew = turn::estimate_skew(&small);
        let level;
        let seen = if turn::tilted(skew) {
            level = turn::rotate_page(&small, skew);
            &level
        } else {
            &small
        };
        let mut k = 0;
        if let Some(p) = self.orientation_probabilities(seen)?
            && p.len() >= 4
        {
            k = (1..p.len()).fold(0, |best, i| if p[i] > p[best] { i } else { best });
            if p[k] <= ORIENT_MIN {
                let sideways = p[1] + p[3] + p.get(VERTICAL).copied().unwrap_or(0.0);
                k = if sideways >= SIDEWAYS_MASS {
                    self.read_turn(gray, skew, &small, &p)?
                } else {
                    0
                };
            } else if k == 2 {
                k = self.read_half_turn(gray, skew, &small)?;
            }
        }
        Ok(turn::turn(gray, k, skew, &small))
    }

    /// Line thumbnails for the order model: ink, scaled to the thumbnail height.
    fn thumbnails(&self, gray: &Gray, lines: &[Line]) -> Vec<f32> {
        let (th, tw) = self.order.thumb;
        let mut out = vec![0.0; lines.len() * th * tw];
        for (line, thumb) in lines.iter().zip(out.chunks_mut(th * tw)) {
            let [x0, y0, x1, y1] = line.bbox;
            let h = (y1 - y0).max(2.0);
            let top = (y0 - THUMB_CONTEXT * h).max(0.0) as usize;
            let bottom = ((y1 + THUMB_CONTEXT * h).max(0.0) as usize).min(gray.h);
            let left = x0.max(0.0) as usize;
            let right = (x1.max(0.0) as usize).min(gray.w);
            if bottom < top + 2 || right < left + 1 {
                continue;
            }
            let crop = gray.crop(left, top, right, bottom);
            let w = detect::size(crop.w as f64 * th as f64 / crop.h as f64).min(tw);
            let small = crop.resize(w, th, self.order.interp);
            for y in 0..th {
                for (x, &v) in small.row(y).iter().enumerate() {
                    thumb[y * tw + x] = (255.0 - f32::from(v)) / 255.0;
                }
            }
        }
        out
    }

    fn layout(
        &self,
        gray: &Gray,
        lines: &[Line],
        boxes: &[Rect],
        vertical: bool,
    ) -> Result<Layout> {
        let n = lines.len();
        let (th, tw) = self.order.thumb;
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        let features = order::line_features(boxes, (gray.w as f32, gray.h as f32), &texts);
        let inputs = vec![
            input("feats", vec![1, n, order::FEATURES], features)?,
            input("mask", vec![1, n], vec![true; n])?,
            input(
                "thumbs",
                vec![1, n, 1, th, tw],
                self.thumbnails(gray, lines),
            )?,
            input("has_img", vec![1, n], vec![1.0f32; n])?,
        ];
        let (a, mut cls, same) = self.order.model.run(inputs, |out| {
            let (_, a) = floats(out, 0)?;
            let (_, cls) = floats(out, 1)?;
            let (_, same) = floats(out, 2)?;
            if a.len() != n * n || cls.len() != n * CLASSES || same.len() != n * n {
                return Err(err("unexpected order model output"));
            }
            Ok((a.to_vec(), cls.to_vec(), same.to_vec()))
        })?;
        let (a, mut same) = (Square { n, d: a }, Square { n, d: same });
        let order = if vertical {
            // The order model does not read vertical pages: XY-cut, no grid classes.
            let blocks = order::xycut_blocks(boxes);
            same = Square::filled(n, -1.0);
            for block in &blocks {
                for &i in block {
                    for &j in block {
                        same.d[i * n + j] = 1.0;
                    }
                }
            }
            for row in cls.chunks_mut(CLASSES) {
                for c in [order::TABLE, order::TABLE_OF_CONTENTS, order::FORM] {
                    row[c] = -1e4;
                }
            }
            blocks.concat()
        } else {
            order::blocks_order(&a, &same, boxes, &cls)
        };
        Ok(Layout { order, cls, same })
    }

    /// The page's blocks, in pixels of the upright page.
    fn parts(&self, gray: &Gray, vertical: bool) -> Result<Vec<Part>> {
        let (boxes, pictures) = detect::detect(&self.det, gray, self.long_side)?;
        if boxes.len() > limits::MAX_OCR_LINES {
            return Err(err("too many text lines on one page"));
        }
        let raw = self.rec.read(gray, &boxes, vertical)?;
        // More right-to-left letters than others: the page reads right to left.
        let letters = || {
            raw.iter().flat_map(|l| l.text.chars()).filter(|c| {
                c.general_category_group() == unicode_properties::GeneralCategoryGroup::Letter
            })
        };
        let rtl_letters = letters().filter(|&c| text::is_rtl(c)).count();
        let rtl = rtl_letters > letters().count() - rtl_letters;
        let decoder = Decoder {
            vocab: &self.rec.vocab,
            page_rtl: rtl,
        };
        let cuts = lines::gutter_cuts(&raw);
        let split: Vec<Line> = raw
            .iter()
            .zip(&cuts)
            .flat_map(|(line, at)| decoder.split(line, SPLIT_GAP, at))
            .collect();
        let lines = lines::tidy(split, rtl);
        if lines.len() > limits::MAX_OCR_LINES {
            return Err(err("too many text lines on one page"));
        }
        let width = gray.w as f32;
        let geo: Vec<Rect> = lines.iter().map(|l| mirror(l.bbox, width, rtl)).collect();

        let mut parts = Vec::new();
        if lines.len() >= 2 {
            let Layout {
                order,
                mut cls,
                same,
            } = self.layout(gray, &lines, &geo, vertical)?;
            let cells: Vec<Vec<(Rect, String)>> = lines
                .iter()
                .map(|l| {
                    decoder
                        .split(l, CELL_GAP, &[])
                        .into_iter()
                        .map(|c| (mirror(c.bbox, width, rtl), c.text))
                        .collect()
                })
                .collect();
            let mut tables: HashMap<Vec<usize>, Grid> = HashMap::new();
            let table_blocks: Vec<Vec<usize>> = split_blocks(&order, &same)
                .into_iter()
                .filter(|b| class_of(&cls, b) == order::TABLE)
                .collect();
            if let Some(model) = self.tables.as_ref().filter(|_| !vertical) {
                for block in table_blocks.iter().filter(|b| b.len() >= 2) {
                    let members: Vec<&Line> = block.iter().map(|&i| &lines[i]).collect();
                    if let Some(grid) = model.read(gray, &members, &decoder)? {
                        tables.insert(block.clone(), grid);
                    }
                }
            }
            if let Some(verifier) = self.verifier.as_ref().filter(|_| !vertical) {
                let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
                let mut verified = cls.clone();
                for block in &table_blocks {
                    let geometric;
                    let grid = match tables.get(block) {
                        Some(grid) => Some(grid),
                        None if block.len() > 1 => {
                            let all: Vec<&(Rect, String)> =
                                block.iter().flat_map(|&i| &cells[i]).collect();
                            let b: Vec<Rect> = all.iter().map(|c| c.0).collect();
                            let t: Vec<&str> = all.iter().map(|c| c.1.as_str()).collect();
                            geometric = (!b.is_empty()).then(|| layout::grid_by_geometry(&b, &t));
                            geometric.as_ref()
                        }
                        None => None,
                    };
                    let test = verify::Block {
                        lines: block,
                        boxes: &geo,
                        texts: &texts,
                        cls: &cls,
                        grid,
                        from_table_model: tables.contains_key(block),
                        tables_on_page: table_blocks.len(),
                    };
                    if verifier.is_false(&test, gray) {
                        for &i in block {
                            verified[i * CLASSES + order::TABLE] = -1e4;
                        }
                        tables.remove(block);
                    }
                }
                cls = verified;
            }
            let page = layout::Page {
                lines: &lines,
                boxes: &geo,
                cells: &cells,
                cls: &cls,
            };
            parts = page.blocks(&order, &same, &tables);
        } else if let Some(line) = lines.first().filter(|l| !l.text.is_empty()) {
            parts.push(Part {
                kind: BlockKind::Paragraph,
                bbox: geo[0],
                markdown: crate::escape::escape_markdown(&line.text),
                confidence: Some(line.conf),
            });
        }
        if !vertical {
            let pictures: Vec<Rect> = pictures.iter().map(|&p| mirror(p, width, rtl)).collect();
            layout::add_pictures(&mut parts, &pictures);
        }
        for part in &mut parts {
            part.bbox = mirror(part.bbox, width, rtl);
        }
        Ok(parts)
    }
}

impl OcrEngine for IndraOcr {
    fn name(&self) -> &str {
        INDRA_NAME
    }

    fn dpi(&self) -> f32 {
        DPI
    }

    fn read(&self, page: &PageImage) -> std::result::Result<Vec<Block>, EngineError> {
        let (w, h) = (page.width as usize, page.height as usize);
        let side = limits::MAX_RENDER_SIDE_PX;
        if page.width == 0 || page.height == 0 || page.width > side || page.height > side {
            return Err(err("page image is empty or too large"));
        }
        if page.rgb.len() != w * h * 3 {
            return Err(err("page image size does not match its pixels"));
        }
        let upright = self.upright(&Gray::from_rgb(w, h, &page.rgb))?;
        let parts = self.parts(&upright.gray, upright.class == VERTICAL)?;
        Ok(parts
            .into_iter()
            .map(|p| Block {
                kind: p.kind,
                bbox: BBox::from_pixels(upright.original(p.bbox), page.width, page.height),
                markdown: p.markdown,
                confidence: p.confidence,
                engine: Engine::Ocr {
                    name: INDRA_NAME.into(),
                },
            })
            .collect())
    }
}
