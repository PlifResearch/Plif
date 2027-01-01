use std::io::{self, BufRead};
use std::ops::ControlFlow;

pub(crate) struct Line<'a> {
    pub(crate) number: usize,
    pub(crate) kept: &'a [u8],
    pub(crate) bytes: usize,
}

impl Line<'_> {
    pub(crate) fn text(&self) -> String {
        let kept = self.kept.strip_suffix(b"\r").unwrap_or(self.kept);
        String::from_utf8_lossy(kept).into_owned()
    }
}

pub(crate) fn scan(
    mut reader: impl BufRead,
    longest: usize,
    mut visit: impl FnMut(Line<'_>) -> ControlFlow<()>,
) -> io::Result<usize> {
    let mut number = 0;
    let mut kept = Vec::new();
    let mut bytes = 0;
    loop {
        let chunk = reader.fill_buf()?;
        let last = chunk.is_empty();
        let (piece, ended) = match memchr::memchr(b'\n', chunk) {
            Some(at) => (&chunk[..at], true),
            None => (chunk, false),
        };
        let room = longest - kept.len();
        kept.extend_from_slice(&piece[..piece.len().min(room)]);
        bytes += piece.len();
        let used = piece.len() + usize::from(ended);
        reader.consume(used);
        if ended || (last && bytes > 0) {
            number += 1;
            let line = Line {
                number,
                kept: &kept,
                bytes,
            };
            if visit(line).is_break() {
                return Ok(number);
            }
            kept.clear();
            bytes = 0;
        }
        if last {
            return Ok(number);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::BufReader;

    use super::*;

    fn collect(
        source: &str,
        buffer: usize,
        longest: usize,
    ) -> (Vec<(usize, String, usize)>, usize) {
        let mut seen = Vec::new();
        let total = scan(
            BufReader::with_capacity(buffer, source.as_bytes()),
            longest,
            |line| {
                seen.push((line.number, line.text(), line.bytes));
                ControlFlow::Continue(())
            },
        )
        .unwrap();
        (seen, total)
    }

    #[test]
    fn lines_survive_any_buffer_size_and_long_ones_are_clipped() {
        let source = "one\r\n\ntwenty chars in here\nlast";
        for buffer in [1, 3, 64] {
            let (seen, total) = collect(source, buffer, 6);
            assert_eq!(total, 4);
            assert_eq!(
                seen,
                [
                    (1, "one".to_owned(), 4),
                    (2, String::new(), 0),
                    (3, "twenty".to_owned(), 20),
                    (4, "last".to_owned(), 4),
                ]
            );
        }
        assert_eq!(collect("a\nb\n", 8, 8).1, 2);
        assert_eq!(collect("", 8, 8).1, 0);
    }
}
