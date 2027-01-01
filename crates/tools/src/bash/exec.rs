use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use process_wrap::tokio::CommandWrap;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_util::sync::CancellationToken;

use super::capture::Capture;

const EXIT_GRACE: Duration = Duration::from_millis(500);
const DRAIN_LIMIT: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub(crate) enum Status {
    Exited(ExitStatus),
    WaitFailed(String),
    TimedOut(Duration),
    Interrupted,
}

#[derive(Debug)]
pub(crate) struct Finished {
    pub(crate) output: String,
    pub(crate) status: Status,
    pub(crate) elapsed: Duration,
}

pub(crate) async fn run(
    mut command: CommandWrap,
    spill_path: PathBuf,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Finished, String> {
    let started = Instant::now();
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let stdout = child.stdout().take();
    let stderr = child.stderr().take();
    let capture = Arc::new(Mutex::new(Capture::new(spill_path)));
    let mut reader = tokio::spawn({
        let capture = Arc::clone(&capture);
        async move {
            tokio::join!(pump(stdout, 0, &capture), pump(stderr, 1, &capture));
        }
    });
    let status = tokio::select! {
        status = child.inner_mut().wait() => match status {
            Ok(status) => Status::Exited(status),
            Err(error) => Status::WaitFailed(error.to_string()),
        },
        () = tokio::time::sleep(timeout) => Status::TimedOut(timeout),
        () = cancel.cancelled() => Status::Interrupted,
    };
    let exited = matches!(status, Status::Exited(_));
    if !exited {
        let _ = child.start_kill();
    }
    let grace = if exited { EXIT_GRACE } else { DRAIN_LIMIT };
    if tokio::time::timeout(grace, &mut reader).await.is_err() {
        let _ = child.start_kill();
        if tokio::time::timeout(DRAIN_LIMIT, &mut reader)
            .await
            .is_err()
        {
            reader.abort();
        }
    }
    let _ = child.start_kill();
    drop(child);
    let output = {
        let mut capture = capture.lock().unwrap_or_else(PoisonError::into_inner);
        capture.finish();
        capture.render()
    };
    Ok(Finished {
        output,
        status,
        elapsed: started.elapsed(),
    })
}

async fn pump<R: AsyncRead + Unpin>(stream: Option<R>, index: usize, capture: &Mutex<Capture>) {
    let Some(mut stream) = stream else {
        return;
    };
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        match stream.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(read) => capture
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(index, &buffer[..read]),
        }
    }
}

pub(crate) fn describe_exit(status: &ExitStatus) -> String {
    if let Some(code) = status.code() {
        return format!("exit code {code}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return format!("killed by signal {signal}");
        }
    }
    "exited without a code".to_owned()
}
