use std::collections::HashMap;
use std::path::{Path, PathBuf};

const NESTING: usize = 12;
const BRACE_WORDS: usize = 64;

#[derive(Debug, Clone, Default)]
pub(super) struct Word {
    pub text: String,
    pub dynamic: bool,
    pub glob: bool,
    pub fresh: bool,
    pub escaped: bool,
    pub subs: Vec<String>,
}

#[derive(Debug, Clone)]
pub(super) struct Redirect {
    pub write: bool,
    pub target: Word,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Simple {
    pub words: Vec<Word>,
    pub redirects: Vec<Redirect>,
    pub input: Option<String>,
    pub input_subs: Vec<String>,
    pub piped_from: Option<usize>,
    pub cwd: Option<PathBuf>,
}

#[derive(Debug, Default)]
pub(super) struct Script {
    pub commands: Vec<Simple>,
    pub broken: bool,
}

pub(super) struct Context<'a> {
    pub cwd: Option<PathBuf>,
    pub home: Option<&'a Path>,
    pub temp: &'a Path,
}

enum Token {
    Word(Word),
    Separator,
    Pipe,
    Open,
    Close,
    Redirect { write: bool, duplicate: bool },
    Heredoc(usize),
}

struct Heredoc {
    delimiter: String,
    literal: bool,
    strip_tabs: bool,
    body: String,
}

struct Lexer<'a> {
    chars: Vec<char>,
    at: usize,
    tokens: Vec<Token>,
    heredocs: Vec<Heredoc>,
    waiting: Vec<usize>,
    variables: HashMap<String, Word>,
    context: &'a Context<'a>,
    broken: bool,
}

pub(super) fn parse(script: &str, context: &Context) -> Script {
    let mut lexer = Lexer {
        chars: script.chars().collect(),
        at: 0,
        tokens: Vec::new(),
        heredocs: Vec::new(),
        waiting: Vec::new(),
        variables: HashMap::new(),
        context,
        broken: false,
    };
    for (name, value) in [("SHELL", "bash"), ("BASH", "bash")] {
        lexer.variables.insert(name.to_owned(), literal(value));
    }
    if let Some(home) = context.home {
        let home = literal(&home.to_string_lossy());
        lexer.variables.insert("HOME".to_owned(), home);
    }
    lexer.run()
}

fn literal(text: &str) -> Word {
    Word {
        text: text.to_owned(),
        ..Word::default()
    }
}

