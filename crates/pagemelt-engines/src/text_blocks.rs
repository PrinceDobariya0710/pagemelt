//! LiteParse's classified layout blocks -> core blocks.
//!
//! Boxes are not guessed from text: LiteParse reports each block's region as the
//! union of the source lines it was built from, in 72-DPI viewport space (the same
//! space as the page size), so the box is that region divided by the page size. A
//! block with no region, or an empty or off-page one, gets `None`.

use liteparse::ParsedPage;
use liteparse::layout::{LayoutBlock, LayoutCell};
use liteparse::types::Rect;
use pagemelt_core::document::{BBox, Block, BlockKind, Engine};
use pagemelt_core::engine::TextLayer;
use pagemelt_core::limits::MAX_TABLE_SPAN;

use crate::escape::{escape_html, escape_markdown};

/// The core text layer of one parsed page: blocks plus character counts for the router.
pub(crate) fn page_text_layer(page: &ParsedPage) -> TextLayer {
    let (w, h) = (page.page_width, page.page_height);
    let mut blocks: Vec<Block> = page
        .blocks
        .iter()
        .flatten()
        .filter_map(|b| block(b, w, h))
        .collect();
    // No classified blocks but there is text: keep it as one unboxed paragraph.
    if blocks.is_empty() && !page.markdown.trim().is_empty() {
        blocks.push(text_block(
            BlockKind::Paragraph,
            escape_markdown(&page.markdown),
            None,
        ));
    }
    TextLayer {
        blocks,
        chars: page.text.chars().filter(|c| !c.is_whitespace()).count(),
        replacement_chars: page.text.chars().filter(|&c| c == '\u{FFFD}').count(),
    }
}

fn text_block(kind: BlockKind, markdown: String, bbox: Option<BBox>) -> Block {
    Block {
        kind,
        bbox,
        markdown,
        confidence: None,
        engine: Engine::TextLayer,
    }
}

/// `None` for blocks that carry nothing to show (rules, empty text).
fn block(b: &LayoutBlock, page_w: f32, page_h: f32) -> Option<Block> {
    // LiteParse's own `<u>`/`<sup>` tags are escaped too: in its output they cannot
    // be told apart from the same characters written in the document.
    let text = escape_markdown(b.text.as_deref().unwrap_or("").trim());
    let (kind, markdown) = match b.kind.as_str() {
        "heading" if !text.is_empty() => {
            let level = b.level.unwrap_or(1).clamp(1, 6);
            (
                BlockKind::Heading { level },
                format!("{} {text}", "#".repeat(level.into())),
            )
        }
        "paragraph" if !text.is_empty() => (BlockKind::Paragraph, text),
        "list_item" if !text.is_empty() => {
            let indent = "  ".repeat(b.level.unwrap_or(1).saturating_sub(1).into());
            let marker = match (b.ordered, b.marker.as_deref()) {
                (Some(true), Some(m)) => escape_markdown(m),
                _ => "-".to_owned(),
            };
            (BlockKind::ListItem, format!("{indent}{marker} {text}"))
        }
        "code" | "grid_fallback" => {
            let lines = b.lines.as_deref()?.join("\n");
            (BlockKind::Paragraph, fenced(&lines))
        }
        "table" | "merged_table" => (BlockKind::Table, table_markdown(b)?),
        "figure" => {
            let src = match (&b.id, &b.format) {
                (Some(id), Some(f)) => format!("img_{id}.{f}"),
                _ => String::new(),
            };
            (BlockKind::Figure, format!("![Figure]({src})"))
        }
        _ => return None,
    };
    Some(text_block(
        kind,
        markdown,
        b.bbox.as_ref().and_then(|r| fraction(r, page_w, page_h)),
    ))
}

/// A code block whose fence no backtick run inside `code` can close.
fn fenced(code: &str) -> String {
    let longest = code.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{code}\n{fence}")
}

/// A rectangle in page points as page fractions; `None` when empty or not on the page.
fn fraction(r: &Rect, page_w: f32, page_h: f32) -> Option<BBox> {
    if !(page_w > 0.0 && page_h > 0.0) {
        return None;
    }
    let b = BBox {
        x0: (r.x / page_w).clamp(0.0, 1.0),
        y0: (r.y / page_h).clamp(0.0, 1.0),
        x1: ((r.x + r.width) / page_w).clamp(0.0, 1.0),
        y1: ((r.y + r.height) / page_h).clamp(0.0, 1.0),
    };
    let finite = [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite());
    (finite && b.x1 > b.x0 && b.y1 > b.y0).then_some(b)
}

fn cell_text(c: &LayoutCell) -> String {
    escape_markdown(&c.text)
        .replace('|', "\\|")
        .replace('\n', " ")
}

