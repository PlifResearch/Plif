use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::text::{Line, Style, width_of, wrap, wrap_hard};
use crate::theme;

const MIN_WIDTH: usize = 12;
const MIN_COLUMN_WIDTH: usize = 6;
const COLUMN_GAP: &str = "  ";

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

pub(crate) struct Rendered {
    pub(crate) lines: Vec<Line>,
    pub(crate) last_block: usize,
    pub(crate) last_line: usize,
}

pub(crate) fn render(source: &str, width: usize) -> Rendered {
    let mut renderer = Renderer::new(width.max(MIN_WIDTH));
    let mut depth = 0_usize;
    let mut last_block = 0;
    let mut last_line = 0;
    for (event, range) in Parser::new_ext(source, options()).into_offset_iter() {
        if depth == 0 && matches!(event, Event::Start(_) | Event::Rule) {
            last_block = range.start;
            last_line = renderer.lines.len();
        }
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
        renderer.event(event);
    }
    Rendered {
        lines: renderer.finish(),
        last_block,
        last_line,
    }
}

struct Container {
    first: Line,
    rest: Line,
    first_used: bool,
    quote: bool,
}

struct CodeBlock {
    text: String,
}

#[derive(Default)]
struct Table {
    rows: Vec<Vec<Line>>,
    row: Vec<Line>,
}

struct Renderer {
    width: usize,
    lines: Vec<Line>,
    inline: Line,
    styles: Vec<Style>,
    containers: Vec<Container>,
    lists: Vec<Option<u64>>,
    links: Vec<(String, usize)>,
    code: Option<CodeBlock>,
    table: Option<Table>,
    gap: bool,
}

impl Renderer {
    fn new(width: usize) -> Self {
        Self {
            width,
            lines: Vec::new(),
            inline: Line::default(),
            styles: vec![Style::default()],
            containers: Vec::new(),
            lists: Vec::new(),
            links: Vec::new(),
            code: None,
            table: None,
            gap: false,
        }
    }

    fn style(&self) -> Style {
        self.styles.last().copied().unwrap_or_default()
    }

    fn push_style(&mut self, extra: Style) {
        let style = self.style().patch(extra);
        self.styles.push(style);
    }

    fn pop_style(&mut self) {
        if self.styles.len() > 1 {
            self.styles.pop();
        }
    }

    fn text(&mut self, text: &str) {
        let style = self.style();
        let mut parts = text.split('\n').peekable();
        while let Some(part) = parts.next() {
            self.inline.push(part, style);
            if parts.peek().is_some() {
                self.flush();
            }
        }
    }

