//! Page blocks from the ordered lines and the order model's layout heads
//! (`indra_ocr/layout_post.py`, Apache-2.0). All text is escaped here.

use std::collections::HashMap;

use pagemelt_core::document::BlockKind;

use super::detect::Rect;
use super::img::median;
use super::lines::{Line, union};
use super::order::{self, Square, class_of};
use crate::escape::{escape_html, escape_markdown};

/// One block of a page, in pixels of the page it was read on.
#[derive(Debug)]
pub(super) struct Part {
    pub kind: BlockKind,
    pub bbox: Rect,
    pub markdown: String,
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Cell {
    pub text: String,
    pub cols: usize,
    pub rows: usize,
    pub header: bool,
}

/// A table, and the text that belongs just before it.
#[derive(Debug, Default)]
pub(crate) struct Grid {
    pub before: String,
    pub rows: Vec<Vec<Cell>>,
}

impl Grid {
    pub fn html(&self) -> String {
        let mut out = String::from("<table>\n");
        for row in &self.rows {
            out.push_str("<tr>");
            for cell in row {
                let tag = if cell.header { "th" } else { "td" };
                out.push('<');
                out.push_str(tag);
                if cell.rows > 1 {
                    out.push_str(&format!(" rowspan=\"{}\"", cell.rows));
                }
                if cell.cols > 1 {
                    out.push_str(&format!(" colspan=\"{}\"", cell.cols));
                }
                // A blank line would end the HTML block.
                let text = escape_html(&cell.text).replace('\n', " ");
                out.push_str(&format!(">{text}</{tag}>"));
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table>");
        out
    }
}

/// Runs of the reading order with a positive same-block logit between neighbours.
pub(super) fn split_blocks(order: &[usize], same: &Square) -> Vec<Vec<usize>> {
    let mut blocks: Vec<Vec<usize>> = Vec::new();
    for &i in order {
        match blocks.last_mut() {
            Some(b) if b.last().is_some_and(|&last| same.at(last, i) > 0.0) => b.push(i),
            _ => blocks.push(vec![i]),
        }
    }
    blocks
}

/// Han, kana and fullwidth forms are written without spaces (Hangul is not).
fn is_cjk(c: char) -> bool {
    matches!(u32::from(c),
        0x3000..=0x30FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FA1F)
}

/// The lines of one paragraph, with words split by a hyphen joined again.
pub(super) fn join_lines<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for t in texts {
        let t = t.trim();
        let Some(first) = t.chars().next() else {
            continue;
        };
        let mut back = out.chars().rev();
        let (last, previous) = (back.next(), back.next());
        if last == Some('-') && previous.is_some_and(char::is_alphabetic) && first.is_lowercase() {
            out.pop();
        } else if last.is_some_and(|c| !(is_cjk(c) && is_cjk(first))) {
            out.push(' ');
        }
        out.push_str(t);
    }
    out
}

/// Whether a line starts a list item: a bullet, "1.", "(a)" and so on.
fn starts_item(t: &str) -> bool {
    let t = t.trim_start();
    let ends = |rest: &str| rest.is_empty() || rest.starts_with(char::is_whitespace);
    let mut chars = t.chars();
    if chars.next().is_some_and(|c| "•-–▪◦*·→".contains(c)) {
        return ends(chars.as_str());
    }
    let t = t.strip_prefix('(').unwrap_or(t);
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match digits {
        0 => usize::from(t.starts_with(|c: char| c.is_ascii_alphabetic())),
        1..=3 => digits,
        _ => 0,
    };
    marker > 0 && t[marker..].strip_prefix(['.', ')']).is_some_and(ends)
}

/// Indexes of the boxes on each line of the page, top to bottom, then left to right.
pub(crate) fn rows_of(boxes: &[Rect]) -> Vec<Vec<usize>> {
    let centre = |i: usize| (boxes[i][1] + boxes[i][3]) / 2.0;
    let h = median(boxes.iter().map(|b| b[3] - b[1]).collect());
    let mut by_centre: Vec<usize> = (0..boxes.len()).collect();
    by_centre.sort_by(|&a, &b| centre(a).total_cmp(&centre(b)));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in by_centre {
        match rows.last_mut() {
            Some(row)
                if (centre(i) - row.iter().map(|&k| centre(k)).sum::<f32>() / row.len() as f32)
                    .abs()
                    < 0.5 * h =>
            {
                row.push(i)
            }
            _ => rows.push(vec![i]),
        }
    }
    for row in &mut rows {
        row.sort_by(|&a, &b| boxes[a][0].total_cmp(&boxes[b][0]));
    }
    rows
}

/// Joins the line rows of wrapped cells into one table row.
fn merge_wrapped(rows: Vec<Vec<usize>>, boxes: &[Rect]) -> Vec<Vec<usize>> {
    if rows.len() < 3 {
        return rows;
    }
    let h = median(boxes.iter().map(|b| b[3] - b[1]).collect());
    let gaps: Vec<f32> = rows
        .windows(2)
        .map(|w| {
            let next = w[1]
                .iter()
                .map(|&i| boxes[i][1])
                .fold(f32::INFINITY, f32::min);
            let current = w[0]
                .iter()
                .map(|&i| boxes[i][3])
                .fold(f32::NEG_INFINITY, f32::max);
            next - current
        })
        .collect();
    let typical = median(gaps.clone());
    let mut out = vec![rows[0].clone()];
    let mut previous = rows[0].len();
    for (gap, row) in gaps.into_iter().zip(rows.into_iter().skip(1)) {
        let length = row.len();
        // A continuation fills only the wrapped columns.
        match out.last_mut() {
            Some(last) if gap < 0.5 * typical && gap < 0.6 * h && length < previous => {
                last.extend(row)
            }
            _ => out.push(row),
        }
        previous = length;
    }
    out
}

/// A table from cell lines by geometry alone (columns anchored on the fullest rows).
pub(crate) fn grid_by_geometry(boxes: &[Rect], texts: &[&str]) -> Grid {
    let rows = rows_of(boxes);
    let widest = rows.iter().map(Vec::len).max().unwrap_or(0);
    let low = boxes.iter().map(|b| b[0]).fold(f32::INFINITY, f32::min);
    let high = boxes.iter().map(|b| b[2]).fold(f32::NEG_INFINITY, f32::max);
    // A first row of one line across most of the table is a title.
    if let [title] = rows.first().map_or(&[][..], Vec::as_slice)
        && rows.len() > 2
        && widest > 1
        && boxes[*title][2] - boxes[*title][0] > 0.6 * (high - low)
    {
        let title = *title;
        let keep: Vec<usize> = (0..texts.len()).filter(|&k| k != title).collect();
        let b: Vec<Rect> = keep.iter().map(|&k| boxes[k]).collect();
        let t: Vec<&str> = keep.iter().map(|&k| texts[k]).collect();
        let mut grid = grid_by_geometry(&b, &t);
        grid.before = join_lines([texts[title], grid.before.as_str()]);
        return grid;
    }
    let full: Vec<Vec<usize>> = rows.iter().filter(|r| r.len() == widest).cloned().collect();
    let rows = merge_wrapped(rows, boxes);
    let bands: Vec<(f32, f32)> = (0..widest)
        .map(|c| {
            (
                median(full.iter().map(|r| boxes[r[c]][0]).collect()),
                median(full.iter().map(|r| boxes[r[c]][2]).collect()),
            )
        })
        .collect();
    // Midpoints between neighbours, so every x falls in one band.
    let edges: Vec<f32> = bands.windows(2).map(|w| (w[0].1 + w[1].0) / 2.0).collect();
    let band_of = |x: f32| edges.iter().filter(|&&e| e <= x).count();
    let mut grid = Grid::default();
    for (index, row) in rows.iter().enumerate() {
        let mut sorted = row.clone();
        sorted.sort_by(|&a, &b| {
            boxes[a][1]
                .total_cmp(&boxes[b][1])
                .then(boxes[a][0].total_cmp(&boxes[b][0]))
        });
        let mut cells: HashMap<usize, (usize, String)> = HashMap::new();
        for k in sorted {
            let (x0, x1) = (boxes[k][0], boxes[k][2]);
            let (first, last) = (band_of(x0), band_of(x1));
            // A cell spans every band it covers by more than half.
            let span: Vec<usize> = (first..=last.min(widest - 1))
                .filter(|&c| {
                    x1.min(bands[c].1) - x0.max(bands[c].0) > 0.5 * (bands[c].1 - bands[c].0)
                })
                .collect();
            let start = span
                .first()
                .copied()
                .unwrap_or_else(|| first.min(widest - 1));
            let width = span.len().max(1);
            cells
                .entry(start)
                .and_modify(|c| {
                    c.0 = c.0.max(width);
                    c.1.push(' ');
                    c.1.push_str(texts[k]);
                })
                .or_insert_with(|| (width, texts[k].to_owned()));
        }
        let header = index == 0 && rows.len() > 1;
        let mut out = Vec::new();
        let mut c = 0;
        while c < widest {
            let (cols, text) = cells.remove(&c).unwrap_or((1, String::new()));
            out.push(Cell {
                text,
                cols,
                rows: 1,
                header,
            });
            c += cols;
        }
        grid.rows.push(out);
    }
    grid
}

/// What the page's blocks are made from.
pub(super) struct Page<'a> {
    pub lines: &'a [Line],
    /// Boxes as the layout sees them (mirrored on a right-to-left page).
    pub boxes: &'a [Rect],
    /// Table cells inside each line.
    pub cells: &'a [Vec<(Rect, String)>],
    pub cls: &'a [f32],
}

impl Page<'_> {
    fn part(&self, kind: BlockKind, lines: &[usize], markdown: String) -> Part {
        let bbox = lines
            .iter()
            .map(|&i| self.boxes[i])
            .reduce(union)
            .unwrap_or_default();
        let scores: Vec<f32> = lines
            .iter()
            .filter(|&&i| !self.lines[i].text.is_empty())
            .map(|&i| self.lines[i].conf)
            .collect();
        let confidence =
            (!scores.is_empty()).then(|| scores.iter().sum::<f32>() / scores.len() as f32);
        Part {
            kind,
            bbox,
            markdown,
            confidence,
        }
    }

