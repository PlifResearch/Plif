use std::io::{self, Write};
use std::sync::Mutex;

use anyhow::{Context, Result};
use crossterm::cursor::Show;
use crossterm::execute;
use crossterm::terminal::{
    DisableLineWrap, EnableLineWrap, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
    enable_raw_mode,
};

pub(crate) use platform::output;

const UI_THREAD: &str = "main";

static BACKGROUND_PANICS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) struct FullScreen;

impl FullScreen {
    pub(crate) fn enter() -> Result<Self> {
        enable_raw_mode().context("cannot take over the terminal")?;
        let guard = Self;
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            if std::thread::current().name() == Some(UI_THREAD) {
                leave();
                report(panic);
            } else if let Ok(mut panics) = BACKGROUND_PANICS.lock() {
                panics.push(panic.to_string());
            }
        }));
        execute!(io::stdout(), EnterAlternateScreen, DisableLineWrap)
            .context("cannot open the full screen")?;
        platform::grab_input().context("cannot configure the terminal")?;
        Ok(guard)
    }
}

impl Drop for FullScreen {
    fn drop(&mut self) {
        leave();
        if let Ok(mut panics) = BACKGROUND_PANICS.lock() {
            for panic in panics.drain(..) {
                let _ = writeln!(io::stderr(), "{panic}");
            }
        }
    }
}

fn leave() {
    let _ = platform::release_input();
    let _ = execute!(io::stdout(), EnableLineWrap, LeaveAlternateScreen, Show);
    let _ = disable_raw_mode();
}

#[cfg(windows)]
mod platform {
    use std::io::{self, Write};

    use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
    use crossterm::execute;
    use winsafe::{HSTD, co};

    pub(super) fn grab_input() -> io::Result<()> {
        execute!(io::stdout(), EnableMouseCapture)
    }

    pub(super) fn release_input() -> io::Result<()> {
        execute!(io::stdout(), DisableMouseCapture)
    }

    pub(crate) struct Console(HSTD);

    pub(crate) fn output() -> io::Result<Console> {
        let mut handle = HSTD::GetStdHandle(co::STD_HANDLE::OUTPUT).map_err(system_error)?;
        Ok(Console(handle.leak()))
    }

    impl Write for Console {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let text = std::str::from_utf8(bytes)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            self.0.WriteConsole(text).map_err(system_error)?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn system_error(error: co::ERROR) -> io::Error {
        io::Error::other(error)
    }
}

#[cfg(not(windows))]
mod platform {
    use std::io;

    use crossterm::event::{
        DisableBracketedPaste, DisableFocusChange, EnableBracketedPaste, EnableFocusChange,
    };
    use crossterm::execute;
    use crossterm::style::Print;

    const REPORT_BUTTONS_AND_DRAGS: &str = "\x1b[?1000h\x1b[?1002h\x1b[?1006h";
    const STOP_REPORTS: &str = "\x1b[?1006l\x1b[?1002l\x1b[?1000l";

    pub(super) fn grab_input() -> io::Result<()> {
        execute!(
            io::stdout(),
            EnableBracketedPaste,
            EnableFocusChange,
            Print(REPORT_BUTTONS_AND_DRAGS)
        )
    }

    pub(super) fn release_input() -> io::Result<()> {
        execute!(
            io::stdout(),
            Print(STOP_REPORTS),
            DisableFocusChange,
            DisableBracketedPaste
        )
    }

    pub(crate) fn output() -> io::Result<io::Stdout> {
        Ok(io::stdout())
    }
}