impl Lexer<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn run(mut self) -> Script {
        let mut script = Script::default();
        let mut current = Simple::default();
        let mut cwd = self.context.cwd.clone();
        let mut outer = Vec::new();
        let mut redirect = None;
        let mut pipe = None;
        loop {
            let token = self.next();
            let end = token.is_none();
            match token {
                Some(Token::Word(word)) => match redirect.take() {
                    Some((write, duplicate)) => {
                        let descriptor = duplicate
                            && (word.text == "-" || word.text.chars().all(|c| c.is_ascii_digit()));
                        if !descriptor {
                            current.redirects.push(Redirect {
                                write,
                                target: word,
                            });
                        }
                    }
                    None => current.words.push(word),
                },
                Some(Token::Redirect { write, duplicate }) => redirect = Some((write, duplicate)),
                Some(Token::Heredoc(index)) => {
                    current.input = Some(format!("\u{0}{index}"));
                }
                other => {
                    let piped = matches!(other, Some(Token::Pipe));
                    let finished = self.finish(&mut current, &mut cwd, pipe);
                    if let Some(command) = finished {
                        script.commands.push(command);
                        pipe = piped.then(|| script.commands.len() - 1);
                    } else if !piped && !matches!(other, Some(Token::Separator)) {
                        pipe = pipe.filter(|_| matches!(other, Some(Token::Close)));
                    }
                    if piped && !script.commands.is_empty() {
                        pipe = Some(script.commands.len() - 1);
                    }
                    match other {
                        Some(Token::Open) => outer.push(cwd.clone()),
                        Some(Token::Close) => {
                            if let Some(previous) = outer.pop() {
                                cwd = previous;
                            }
                        }
                        _ => {}
                    }
                }
            }
            if end {
                break;
            }
        }
        for command in &mut script.commands {
            let Some(index) = command
                .input
                .as_deref()
                .and_then(|input| input.strip_prefix('\u{0}'))
                .and_then(|index| index.parse::<usize>().ok())
            else {
                continue;
            };
            let heredoc = &self.heredocs[index];
            if !heredoc.literal {
                command.input_subs = substitutions(&heredoc.body);
            }
            command.input = Some(heredoc.body.clone());
        }
        script.broken = self.broken;
        script
    }

    fn finish(
        &mut self,
        current: &mut Simple,
        cwd: &mut Option<PathBuf>,
        pipe: Option<usize>,
    ) -> Option<Simple> {
        let mut command = std::mem::take(current);
        let keywords = [
            "if", "then", "else", "elif", "fi", "while", "until", "do", "done", "esac", "!", "{",
            "}", "coproc",
        ];
        while command
            .words
            .first()
            .is_some_and(|word| keywords.contains(&word.text.as_str()) && !word.dynamic)
        {
            command.words.remove(0);
        }
        match command.words.first().map(|word| word.text.as_str()) {
            Some("function") => {
                command.words.drain(..command.words.len().min(2));
            }
            Some("for" | "select") => {
                if let Some(name) = command.words.get(1) {
                    self.variables.insert(
                        name.text.clone(),
                        Word {
                            text: format!("${}", name.text),
                            dynamic: true,
                            ..Word::default()
                        },
                    );
                }
                let subs = command.words.drain(..).flat_map(|word| word.subs).collect();
                command.input_subs = subs;
            }
            _ => {}
        }
        if command.words.first().is_some_and(|w| w.text == "{") {
            command.words.remove(0);
        }
        let assignments = command
            .words
            .iter()
            .take_while(|word| assignment(&word.text).is_some())
            .count();
        let only = assignments == command.words.len()
            || command.words.first().is_some_and(|w| {
                matches!(w.text.as_str(), "export" | "local" | "declare" | "readonly")
            });
        if only {
            for word in &command.words {
                if let Some((name, value)) = assignment(&word.text) {
                    let mut stored = word.clone();
                    stored.text = value.to_owned();
                    stored.subs.clear();
                    self.variables.insert(name.to_owned(), stored);
                }
            }
        }
        // the prefix of a command stays in the words, so wrappers and hooks see it
        command.cwd = cwd.clone();
        command.piped_from = pipe;
        if command
            .words
            .first()
            .is_some_and(|w| w.text == "cd" || w.text == "pushd")
        {
            let target = command
                .words
                .iter()
                .skip(1)
                .find(|w| w.text != "--" && w.text != "-P" && w.text != "-L");
            *cwd = match target {
                None => self.context.home.map(Path::to_owned),
                Some(word) if word.dynamic || word.glob || word.text == "-" => None,
                Some(word) => place(&word.text, cwd.as_deref(), self.context.home),
            };
        }
        let empty = command.words.is_empty()
            && command.redirects.is_empty()
            && command.input.is_none()
            && command.input_subs.is_empty();
        (!empty).then_some(command)
    }

    fn next(&mut self) -> Option<Token> {
        if !self.tokens.is_empty() {
            return Some(self.tokens.remove(0));
        }
        loop {
            let c = self.peek(0)?;
            match c {
                ' ' | '\t' | '\r' => self.at += 1,
                '\\' if self.peek(1) == Some('\n') => self.at += 2,
                '#' => {
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                '\n' => {
                    self.at += 1;
                    self.read_heredocs();
                    return Some(Token::Separator);
                }
                ';' => {
                    self.at += 1;
                    return Some(Token::Separator);
                }
                '&' if self.peek(1) == Some('>') => {
                    self.at += 2;
                    if self.peek(0) == Some('>') {
                        self.at += 1;
                    }
                    return Some(Token::Redirect {
                        write: true,
                        duplicate: false,
                    });
                }
                '&' => {
                    self.at += if self.peek(1) == Some('&') { 2 } else { 1 };
                    return Some(Token::Separator);
                }
                '|' if self.peek(1) == Some('|') => {
                    self.at += 2;
                    return Some(Token::Separator);
                }
                '|' => {
                    self.at += if self.peek(1) == Some('&') { 2 } else { 1 };
                    return Some(Token::Pipe);
                }
                '(' => {
                    self.at += 1;
                    return Some(Token::Open);
                }
                ')' => {
                    self.at += 1;
                    return Some(Token::Close);
                }
                '<' | '>' if self.peek(1) == Some('(') => {
                    return Some(Token::Word(self.word()));
                }
                '<' if self.peek(1) == Some('<') && self.peek(2) == Some('<') => {
                    self.at += 3;
                    while self.peek(0).is_some_and(|c| c == ' ' || c == '\t') {
                        self.at += 1;
                    }
                    let word = self.word();
                    self.heredocs.push(Heredoc {
                        delimiter: String::new(),
                        literal: true,
                        strip_tabs: false,
                        body: word.text.clone(),
                    });
                    let index = self.heredocs.len() - 1;
                    if word.dynamic || !word.subs.is_empty() {
                        self.heredocs[index].literal = false;
                        self.heredocs[index].body = word
                            .subs
                            .iter()
                            .map(|sub| format!("$({sub})"))
                            .collect::<String>()
                            + &word.text;
                    }
                    return Some(Token::Heredoc(index));
                }
                '<' if self.peek(1) == Some('<') => {
                    self.at += 2;
                    let strip_tabs = self.peek(0) == Some('-');
                    if strip_tabs {
                        self.at += 1;
                    }
                    while self.peek(0).is_some_and(|c| c == ' ' || c == '\t') {
                        self.at += 1;
                    }
                    let start = self.at;
                    let word = self.word();
                    let written: String = self.chars[start..self.at].iter().collect();
                    self.heredocs.push(Heredoc {
                        literal: written.contains(['\'', '"', '\\']),
                        delimiter: word.text,
                        strip_tabs,
                        body: String::new(),
                    });
                    let index = self.heredocs.len() - 1;
                    self.waiting.push(index);
                    return Some(Token::Heredoc(index));
                }
                '<' => {
                    let write = self.peek(1) == Some('>');
                    let duplicate = self.peek(1) == Some('&');
                    self.at += if write || duplicate { 2 } else { 1 };
                    return Some(Token::Redirect { write, duplicate });
                }
                '>' => {
                    let duplicate = self.peek(1) == Some('&');
                    self.at += if matches!(self.peek(1), Some('>' | '|' | '&')) {
                        2
                    } else {
                        1
                    };
                    return Some(Token::Redirect {
                        write: true,
                        duplicate,
                    });
                }
                _ => {
                    let word = self.word();
                    let descriptor = matches!(self.peek(0), Some('<' | '>'))
                        && !word.text.is_empty()
                        && word.text.chars().all(|c| c.is_ascii_digit());
                    if descriptor {
                        continue;
                    }
                    let mut words = braces(word);
                    let first = words.remove(0);
                    self.tokens.extend(words.into_iter().map(Token::Word));
                    return Some(Token::Word(first));
                }
            }
        }
    }

    fn read_heredocs(&mut self) {
        for index in std::mem::take(&mut self.waiting) {
            let mut body = String::new();
            while self.peek(0).is_some() {
                let mut line = String::new();
                while let Some(c) = self.peek(0) {
                    self.at += 1;
                    if c == '\n' {
                        break;
                    }
                    line.push(c);
                }
                let heredoc = &self.heredocs[index];
                let shown = if heredoc.strip_tabs {
                    line.trim_start_matches('\t')
                } else {
                    &line
                };
                if shown == heredoc.delimiter {
                    break;
                }
                body.push_str(shown);
                body.push('\n');
            }
            self.heredocs[index].body = body;
        }
    }

    fn word(&mut self) -> Word {
        let mut word = Word::default();
        let mut braced = false;
        while let Some(c) = self.peek(0) {
            match c {
                ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | ')' => break,
                '(' if word.text.ends_with(['?', '*', '+', '@', '!']) => {
                    word.glob = true;
                    word.text.push(c);
                    self.at += 1;
                }
                '(' if word.text.ends_with('=') => {
                    self.at += 1;
                    word.dynamic = true;
                    let inside = self.balanced(')');
                    word.subs.extend(substitutions(&inside));
                }
                '(' => break,
                '<' | '>' if self.peek(1) == Some('(') && word.text.is_empty() => {
                    self.at += 2;
                    let inside = self.balanced(')');
                    word.subs.push(inside);
                    word.text.push_str("/dev/fd/63");
                }
                '<' | '>' => break,
                '\'' => {
                    self.at += 1;
                    loop {
                        match self.peek(0) {
                            Some('\'') => break,
                            Some(c) => word.text.push(c),
                            None => {
                                self.broken = true;
                                break;
                            }
                        }
                        self.at += 1;
                    }
                    self.at += 1;
                }
                '"' => {
                    self.at += 1;
                    self.quoted(&mut word);
                }
                '\\' => {
                    if let Some(next) = self.peek(1)
                        && next != '\n'
                    {
                        word.text.push(next);
                    }
                    self.at += 2;
                }
                '$' if self.peek(1) == Some('\'') => {
                    self.at += 2;
                    self.ansi(&mut word);
                }
                '$' if self.peek(1) == Some('"') => self.at += 1,
                '$' => self.dollar(&mut word),
                '`' => {
                    self.at += 1;
                    self.backtick(&mut word);
                }
                '~' if word.text.is_empty()
                    && matches!(self.peek(1), None | Some('/' | ' ' | '\n' | ';' | ')')) =>
                {
                    match self.context.home {
                        Some(home) => word.text.push_str(&home.to_string_lossy()),
                        None => word.text.push('~'),
                    }
                    self.at += 1;
                }
                '*' | '?' | '[' => {
                    word.glob |= c != '[' || self.chars[self.at + 1..].contains(&']');
                    word.text.push(c);
                    self.at += 1;
                }
                '{' => {
                    braced = true;
                    word.text.push('\u{1}');
                    self.at += 1;
                }
                '}' if braced => {
                    word.text.push('\u{2}');
                    self.at += 1;
                }
                ',' if braced => {
                    word.text.push('\u{3}');
                    self.at += 1;
                }
                c => {
                    word.text.push(c);
                    self.at += 1;
                }
            }
        }
        word
    }

    fn quoted(&mut self, word: &mut Word) {
        loop {
            match self.peek(0) {
                None => {
                    self.broken = true;
                    return;
                }
                Some('"') => {
                    self.at += 1;
                    return;
                }
                Some('\\') if matches!(self.peek(1), Some('"' | '\\' | '$' | '`' | '\n')) => {
                    if let Some(next) = self.peek(1)
                        && next != '\n'
                    {
                        word.text.push(next);
                    }
                    self.at += 2;
                }
                Some('$') => self.dollar(word),
                Some('`') => {
                    self.at += 1;
                    self.backtick(word);
                }
                Some(c) => {
                    word.text.push(c);
                    self.at += 1;
                }
            }
        }
    }

    fn ansi(&mut self, word: &mut Word) {
        loop {
            let Some(c) = self.peek(0) else {
                self.broken = true;
                return;
            };
            self.at += 1;
            match c {
                '\'' => return,
                '\\' => {
                    let Some(next) = self.peek(0) else { continue };
                    self.at += 1;
                    let (radix, most) = match next {
                        'x' => (16, 2),
                        'u' => (16, 4),
                        'U' => (16, 8),
                        '0'..='7' => (8, 3),
                        'n' => {
                            word.text.push('\n');
                            continue;
                        }
                        't' => {
                            word.text.push('\t');
                            continue;
                        }
                        other => {
                            word.text.push(other);
                            continue;
                        }
                    };
                    if radix == 8 {
                        self.at -= 1;
                    }
                    let mut value = 0u32;
                    for _ in 0..most {
                        let Some(digit) = self.peek(0).and_then(|c| c.to_digit(radix)) else {
                            break;
                        };
                        value = value.wrapping_mul(radix).wrapping_add(digit);
                        self.at += 1;
                    }
                    word.text.extend(char::from_u32(value));
                    word.escaped = true;
                }
                other => word.text.push(other),
            }
        }
    }

    fn backtick(&mut self, word: &mut Word) {
        let mut inside = String::new();
        loop {
            match self.peek(0) {
                None => {
                    self.broken = true;
                    break;
                }
                Some('`') => {
                    self.at += 1;
                    break;
                }
                Some('\\') => {
                    inside.extend(self.peek(1));
                    self.at += 2;
                }
                Some(c) => {
                    inside.push(c);
                    self.at += 1;
                }
            }
        }
        word.subs.push(inside);
        word.dynamic = true;
        word.text.push_str("$()");
    }

    fn balanced(&mut self, close: char) -> String {
        let open = if close == ')' { '(' } else { '{' };
        let mut inside = String::new();
        let mut depth = 0;
        let mut quote = None;
        while let Some(c) = self.peek(0) {
            self.at += 1;
            match quote {
                Some(q) if c == q => quote = None,
                Some('"') | None if c == '\\' => {
                    inside.push(c);
                    inside.extend(self.peek(0));
                    self.at += 1;
                    continue;
                }
                Some(_) => {}
                None if c == '\'' || c == '"' => quote = Some(c),
                None if c == open => depth += 1,
                None if c == close => {
                    if depth == 0 {
                        return inside;
                    }
                    depth -= 1;
                }
                None => {}
            }
            inside.push(c);
        }
        self.broken = true;
        inside
    }

    fn dollar(&mut self, word: &mut Word) {
        self.at += 1;
        match self.peek(0) {
            Some('(') => {
                self.at += 1;
                let inside = self.balanced(')');
                word.dynamic = true;
                if inside.starts_with('(') {
                    word.subs.extend(substitutions(&inside));
                    word.text.push('0');
                    return;
                }
                if inside.trim() == "mktemp -d" || inside.trim() == "mktemp" {
                    word.dynamic = false;
                    word.fresh = true;
                    let path = self.context.temp.join("plif-mktemp");
                    word.text.push_str(&path.to_string_lossy());
                } else {
                    word.text.push_str("$()");
                }
                word.subs.push(inside);
            }
            Some('{') => {
                self.at += 1;
                let inside = self.balanced('}');
                word.subs.extend(substitutions(&inside));
                self.variable(&inside, word);
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let mut name = String::new();
                while let Some(c) = self.peek(0)
                    && (c.is_ascii_alphanumeric() || c == '_')
                {
                    name.push(c);
                    self.at += 1;
                }
                self.variable(&name, word);
            }
            Some(c) if c.is_ascii_digit() || "@*#?!$-".contains(c) => {
                self.at += 1;
                word.dynamic = true;
                word.text.push('$');
                word.text.push(c);
            }
            _ => word.text.push('$'),
        }
    }

    fn variable(&mut self, name: &str, word: &mut Word) {
        if let Some(value) = self.variables.get(name) {
            word.dynamic |= value.dynamic;
            word.fresh |= value.fresh;
            word.glob |= value.glob;
            word.escaped |= value.escaped;
            word.text.push_str(&value.text);
        } else if name == "PWD" && self.context.cwd.is_some() {
            let cwd = self.context.cwd.clone().unwrap_or_default();
            word.text.push_str(&cwd.to_string_lossy());
        } else {
            word.dynamic = true;
            word.text.push('$');
            word.text.push_str(name);
        }
    }
}

