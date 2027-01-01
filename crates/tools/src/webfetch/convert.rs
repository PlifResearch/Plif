use dom_smoothie::dom_query::{Document, NodeRef, Selection};
use dom_smoothie::{Config, Readability};
use html_to_markdown_rs::ConversionOptions;
use html_to_markdown_rs::options::PreprocessingOptions;
use reqwest::Url;

const MIN_ARTICLE_CHARS: usize = 250;
const MIN_COVERAGE_PERCENT: usize = 60;
const MAX_TAB_LABEL_CHARS: usize = 60;
const TAB_PANEL: &str = "[role=\"tabpanel\"]";
const ZERO_WIDTH: [char; 4] = ['\u{200B}', '\u{200C}', '\u{200D}', '\u{FEFF}'];
const NOISE: &str = "script, style, noscript, template, svg, canvas, iframe, object, embed, button, input, select, textarea, \
    [hidden], [aria-hidden=\"true\"], .sr-only, .visually-hidden, .headerlink, .hash-link, a.anchor, .test-arrow, .mw-editsection";
const CHROME: &str = "nav, header, footer, aside, form, [role=\"navigation\"], [role=\"banner\"], [role=\"contentinfo\"], [role=\"search\"]";
const PERMALINK_TEXT: [&str; 5] = ["", "#", "¶", "§", "🔗"];

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Page {
    pub(crate) title: Option<String>,
    pub(crate) markdown: String,
}

pub(crate) fn html_to_markdown(html: &str, url: &str) -> Page {
    let document = Document::from(html);
    let page_title = non_empty(&document.select("title").text());
    reveal_tabs(&document);
    document.select(NOISE).remove();
    let container = main_container(&document);
    let prepared = document.html().to_string();
    let config = Config {
        keep_classes: true,
        ..Config::default()
    };
    let article = Readability::with_document(document, Some(url), Some(config))
        .and_then(|mut reader| reader.parse())
        .ok();
    let article_title = article
        .as_ref()
        .and_then(|article| non_empty(&article.title));
    let container_chars = container.as_ref().map(|(_, total)| *total);
    let readable =
        article.filter(|article| covers(visible_chars(&article.text_content), container_chars));
    let (content, full_page) = match (readable, container) {
        (Some(article), _) => (article.content.to_string(), false),
        (None, Some((container, total))) if total >= MIN_ARTICLE_CHARS => (container, true),
        _ => (prepared, true),
    };
    let base = Url::parse(url).ok();
    Page {
        title: article_title.or(page_title),
        markdown: tidy(&convert(&clean(&content, base.as_ref(), full_page))),
    }
}

fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn covers(kept: usize, container_chars: Option<usize>) -> bool {
    kept >= MIN_ARTICLE_CHARS
        && container_chars.is_none_or(|total| kept * 100 >= total * MIN_COVERAGE_PERCENT)
}

pub(crate) fn visible_chars(text: &str) -> usize {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .count()
}

fn main_container(document: &Document) -> Option<(String, usize)> {
    ["article", "main, [role=\"main\"]"]
        .into_iter()
        .find_map(|selector| {
            let found = document.select(selector);
            (found.length() == 1).then(|| (found.html().to_string(), visible_chars(&found.text())))
        })
}

fn reveal_tabs(document: &Document) {
    for list in document.select("[role=\"tablist\"]").iter() {
        let labels: Vec<String> = list
            .select("[role=\"tab\"]")
            .iter()
            .map(|tab| tab.text().split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();
        let panels = owned_panels(&list);
        let labelled = !labels.is_empty()
            && panels.len() == labels.len()
            && labels
                .iter()
                .all(|label| !label.is_empty() && label.chars().count() <= MAX_TAB_LABEL_CHARS);
        if labelled {
            for (panel, label) in panels.iter().zip(&labels) {
                panel.prepend_html(format!("<p><strong>{}</strong></p>", escape_html(label)));
            }
            list.remove();
        }
    }
    document
        .select(TAB_PANEL)
        .remove_attrs(&["hidden", "aria-hidden"]);
}

fn owned_panels<'a>(list: &Selection<'a>) -> Vec<NodeRef<'a>> {
    let mut scope = list.parent();
    for _ in 0..3 {
        let Some(root) = scope.nodes().first().cloned() else {
            return Vec::new();
        };
        let panels: Vec<NodeRef<'a>> = scope
            .select(TAB_PANEL)
            .nodes()
            .iter()
            .filter(|panel| directly_under(panel, &root))
            .cloned()
            .collect();
        if !panels.is_empty() {
            return panels;
        }
        scope = scope.parent();
    }
    Vec::new()
}

