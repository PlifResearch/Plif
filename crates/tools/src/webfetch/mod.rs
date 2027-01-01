mod convert;
mod fetch;
mod guard;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plif_protocol::{ErrorCode, Image, Part, ToolOutput, ToolSpec};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::failure::Failure;

const PAGE_CHARS: usize = 40_000;
const CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const CACHE_ENTRIES: usize = 32;
const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const ATTACHABLE_IMAGES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const SPARSE_CHARS: usize = 200;
const DRAWN_BY_SCRIPT: &str = "\n\n[This page has scripts and almost no text. It is probably drawn in the browser, and webfetch does not run scripts. Look for the same content in a raw file, an API or another page.]";

#[derive(Debug, Deserialize)]
pub(crate) struct Input {
    url: String,
    offset: Option<usize>,
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: "webfetch".to_owned(),
        description: include_str!("webfetch.md").trim_end().to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "description": "The http(s) URL to fetch." },
                "offset": { "type": "integer", "minimum": 1, "description": "Line to continue from, as given at the end of a previous call." }
            },
            "required": ["url"],
            "additionalProperties": false
        }),
    }
}

#[derive(Debug)]
enum Body {
    Text(String),
    Image(Image),
}

#[derive(Debug)]
struct Page {
    url: Url,
    body: Body,
}

#[derive(Default)]
pub(crate) struct WebFetch {
    client: OnceLock<Result<Client, Failure>>,
    cache: Mutex<HashMap<String, (Instant, Arc<Page>)>>,
}

impl WebFetch {
    pub(crate) async fn run(
        &self,
        input: Input,
        vision: bool,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        self.open(input, vision, cancel)
            .await
            .unwrap_or_else(Into::into)
    }

    async fn open(
        &self,
        input: Input,
        vision: bool,
        cancel: &CancellationToken,
    ) -> Result<ToolOutput, Failure> {
        let url = parse_url(&input.url)?;
        let page = match self.cached(url.as_str()) {
            Some(page) => page,
            None => {
                let page = tokio::select! {
                    loaded = self.load(url.clone(), vision) => Arc::new(loaded?),
                    () = cancel.cancelled() => return Err(Failure::interrupted("webfetch")),
                };
                self.store(url.as_str(), Arc::clone(&page));
                page
            }
        };
        let host = page.url.host_str().unwrap_or_default().to_owned();
        match &page.body {
            Body::Image(image) => Ok(ToolOutput {
                changes: Vec::new(),
                content: vec![
                    Part::text(format!("Image from {}", page.url)),
                    Part::Image(image.clone()),
                ],
                is_error: false,
                summary: format!("{host} · image"),
            }),
            Body::Text(text) => {
                let (output, total) = paginate(text, input.offset)?;
                Ok(ToolOutput::ok(output, format!("{host} · {total} lines")))
            }
        }
    }

    async fn load(&self, url: Url, vision: bool) -> Result<Page, Failure> {
        let client = self
            .client
            .get_or_init(fetch::client)
            .as_ref()
            .map_err(Clone::clone)?;
        let fetched = fetch::fetch(client, url).await?;
        let address = fetched.url.clone();
        tokio::task::spawn_blocking(move || build_page(fetched, vision))
            .await
            .map_err(|error| {
                unusable(
                    format!("{address} could not be converted to text: {error}"),
                    "Use another page with the same information.",
                )
            })?
    }

    fn cached(&self, key: &str) -> Option<Arc<Page>> {
        let mut cache = self.lock();
        cache.retain(|_, (stored, _)| stored.elapsed() < CACHE_TTL);
        cache.get(key).map(|(_, page)| Arc::clone(page))
    }

    fn store(&self, key: &str, page: Arc<Page>) {
        let mut cache = self.lock();
        if cache.len() >= CACHE_ENTRIES
            && let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, (stored, _))| *stored)
                .map(|(key, _)| key.clone())
        {
            cache.remove(&oldest);
        }
        cache.insert(key.to_owned(), (Instant::now(), page));
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, (Instant, Arc<Page>)>> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn unusable(what: String, next: &str) -> Failure {
    Failure::new(ErrorCode::WebContent, what, next)
}