fn substitutions(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        if chars[at] == '\\' {
            at += 2;
            continue;
        }
        let dollar = chars[at] == '$' && chars.get(at + 1) == Some(&'(');
        if dollar || chars[at] == '`' {
            let start = at + if dollar { 2 } else { 1 };
            let mut end = start;
            let mut depth = 0;
            while end < chars.len() {
                match chars[end] {
                    '`' if !dollar => break,
                    '(' if dollar => depth += 1,
                    ')' if dollar && depth == 0 => break,
                    ')' if dollar => depth -= 1,
                    _ => {}
                }
                end += 1;
            }
            found.push(chars[start..end.min(chars.len())].iter().collect());
            at = end;
        }
        at += 1;
    }
    found.truncate(NESTING);
    found
}

fn braces(word: Word) -> Vec<Word> {
    let mut texts = vec![word.text.clone()];
    let mut at = 0;
    while at < texts.len() && texts.len() < BRACE_WORDS {
        match group(&texts[at]) {
            Some(expanded) => {
                texts.splice(at..=at, expanded);
            }
            None => at += 1,
        }
    }
    texts
        .into_iter()
        .map(|text| {
            let mut copy = word.clone();
            copy.glob |= text.contains('\u{1}') && text.contains("..");
            copy.text = text
                .replace('\u{1}', "{")
                .replace('\u{2}', "}")
                .replace('\u{3}', ",");
            copy
        })
        .collect()
}