fn directly_under(panel: &NodeRef, root: &NodeRef) -> bool {
    let mut current = panel.parent();
    while let Some(node) = current {
        if node.id == root.id {
            return true;
        }
        if node.is(TAB_PANEL) {
            return false;
        }
        current = node.parent();
    }
    false
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn clean(html: &str, base: Option<&Url>, full_page: bool) -> String {
    let document = Document::from(html);
    if full_page {
        document.select(CHROME).remove();
    }
    for anchor in document.select("a[href]").iter() {
        let href = anchor
            .attr("href")
            .map(|href| href.to_string())
            .unwrap_or_default();
        if is_permalink(&anchor.text()) && !anchor.select("img").exists() {
            anchor.remove();
            continue;
        }
        match resolve_link(base, &href) {
            Some(target) => {
                anchor.set_attr("href", &target);
                anchor.remove_attr("title");
            }
            None => anchor.replace_with_html(anchor.inner_html()),
        }
    }
    for image in document.select("img").iter() {
        let source = image
            .attr("src")
            .map(|source| source.to_string())
            .unwrap_or_default();
        let alt = image
            .attr("alt")
            .map(|alt| alt.trim().to_owned())
            .unwrap_or_default();
        match resolve_link(base, &source).filter(|_| !alt.is_empty()) {
            Some(target) => {
                image.set_attr("src", &target);
                image.remove_attr("title");
            }
            None => image.remove(),
        }
    }
    for pre in document.select("pre").iter() {
        if pre.select("h1, h2, h3, h4, h5, h6").exists() {
            pre.rename("div");
        } else if let Some(language) = code_language(&pre) {
            pre.set_attr("class", &format!("language-{language}"));
        }
    }
    document.html().to_string()
}

fn is_permalink(text: &str) -> bool {
    let visible = text.trim_matches(|character: char| {
        character.is_whitespace() || ZERO_WIDTH.contains(&character)
    });
    PERMALINK_TEXT.contains(&visible)
}

fn resolve_link(base: Option<&Url>, link: &str) -> Option<String> {
    let link = link.trim();
    if link.is_empty() || link.starts_with('#') {
        return None;
    }
    let mut url = match base {
        Some(base) => base.join(link).ok()?,
        None => Url::parse(link).ok()?,
    };
    if !matches!(url.scheme(), "http" | "https" | "mailto") {
        return None;
    }
    if url.query().is_some_and(|query| query.contains("utm_")) {
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(key, _)| !key.starts_with("utm_"))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        if kept.is_empty() {
            url.set_query(None);
        } else {
            url.query_pairs_mut().clear().extend_pairs(kept);
        }
    }
    Some(url.into())
}

fn code_language(pre: &Selection) -> Option<String> {
    let mut classes = vec![pre.attr("class"), pre.select("code").attr("class")];
    let mut ancestor = pre.parent();
    for _ in 0..3 {
        classes.push(ancestor.attr("class"));
        ancestor = ancestor.parent();
    }
    classes
        .into_iter()
        .flatten()
        .find_map(|classes| language_from_classes(&classes))
}

pub(crate) fn language_from_classes(classes: &str) -> Option<String> {
    let tokens: Vec<&str> = classes.split_whitespace().collect();
    for (index, token) in tokens.iter().enumerate() {
        for prefix in [
            "language-",
            "lang-",
            "highlight-source-",
            "highlight-",
            "brush:",
        ] {
            if let Some(rest) = token.strip_prefix(prefix) {
                let candidate = if rest.is_empty() {
                    tokens.get(index + 1).copied().unwrap_or_default()
                } else {
                    rest
                };
                if let Some(language) = valid_language(candidate) {
                    return Some(language);
                }
            }
        }
        if *token == "sourceCode"
            && let Some(language) = tokens.get(index + 1).and_then(|next| valid_language(next))
        {
            return Some(language);
        }
    }
    tokens.contains(&"rust").then(|| "rust".to_owned())
}

fn valid_language(candidate: &str) -> Option<String> {
    let language = candidate.trim_end_matches(';').to_ascii_lowercase();
    let well_formed = !language.is_empty()
        && language.len() <= 20
        && language
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "+-#_.".contains(character));
    if !well_formed
        || matches!(
            language.as_str(),
            "default" | "none" | "text" | "plain" | "plaintext" | "notranslate"
        )
    {
        return None;
    }
    Some(match language.as_str() {
        "python3" | "py3" | "py" => "python".to_owned(),
        _ => language,
    })
}

fn convert(html: &str) -> String {
    let options = ConversionOptions {
        extract_metadata: false,
        compact_tables: true,
        preprocessing: PreprocessingOptions {
            remove_navigation: true,
            remove_forms: true,
            ..PreprocessingOptions::default()
        },
        ..ConversionOptions::default()
    };
    html_to_markdown_rs::convert(html, options)
        .ok()
        .and_then(|result| result.content)
        .unwrap_or_default()
}

fn tidy(markdown: &str) -> String {
    let visible: String = markdown
        .chars()
        .filter(|character| !ZERO_WIDTH.contains(character))
        .collect();
    let mut output = String::with_capacity(visible.len());
    let mut previous_blank = true;
    for line in visible.lines() {
        let line = remove_empty_links(line);
        let line = line.trim_end();
        if line.is_empty() {
            if !previous_blank {
                output.push('\n');
            }
            previous_blank = true;
            continue;
        }
        output.push_str(line);
        output.push('\n');
        previous_blank = false;
    }
    output.trim().to_owned()
}

fn remove_empty_links(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("[](") {
        result.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        match after.find(')') {
            Some(end) => rest = &after[end + 1..],
            None => {
                result.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
#[path = "convert_tests.rs"]
mod tests;
