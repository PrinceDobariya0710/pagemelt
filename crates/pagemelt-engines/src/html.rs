//! Turns a vision model's HTML into our Markdown. Model output is untrusted:
//! only known structure is rebuilt, every attribute but the table spans is
//! dropped, and all text goes through [`crate::escape`].

use pagemelt_core::limits;

use crate::escape::{escape_html, escape_markdown};

/// Tags kept inside tables, which stay HTML so merged cells survive.
const TABLE_TAGS: &[&str] = &[
    "table", "thead", "tbody", "tr", "th", "td", "caption", "br", "b", "i", "u", "del", "sup",
    "sub", "strong",
];

#[derive(Default)]
struct Out {
    markdown: String,
    /// Text not yet escaped: escaping must see a whole run, or two halves of a
    /// tag split by a dropped element could join.
    text: String,
    tables: u32,
}

impl Out {
    fn flush(&mut self) {
        let mut run = String::new();
        for c in self.text.chars() {
            if !c.is_whitespace() {
                run.push(c);
            } else if !run.ends_with(' ') {
                run.push(' ');
            }
        }
        self.text.clear();
        self.markdown.push_str(&if self.tables > 0 {
            escape_html(&run)
        } else {
            escape_markdown(&run)
        });
    }

    /// Appends structure we wrote ourselves.
    fn push(&mut self, syntax: &str) {
        self.flush();
        self.markdown.push_str(syntax);
    }

    fn tag(&mut self, tag: &str) {
        let closing = tag.starts_with('/');
        let body = tag.trim_start_matches('/');
        let name: String = body
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        let name = name.as_str();

        if name == "table" && !closing {
            if self.tables == 0 {
                self.push("\n\n");
            }
            self.flush();
            self.tables += 1;
        }
        if self.tables > 0 {
            if TABLE_TAGS.contains(&name) {
                self.push(if closing { "</" } else { "<" });
                self.markdown.push_str(name);
                if !closing {
                    for span in ["colspan", "rowspan"] {
                        let n = attribute(body, span).and_then(|v| v.parse::<u32>().ok());
                        if let Some(n) = n.filter(|n| (2..=limits::MAX_TABLE_SPAN).contains(n)) {
                            self.markdown.push_str(&format!(" {span}=\"{n}\""));
                        }
                    }
                }
                self.markdown.push('>');
            }
            if closing && name == "tr" {
                self.markdown.push('\n');
            }
            if closing && name == "table" {
                self.tables -= 1;
                if self.tables == 0 {
                    self.push("\n\n");
                }
            }
            return;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" if !closing => {
                let level = usize::from(name.as_bytes()[1] - b'0');
                self.push(&format!("\n\n{} ", "#".repeat(level)));
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "p" | "div" | "ul" | "ol" | "pre" | "hr" => {
                self.push("\n\n");
            }
            "br" => self.push("\n"),
            "li" if !closing => self.push("\n- "),
            "img" => {
                if let Some(alt) = attribute(body, "alt") {
                    self.text.push_str(&format!(" [Image: {}] ", decode(&alt)));
                }
            }
            "input" => {
                let ticked = body.split_whitespace().any(|a| a.starts_with("checked"));
                self.text.push_str(if ticked { "[x] " } else { "[ ] " });
            }
            _ => {}
        }
    }
}

/// The value of a quoted or bare attribute inside a tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!(" {name}="))? + name.len() + 2;
    let rest = &tag[start..];
    let value = match rest.chars().next()? {
        quote @ ('"' | '\'') => rest[1..].split(quote).next()?,
        _ => rest.split(|c: char| c.is_whitespace() || c == '/').next()?,
    };
    Some(value.to_owned())
}

/// The common entities, so escaping does not show them to the reader literally.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = rest
            .char_indices()
            .take(10)
            .find(|&(_, c)| c == ';')
            .and_then(|(end, _)| {
                let c = match &rest[1..end] {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => ' ',
                    n => {
                        let n = n.strip_prefix('#')?;
                        let code = match n.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => n.parse().ok()?,
                        };
                        char::from_u32(code)?
                    }
                };
                Some((c, end + 1))
            });
        let (c, used) = entity.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out
}

/// Where the tag starting at `rest` (just after `<`) ends; `>` inside quotes is skipped.
fn tag_end(rest: &str) -> Option<usize> {
    if !rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
        return None;
    }
    let mut quote = None;
    for (i, c) in rest.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

pub(crate) fn to_markdown(html: &str) -> String {
    let html = html.trim();
    let html = html
        .strip_prefix("```html")
        .and_then(|h| h.strip_suffix("```"))
        .unwrap_or(html);
    let mut out = Out::default();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let after = &rest[at + 1..];
        match tag_end(after) {
            Some(end) => {
                out.text.push_str(&decode(&rest[..at]));
                out.tag(&after[..end]);
                rest = &after[end + 1..];
            }
            None => {
                out.text.push_str(&decode(&rest[..=at]));
                rest = after;
            }
        }
    }
    out.text.push_str(&decode(rest));
    out.flush();
    // A table the model left open would swallow what follows it.
    for _ in 0..out.tables {
        out.markdown.push_str("</table>");
    }

    let mut markdown = String::new();
    let mut blank = false;
    for line in out.markdown.lines().map(str::trim) {
        if line.is_empty() {
            blank = !markdown.is_empty();
            continue;
        }
        if !markdown.is_empty() {
            markdown.push_str(if blank { "\n\n" } else { "\n" });
        }
        blank = false;
        markdown.push_str(line);
    }
    markdown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structure_becomes_markdown_and_merged_cells_stay_html() {
        let html = "<div data-label=\"x\"><h2>Costs</h2><p>Paid in\n full<br/>today</p>\
                    <ul><li>one</li><li>two</li></ul>\
                    <table border=\"1\"><tr><td colspan=\"2\" onclick=\"x()\">R&amp;D &lt; 5</td></tr></table></div>";
        assert_eq!(
            to_markdown(html),
            "## Costs\n\nPaid in full\ntoday\n\n- one\n- two\n\n\
             <table><tr><td colspan=\"2\">R&amp;D &lt; 5</td></tr>\n</table>"
        );
    }

    #[test]
    fn model_output_cannot_become_live_markup_or_links() {
        let out = to_markdown(
            "<script>alert(1)</script><a href=\"javascript:x\">[y](javascript:z)</a> \
             &lt;<span></span>img src=x&gt; <img alt=\"a > <b>\" src=\"http://e\">",
        );
        assert!(!out.contains("<img") && !out.contains("<b>") && !out.contains("<script"));
        assert!(out.contains(r"\[y\](javascript:z)"), "{out}");
        assert!(!out.contains("href") && !out.contains("http://e"));
    }
}
