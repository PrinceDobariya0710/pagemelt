//! `OcrEngine` over oar-ocr's structure pipeline: layout detection, table structure
//! and PP-OCRv6 text, in one pass per page. The light model set only.

use std::path::{Path, PathBuf};

use image::RgbImage;
use oar_ocr::domain::structure::{LayoutElement, LayoutElementType, StructureResult};
use oar_ocr::oarocr::{OARStructure, OARStructureBuilder};
use pagemelt_core::document::{BBox, Block, BlockKind, Engine};
use pagemelt_core::engine::{EngineError, OcrEngine, PageImage};
use pagemelt_core::limits::MAX_TABLE_SPAN;

const ENGINE_NAME: &str = "PP-OCRv6";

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
    result
        .layout_elements
        .iter()
        .filter_map(|e| {
            let kind = label_kind(e)?;
            let markdown = markdown(result, e, kind)?;
            let (x0, y0, x1, y1) = e.bbox.aabb();
            Some(Block {
                kind,
                bbox: BBox::from_pixels([x0, y0, x1, y1], width, height),
                markdown,
                confidence: mean_confidence(result, e),
                engine: Engine::Ocr {
                    name: ENGINE_NAME.into(),
                },
            })
        })
        .collect()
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
    match kind {
        BlockKind::Table => {
            let html = result
                .tables
                .iter()
                .find(|t| t.bbox.iou(&e.bbox) > 0.5)
                .and_then(|t| t.html_structure.as_deref())?;
            Some(cap_spans(table_only(html)))
        }
        BlockKind::Figure => Some("![Figure]()".to_owned()),
        BlockKind::Formula => {
            let latex = result
                .formulas
                .iter()
                .find(|f| f.bbox.iou(&e.bbox) > 0.5)
                .map(|f| f.latex.as_str())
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
        _ => text.map(str::to_owned),
    }
}

/// The `<table>...</table>` part of a model's HTML, without any `<html><body>` wrapper.
fn table_only(html: &str) -> &str {
    match (html.find("<table"), html.rfind("</table>")) {
        (Some(a), Some(b)) if a < b => &html[a..b + "</table>".len()],
        _ => html,
    }
}

/// Caps every `rowspan="N"` and `colspan="N"` at [`MAX_TABLE_SPAN`], so a bad model
/// output cannot ask a renderer for a huge grid.
fn cap_spans(html: &str) -> String {
    const KEY: &str = "span=\"";
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find(KEY) {
        let (head, tail) = rest.split_at(i + KEY.len());
        out.push_str(head);
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        let n: u32 = tail[..digits].parse().unwrap_or(MAX_TABLE_SPAN);
        out.push_str(&n.min(MAX_TABLE_SPAN).to_string());
        rest = &tail[digits..];
    }
    out.push_str(rest);
    out
}

/// Mean recognition confidence of the OCR lines whose centre lies inside the element.
fn mean_confidence(result: &StructureResult, e: &LayoutElement) -> Option<f32> {
    let (x0, y0, x1, y1) = e.bbox.aabb();
    let scores: Vec<f32> = result
        .text_regions
        .iter()
        .flatten()
        .filter(|r| {
            let c = r.bounding_box.center();
            c.x >= x0 && c.x <= x1 && c.y >= y0 && c.y <= y1
        })
        .filter_map(|r| r.confidence)
        .collect();
    (!scores.is_empty()).then(|| scores.iter().sum::<f32>() / scores.len() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oar_ocr::processors::BoundingBox;

    fn el(t: LayoutElementType) -> LayoutElement {
        LayoutElement::new(BoundingBox::from_coords(0.0, 0.0, 10.0, 10.0), t, 0.9)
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
    fn spans_are_capped() {
        let html = r#"<table><tr><td colspan="2">a</td><td rowspan="99999999999">b</td><td colspan="5000">c</td></tr></table>"#;
        let out = cap_spans(html);
        assert!(out.contains(r#"colspan="2""#));
        assert!(out.contains(r#"rowspan="1000""#));
        assert!(out.contains(r#"colspan="1000""#));
    }

    #[test]
    fn wrapper_is_stripped() {
        assert_eq!(
            table_only("<html><body><table><tr></tr></table></body></html>"),
            "<table><tr></tr></table>"
        );
    }
}
