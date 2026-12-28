//! `OcrEngine` over oar-ocr's structure pipeline: layout detection, table structure
//! and PP-OCRv6 text, in one pass per page. The light model set only.

use std::path::{Path, PathBuf};

use image::RgbImage;
use oar_ocr::domain::structure::{LayoutElement, LayoutElementType, StructureResult};
use oar_ocr::oarocr::{OARStructure, OARStructureBuilder, TextRegion};
use oar_ocr::predictors::TextDetectionConfig;
use oar_ocr::processors::LimitType;
use pagemelt_core::document::{BBox, Block, BlockKind, Engine};
use pagemelt_core::engine::{EngineError, OcrEngine, PageImage};
use pagemelt_core::limits::MAX_TABLE_SPAN;

use crate::escape::{escape_html, escape_markdown, escape_tags};
use crate::indra::layout::{Grid, grid_by_geometry, rows_of};

const ENGINE_NAME: &str = "PP-OCRv6";
/// Longest side of the image text detection sees. Unlimited, a scanned page needs
/// 3 to 5 GB; recognition still crops from the full render.
const DETECTION_MAX_SIDE_PX: u32 = 1_280;

pub(crate) struct StructureOcr {
    structure: OARStructure,
}

impl std::fmt::Debug for StructureOcr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StructureOcr").finish_non_exhaustive()
    }
}

fn ocr_err(e: impl std::fmt::Display) -> EngineError {
    EngineError::Ocr(e.to_string())
}

fn model(dir: &Path, name: &str) -> Result<PathBuf, EngineError> {
    let p = dir.join(name);
    if p.is_file() {
        Ok(p)
    } else {
        Err(EngineError::Ocr(format!(
            "model file missing: {} (run scripts/fetch-models.sh)",
            p.display()
        )))
    }
}

impl StructureOcr {
    pub(crate) fn load(models: &Path) -> Result<Self, EngineError> {
        let det = model(models, "pp-ocrv6_small_det.onnx")?;
        let rec = model(models, "pp-ocrv6_small_rec.onnx")?;
        let dict = model(models, "ppocrv6_dict.txt")?;
        let slanet = model(models, "slanet_plus.onnx")?;
        // The structure pipeline carries its own OCR; a second plain OCR would double memory.
        let structure = OARStructureBuilder::new(model(models, "pp-doclayout-s.onnx")?)
            .layout_model_name("PP-DocLayout-S")
            // One model for both table kinds: without the wired entry, ruled tables get no structure.
            .with_wired_table_structure(slanet.clone())
            .wired_table_structure_model_name("SLANet_plus")
            .with_table_classification(model(models, "pp-lcnet_x1_0_table_cls.onnx")?)
            .with_wireless_table_structure(slanet)
            .wireless_table_structure_model_name("SLANet_plus")
            .table_structure_dict_path(model(models, "table_structure_dict_ch.txt")?)
            .with_ocr(det, rec, dict)
            .text_recognition_model_name("PP-OCRv6_small_rec")
            .text_detection_config(TextDetectionConfig {
                limit_side_len: Some(DETECTION_MAX_SIDE_PX),
                limit_type: Some(LimitType::Max),
                ..Default::default()
            })
            .build()
            .map_err(ocr_err)?;
        Ok(Self { structure })
    }
}

impl OcrEngine for StructureOcr {
    fn name(&self) -> &str {
        ENGINE_NAME
    }

    fn read(&self, page: &PageImage) -> Result<Vec<Block>, EngineError> {
        let img = RgbImage::from_raw(page.width, page.height, page.rgb.clone())
            .ok_or_else(|| EngineError::Ocr("page image size does not match its pixels".into()))?;
        let result = self.structure.predict_image(&img).map_err(ocr_err)?;
        Ok(blocks(&result, page.width, page.height))
    }
}

