//! Keeps document text (text layer or OCR) from becoming live HTML, links or code
//! fences in our Markdown. Each output context has its own escaper.

/// Text placed inside HTML (table cells): every `&`, `<` and `>` is escaped, so the
/// result is safe whatever surrounds it.
pub(crate) fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Text placed in Markdown: [`escape_tags`], plus `\`, `[`, `]` (no links or images from
/// document text) and runs of three or more backticks or tildes (no code fences).
pub(crate) fn escape_markdown(text: &str) -> String {
    let text = escape_tags(text);
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            // A document `\` is doubled, or it would cancel the escape of the `[` after it.
            '\\' | '[' | ']' => out.push('\\'),
            '`' | '~' => {
                // The whole run is consumed here, so counting stays linear.
                let run = chars[i..].iter().take_while(|&&n| n == c).count();
                for _ in 0..run {
                    if run >= 3 {
                        out.push('\\');
                    }
                    out.push(c);
                }
                i += run;
                continue;
            }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Escapes `<` only where it could start a tag or autolink (`<a`, `</`, `<!`, `<?`)
/// and `&` only where it starts an entity (`&name;`, `&#123;`, `&#x1F;`), so `a < b`
/// and `R&D` stay readable. Safe only on a whole string: text joined after it is
/// escaped can complete a tag.
pub(crate) fn escape_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.char_indices() {
        let rest = &text[i + c.len_utf8()..];
        match c {
            '<' if rest.starts_with(|n: char| n.is_ascii_alphabetic() || "/!?".contains(n)) => {
                out.push_str("&lt;");
            }
            '&' if starts_entity(rest) => out.push_str("&amp;"),
            _ => out.push(c),
        }
    }
    out
}

/// Whether what follows a `&` completes an entity.
fn starts_entity(rest: &str) -> bool {
    let Some((body, _)) = rest.split_once(';') else {
        return false;
    };
    let all = |s: &str, f: fn(&u8) -> bool| !s.is_empty() && s.bytes().all(|b| f(&b));
    match body.strip_prefix('#') {
        Some(n) => match n.strip_prefix(['x', 'X']) {
            Some(hex) => all(hex, u8::is_ascii_hexdigit),
            None => all(n, u8::is_ascii_digit),
        },
        None => {
            body.starts_with(|c: char| c.is_ascii_alphabetic())
                && all(body, u8::is_ascii_alphanumeric)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tag_and_entity_starts_are_escaped() {
        assert_eq!(
            escape_tags("a < b <3 R&D & x; </p> <!-- <?x &amp; &#12; &#x1F; &#; é<é"),
            "a < b <3 R&D & x; &lt;/p> &lt;!-- &lt;?x &amp;amp; &amp;#12; &amp;#x1F; &#; é<é"
        );
    }

    #[test]
    fn markdown_text_cannot_open_links_or_fences() {
        assert_eq!(
            escape_markdown(
                "[x](javascript:alert(1)) ![i](http://a) ``` ~~~~ `a` ~b~ <javascript:x>"
            ),
            r"\[x\](javascript:alert(1)) !\[i\](http://a) \`\`\` \~\~\~\~ `a` ~b~ &lt;javascript:x>"
        );
    }

    #[test]
    fn document_backslashes_cannot_cancel_an_escape() {
        assert_eq!(
            escape_markdown(r"\[x\](javascript:alert(1)) \```"),
            r"\\\[x\\\](javascript:alert(1)) \\\`\`\`"
        );
    }

    #[test]
    fn html_text_is_fully_escaped() {
        assert_eq!(escape_html("<<b>img &x"), "&lt;&lt;b&gt;img &amp;x");
    }
}
