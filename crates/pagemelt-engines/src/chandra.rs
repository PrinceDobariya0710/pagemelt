//! Chandra OCR (Datalab) on a server the user runs on this computer, reached
//! through its OpenAI-compatible chat completions API. Pagemelt neither bundles
//! nor downloads the model: its weights are under a modified OpenRAIL-M licence.
//! Page images never leave the machine, so only loopback addresses are accepted.

use std::cell::OnceCell;
use std::time::Duration;

use base64::Engine as _;
use pagemelt_core::document::{Block, BlockKind, CHANDRA_NAME, Engine};
use pagemelt_core::engine::{EngineError, OcrEngine, PageImage};
use pagemelt_core::limits;
use serde_json::{Value, json};
use url::{Host, Url};

use crate::html::to_markdown;

/// Longest reply read from the server.
const MAX_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;
/// Below the page timeout, so the page fails with a reason before the worker is killed.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(limits::PAGE_TIMEOUT_SECS - 10);

/// The "ocr" prompt of Chandra's `prompts.py` (Apache-2.0, datalab-to/chandra).
const PROMPT: &str = "OCR this image to HTML.

Only use these tags ['math', 'br', 'i', 'b', 'u', 'del', 'sup', 'sub', 'table', 'tr', 'td', 'p', 'th', 'div', 'pre', 'h1', 'h2', 'h3', 'h4', 'h5', 'ul', 'ol', 'li', 'input', 'a', 'span', 'img', 'hr', 'tbody', 'small', 'caption', 'strong', 'thead', 'big', 'code', 'chem'], and these attributes ['class', 'colspan', 'rowspan', 'display', 'checked', 'type', 'border', 'value', 'style', 'href', 'alt', 'align', 'data-bbox', 'data-label'].

Guidelines:
* Inline math: Surround math with <math>...</math> tags. Math expressions should be rendered in KaTeX-compatible LaTeX. Use display for block math.
* Tables: Use colspan and rowspan attributes to match table structure.
* Formatting: Maintain consistent formatting with the image, including spacing, indentation, subscripts/superscripts, and special characters.
* Images: Include a description of any images in the alt attribute of an <img> tag. Do not fill out the src property. Describe in detail inside the div tag. Also convert charts to high fidelity data, and convert diagrams to mermaid.
* Forms: Mark checkboxes and radio buttons properly.
* Text: join lines together properly into paragraphs using <p>...</p> tags.  Use <br> tags for line breaks within paragraphs, but only when absolutely necessary to maintain meaning.
* Chemistry: Use <chem>...</chem> tags for chemical formulas with reactive SMILES.
* Lists: Preserve indents and proper list markers.
* Use the simplest possible HTML structure that accurately represents the content of the block.
* Make sure the text is accurate and easy for a human to read and interpret.  Reading order should be correct and natural.";

/// The adapter for one user-run server.
#[derive(Debug)]
pub(crate) struct ChandraOcr {
    base: String,
    agent: ureq::Agent,
    model: OnceCell<String>,
}

/// The endpoint without a trailing slash, if it is plain HTTP on this computer.
fn local_base(endpoint: &str) -> Result<String, EngineError> {
    let refused = || {
        EngineError::Ocr(format!(
            "the Chandra server must be on this computer (http://127.0.0.1, localhost or [::1]), \
             not \"{endpoint}\""
        ))
    };
    let url = Url::parse(endpoint.trim()).map_err(|_| refused())?;
    let local = match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(ip)) => ip == std::net::Ipv4Addr::LOCALHOST,
        Some(Host::Ipv6(ip)) => ip == std::net::Ipv6Addr::LOCALHOST,
        None => false,
    };
    let plain = url.scheme() == "http"
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    if local && plain {
        Ok(url.as_str().trim_end_matches('/').to_owned())
    } else {
        Err(refused())
    }
}

impl ChandraOcr {
    pub(crate) fn new(endpoint: &str) -> Result<Self, EngineError> {
        // No proxy and no redirects: either could carry the page off this computer.
        let config = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build();
        Ok(Self {
            base: local_base(endpoint)?,
            agent: config.into(),
            model: OnceCell::new(),
        })
    }

    fn failed(&self, e: ureq::Error) -> EngineError {
        EngineError::Ocr(match e {
            ureq::Error::Io(_) | ureq::Error::ConnectionFailed => {
                format!("Chandra server not reachable at {} ({e})", self.base)
            }
            _ => format!("the Chandra server at {} failed: {e}", self.base),
        })
    }

    /// The first model the server lists, as Chandra's own client does.
    fn model(&self) -> Result<&str, EngineError> {
        if let Some(model) = self.model.get() {
            return Ok(model);
        }
        let list: Value = self
            .agent
            .get(format!("{}/models", self.base))
            .call()
            .and_then(|mut r| {
                r.body_mut()
                    .with_config()
                    .limit(MAX_RESPONSE_BYTES)
                    .read_json()
            })
            .map_err(|e| self.failed(e))?;
        let name = list["data"][0]["id"].as_str().unwrap_or("chandra");
        Ok(self.model.get_or_init(|| name.to_owned()))
    }
}