/// Layout elements in the pipeline's reading order, as core blocks.
fn blocks(result: &StructureResult, width: u32, height: u32) -> Vec<Block> {
    let mut out = Vec::new();
    for e in &result.layout_elements {
        let Some(kind) = label_kind(e) else { continue };
        let (x0, y0, x1, y1) = e.bbox.aabb();
        let mut push = |kind, markdown| {
            out.push(Block {
                kind,
                bbox: BBox::from_pixels([x0, y0, x1, y1], width, height),
                markdown,
                confidence: mean_confidence(result, e),
                engine: Engine::Ocr {
                    name: ENGINE_NAME.into(),
                },
            })
        };
        // The layout model calls some tables pictures, and the table model can return
        // nothing; the lines are read either way, so the text is never lost.
        let rebuilt = match kind {
            BlockKind::Table if table_html(result, e).is_none() => lines_as_grid(result, e, false),
            BlockKind::Figure => lines_as_grid(result, e, true),
            _ => None,
        };
        if let Some(grid) = rebuilt {
            if !grid.before.trim().is_empty() {
                push(BlockKind::Paragraph, escape_markdown(grid.before.trim()));
            }
            push(BlockKind::Table, grid.html());
        } else if let Some(markdown) = markdown(result, e, kind) {
            push(kind, markdown);
        }
    }
    out
}

/// The table model's HTML for a table element, if it found any text in it.
fn table_html(result: &StructureResult, e: &LayoutElement) -> Option<String> {
    let table = result.tables.iter().find(|t| t.bbox.iou(&e.bbox) > 0.5)?;
    let html = clean_table(table.html_structure.as_deref()?);
    let mut in_tag = false;
    let has_text = html.chars().any(|c| {
        in_tag = c == '<' || (in_tag && c != '>');
        !in_tag && c != '>' && !c.is_whitespace()
    });
    has_text.then_some(html)
}

/// A table made from the positions of the lines read inside `e`. With `only_aligned`,
/// `None` unless the lines sit in rows and columns.
fn lines_as_grid(result: &StructureResult, e: &LayoutElement, only_aligned: bool) -> Option<Grid> {
    let (boxes, texts): (Vec<[f32; 4]>, Vec<&str>) = regions_in(result, e)
        .filter_map(|r| {
            let text = r.text.as_deref().map(str::trim).filter(|t| !t.is_empty())?;
            let (x0, y0, x1, y1) = r.bounding_box.aabb();
            Some(([x0, y0, x1, y1], text))
        })
        .unzip();
    if boxes.is_empty() || (only_aligned && !is_aligned(&boxes)) {
        return None;
    }
    Some(grid_by_geometry(&boxes, &texts))
}

/// At least three rows, and most rows, hold two or more lines side by side.
fn is_aligned(boxes: &[[f32; 4]]) -> bool {
    let rows = rows_of(boxes);
    let shared = rows.iter().filter(|r| r.len() > 1).count();
    shared >= 3 && shared * 2 > rows.len()
}

/// Core kind for a layout label; `None` for labels with nothing to show.
fn label_kind(e: &LayoutElement) -> Option<BlockKind> {
    use LayoutElementType::*;
    Some(match e.element_type {
        DocTitle => BlockKind::Heading { level: 1 },
        ParagraphTitle => BlockKind::Heading {
            level: title_level(e.text.as_deref().unwrap_or("")),
        },
        Text | Content | Abstract | Reference | ReferenceContent | Algorithm => {
            BlockKind::Paragraph
        }
        List => BlockKind::ListItem,
        Table => BlockKind::Table,
        Image | Chart => BlockKind::Figure,
        FigureTitle | TableTitle | ChartTitle | FigureTableChartTitle => BlockKind::Caption,
        Formula => BlockKind::Formula,
        Header => BlockKind::PageHeader,
        Footer | Footnote => BlockKind::PageFooter,
        // Page numbers, seals, margin notes, stamps and region groupings are not content.
        _ => return None,
    })
}

/// Section level from numbering: "1" is 2, "1.2" is 3, "1.2.3" is 4 (at most 6).
fn title_level(text: &str) -> u8 {
    let numbering: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if numbering.is_empty() {
        return 2;
    }
    let dots = numbering.trim_end_matches('.').matches('.').count();
    (2 + dots).min(6) as u8
}

fn markdown(result: &StructureResult, e: &LayoutElement, kind: BlockKind) -> Option<String> {
    let text = e.text.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let text = text.map(escape_markdown);
    match kind {
        BlockKind::Table => table_html(result, e),
        BlockKind::Figure => Some("![Figure]()".to_owned()),
        BlockKind::Formula => {
            let latex = result
                .formulas
                .iter()
                .find(|f| f.bbox.iou(&e.bbox) > 0.5)
                // `$` would end the math block early; `[` must stay unescaped LaTeX.
                .map(|f| escape_tags(&f.latex.replace('$', "")))
                .or(text)?;
            Some(format!("$${}$$", latex.trim_matches('$')))
        }
        BlockKind::Heading { level } => text.map(|t| format!("{} {t}", "#".repeat(level.into()))),
        BlockKind::ListItem => text.map(|t| {
            t.lines()
                .map(|l| format!("- {}", l.trim()))
                .collect::<Vec<_>>()
                .join("\n")
        }),
        _ => text,
    }
}