fn group(text: &str) -> Option<Vec<String>> {
    for (open, _) in text.match_indices('\u{1}') {
        let mut depth = 0;
        let mut cuts = Vec::new();
        for (at, c) in text[open + 1..].char_indices() {
            let at = at + open + 1;
            match c {
                '\u{1}' => depth += 1,
                '\u{2}' if depth > 0 => depth -= 1,
                '\u{2}' => {
                    if cuts.is_empty() {
                        break;
                    }
                    let mut from = open + 1;
                    cuts.push(at);
                    return Some(
                        cuts.into_iter()
                            .map(|cut| {
                                let part = &text[from..cut];
                                from = cut + 1;
                                format!("{}{part}{}", &text[..open], &text[at + 1..])
                            })
                            .collect(),
                    );
                }
                '\u{3}' if depth == 0 => cuts.push(at),
                _ => {}
            }
        }
    }
    None
}

pub(super) fn assignment(text: &str) -> Option<(&str, &str)> {
    let (name, value) = text.split_once('=')?;
    let name = name.strip_suffix('+').unwrap_or(name);
    let valid = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some((name, value))
}

pub(super) fn place(text: &str, cwd: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let path = match (text.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            home.join(rest.trim_start_matches('/'))
        }
        // (HotFix) | fixing the /c paths of Git Bash.
        _ => plif_tools::msys_to_windows(text),
    };
    // (HotFix) | fixing the paths of Git Bash that have no drive.
    if path.has_root() {
        Some(path)
    } else {
        cwd.map(|cwd| cwd.join(path))
    }
}

#[cfg(test)]
#[path = "shell_tests.rs"]
mod tests;
