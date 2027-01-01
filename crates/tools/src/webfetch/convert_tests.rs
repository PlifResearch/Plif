use super::*;

const ARTICLE: &str = r##"<!doctype html>
<html><head><title>Guide | Docs</title></head>
<body>
<nav><a href="/">Home</a><a href="/docs">Docs</a></nav>
<main><article>
<h1>Using the API<a class="hash-link" href="#using">&#8203;</a></h1>
<p>The client sends requests to the server and receives responses. This paragraph is long enough to look like real
documentation so the readability scorer keeps it as the main content of the page, which is what happens on real sites.</p>
<p>See <a href="/docs/errors">the error guide</a> for details about failures, retries and timeouts.
Another sentence makes the article clearly longer than the navigation around it.</p>
<div class="highlight-python3 notranslate"><div class="highlight"><pre><span class="k">import</span> asyncio
<span class="n">asyncio</span>.run(main())</pre></div></div>
<table><thead><tr><th>Code</th><th>Meaning</th></tr></thead>
<tbody><tr><td>429</td><td>Rate limited</td></tr><tr><td>503</td><td>Overloaded</td></tr></tbody></table>
<img src="data:image/png;base64,AAAA" alt="inline">
<img src="/img/diagram.png" alt="Request flow">
<button>Copy</button>
<script>alert(1)</script>
</article></main>
<footer>Copyright</footer>
</body></html>"##;

#[test]
fn extracts_the_article_as_clean_markdown() {
    let page = html_to_markdown(ARTICLE, "https://docs.example.com/guide/");

    assert_eq!(page.title.as_deref(), Some("Guide | Docs"));
    let markdown = page.markdown;
    assert!(markdown.contains("# Using the API"), "{markdown}");
    assert!(!markdown.contains("](#using"), "{markdown}");
    assert!(
        markdown.contains("[the error guide](https://docs.example.com/docs/errors)"),
        "{markdown}"
    );
    assert!(
        markdown.contains("```python\nimport asyncio\nasyncio.run(main())\n```"),
        "{markdown}"
    );
    assert!(markdown.contains("| 429 | Rate limited |"), "{markdown}");
    assert!(
        markdown.contains("![Request flow](https://docs.example.com/img/diagram.png)"),
        "{markdown}"
    );
    assert!(!markdown.contains("base64"), "{markdown}");
    assert!(!markdown.contains("alert(1)"), "{markdown}");
    assert!(!markdown.contains("Copy"), "{markdown}");
    assert!(!markdown.contains("Copyright"), "{markdown}");
    assert!(!markdown.contains("\n\n\n"), "{markdown}");
}

#[test]
fn short_pages_fall_back_to_the_whole_body() {
    let html = "<html><head><title>Tiny</title></head><body><nav>Menu</nav><p>Just one line.</p><footer>f</footer></body></html>";

    let page = html_to_markdown(html, "https://example.com/");

    assert_eq!(page.title.as_deref(), Some("Tiny"));
    assert!(
        page.markdown.contains("Just one line."),
        "{}",
        page.markdown
    );
    assert!(!page.markdown.contains("Menu"), "{}", page.markdown);
}

#[test]
fn recognizes_code_languages_from_common_doc_generators() {
    assert_eq!(
        language_from_classes("language-rust").as_deref(),
        Some("rust")
    );
    assert_eq!(
        language_from_classes("highlight highlight-source-js notranslate").as_deref(),
        Some("js")
    );
    assert_eq!(
        language_from_classes("highlight-python3 notranslate").as_deref(),
        Some("python")
    );
    assert_eq!(
        language_from_classes("brush: js notranslate").as_deref(),
        Some("js")
    );
    assert_eq!(
        language_from_classes("sourceCode haskell").as_deref(),
        Some("haskell")
    );
    assert_eq!(
        language_from_classes("rust rust-example-rendered").as_deref(),
        Some("rust")
    );
    assert_eq!(language_from_classes("highlight-default notranslate"), None);
    assert_eq!(language_from_classes("highlight"), None);
}

#[test]
fn empty_links_and_extra_blank_lines_are_removed() {
    assert_eq!(tidy("a [](#x) b\n\n\n\nc\u{200B}"), "a  b\n\nc");
}

const LONG_TEXT: &str = "<p>This guide shows how to send the first request to the service, how to read the response and how to \
    handle the errors that come back when something goes wrong, which is enough text to count as real documentation.</p>";

fn page(body: &str) -> String {
    format!(
        "<html><head><title>Docs</title></head><body><main><article><h1>First call</h1>{LONG_TEXT}{body}</article></main></body></html>"
    )
}