const TABLE_TAGS: [&str; 6] = ["table", "thead", "tbody", "tr", "td", "th"];

/// Rebuilds a model's table HTML, which may carry document text verbatim: only table
/// tags and numeric spans (capped at [`MAX_TABLE_SPAN`]) survive, all else is escaped text.
fn clean_table(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while !rest.is_empty() {
        if let Some((tag, after)) = split_tag(rest) {
            rest = after;
            let (closing, tag) = match tag.strip_prefix('/') {
                Some(t) => (true, t),
                None => (false, tag),
            };
            let name_end = tag
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(tag.len());
            let name = tag[..name_end].to_ascii_lowercase();
            if TABLE_TAGS.contains(&name.as_str()) {
                if closing {
                    out.push_str(&format!("</{name}>"));
                } else {
                    out.push_str(&format!("<{name}{}>", spans(&tag[name_end..])));
                }
            } else if !closing && (name == "script" || name == "style") {
                // Their content is code, not table text.
                let end = rest.to_ascii_lowercase().find(&format!("</{name}"));
                rest = &rest[end.unwrap_or(rest.len())..];
            }
            continue;
        }
        // Text up to the next `<`; a `<` that opens no tag is part of the text.
        let first = rest.chars().next().map_or(1, char::len_utf8);
        let end = rest[first..].find('<').map_or(rest.len(), |i| i + first);
        let text = &rest[..end];
        rest = &rest[end..];
        if !text.trim().is_empty() {
            // A blank line would end the HTML block, so newlines become spaces.
            out.push_str(&escape_html(&decode(text)).replace('\n', " "));
        }
    }
    out
}

/// Splits `<...>` off the front: the inside of the tag, and what follows it.
/// `None` when `html` does not start with a complete tag.
fn split_tag(html: &str) -> Option<(&str, &str)> {
    let inner = html.strip_prefix('<')?;
    if !inner.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
        return None;
    }
    let mut quote = None;
    let mut previous = ' ';
    for (i, c) in inner.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '>' => return Some((&inner[..i], &inner[i + 1..])),
            None if previous == '=' && (c == '"' || c == '\'') => quote = Some(c),
            None => {}
        }
        previous = c;
    }
    None
}

/// The numeric `colspan`/`rowspan` attributes of a tag, capped.
fn spans(attributes: &str) -> String {
    let mut out = String::new();
    for attribute in attributes.split_ascii_whitespace() {
        let Some((name, value)) = attribute.split_once('=') else {
            continue;
        };
        let name = name.to_ascii_lowercase();
        let value = value.trim_matches(['"', '\'', '/']);
        let numeric = !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
        if numeric && (name == "colspan" || name == "rowspan") {
            // Only overflow can fail to parse here.
            let n = value.parse().unwrap_or(MAX_TABLE_SPAN).min(MAX_TABLE_SPAN);
            out.push_str(&format!(" {name}=\"{n}\""));
        }
    }
    out
}

/// The few entities the model may emit; `&amp;` last so nothing is decoded twice.
fn decode(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// The OCR lines whose centre lies inside the element.
fn regions_in<'a>(
    result: &'a StructureResult,
    e: &LayoutElement,
) -> impl Iterator<Item = &'a TextRegion> {
    let (x0, y0, x1, y1) = e.bbox.aabb();
    result.text_regions.iter().flatten().filter(move |r| {
        let c = r.bounding_box.center();
        c.x >= x0 && c.x <= x1 && c.y >= y0 && c.y <= y1
    })
}