fn parse_url(raw: &str) -> Result<Url, Failure> {
    let raw = raw.trim();
    let candidate = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    Url::parse(&candidate).map_err(|error| {
        Failure::arguments(
            format!("Invalid URL `{raw}`: {error}."),
            "Give the full public address, such as https://example.org/page.",
        )
    })
}

fn build_page(fetched: fetch::Fetched, vision: bool) -> Result<Page, Failure> {
    let mime = fetched.mime.as_str();
    let url = fetched.url;
    let looks_like_html = mime.is_empty() && {
        let start = String::from_utf8_lossy(&fetched.body[..fetched.body.len().min(512)])
            .to_ascii_lowercase();
        start.contains("<!doctype html") || start.contains("<html")
    };
    if ATTACHABLE_IMAGES.contains(&mime) {
        if !vision {
            return Err(Failure::new(
                ErrorCode::ImageUnsupported,
                format!("{url} is an image and the current model does not accept images."),
                "Look for a page that says the same in text.",
            ));
        }
        if fetched.body.len() > MAX_IMAGE_BYTES {
            return Err(unusable(
                format!("{url} is an image larger than 10 MB."),
                "Look for a smaller version of it.",
            ));
        }
        let image = Image {
            media_type: mime.to_owned(),
            data: STANDARD.encode(&fetched.body),
        };
        return Ok(Page {
            url,
            body: Body::Image(image),
        });
    }
    let charset = fetched.charset.as_deref();
    let text = if matches!(mime, "text/html" | "application/xhtml+xml") || looks_like_html {
        let html = fetch::decode_text(&fetched.body, charset, true);
        let page = convert::html_to_markdown(&html, url.as_str());
        let sparse = convert::visible_chars(&page.markdown) < SPARSE_CHARS;
        let note = if sparse && html.contains("<script") {
            DRAWN_BY_SCRIPT
        } else {
            ""
        };
        match page.title {
            Some(title) => format!("# {title}\nSource: {url}\n\n{}{note}", page.markdown),
            None => format!("Source: {url}\n\n{}{note}", page.markdown),
        }
    } else if mime == "application/json" || mime.ends_with("+json") {
        let raw = fetch::decode_text(&fetched.body, charset, false);
        let pretty = serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|value| serde_json::to_string_pretty(&value).ok())
            .unwrap_or(raw);
        format!("Source: {url}\n\n{pretty}")
    } else if mime.is_empty() || mime.starts_with("text/") || is_textual(mime) {
        format!(
            "Source: {url}\n\n{}",
            fetch::decode_text(&fetched.body, charset, false)
        )
    } else {
        return Err(unusable(
            format!(
                "{url} returned {mime}, and webfetch reads HTML, text, JSON and PNG, JPEG, GIF or WebP images."
            ),
            "Look for an HTML or text version. Download the file only if the user wants it on this computer.",
        ));
    };
    Ok(Page {
        url,
        body: Body::Text(text),
    })
}

fn is_textual(mime: &str) -> bool {
    matches!(
        mime,
        "application/xml"
            | "application/javascript"
            | "application/x-yaml"
            | "application/yaml"
            | "application/toml"
    ) || mime.ends_with("+xml")
}

fn paginate(text: &str, offset: Option<usize>) -> Result<(String, usize), Failure> {
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len().max(1);
    let start = offset.unwrap_or(1).max(1);
    if start > total {
        return Err(Failure::new(
            ErrorCode::PastEnd,
            format!("offset {start} is past the end of the page, which has {total} lines."),
            format!("Use an offset from 1 to {total}."),
        ));
    }
    let mut output = String::new();
    let mut end = start - 1;
    for line in lines.iter().skip(start - 1) {
        if !output.is_empty() && output.len() + line.len() + 1 > PAGE_CHARS {
            break;
        }
        if line.len() > PAGE_CHARS {
            output.extend(line.chars().take(PAGE_CHARS));
            output.push_str("… [line truncated]\n");
        } else {
            output.push_str(line);
            output.push('\n');
        }
        end += 1;
    }
    let mut output = output.trim_end().to_owned();
    if end < lines.len() {
        output.push_str(&format!(
            "\n\n[Lines {start}-{end} of {total}. Call webfetch again with offset={} for the rest.]",
            end + 1
        ));
    }
    Ok((output, total))
}

#[cfg(test)]
#[path = "webfetch_tests.rs"]
mod tests;
