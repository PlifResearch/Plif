use std::thread;
use std::time::Duration;

use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use crossterm::terminal;
use tokio::sync::mpsc::UnboundedSender;

const TERMINAL_CHECK: Duration = Duration::from_secs(2);
const BURST_WINDOW: Duration = Duration::from_millis(20);
const BURST_KEYS: usize = 2;
const TYPED_BURST: usize = 8;
const WHEEL_LINES: isize = 3;
const WHEEL_ARROWS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Input {
    Key(KeyEvent),
    Paste(String),
    Resize(u16, u16),
    Scroll(isize),
    Mouse(MouseEvent),
    Focused,
}

pub(crate) fn spawn(sender: UnboundedSender<Vec<Input>>) -> std::io::Result<()> {
    thread::Builder::new()
        .name("plif-input".to_owned())
        .spawn(move || {
            while let Ok(first) = next_event() {
                let mut batch = vec![first];
                drain(&mut batch, Duration::ZERO);
                if burst_keys(&batch) >= BURST_KEYS {
                    drain(&mut batch, BURST_WINDOW);
                }
                let mut inputs = group(batch);
                measure(&mut inputs);
                if !inputs.is_empty() && sender.send(inputs).is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}

fn next_event() -> std::io::Result<Event> {
    while !event::poll(TERMINAL_CHECK)? {
        terminal::size()?;
    }
    event::read()
}

fn drain(batch: &mut Vec<Event>, window: Duration) {
    while matches!(event::poll(window), Ok(true)) {
        match event::read() {
            Ok(event) => batch.push(event),
            Err(_) => break,
        }
    }
}

fn measure(inputs: &mut [Input]) {
    for input in inputs {
        if let Input::Resize(columns, rows) = input
            && let Ok(size) = terminal::size()
        {
            (*columns, *rows) = size;
        }
    }
}

pub(crate) fn typed(key: &KeyEvent) -> Option<char> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Char(character) if control == alt => Some(character),
        _ => None,
    }
}

fn burst_char(key: &KeyEvent) -> Option<char> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Enter if !control && !alt => Some('\n'),
        KeyCode::Char('j') if control && !alt => Some('\n'),
        KeyCode::Tab if key.modifiers.is_empty() => Some('\t'),
        _ => typed(key),
    }
}

fn burst_keys(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, Event::Key(key) if burst_char(key).is_some()))
        .count()
}

fn wheel_of_arrows(events: &[Event]) -> Option<isize> {
    let mut lines = 0_isize;
    for event in events {
        match event {
            Event::Key(key) if key.kind == KeyEventKind::Release => {}
            Event::Key(key) if key.modifiers.is_empty() => match key.code {
                KeyCode::Up if lines <= 0 => lines -= 1,
                KeyCode::Down if lines >= 0 => lines += 1,
                _ => return None,
            },
            _ => return None,
        }
    }
    (lines.unsigned_abs() >= WHEEL_ARROWS).then_some(lines)
}

fn mouse_input(mouse: MouseEvent) -> Option<Input> {
    let zooming = mouse.modifiers.contains(KeyModifiers::CONTROL);
    match mouse.kind {
        MouseEventKind::ScrollUp if !zooming => Some(Input::Scroll(-WHEEL_LINES)),
        MouseEventKind::ScrollDown if !zooming => Some(Input::Scroll(WHEEL_LINES)),
        MouseEventKind::Down(MouseButton::Left | MouseButton::Right)
        | MouseEventKind::Drag(MouseButton::Left)
        | MouseEventKind::Up(MouseButton::Left) => Some(Input::Mouse(mouse)),
        _ => None,
    }
}

pub(crate) fn group(events: Vec<Event>) -> Vec<Input> {
    if let Some(lines) = wheel_of_arrows(&events) {
        return vec![Input::Scroll(lines)];
    }
    let burst = burst_keys(&events) >= BURST_KEYS;
    let mut inputs = Vec::new();
    let mut run = Vec::new();
    for event in events {
        if let Event::Key(key) = &event {
            if key.kind == KeyEventKind::Release {
                continue;
            }
            if burst && let Some(character) = burst_char(key) {
                run.push((*key, character));
                continue;
            }
        }
        flush_run(&mut run, &mut inputs);
        let input = match event {
            Event::Key(key) => Some(Input::Key(key)),
            Event::Paste(text) => Some(Input::Paste(text)),
            Event::Resize(columns, rows) => Some(Input::Resize(columns, rows)),
            Event::FocusGained => Some(Input::Focused),
            Event::Mouse(mouse) => mouse_input(mouse),
            Event::FocusLost => None,
        };
        match (inputs.last_mut(), input) {
            (_, None) => {}
            (Some(Input::Scroll(total)), Some(Input::Scroll(lines))) => *total += lines,
            (Some(last @ Input::Resize(..)), Some(size @ Input::Resize(..))) => *last = size,
            (_, Some(input)) => inputs.push(input),
        }
    }
    flush_run(&mut run, &mut inputs);
    inputs
}

fn flush_run(run: &mut Vec<(KeyEvent, char)>, inputs: &mut Vec<Input>) {
    let run = std::mem::take(run);
    let text: String = run.iter().map(|(_, character)| character).collect();
    let line = text.trim_end_matches('\n');
    let hurried_typing =
        run.len() <= TYPED_BURST && line.len() < text.len() && !line.contains(['\n', '\t']);
    if hurried_typing {
        inputs.extend(run.into_iter().map(|(key, _)| Input::Key(key)));
    } else if !text.is_empty() {
        inputs.push(Input::Paste(text));
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