/// Mean recognition confidence of the lines inside the element.
fn mean_confidence(result: &StructureResult, e: &LayoutElement) -> Option<f32> {
    let scores: Vec<f32> = regions_in(result, e).filter_map(|r| r.confidence).collect();
    (!scores.is_empty()).then(|| scores.iter().sum::<f32>() / scores.len() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oar_ocr::processors::BoundingBox;

    fn el(t: LayoutElementType) -> LayoutElement {
        LayoutElement::new(BoundingBox::from_coords(0.0, 0.0, 10.0, 10.0), t, 0.9)
    }

    /// A page with one element over the given lines (`x`, `y`, text) and no table structure.
    fn page_of(t: LayoutElementType, lines: &[(f32, f32, &str)]) -> StructureResult {
        let mut result = StructureResult::new("page", 0);
        let area = BoundingBox::from_coords(0.0, 0.0, 200.0, 200.0);
        result.layout_elements = vec![LayoutElement::new(area, t, 0.9)];
        result.text_regions = Some(
            lines
                .iter()
                .map(|&(x, y, text)| {
                    let line = BoundingBox::from_coords(x, y, x + 30.0, y + 10.0);
                    TextRegion::with_recognition(line, Some(text.into()), Some(0.9))
                })
                .collect(),
        );
        result
    }

    const TABLE_LINES: [(f32, f32, &str); 6] = [
        (10.0, 10.0, "Item"),
        (100.0, 10.0, "Qty"),
        (10.0, 40.0, "Room"),
        (100.0, 40.0, "3"),
        (10.0, 70.0, "<Meals>"),
        (100.0, 70.0, "2"),
    ];
    const TABLE_HTML: &str = "<table>\n<tr><th>Item</th><th>Qty</th></tr>\n<tr><td>Room</td><td>3</td></tr>\n<tr><td>&lt;Meals&gt;</td><td>2</td></tr>\n</table>";

    #[test]
    fn a_table_without_structure_is_rebuilt_from_its_lines() {
        let found = blocks(&page_of(LayoutElementType::Table, &TABLE_LINES), 200, 200);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, BlockKind::Table);
        assert_eq!(found[0].markdown, TABLE_HTML);
    }

    #[test]
    fn a_table_mistaken_for_a_picture_is_still_a_table() {
        let found = blocks(&page_of(LayoutElementType::Image, &TABLE_LINES), 200, 200);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, BlockKind::Table);
        assert_eq!(found[0].markdown, TABLE_HTML);
    }

    #[test]
    fn a_picture_with_loose_labels_stays_a_picture() {
        let labels = [
            (10.0, 10.0, "Fig"),
            (60.0, 90.0, "axis"),
            (120.0, 90.0, "x"),
        ];
        let found = blocks(&page_of(LayoutElementType::Chart, &labels), 200, 200);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, BlockKind::Figure);
    }

    #[test]
    fn labels_map_to_kinds() {
        use LayoutElementType::*;
        assert_eq!(
            label_kind(&el(DocTitle)),
            Some(BlockKind::Heading { level: 1 })
        );
        assert_eq!(label_kind(&el(Table)), Some(BlockKind::Table));
        assert_eq!(label_kind(&el(FigureTitle)), Some(BlockKind::Caption));
        assert_eq!(label_kind(&el(Footnote)), Some(BlockKind::PageFooter));
        assert_eq!(label_kind(&el(Number)), None);
    }

    #[test]
    fn title_levels_follow_numbering() {
        assert_eq!(title_level("Introduction"), 2);
        assert_eq!(title_level("1 Intro"), 2);
        assert_eq!(title_level("2.3. Methods"), 3);
        assert_eq!(title_level("1.2.3.4.5.6.7 Deep"), 6);
    }

    #[test]
    fn dropped_tags_cannot_join_text_into_a_tag() {
        let out = clean_table("<table><tr><td><<b>img src=x onerror=alert(1)></td></tr></table>");
        assert_eq!(
            out,
            "<table><tr><td>&lt;img src=x onerror=alert(1)&gt;</td></tr></table>"
        );
    }

    #[test]
    fn table_html_is_rebuilt_from_allowed_tags_and_escaped_text() {
        let html = r#"<html><body><table><tr><td onclick="x>y"><img src=x onerror=1>13,500</td><script>bad()</script><TD colspan="99999" rowspan=2>a &lt;b&gt; &amp; c < d</TD><th colspan="x&quot;">R&D
</th></tr></table></body></html>"#;
        assert_eq!(
            clean_table(html),
            r#"<table><tr><td>13,500</td><td colspan="1000" rowspan="2">a &lt;b&gt; &amp; c &lt; d</td><th>R&amp;D </th></tr></table>"#
        );
    }
}
