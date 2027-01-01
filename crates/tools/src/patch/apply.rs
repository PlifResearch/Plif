use super::parse::Hunk;

pub(crate) fn apply_hunks(original: &str, hunks: &[Hunk], display: &str) -> Result<String, String> {
    let trailing_newline = original.ends_with('\n');
    let mut lines: Vec<String> = original.split('\n').map(str::to_owned).collect();
    if trailing_newline || original.is_empty() {
        lines.pop();
    }
    let mut replacements: Vec<(usize, usize, Vec<String>)> = Vec::new();
    let mut cursor = 0;
    for (number, hunk) in hunks
        .iter()
        .enumerate()
        .map(|(index, hunk)| (index + 1, hunk))
    {
        if let Some(anchor) = &hunk.anchor {
            let found = find_sequence(&lines, std::slice::from_ref(anchor), cursor, false)
                .ok_or_else(|| {
                    format!("Hunk {number} in {display}: the @@ line `{anchor}` was not found.")
                })?;
            cursor = found + 1;
        }
        if hunk.old.is_empty() {
            let position = if hunk.anchor.is_some() && !hunk.at_eof {
                cursor
            } else {
                lines.len()
            };
            replacements.push((position, 0, hunk.new.clone()));
            continue;
        }
        let start = find_sequence(&lines, &hunk.old, cursor, hunk.at_eof).ok_or_else(|| {
            format!(
                "Hunk {number} in {display}: these lines were not found{}:\n{}",
                if cursor > 0 {
                    " after the previous hunk"
                } else {
                    ""
                },
                hunk.old.join("\n")
            )
        })?;
        replacements.push((start, hunk.old.len(), hunk.new.clone()));
        cursor = start + hunk.old.len();
    }
    replacements.sort_by_key(|(start, ..)| *start);
    for (start, length, new) in replacements.into_iter().rev() {
        lines.splice(start..start + length, new);
    }
    let mut result = lines.join("\n");
    if trailing_newline || (original.is_empty() && !result.is_empty()) {
        result.push('\n');
    }
    Ok(result)
}

fn find_sequence(
    lines: &[String],
    pattern: &[String],
    start: usize,
    at_eof: bool,
) -> Option<usize> {
    if pattern.len() > lines.len() {
        return None;
    }
    let last_start = lines.len() - pattern.len();
    let matchers: [fn(&str, &str) -> bool; 4] = [
        |a, b| a == b,
        |a, b| a.trim_end() == b.trim_end(),
        |a, b| a.trim() == b.trim(),
        |a, b| normalize_punctuation(a.trim()) == normalize_punctuation(b.trim()),
    ];
    for matches in matchers {
        let fits = |position: usize| {
            lines[position..position + pattern.len()]
                .iter()
                .zip(pattern)
                .all(|(line, expected)| matches(line, expected))
        };
        if at_eof && last_start >= start && fits(last_start) {
            return Some(last_start);
        }
        if let Some(position) = (start..=last_start).find(|&position| fits(position)) {
            return Some(position);
        }
    }
    None
}

fn normalize_punctuation(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{2032}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201F}' | '\u{2033}' => '"',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{00A0}' | '\u{2002}'..='\u{200A}' | '\u{202F}' => ' ',
            other => other,
        })
        .collect()
}