    fn table(&self, lines: &[usize], grid: &Grid, out: &mut Vec<Part>) {
        if !grid.before.trim().is_empty() {
            let text = escape_markdown(grid.before.trim());
            out.push(self.part(BlockKind::Paragraph, lines, text));
        }
        out.push(self.part(BlockKind::Table, lines, grid.html()));
    }

    /// The blocks in reading order; a table read by the table model wins over geometry.
    pub fn blocks(
        &self,
        order: &[usize],
        same: &Square,
        tables: &HashMap<Vec<usize>, Grid>,
    ) -> Vec<Part> {
        let mut out = Vec::new();
        for block in split_blocks(order, same) {
            if let Some(grid) = tables.get(&block) {
                self.table(&block, grid, &mut out);
                continue;
            }
            self.block(&block, &mut out);
        }
        out.retain(|p| !p.markdown.trim().is_empty());
        out
    }

    fn block(&self, block: &[usize], out: &mut Vec<Part>) {
        let texts: Vec<&str> = block.iter().map(|&i| self.lines[i].text.as_str()).collect();
        let class = class_of(self.cls, block);
        let joined = || escape_markdown(&join_lines(texts.iter().copied()));
        let (kind, markdown) = match class {
            order::SECTION_HEADER => {
                let text = joined();
                let heading = (!text.is_empty()).then(|| format!("## {text}"));
                (BlockKind::Heading { level: 2 }, heading.unwrap_or_default())
            }
            order::TABLE if block.len() > 1 => {
                let cells: Vec<&(Rect, String)> =
                    block.iter().flat_map(|&i| &self.cells[i]).collect();
                let boxes: Vec<Rect> = cells.iter().map(|c| c.0).collect();
                let texts: Vec<&str> = cells.iter().map(|c| c.1.as_str()).collect();
                if !boxes.is_empty() {
                    self.table(block, &grid_by_geometry(&boxes, &texts), out);
                }
                return;
            }
            order::LIST_GROUP => {
                let mut items: Vec<Vec<&str>> = Vec::new();
                for &t in &texts {
                    match items.last_mut() {
                        Some(item) if !starts_item(t) => item.push(t),
                        _ => items.push(vec![t]),
                    }
                }
                let lines: Vec<String> = items.into_iter().filter_map(list_item).collect();
                (BlockKind::ListItem, lines.join("\n"))
            }
            order::PAGE_HEADER => (BlockKind::PageHeader, joined()),
            order::PAGE_FOOTER | order::FOOTNOTE => (BlockKind::PageFooter, joined()),
            order::CAPTION => (BlockKind::Caption, joined()),
            _ => (BlockKind::Paragraph, joined()),
        };
        out.push(self.part(kind, block, markdown));
    }
}

