//! Keeps document text (text layer or OCR) from becoming live HTML in our Markdown.

/// Escapes `<` only where it could start a tag (`<a`, `</`, `<!`, `<?`) and `&` only
/// where it starts an entity (`&name;`, `&#123;`, `&#x1F;`), so `a < b` and `R&D`
/// stay readable.
pub(crate) fn escape_text(text: &str) -> String {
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
    use super::escape_text;

    #[test]
    fn only_tag_and_entity_starts_are_escaped() {
        assert_eq!(
            escape_text("a < b <3 R&D & x; </p> <!-- <?x &amp; &#12; &#x1F; &#; é<é"),
            "a < b <3 R&D & x; &lt;/p> &lt;!-- &lt;?x &amp;amp; &amp;#12; &amp;#x1F; &#; é<é"
        );
    }
}
