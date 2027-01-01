use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use crate::scratch::create_private_dir;
use crate::text::clean_terminal_output;

const HEAD_BYTES: usize = 8 * 1024;
const TAIL_BYTES: usize = 24 * 1024;

pub(crate) struct Capture {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    total: usize,
    spill_path: PathBuf,
    spill: Option<BufWriter<File>>,
    spill_failed: bool,
    carry: [Vec<u8>; 2],
}

impl Capture {
    pub(crate) fn new(spill_path: PathBuf) -> Self {
        Self {
            head: Vec::new(),
            tail: VecDeque::new(),
            total: 0,
            spill_path,
            spill: None,
            spill_failed: false,
            carry: [Vec::new(), Vec::new()],
        }
    }

    pub(crate) fn push(&mut self, stream: usize, bytes: &[u8]) {
        let Some(carry) = self.carry.get_mut(stream) else {
            return;
        };
        let mut data = std::mem::take(carry);
        data.extend_from_slice(bytes);
        let complete = complete_utf8_len(&data);
        let rest = data.split_off(complete);
        self.carry[stream] = rest;
        self.append(&data);
    }

    pub(crate) fn finish(&mut self) {
        for stream in 0..self.carry.len() {
            let rest = std::mem::take(&mut self.carry[stream]);
            self.append(&rest);
        }
        if let Some(spill) = self.spill.as_mut() {
            let _ = spill.flush();
        }
    }

    pub(crate) fn render(&self) -> String {
        let kept = self.head.len() + self.tail.len();
        let tail: Vec<u8> = self.tail.iter().copied().collect();
        if self.total <= kept {
            let mut all = self.head.clone();
            all.extend_from_slice(&tail);
            return clean_terminal_output(&all).trim_end().to_owned();
        }
        let head = clean_terminal_output(&self.head);
        let tail = clean_terminal_output(&tail);
        let tail = tail
            .split_once('\n')
            .map_or(tail.as_str(), |(_, rest)| rest);
        let omitted = self.total - kept;
        let note = if self.spill.is_some() && !self.spill_failed {
            format!(
                "[… {omitted} bytes omitted. Full output: {}]",
                self.spill_path.display()
            )
        } else {
            format!("[… {omitted} bytes omitted]")
        };
        format!("{}\n\n{note}\n\n{}", head.trim_end(), tail.trim_end())
    }

    fn append(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        self.total += data.len();
        self.spill_if_needed(data);
        let mut rest = data;
        if self.tail.is_empty() && self.head.len() < HEAD_BYTES {
            let mut take = (HEAD_BYTES - self.head.len()).min(rest.len());
            while take > 0 && take < rest.len() && rest[take] & 0xC0 == 0x80 {
                take -= 1;
            }
            self.head.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
        }
        if rest.len() >= TAIL_BYTES {
            self.tail.clear();
            self.tail.extend(&rest[rest.len() - TAIL_BYTES..]);
        } else {
            self.tail.extend(rest);
            let excess = self.tail.len().saturating_sub(TAIL_BYTES);
            self.tail.drain(..excess);
        }
    }

    fn spill_if_needed(&mut self, data: &[u8]) {
        if self.spill_failed {
            return;
        }
        if let Some(spill) = self.spill.as_mut() {
            if spill.write_all(data).is_err() {
                self.spill_failed = true;
            }
            return;
        }
        if self.head.len() + self.tail.len() + data.len() <= HEAD_BYTES + TAIL_BYTES {
            return;
        }
        let opened = self
            .spill_path
            .parent()
            .map_or(Ok(()), create_private_dir)
            .and_then(|()| File::create(&self.spill_path));
        let Ok(file) = opened else {
            self.spill_failed = true;
            return;
        };
        let mut writer = BufWriter::new(file);
        let (front, back) = self.tail.as_slices();
        let written = writer
            .write_all(&self.head)
            .and_then(|()| writer.write_all(front))
            .and_then(|()| writer.write_all(back))
            .and_then(|()| writer.write_all(data));
        if written.is_err() {
            self.spill_failed = true;
            return;
        }
        self.spill = Some(writer);
    }
}

fn complete_utf8_len(data: &[u8]) -> usize {
    let len = data.len();
    for back in 1..=len.min(3) {
        let byte = data[len - back];
        if byte & 0xC0 == 0x80 {
            continue;
        }
        let needed = match byte {
            0x00..=0x7F => 1,
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => 1,
        };
        return if needed > back { len - back } else { len };
    }
    len
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