/// A pipe table for plain tables, HTML for merged cells or tables without a header row.
fn table_markdown(b: &LayoutBlock) -> Option<String> {
    let header = b.header.as_deref().unwrap_or(&[]);
    let rows = b.rows.as_deref().unwrap_or(&[]);
    if header.is_empty() && rows.is_empty() {
        return None;
    }
    let spans = |r: &[LayoutCell]| r.iter().any(|c| c.colspan.is_some() || c.rowspan.is_some());
    let plain =
        b.kind == "table" && !header.is_empty() && !spans(header) && !rows.iter().any(|r| spans(r));
    if plain {
        let row = |cells: &[LayoutCell]| {
            format!(
                "| {} |",
                cells.iter().map(cell_text).collect::<Vec<_>>().join(" | ")
            )
        };
        let mut lines = vec![row(header), format!("|{}", " --- |".repeat(header.len()))];
        lines.extend(rows.iter().map(|r| row(r)));
        return Some(lines.join("\n"));
    }
    let head_rows = if b.kind == "merged_table" {
        b.header_rows.unwrap_or(0)
    } else {
        0
    };
    let mut html = String::from("<table>");
    let all = (!header.is_empty())
        .then_some(header)
        .into_iter()
        .chain(rows.iter().map(Vec::as_slice));
    for (i, r) in all.enumerate() {
        let tag = if i < head_rows || (b.kind == "table" && i == 0 && !header.is_empty()) {
            "th"
        } else {
            "td"
        };
        html.push_str("<tr>");
        for c in r {
            html.push_str(&format!("<{tag}"));
            if let Some(n) = c.colspan {
                html.push_str(&format!(
                    " colspan=\"{}\"",
                    u32::from(n).min(MAX_TABLE_SPAN)
                ));
            }
            if let Some(n) = c.rowspan {
                html.push_str(&format!(
                    " rowspan=\"{}\"",
                    u32::from(n).min(MAX_TABLE_SPAN)
                ));
            }
            html.push_str(&format!(
                ">{}</{tag}>",
                escape_html(&c.text).replace('\n', " ")
            ));
        }
        html.push_str("</tr>");
    }
    html.push_str("</table>");
    Some(html)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lb(json: &str) -> LayoutBlock {
        serde_json::from_str(json).expect("test block parses")
    }

    #[test]
    fn rect_becomes_page_fractions_and_is_clamped() {
        let r = Rect {
            x: 61.2,
            y: 79.2,
            width: 489.6,
            height: 100.0,
        };
        let b = fraction(&r, 612.0, 792.0).expect("box");
        assert!((b.x0 - 0.1).abs() < 1e-4 && (b.y0 - 0.1).abs() < 1e-4);
        let off = Rect {
            x: 600.0,
            y: 0.0,
            width: 50.0,
            height: 10.0,
        };
        assert_eq!(fraction(&off, 612.0, 792.0).map(|b| b.x1), Some(1.0));
        let outside = Rect {
            x: 700.0,
            y: 0.0,
            width: 5.0,
            height: 5.0,
        };
        assert_eq!(fraction(&outside, 612.0, 792.0), None);
        assert_eq!(fraction(&r, 0.0, 0.0), None);
    }

    #[test]
    fn heading_and_list_markdown() {
        let h = block(
            &lb(r#"{"kind":"heading","text":"Intro","level":2}"#),
            612.0,
            792.0,
        )
        .expect("h");
        assert_eq!(h.markdown, "## Intro");
        assert_eq!(h.kind, BlockKind::Heading { level: 2 });
        let l = block(
            &lb(r#"{"kind":"list_item","text":"a","level":2,"ordered":true,"marker":"1."}"#),
            612.0,
            792.0,
        )
        .expect("l");
        assert_eq!(l.markdown, "  1. a");
        assert!(block(&lb(r#"{"kind":"rule"}"#), 612.0, 792.0).is_none());
    }

    #[test]
    fn document_text_cannot_become_html() {
        let p = lb(r#"{"kind":"paragraph","text":"<img src=x onerror=alert(1)> and a < b, R&D"}"#);
        assert_eq!(
            block(&p, 612.0, 792.0).map(|b| b.markdown).as_deref(),
            Some("&lt;img src=x onerror=alert(1)> and a < b, R&D")
        );
        let p = lb(r#"{"kind":"paragraph","text":"```"}"#);
        assert_eq!(
            block(&p, 612.0, 792.0).map(|b| b.markdown).as_deref(),
            Some(r"\`\`\`")
        );
        let t = lb(r#"{"kind":"table","header":[{"text":"<b>|"}],"rows":[]}"#);
        assert_eq!(
            table_markdown(&t).as_deref(),
            Some("| &lt;b>\\| |\n| --- |")
        );
    }

    #[test]
    fn code_fence_is_longer_than_any_backtick_run_inside() {
        let c = lb(r#"{"kind":"code","lines":["```","<script>"]}"#);
        assert_eq!(
            block(&c, 612.0, 792.0).map(|b| b.markdown).as_deref(),
            Some("````\n```\n<script>\n````")
        );
    }

    #[test]
    fn plain_table_is_a_pipe_table() {
        let t = lb(
            r#"{"kind":"table","header":[{"text":"A"},{"text":"B|"}],"rows":[[{"text":"1"},{"text":"2"}]]}"#,
        );
        assert_eq!(
            table_markdown(&t).as_deref(),
            Some("| A | B\\| |\n| --- | --- |\n| 1 | 2 |")
        );
    }

    #[test]
    fn merged_table_caps_spans() {
        let t = lb(
            r#"{"kind":"merged_table","header_rows":1,"rows":[[{"text":"x<y","colspan":60000}],[{"text":"y","rowspan":2}]]}"#,
        );
        let html = table_markdown(&t).expect("html");
        assert!(html.contains(r#"<th colspan="1000">x&lt;y</th>"#), "{html}");
        assert!(html.contains(r#"<td rowspan="2">y</td>"#), "{html}");
    }
}
