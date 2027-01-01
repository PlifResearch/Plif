// strip-ansi-escapes drops every control character except the line feed
const PROTECTED_TAB: &str = "\u{FDD0}";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextFile {
    pub(crate) text: String,
    pub(crate) bom: bool,
    pub(crate) crlf: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decoded {
    Text(TextFile),
    Binary,
    Utf16,
    NotUtf8,
}

pub(crate) fn decode(bytes: &[u8]) -> Decoded {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Decoded::Utf16;
    }
    let (bom, body) = match bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    if body.iter().take(8192).any(|&byte| byte == 0) {
        return Decoded::Binary;
    }
    let Ok(text) = std::str::from_utf8(body) else {
        return Decoded::NotUtf8;
    };
    let crlf_count = text.matches("\r\n").count();
    let lf_count = text.matches('\n').count();
    let crlf = crlf_count > 0 && crlf_count * 2 >= lf_count;
    let text = if crlf_count > 0 {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    };
    Decoded::Text(TextFile { text, bom, crlf })
}

pub(crate) fn encode(text: &str, bom: bool, crlf: bool) -> Vec<u8> {
    let text = normalize_newlines(text);
    let body = if crlf {
        text.replace('\n', "\r\n")
    } else {
        text
    };
    let mut bytes = Vec::with_capacity(body.len() + 3);
    if bom {
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    bytes.extend_from_slice(body.as_bytes());
    bytes
}

pub(crate) fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n")
}

pub(crate) fn not_text_reason(decoded: &Decoded) -> &'static str {
    match decoded {
        Decoded::Text(_) => "text",
        Decoded::Binary => "a binary file",
        Decoded::Utf16 => "UTF-16 encoded (only UTF-8 text is supported)",
        Decoded::NotUtf8 => "not valid UTF-8 text",
    }
}

pub(crate) fn line_of(text: &str, byte_offset: usize) -> usize {
    text.get(..byte_offset)
        .map_or(1, |prefix| prefix.matches('\n').count() + 1)
}

pub(crate) fn clean_terminal_output(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let overwritten: Vec<&str> = text
        .split('\n')
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            line.rsplit('\r').next().unwrap_or(line)
        })
        .collect();
    let protected = overwritten.join("\n").replace('\t', PROTECTED_TAB);
    strip_ansi_escapes::strip_str(protected).replace(PROTECTED_TAB, "\t")
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