#[test]
fn hidden_tab_panels_are_kept_under_their_tab_names() {
    let html = page(
        r#"<div class="tabs-container"><ul role="tablist"><li role="tab" aria-selected="true">curl</li><li role="tab">python</li></ul>
        <div class="margin-top--md"><div role="tabpanel"><pre><code class="language-bash">curl https://api.example.com</code></pre></div>
        <div role="tabpanel" hidden=""><pre><code class="language-python">import client</code></pre></div></div></div>"#,
    );

    let markdown = html_to_markdown(&html, "https://docs.example.com/").markdown;

    assert!(
        markdown.contains("**curl**\n\n```bash\ncurl https://api.example.com\n```"),
        "{markdown}"
    );
    assert!(
        markdown.contains("**python**\n\n```python\nimport client\n```"),
        "{markdown}"
    );
    assert!(!markdown.contains("- curl"), "{markdown}");
}

#[test]
fn nested_tabs_label_their_own_panels() {
    let html = page(
        r#"<div><ul role="tablist"><li role="tab"><div>200</div></li><li role="tab"><div>4XX</div></li></ul>
        <div role="tabpanel"><div><ul role="tablist"><li role="tab">Schema</li><li role="tab">Example</li></ul>
          <div role="tabpanel"><p>The completion object returned by the API with choices and usage.</p></div>
          <div role="tabpanel" hidden><p>An example completion object with a single choice.</p></div></div></div>
        <div role="tabpanel" hidden><p>The request was rejected because a parameter is invalid.</p></div></div>"#,
    );

    let markdown = html_to_markdown(&html, "https://docs.example.com/").markdown;

    for expected in [
        "**200**",
        "**4XX**",
        "**Schema**",
        "**Example**",
        "An example completion object",
        "parameter is invalid",
    ] {
        assert!(
            markdown.contains(expected),
            "missing {expected}:\n{markdown}"
        );
    }
    assert!(
        markdown.find("**200**") < markdown.find("**Schema**"),
        "{markdown}"
    );
    assert!(
        markdown.find("**Example**") < markdown.find("**4XX**"),
        "{markdown}"
    );
}

#[test]
fn readability_must_cover_most_of_the_main_container() {
    assert!(covers(900, Some(1_000)));
    assert!(covers(600, Some(1_000)));
    assert!(!covers(500, Some(1_000)));
    assert!(covers(300, None));
    assert!(!covers(100, None));
}

#[test]
fn the_main_container_is_a_single_article_or_main() {
    let single = Document::from("<main><nav>menu</nav><article><p>text</p></article></main>");
    let articles =
        Document::from("<main><article><p>one</p></article><article><p>two</p></article></main>");
    let neither = Document::from("<div><p>text</p></div>");

    assert_eq!(
        main_container(&single),
        Some(("<article><p>text</p></article>".to_owned(), 4))
    );
    assert_eq!(main_container(&articles).map(|(_, chars)| chars), Some(6));
    assert_eq!(main_container(&neither), None);
}

#[test]
fn preformatted_blocks_holding_headings_are_not_code() {
    let html = page(
        r#"<pre class="openapi__method-endpoint"><span>POST</span> <h2>/chat/completions</h2></pre>"#,
    );

    let markdown = html_to_markdown(&html, "https://docs.example.com/").markdown;

    assert!(markdown.contains("## /chat/completions"), "{markdown}");
    assert!(!markdown.contains("```"), "{markdown}");
}

#[test]
fn links_lose_what_only_matters_in_a_browser() {
    let html = page(
        r##"<h2><a href="#syntax">Syntax</a></h2>
        <p>Read <a href="/wiki/Mozilla" title="Mozilla">Mozilla</a> and <a href="javascript:void(0)">menu</a>
        and <a href="https://example.com/a?utm_source=feed&amp;id=3">this</a>.<sup><a href="#cite_note-1">[1]</a></sup></p>
        <h3>History<span class="mw-editsection">[<a href="/w/index.php?action=edit">edit</a>]</span></h3>
        <img src="/logo.png?utm_campaign=parser" alt="Logo" title="Logo">"##,
    );

    let markdown = html_to_markdown(&html, "https://docs.example.com/").markdown;

    assert!(markdown.contains("## Syntax\n"), "{markdown}");
    assert!(
        markdown.contains("[Mozilla](https://docs.example.com/wiki/Mozilla) and menu"),
        "{markdown}"
    );
    assert!(
        markdown.contains("[this](https://example.com/a?id=3)"),
        "{markdown}"
    );
    assert!(markdown.contains(".[1]"), "{markdown}");
    assert!(markdown.contains("### History\n"), "{markdown}");
    assert!(!markdown.contains("edit"), "{markdown}");
    assert!(
        markdown.contains("![Logo](https://docs.example.com/logo.png)"),
        "{markdown}"
    );
}
