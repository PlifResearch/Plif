use std::error::Error;
use std::time::Duration;

use futures_util::StreamExt;
use plif_protocol::ErrorCode;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, StatusCode, Url, redirect};

use super::guard::{self, BlockedAddress, PublicResolver};
use super::unusable;
use crate::failure::Failure;

const MAX_BODY_BYTES: usize = 10 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;
const ACCEPT_VALUE: &str =
    "text/markdown, text/html;q=0.9, application/xhtml+xml;q=0.9, text/plain;q=0.8, */*;q=0.5";

pub(crate) struct Fetched {
    pub(crate) url: Url,
    pub(crate) mime: String,
    pub(crate) charset: Option<String>,
    pub(crate) body: Vec<u8>,
}

pub(crate) fn client() -> Result<Client, Failure> {
    Client::builder()
        .user_agent(concat!(
            "Mozilla/5.0 (compatible; Plif/",
            env!("CARGO_PKG_VERSION"),
            ")"
        ))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(45))
        .no_proxy()
        .dns_resolver(PublicResolver)
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS {
                return attempt.error(format!("stopped after {MAX_REDIRECTS} redirects"));
            }
            match guard::check_url(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(reason) => attempt.error(reason),
            }
        }))
        .build()
        .map_err(|error| no_answer(format!("Plif could not create its HTTP client: {error}")))
}

fn no_answer(what: String) -> Failure {
    Failure::new(
        ErrorCode::WebFailed,
        what,
        "Check the address and try once more. If it fails again, use another source and say that this one could not be reached.",
    )
}

fn refused(status: StatusCode, url: &Url) -> Failure {
    let next = match status {
        StatusCode::NOT_FOUND | StatusCode::GONE => {
            "The page is not at this address. Open the site's index or a page that links to it."
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            "The site wants a login or turns automated readers away. Use another public source, or ask the user to paste the text."
        }
        status if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS => {
            "The site is busy or failing. Use another source, or try again later in the task."
        }
        _ => "Check the address, or use another source.",
    };
    Failure::new(
        ErrorCode::WebHttpStatus,
        format!("HTTP {status} for {url}."),
        next,
    )
}

fn too_large(url: &Url) -> Failure {
    unusable(
        format!("{url} is larger than 10 MB."),
        "Look for a page that covers just the part you need.",
    )
}

pub(crate) async fn fetch(client: &Client, url: Url) -> Result<Fetched, Failure> {
    guard::check_url(&url).map_err(|blocked| blocked.explain())?;
    let response = client
        .get(url.clone())
        .header(ACCEPT, ACCEPT_VALUE)
        .send()
        .await
        .map_err(|error| describe(&error, &url))?;
    let final_url = response.url().clone();
    let status = response.status();
    if !status.is_success() {
        return Err(refused(status, &final_url));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_BODY_BYTES as u64)
    {
        return Err(too_large(&final_url));
    }
    let (mime, charset) = content_type(&response);
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| describe(&error, &final_url))?;
        if body.len() + chunk.len() > MAX_BODY_BYTES {
            return Err(too_large(&final_url));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Fetched {
        url: final_url,
        mime,
        charset,
        body,
    })
}

fn content_type(response: &reqwest::Response) -> (String, Option<String>) {
    let Some(value) = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
    else {
        return (String::new(), None);
    };
    let mut parts = value.split(';');
    let mime = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
    let charset = parts.find_map(|part| {
        let (key, value) = part.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| value.trim().trim_matches('"').to_owned())
    });
    (mime, charset)
}

fn describe(error: &reqwest::Error, url: &Url) -> Failure {
    if error.is_timeout() {
        return no_answer(format!("{url} did not answer within the time limit."));
    }
    let mut messages: Vec<String> = Vec::new();
    let mut source: Option<&dyn Error> = Some(error);
    while let Some(current) = source {
        if let Some(blocked) = current.downcast_ref::<BlockedAddress>() {
            return blocked.explain();
        }
        let message = current.to_string();
        if !messages.iter().any(|seen| seen.contains(&message)) {
            messages.push(message);
        }
        source = current.source();
    }
    no_answer(messages.join(": "))
}

pub(crate) fn decode_text(body: &[u8], charset: Option<&str>, html: bool) -> String {
    let label = charset
        .map(str::to_owned)
        .or_else(|| html.then(|| sniff_meta_charset(body)).flatten());
    let encoding = label
        .and_then(|label| encoding_rs::Encoding::for_label(label.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    encoding.decode(body).0.into_owned()
}

fn sniff_meta_charset(body: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&body[..body.len().min(4096)]).to_ascii_lowercase();
    let position = head.find("charset=")?;
    let rest = head[position + "charset=".len()..].trim_start_matches(['"', '\'']);
    let end = rest
        .find(|character: char| {
            !(character.is_ascii_alphanumeric() || character == '-' || character == '_')
        })
        .unwrap_or(rest.len());
    (end > 0).then(|| rest[..end].to_owned())
}