    fn event(&mut self, event: Event<'_>) {
        if let Some(code) = self.code.as_mut() {
            match event {
                Event::Text(text) => code.text.push_str(&text),
                Event::End(TagEnd::CodeBlock) => self.end_code_block(),
                _ => {}
            }
            return;
        }
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) | Event::InlineMath(text) | Event::DisplayMath(text) => {
                self.text(&text)
            }
            Event::Html(text) | Event::InlineHtml(text) => self.text(text.trim_end_matches('\n')),
            Event::Code(text) => {
                let style = self.style().patch(theme::code());
                self.inline.push(&text, style);
            }
            Event::FootnoteReference(name) => {
                let style = self.style();
                self.inline.push(&format!("[^{name}]"), style);
            }
            Event::SoftBreak => self.inline.push(" ", Style::default()),
            Event::HardBreak => self.flush(),
            Event::Rule => {
                self.begin_block();
                let width = self.width.saturating_sub(self.prefix_width()).min(48);
                self.emit(Line::styled(&"─".repeat(width), theme::muted()).decoration());
                self.end_block();
            }
            Event::TaskListMarker(done) => {
                let marker = if done { "[x] " } else { "[ ] " };
                self.inline.push(marker, theme::muted());
            }
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph | Tag::DefinitionListTitle | Tag::DefinitionListDefinition => {
                self.begin_block()
            }
            Tag::Heading { level, .. } => {
                self.begin_block();
                let style = match level {
                    HeadingLevel::H1 => theme::accent().bold().underline(),
                    HeadingLevel::H2 => theme::accent().bold(),
                    _ => Style::default().bold(),
                };
                self.push_style(style);
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.begin_block();
                let bar = Line::styled("▌ ", theme::border());
                self.containers.push(Container {
                    first: bar.clone(),
                    rest: bar,
                    first_used: false,
                    quote: true,
                });
                self.push_style(Style::default().italic());
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.begin_block();
                if let CodeBlockKind::Fenced(info) = kind {
                    let language = info.split_whitespace().next().unwrap_or_default();
                    if !language.is_empty() {
                        self.emit(Line::styled(language, theme::muted()).decoration());
                    }
                }
                self.code = Some(CodeBlock {
                    text: String::new(),
                });
            }
            Tag::List(start) => {
                self.flush();
                if self.lists.is_empty() {
                    self.begin_block();
                }
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush();
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}. ");
                        *number += 1;
                        marker
                    }
                    _ => "• ".to_owned(),
                };
                let indent = " ".repeat(width_of(&marker));
                self.containers.push(Container {
                    first: Line::styled(&marker, theme::accent()),
                    rest: Line::raw(&indent),
                    first_used: false,
                    quote: false,
                });
            }
            Tag::Table(_) => {
                self.flush();
                self.begin_block();
                self.table = Some(Table::default());
            }
            Tag::TableHead => self.push_style(Style::default().bold()),
            Tag::TableRow | Tag::TableCell => {}
            Tag::Emphasis => self.push_style(Style::default().italic()),
            Tag::Strong => self.push_style(Style::default().bold()),
            Tag::Strikethrough => self.push_style(Style::default().strike()),
            Tag::Link { dest_url, .. } => {
                let start = self.inline.text().len();
                self.links.push((dest_url.to_string(), start));
                self.push_style(theme::accent().underline());
            }
            Tag::Image { dest_url, .. } => {
                let start = self.inline.text().len();
                self.links.push((dest_url.to_string(), start));
                self.push_style(theme::muted());
                let style = self.style();
                self.inline.push("[image: ", style);
            }
            Tag::FootnoteDefinition(name) => {
                self.begin_block();
                let style = theme::muted();
                self.inline.push(&format!("[^{name}]: "), style);
            }
            Tag::HtmlBlock
            | Tag::DefinitionList
            | Tag::MetadataBlock(_)
            | Tag::Superscript
            | Tag::Subscript => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::FootnoteDefinition
            | TagEnd::HtmlBlock => {
                self.flush();
                self.end_block();
            }
            TagEnd::Heading(_) => {
                self.flush();
                self.pop_style();
                self.end_block();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.pop_style();
                self.containers.pop();
                self.end_block();
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
                self.end_block();
            }
            TagEnd::Item => {
                self.flush();
                self.containers.pop();
            }
            TagEnd::TableCell => {
                if let Some(table) = self.table.as_mut() {
                    table.row.push(std::mem::take(&mut self.inline));
                }
            }
            TagEnd::TableHead => {
                self.pop_style();
                self.finish_row();
            }
            TagEnd::TableRow => self.finish_row(),
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.render_table(table.rows);
                }
                self.end_block();
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => self.pop_style(),
            TagEnd::Link => {
                self.pop_style();
                if let Some((url, start)) = self.links.pop() {
                    let label = self
                        .inline
                        .text()
                        .get(start..)
                        .unwrap_or_default()
                        .to_owned();
                    if !url.is_empty() && !url.starts_with('#') && !label.contains(url.as_str()) {
                        self.inline.push(&format!(" ({url})"), theme::muted());
                    }
                }
            }
            TagEnd::Image => {
                let style = self.style();
                self.inline.push("]", style);
                self.pop_style();
                self.links.pop();
            }
            TagEnd::CodeBlock
            | TagEnd::DefinitionList
            | TagEnd::MetadataBlock(_)
            | TagEnd::Superscript
            | TagEnd::Subscript => {}
        }
    }

    fn finish_row(&mut self) {
        if let Some(table) = self.table.as_mut() {
            let row = std::mem::take(&mut table.row);
            table.rows.push(row);
        }
    }

    fn begin_block(&mut self) {
        if self.gap && !self.lines.is_empty() {
            let blank = self.blank_prefix();
            self.lines.push(blank);
        }
        self.gap = false;
    }

    fn end_block(&mut self) {
        if self.lists.is_empty() && self.containers.iter().all(|container| container.quote) {
            self.gap = true;
        }
    }

    fn blank_prefix(&self) -> Line {
        let mut line = Line::default();
        for container in &self.containers {
            line.append(container.rest.clone());
        }
        Line::default().behind(Line::styled(line.text().trim_end(), theme::border()))
    }

    fn prefix_width(&self) -> usize {
        self.containers
            .iter()
            .map(|container| container.rest.width())
            .sum()
    }

    fn emit(&mut self, content: Line) {
        let mut prefix = Line::default();
        let mut quotes = 0;
        let mut marked = false;
        for container in &mut self.containers {
            if container.quote && !marked {
                quotes = prefix.width() + container.first.width();
            }
            if container.first_used {
                prefix.append(container.rest.clone());
            } else {
                container.first_used = true;
                marked |= !container.quote;
                prefix.append(container.first.clone());
            }
        }
        let mut line = content.behind(prefix);
        if marked {
            line.gutter = quotes;
        }
        self.lines.push(line);
    }

    fn flush(&mut self) {
        if self.inline.spans.is_empty() {
            return;
        }
        let content = std::mem::take(&mut self.inline);
        let available = self
            .width
            .saturating_sub(self.prefix_width())
            .max(MIN_COLUMN_WIDTH);
        for row in wrap(&content, available) {
            self.emit(row);
        }
    }

    fn end_code_block(&mut self) {
        let Some(code) = self.code.take() else {
            return;
        };
        let available = self
            .width
            .saturating_sub(self.prefix_width() + 2)
            .max(MIN_COLUMN_WIDTH);
        for source in code.text.trim_end_matches('\n').split('\n') {
            for row in wrap_hard(&Line::styled(source, theme::code_block()), available) {
                self.emit(row.behind(Line::styled("│ ", theme::border())));
            }
        }
        self.end_block();
    }

    fn render_table(&mut self, rows: Vec<Vec<Line>>) {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let gaps = width_of(COLUMN_GAP) * (columns - 1);
        let available = self.width.saturating_sub(self.prefix_width() + gaps);
        let natural: Vec<usize> = (0..columns)
            .map(|column| {
                rows.iter()
                    .filter_map(|row| row.get(column))
                    .map(Line::width)
                    .max()
                    .unwrap_or(0)
                    .max(1)
            })
            .collect();
        let widths = fit_columns(&natural, available);
        for (index, row) in rows.iter().enumerate() {
            let cells: Vec<Vec<Line>> = (0..columns)
                .map(|column| {
                    wrap(
                        &row.get(column).cloned().unwrap_or_default(),
                        widths[column],
                    )
                })
                .collect();
            let height = cells.iter().map(Vec::len).max().unwrap_or(1);
            for line_index in 0..height {
                let mut line = Line::default();
                for (column, cell) in cells.iter().enumerate() {
                    let mut part = cell.get(line_index).cloned().unwrap_or_default();
                    if column + 1 < columns {
                        part.pad_to(widths[column]);
                        part.push(COLUMN_GAP, Style::default());
                    }
                    line.append(part);
                }
                self.emit(line);
            }
            if index == 0 && rows.len() > 1 {
                let rule = widths
                    .iter()
                    .map(|&width| "─".repeat(width))
                    .collect::<Vec<_>>()
                    .join(COLUMN_GAP);
                self.emit(Line::styled(&rule, theme::muted()).decoration());
            }
        }
    }

    fn finish(mut self) -> Vec<Line> {
        self.end_code_block();
        self.flush();
        while self.lines.last().is_some_and(Line::is_blank) {
            self.lines.pop();
        }
        self.lines
    }
}

fn fit_columns(natural: &[usize], available: usize) -> Vec<usize> {
    let mut widths = natural.to_vec();
    let mut total: usize = widths.iter().sum();
    while total > available {
        let Some(widest) = widths.iter().copied().max() else {
            break;
        };
        if widest <= MIN_COLUMN_WIDTH {
            break;
        }
        for width in widths.iter_mut().filter(|width| **width == widest) {
            if total <= available {
                break;
            }
            *width -= 1;
            total -= 1;
        }
    }
    widths
}

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod tests;
