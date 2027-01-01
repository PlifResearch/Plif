use super::*;

#[test]
fn urls_without_scheme_default_to_https() {
    assert_eq!(
        parse_url("docs.rs/tokio").unwrap().as_str(),
        "https://docs.rs/tokio"
    );
    assert!(parse_url("http://").is_err());
}

#[test]
fn long_text_is_paginated_by_lines() {
    let line = "x".repeat(100);
    let text = vec![line.as_str(); 1000].join("\n");

    let (first, total) = paginate(&text, None).unwrap();
    let (last, _) = paginate(&text, Some(990)).unwrap();

    assert_eq!(total, 1000);
    assert!(
        first.ends_with("[Lines 1-396 of 1000. Call webfetch again with offset=397 for the rest.]")
    );
    assert_eq!(last.lines().count(), 11);
    assert!(paginate(&text, Some(1001)).is_err());
}

fn fetched(mime: &str, body: &[u8]) -> fetch::Fetched {
    fetch::Fetched {
        url: Url::parse("https://example.com/page").unwrap(),
        mime: mime.to_owned(),
        charset: None,
        body: body.to_vec(),
    }
}

#[test]
fn json_is_pretty_printed_and_binaries_are_refused() {
    let page = build_page(fetched("application/json", br#"{"a":1}"#), false).unwrap();
    assert!(matches!(page.body, Body::Text(text) if text.ends_with("{\n  \"a\": 1\n}")));

    let error = build_page(fetched("application/pdf", b"%PDF"), false).unwrap_err();
    assert_eq!(error.code, ErrorCode::WebContent);
    assert!(error.what.contains("application/pdf"));
}

#[test]
fn a_page_drawn_by_scripts_says_why_it_is_empty() {
    let text = |html: &str| {
        let page = build_page(fetched("text/html", html.as_bytes()), false).unwrap();
        let Body::Text(text) = page.body else {
            unreachable!()
        };
        text
    };
    let empty = text(
        "<html><head><title>App</title></head><body><div id=\"root\"></div><script src=\"/a.js\"></script></body></html>",
    );
    assert!(empty.starts_with("# App\nSource: "), "{empty}");
    assert!(empty.ends_with(DRAWN_BY_SCRIPT), "{empty}");
    let short = text("<html><body><p>Moved to the new address.</p></body></html>");
    assert!(!short.contains("scripts"), "{short}");
}

#[test]
fn images_depend_on_vision() {
    assert!(build_page(fetched("image/png", b"\x89PNG"), false).is_err());
    assert!(matches!(
        build_page(fetched("image/png", b"\x89PNG"), true)
            .unwrap()
            .body,
        Body::Image(_)
    ));
}

#[tokio::test]
async fn local_addresses_are_refused_before_any_request() {
    let tool = WebFetch::default();
    let output = tool
        .run(
            Input {
                url: "http://127.0.0.1:9/secret".to_owned(),
                offset: None,
            },
            false,
            &CancellationToken::new(),
        )
        .await;
    assert!(output.text().starts_with("error[WEB_BLOCKED_ADDRESS]"));
    assert!(
        output.text().contains("local or private"),
        "{}",
        output.text()
    );
}

#[test]
fn only_image_formats_that_models_accept_are_attached() {
    let svg = build_page(fetched("image/svg+xml", b"<svg/>"), true).unwrap();
    assert!(matches!(svg.body, Body::Text(text) if text.ends_with("<svg/>")));

    let error = build_page(fetched("image/avif", b"avif"), true).unwrap_err();
    assert!(error.what.contains("image/avif"), "{error:?}");
}
