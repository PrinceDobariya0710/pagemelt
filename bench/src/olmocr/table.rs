//! Table extraction from Markdown output: pipe tables and HTML `<table>`.
//!
//! Ports `table_parsing.py`: every cell is stored once at its top-left grid
//! position, and up/down/left/right neighbours follow row and column spans.

use std::collections::BTreeSet;

/// One cell as written in the source, before spans are laid out on the grid.
struct Spec {
    text: String,
    rowspan: usize,
    colspan: usize,
    heading: bool,
}

/// A parsed table: cells in reading order plus their neighbour relations.
#[derive(Debug)]
pub struct Table {
    pub cells: Vec<String>,
    headings: BTreeSet<usize>,
    up: Vec<Vec<usize>>,
    down: Vec<Vec<usize>>,
    left: Vec<Vec<usize>>,
    right: Vec<Vec<usize>>,
}

impl Table {
    pub fn up(&self, cell: usize) -> &[usize] {
        &self.up[cell]
    }
    pub fn down(&self, cell: usize) -> &[usize] {
        &self.down[cell]
    }
    pub fn left(&self, cell: usize) -> &[usize] {
        &self.left[cell]
    }
    pub fn right(&self, cell: usize) -> &[usize] {
        &self.right[cell]
    }

    /// Heading cells reached by walking up; the topmost cells if none are headings.
    pub fn top_heading(&self, cell: usize) -> BTreeSet<usize> {
        self.walk_headings(cell, &self.up)
    }

    /// Heading cells reached by walking left; the leftmost cells if none are headings.
    pub fn left_heading(&self, cell: usize) -> BTreeSet<usize> {
        self.walk_headings(cell, &self.left)
    }

    fn walk_headings(&self, start: usize, relation: &[Vec<usize>]) -> BTreeSet<usize> {
        let mut headings = BTreeSet::new();
        let mut ends = BTreeSet::new();
        let mut visited = BTreeSet::new();
        let mut to_visit = vec![start];
        while let Some(cell) = to_visit.pop() {
            if !visited.insert(cell) {
                continue;
            }
            if self.headings.contains(&cell) {
                headings.insert(cell);
            }
            if relation[cell].is_empty() {
                ends.insert(cell);
            }
            to_visit.extend(&relation[cell]);
        }
        headings.remove(&start);
        ends.remove(&start);
        if headings.is_empty() { ends } else { headings }
    }
}

/// Lay specs out on a grid (expanding spans) and derive neighbour relations.
fn build_table(rows: Vec<Vec<Spec>>) -> Option<Table> {
    let mut cells: Vec<(usize, usize, usize, usize)> = Vec::new(); // row, col, rowspan, colspan
    let mut texts = Vec::new();
    let mut headings = BTreeSet::new();
    let mut occupancy: Vec<Vec<Option<usize>>> = Vec::new();
    // Per column: the cell still spanning down into later rows, and rows left.
    let mut active: Vec<Option<(usize, usize)>> = Vec::new();

    for (row_idx, specs) in rows.into_iter().enumerate() {
        let mut entries = Vec::new();
        let mut col = 0;
        let mut specs = specs.into_iter();
        let mut pending = specs.next();
        while pending.is_some() || col < active.len() {
            if let Some(Some((id, remaining))) = active.get(col).copied() {
                entries.push(Some(id));
                active[col] = (remaining > 1).then_some((id, remaining - 1));
                col += 1;
                continue;
            }
            let Some(spec) = pending.take() else {
                entries.push(None);
                col += 1;
                continue;
            };
            pending = specs.next();
            let id = texts.len();
            texts.push(spec.text);
            if spec.heading {
                headings.insert(id);
            }
            cells.push((row_idx, col, spec.rowspan, spec.colspan));
            if active.len() < col + spec.colspan {
                active.resize(col + spec.colspan, None);
            }
            for slot in &mut active[col..col + spec.colspan] {
                entries.push(Some(id));
                *slot = (spec.rowspan > 1).then_some((id, spec.rowspan - 1));
            }
            col += spec.colspan;
        }
        occupancy.push(entries);
    }
    // Spans running past the last row get extra rows.
    while active.iter().any(Option::is_some) {
        let mut entries = Vec::new();
        for slot in &mut active {
            entries.push(slot.map(|(id, _)| id));
            *slot = slot.and_then(|(id, rem)| (rem > 1).then_some((id, rem - 1)));
        }
        occupancy.push(entries);
    }
    if texts.is_empty() {
        return None;
    }
    let width = occupancy
        .iter()
        .flat_map(|row| row.iter().rposition(Option::is_some))
        .max()?
        + 1;
    for row in &mut occupancy {
        row.resize(width, None);
    }
    let height = occupancy.len();

    let n = texts.len();
    let mut table = Table {
        cells: texts,
        headings,
        up: vec![Vec::new(); n],
        down: vec![Vec::new(); n],
        left: vec![Vec::new(); n],
        right: vec![Vec::new(); n],
    };
    let other = |id: usize, slot: Option<usize>| slot.filter(|&o| o != id);
    for (id, &(row, col, rowspan, colspan)) in cells.iter().enumerate() {
        let (row_end, col_end) = (
            (row + rowspan - 1).min(height - 1),
            (col + colspan - 1).min(width - 1),
        );
        for line in &occupancy[row..=row_end] {
            let right = (col_end + 1..width).find_map(|c| other(id, line[c]));
            let left = (0..col).rev().find_map(|c| other(id, line[c]));
            table.right[id].extend(right);
            table.left[id].extend(left);
        }
        for c in col..=col_end {
            let down = (row_end + 1..height).find_map(|r| other(id, occupancy[r][c]));
            let up = (0..row).rev().find_map(|r| other(id, occupancy[r][c]));
            table.down[id].extend(down);
            table.up[id].extend(up);
        }
        for rel in [
            &mut table.up[id],
            &mut table.down[id],
            &mut table.left[id],
            &mut table.right[id],
        ] {
            rel.sort_unstable();
            rel.dedup();
        }
    }
    Some(table)
}