impl OcrEngine for ChandraOcr {
    fn name(&self) -> &str {
        CHANDRA_NAME
    }

    fn read(&self, page: &PageImage) -> Result<Vec<Block>, EngineError> {
        let mut png = std::io::Cursor::new(Vec::new());
        image::write_buffer_with_format(
            &mut png,
            &page.rgb,
            page.width,
            page.height,
            image::ExtendedColorType::Rgb8,
            image::ImageFormat::Png,
        )
        .map_err(|e| EngineError::Image(e.to_string()))?;
        let data = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
        let request = json!({
            "model": self.model()?,
            "temperature": 0.0,
            "top_p": 0.1,
            "max_tokens": 12384,
            "messages": [{"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{data}")}},
                {"type": "text", "text": PROMPT},
            ]}],
        });
        let reply: Value = self
            .agent
            .post(format!("{}/chat/completions", self.base))
            .send_json(&request)
            .and_then(|mut r| {
                r.body_mut()
                    .with_config()
                    .limit(MAX_RESPONSE_BYTES)
                    .read_json()
            })
            .map_err(|e| self.failed(e))?;
        let html = reply["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| EngineError::Ocr("the Chandra server sent no text".into()))?;
        // shortcut: one block per page and no boxes; use the "ocr_layout" prompt
        // when the check screen needs regions.
        Ok(vec![Block {
            kind: BlockKind::Paragraph,
            bbox: None,
            markdown: to_markdown(html),
            confidence: None,
            engine: Engine::Ocr {
                name: CHANDRA_NAME.into(),
            },
        }])
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// Answers one request per reply and returns what was asked.
    fn server(replies: Vec<&'static str>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            replies
                .into_iter()
                .map(|reply| {
                    let (stream, _) = listener.accept().unwrap();
                    let mut reader = BufReader::new(stream);
                    let (mut head, mut length) = (String::new(), 0);
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        if let Some((k, v)) = line.split_once(':')
                            && k.eq_ignore_ascii_case("content-length")
                        {
                            length = v.trim().parse().unwrap();
                        }
                        if line == "\r\n" {
                            break;
                        }
                        head.push_str(&line);
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    write!(
                        reader.get_mut(),
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                         Connection: close\r\nContent-Length: {}\r\n\r\n{reply}",
                        reply.len()
                    )
                    .unwrap();
                    head + &String::from_utf8_lossy(&body)
                })
                .collect()
        });
        (url, thread)
    }

    fn page() -> PageImage {
        PageImage {
            width: 2,
            height: 2,
            rgb: vec![255; 12],
        }
    }

    #[test]
    fn sends_the_page_image_and_reads_the_reply() {
        let (url, thread) = server(vec![
            r#"{"data":[{"id":"datalab-to/chandra-ocr-2"}]}"#,
            r#"{"choices":[{"message":{"content":"<h1>Title</h1><p>a &amp; b</p>"}}]}"#,
        ]);
        let blocks = ChandraOcr::new(&url).unwrap().read(&page()).unwrap();
        assert_eq!(blocks[0].markdown, "# Title\n\na & b");
        let asked = thread.join().unwrap();
        assert!(asked[0].starts_with("GET /v1/models "));
        assert!(asked[1].starts_with("POST /v1/chat/completions "));
        assert!(asked[1].contains("data:image/png;base64,"));
        assert!(asked[1].contains("datalab-to/chandra-ocr-2"));
    }

    #[test]
    fn a_stopped_server_is_a_clear_error() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let ocr = ChandraOcr::new(&format!("http://127.0.0.1:{port}/v1")).unwrap();
        let error = ocr.read(&page()).unwrap_err().to_string();
        assert!(
            error.contains("Chandra server not reachable at http://127.0.0.1"),
            "{error}"
        );
    }

    #[test]
    fn only_addresses_on_this_computer_are_accepted() {
        for good in [
            "http://127.0.0.1:8000/v1",
            "http://localhost:8000/v1/",
            "http://[::1]:8000/v1",
        ] {
            assert!(local_base(good).is_ok(), "{good}");
        }
        for bad in [
            "http://example.com/v1",
            "http://192.168.1.2:8000/v1",
            "http://0.0.0.0:8000/v1",
            "http://127.0.0.1.example.com/v1",
            "http://localhost.example.com/v1",
            "http://127.0.0.1@example.com/v1",
            "http://user@127.0.0.1/v1",
            "http://[::ffff:8.8.8.8]/v1",
            "https://127.0.0.1/v1",
            "file:///tmp/x",
            "127.0.0.1:8000",
            "",
        ] {
            assert!(local_base(bad).is_err(), "{bad}");
        }
    }
}