/// One list item as Markdown. A bullet glyph becomes "- " so the preview shows a list.
fn list_item(lines: Vec<&str>) -> Option<String> {
    let text = join_lines(lines);
    if text.is_empty() {
        return None;
    }
    let mut chars = text.chars();
    Some(match chars.next() {
        Some(c) if "•▪◦·*-–".contains(c) && chars.as_str().starts_with(' ') => {
            format!("- {}", escape_markdown(chars.as_str().trim_start()))
        }
        _ => escape_markdown(&text),
    })
}

/// Puts a figure block before the first block below it that it overlaps sideways.
pub(super) fn add_pictures(parts: &mut Vec<Part>, pictures: &[Rect]) {
    for &p in pictures {
        let centre = (p[1] + p[3]) / 2.0;
        let at = parts
            .iter()
            .position(|b| {
                (b.bbox[1] + b.bbox[3]) / 2.0 > centre && p[2].min(b.bbox[2]) > p[0].max(b.bbox[0])
            })
            .unwrap_or(parts.len());
        parts.insert(
            at,
            Part {
                kind: BlockKind::Figure,
                bbox: p,
                markdown: "![Figure]()".to_owned(),
                confidence: None,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraph_lines_join_across_hyphens_and_cjk() {
        assert_eq!(join_lines(["tumori-", "genesis now"]), "tumorigenesis now");
        assert_eq!(join_lines(["漢字", "漢字", "", "abc"]), "漢字漢字 abc");
        assert!(starts_item("• x") && starts_item("(a) x") && starts_item("12."));
        assert!(!starts_item("1.5 kg") && !starts_item("word"));
    }

    #[test]
    fn cell_lines_become_a_table_with_escaped_text() {
        let boxes = [
            [0.0, 0.0, 20.0, 10.0],
            [50.0, 0.0, 70.0, 10.0],
            [0.0, 20.0, 20.0, 30.0],
            [50.0, 20.0, 70.0, 30.0],
        ];
        let grid = grid_by_geometry(&boxes, &["a", "b", "<x>", "1"]);
        assert_eq!(
            grid.html(),
            "<table>\n<tr><th>a</th><th>b</th></tr>\n<tr><td>&lt;x&gt;</td><td>1</td></tr>\n</table>"
        );
    }

    // Math reading is not ported, so "$..$" is text like any other.
    #[test]
    fn dollar_wrapped_text_cannot_open_links_or_images() {
        for text in ["$![x](http://a)$", "$[y](javascript:z)$"] {
            let lines = [Line {
                bbox: [0.0, 0.0, 10.0, 10.0],
                text: text.to_owned(),
                conf: 1.0,
                toks: Vec::new(),
                chars: false,
            }];
            let cls = [0.0; order::CLASSES];
            let page = Page {
                lines: &lines,
                boxes: &[lines[0].bbox],
                cells: &[Vec::new()],
                cls: &cls,
            };
            let parts = page.blocks(&[0], &Square::filled(1, 0.0), &HashMap::new());
            assert_eq!(parts[0].markdown, escape_markdown(text));
            assert!(parts[0].markdown.contains(r"\[") && !parts[0].markdown.contains("$$"));
        }
    }
}