/// Pipe tables: runs of two or more lines containing `|`. The first row and
/// first column count as headings.
pub fn parse_markdown_tables(md: &str) -> Vec<Table> {
    let mut tables = Vec::new();
    let mut run: Vec<&str> = Vec::new();
    // The sentinel line ends a table that reaches the end of the text.
    for line in md.trim().split('\n').chain(std::iter::once("")) {
        if line.contains('|') {
            run.push(line);
            continue;
        }
        if run.len() >= 2 {
            tables.extend(markdown_run_to_table(&run));
        }
        run.clear();
    }
    tables
}

fn markdown_run_to_table(lines: &[&str]) -> Option<Table> {
    let is_formatting = |s: &str, extra: &str| {
        !s.is_empty() && s.chars().all(|c| "- :".contains(c) || extra.contains(c))
    };
    let separator = lines
        .iter()
        .position(|l| is_formatting(l.replace('|', "").trim(), ""));
    let rows = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| Some(*i) != separator && !(!l.trim().is_empty() && is_formatting(l, "|")))
        .filter_map(|(_, line)| {
            let mut cells: Vec<&str> = line.split('|').map(str::trim).collect();
            if cells.first() == Some(&"") {
                cells.remove(0);
            }
            if cells.last() == Some(&"") {
                cells.pop();
            }
            (!cells.is_empty()).then_some(cells)
        })
        .enumerate()
        .map(|(row, cells)| {
            cells
                .into_iter()
                .enumerate()
                .map(|(col, text)| Spec {
                    text: text.to_string(),
                    rowspan: 1,
                    colspan: 1,
                    heading: row == 0 || col == 0,
                })
                .collect()
        })
        .collect::<Vec<Vec<Spec>>>();
    build_table(rows)
}

// shortcut: nested <table> content merges into the outer table; BeautifulSoup
// would keep it separate. Upgrade if a converter emits nested tables.
/// HTML tables with `th`/`td`, `thead`, `rowspan` and `colspan`.
pub fn parse_html_tables(html: &str) -> Vec<Table> {
    let mut parser = HtmlTables::default();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        parser.text(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(comment) = after.strip_prefix("!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let Some(close) = after.find('>') else {
            rest = "";
            break;
        };
        parser.tag(&after[..close]);
        rest = &after[close + 1..];
    }
    parser.text(rest);
    parser.finish()
}

#[derive(Default)]
struct HtmlTables {
    done: Vec<Table>,
    depth: usize,
    in_thead: bool,
    rows: Vec<Vec<HtmlCell>>,
    rows_thead: Vec<bool>,
    row_open: bool,
    cell: Option<HtmlCell>,
}

struct HtmlCell {
    text: String,
    rowspan: Option<String>,
    colspan: Option<String>,
    heading: bool,
}

