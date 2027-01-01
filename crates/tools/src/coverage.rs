use crate::file_state::Staleness;

const SHOWN_RANGES: usize = 4;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Coverage {
    total: usize,
    ranges: Vec<(usize, usize)>,
    cut: Vec<usize>,
}

impl Coverage {
    pub(crate) fn whole() -> Self {
        Self::default()
    }

    pub(crate) fn nothing_of(bytes: &[u8]) -> Self {
        Self {
            total: bytes.split_inclusive(|&byte| byte == b'\n').count(),
            ..Self::default()
        }
    }

    pub(crate) fn lines(start: usize, end: usize, total: usize, cut: Vec<usize>) -> Self {
        Self {
            total,
            ranges: vec![(start, end)],
            cut,
        }
    }

    pub(crate) fn with(mut self, other: Self) -> Self {
        if self.total == 0 {
            return self;
        }
        self.ranges.extend(other.ranges);
        self.ranges.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for (start, end) in self.ranges {
            match merged.last_mut() {
                Some((_, last)) if start <= *last + 1 => *last = end.max(*last),
                _ => merged.push((start, end)),
            }
        }
        self.cut.extend(other.cut);
        self.cut.sort_unstable();
        self.cut.dedup();
        Self {
            total: self.total,
            ranges: merged,
            cut: self.cut,
        }
    }

    pub(crate) fn unseen(&self) -> Option<Staleness> {
        let mut next = 1;
        for &(start, end) in &self.ranges {
            if start > next {
                break;
            }
            next = next.max(end + 1);
        }
        if next <= self.total {
            return Some(Staleness::Unseen {
                seen: self.describe(),
                first: next,
            });
        }
        self.cut
            .first()
            .map(|&line| Staleness::TooLongToSee { line })
    }

    fn describe(&self) -> String {
        let total = self.total;
        if self.ranges.is_empty() {
            return format!("part of its {total} lines before the last edit");
        }
        let mut shown: Vec<String> = self
            .ranges
            .iter()
            .take(SHOWN_RANGES)
            .map(|(start, end)| {
                if start == end {
                    start.to_string()
                } else {
                    format!("{start}-{end}")
                }
            })
            .collect();
        if self.ranges.len() > SHOWN_RANGES {
            shown.push("others".to_owned());
        }
        format!("lines {} of {total}", shown.join(", "))
    }
}
