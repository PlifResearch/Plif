use std::ops::ControlFlow;
use std::path::Path;

use tokio_util::sync::CancellationToken;
use tree_sitter::{Language, Node, ParseOptions, Parser};

use plif_protocol::ErrorCode;

use crate::failure::Failure;

pub(super) fn language(path: &Path) -> Option<Language> {
    let extension = path.extension()?.to_str()?;
    Some(
        match extension {
            "rs" => tree_sitter_rust::LANGUAGE,
            "py" | "pyi" => tree_sitter_python::LANGUAGE,
            "js" | "jsx" | "mjs" | "cjs" => tree_sitter_javascript::LANGUAGE,
            "ts" | "cts" | "mts" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
            "tsx" => tree_sitter_typescript::LANGUAGE_TSX,
            "java" => tree_sitter_java::LANGUAGE,
            "go" => tree_sitter_go::LANGUAGE,
            "c" => tree_sitter_c::LANGUAGE,
            "cc" | "cpp" | "cxx" | "h" | "hpp" | "hh" | "hxx" => tree_sitter_cpp::LANGUAGE,
            "cs" => tree_sitter_c_sharp::LANGUAGE,
            _ => return None,
        }
        .into(),
    )
}

pub(super) struct Function<'a> {
    pub name: &'a str,
    pub start: usize,
    pub end: usize,
    pub focus: Option<usize>,
}

fn name_node(node: Node<'_>) -> Option<Node<'_>> {
    if let Some(name) = node.child_by_field_name("name") {
        return Some(name);
    }
    node.child_by_field_name("declarator")
        .map(innermost_declarator)
}

fn innermost_declarator(mut declarator: Node<'_>) -> Node<'_> {
    while let Some(inner) = declarator
        .child_by_field_name("declarator")
        .or_else(|| declarator.child_by_field_name("name"))
    {
        declarator = inner;
    }
    declarator
}

fn function(node: Node<'_>) -> bool {
    match node.kind() {
        "function_item"
        | "function_definition"
        | "function_declaration"
        | "method_definition"
        | "method_declaration"
        | "constructor_declaration"
        | "generator_function_declaration"
        | "local_function_statement" => true,
        "variable_declarator" => node.child_by_field_name("value").is_some_and(|value| {
            matches!(
                value.kind(),
                "arrow_function" | "function_expression" | "generator_function"
            )
        }),
        _ => false,
    }
}

pub(super) fn lookup<'a>(
    lang: &Language,
    source: &'a str,
    symbol: Option<&str>,
    text: Option<&str>,
    line: Option<usize>,
    cancel: &CancellationToken,
) -> Result<Option<Function<'a>>, Failure> {
    let mut parser = Parser::new();
    parser.set_language(lang).map_err(|error| {
        Failure::new(
            ErrorCode::SymbolUnsupported,
            format!("The parser for this language could not be loaded: {error}"),
            "Search with text instead of symbol, or give a line.",
        )
    })?;
    let mut stop = |_: &tree_sitter::ParseState| {
        if cancel.is_cancelled() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let tree = parser
        .parse_with_options(
            &mut |offset, _| &source.as_bytes()[offset..],
            None,
            Some(ParseOptions::new().progress_callback(&mut stop)),
        )
        .ok_or_else(|| Failure::interrupted("find"))?;

    let mut cursor = tree.walk();
    let mut best: Option<Function<'_>> = None;
    loop {
        let node = cursor.node();
        if function(node)
            && let Some(name) = name_node(node).and_then(|n| source.get(n.byte_range()))
            && symbol.is_none_or(|wanted| wanted == name)
            && let Some(body) = source.get(node.byte_range())
        {
            let start = node.start_position().row + 1;
            let end = node.end_position().row + 1;
            let focus = match text {
                Some(needle) => body
                    .find(needle)
                    .map(|pos| start + memchr::memchr_iter(b'\n', &body.as_bytes()[..pos]).count()),
                None => line,
            };
            if (text.is_none() || focus.is_some())
                && focus.is_none_or(|pos| (start..=end).contains(&pos))
                && best
                    .as_ref()
                    .is_none_or(|prior| end - start < prior.end - prior.start)
            {
                best = Some(Function {
                    name,
                    start,
                    end,
                    focus,
                });
                if symbol.is_some() {
                    return Ok(best);
                }
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Ok(best);
            }
        }
    }
}