impl HtmlTables {
    fn text(&mut self, raw: &str) {
        if let Some(cell) = &mut self.cell {
            cell.text.push_str(&decode_entities(raw));
        }
    }

    fn tag(&mut self, body: &str) {
        let closing = body.starts_with('/');
        let name: String = body
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        match (name.as_str(), closing) {
            ("table", false) => {
                self.depth += 1;
                if self.depth == 1 {
                    self.rows.clear();
                    self.rows_thead.clear();
                }
            }
            ("table", true) if self.depth > 0 => {
                self.depth -= 1;
                if self.depth == 0 {
                    self.end_row();
                    self.flush_table();
                }
            }
            _ if self.depth == 0 => {}
            ("thead", c) => self.in_thead = !c,
            ("tr", false) => {
                self.end_row();
                self.row_open = true;
                self.rows.push(Vec::new());
                self.rows_thead.push(self.in_thead);
            }
            ("tr", true) => self.end_row(),
            ("td" | "th", false) => {
                self.end_cell();
                if !self.row_open {
                    self.row_open = true;
                    self.rows.push(Vec::new());
                    self.rows_thead.push(self.in_thead);
                }
                self.cell = Some(HtmlCell {
                    text: String::new(),
                    rowspan: attribute(body, "rowspan"),
                    colspan: attribute(body, "colspan"),
                    heading: name == "th",
                });
            }
            ("td" | "th", true) => self.end_cell(),
            ("br", _) => self.text("\n"),
            _ => {}
        }
    }

    fn end_cell(&mut self) {
        if let (Some(cell), Some(row)) = (self.cell.take(), self.rows.last_mut()) {
            row.push(cell);
        }
    }

    fn end_row(&mut self) {
        self.end_cell();
        self.row_open = false;
    }

    fn flush_table(&mut self) {
        let total = self.rows.len();
        let theads = std::mem::take(&mut self.rows_thead);
        let rows = std::mem::take(&mut self.rows)
            .into_iter()
            .zip(theads)
            .enumerate()
            .map(|(idx, (cells, in_thead))| {
                cells
                    .into_iter()
                    .map(|cell| {
                        let rowspan = if cell.rowspan.as_deref().map(str::trim) == Some("0") {
                            total - idx
                        } else {
                            span(cell.rowspan.as_deref())
                        };
                        Spec {
                            text: cell.text.trim().to_string(),
                            rowspan,
                            colspan: span(cell.colspan.as_deref()),
                            heading: cell.heading || in_thead,
                        }
                    })
                    .collect()
            })
            .collect::<Vec<Vec<Spec>>>();
        if total > 0 {
            self.done.extend(build_table(rows));
        }
    }

    fn finish(mut self) -> Vec<Table> {
        // An unclosed <table> still yields what was read, like html.parser.
        if self.depth > 0 {
            self.end_row();
            self.flush_table();
        }
        self.done
    }
}

/// Spans come from model output, so they are capped to keep the grid bounded.
/// 1000 is the HTML standard's colspan limit (it allows rowspan up to 65534;
/// we cap both so a grid is at most 1000 x 1000 slots).
const MAX_SPAN: usize = 1000;

fn span(raw: Option<&str>) -> usize {
    raw.and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
        .map_or(1, |n| n.min(MAX_SPAN as u64) as usize)
}

/// Value of `name="..."` (or unquoted) inside a tag body, case-insensitive.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        let preceded_ok = at > 0 && lower.as_bytes()[at - 1].is_ascii_whitespace();
        let value = lower[from..].trim_start().strip_prefix('=');
        let (true, Some(value)) = (preceded_ok, value) else {
            continue;
        };
        let value = tag[tag.len() - value.len()..].trim_start();
        let end_quote = value.chars().next().filter(|q| *q == '"' || *q == '\'');
        return Some(match end_quote {
            Some(q) => value[1..].split(q).next().unwrap_or("").to_string(),
            None => value
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("")
                .to_string(),
        });
    }
    None
}

fn decode_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let entity = &rest[1..end];
            let ch = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => entity.strip_prefix('#').and_then(|n| {
                    match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => n.parse().ok(),
                    }
                    .and_then(char::from_u32)
                }),
            };
            ch.map(|c| (c, end + 1))
        });
        match decoded {
            Some((c, consumed)) => {
                out.push(c);
                rest = &rest[consumed..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}
