//! Cancellable FFmpeg/ffprobe capture. Drain both pipes while waiting so raw
//! image output cannot deadlock a child on a full pipe.
use std::{
    io::{self, Read},
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

pub(crate) trait CommandOutput {
    fn output_cancellable(&mut self, cancel: Option<&Arc<AtomicBool>>) -> io::Result<Output>;
}
impl CommandOutput for Command {
    fn output_cancellable(&mut self, cancel: Option<&Arc<AtomicBool>>) -> io::Result<Output> {
        let Some(cancel) = cancel else {
            return self.output();
        };
        if cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Artwork preparation cancelled",
            ));
        }
        let mut child = self.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        std::thread::scope(|scope| {
            let out = scope.spawn(move || {
                let mut bytes = Vec::new();
                stdout.read_to_end(&mut bytes).map(|_| bytes)
            });
            let err = scope.spawn(move || {
                let mut bytes = Vec::new();
                stderr.read_to_end(&mut bytes).map(|_| bytes)
            });
            let status = loop {
                if cancel.load(Ordering::Acquire) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "Artwork preparation cancelled",
                    ));
                }
                match child.try_wait() {
                    Ok(Some(status)) => break Ok(status),
                    Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                    Err(error) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break Err(error);
                    }
                }
            };
            let stdout = out
                .join()
                .map_err(|_| io::Error::other("Artwork stdout reader failed"))?;
            let stderr = err
                .join()
                .map_err(|_| io::Error::other("Artwork stderr reader failed"))?;
            Ok(Output {
                status: status?,
                stdout: stdout?,
                stderr: stderr?,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_before_spawn_does_not_launch_a_tool() {
        let token = Arc::new(AtomicBool::new(true));
        assert_eq!(
            Command::new("missing-artwork-executable")
                .output_cancellable(Some(&token))
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
    }
    #[test]
    #[ignore = "subprocess fixture, launched only by cancellation_stops_an_active_child"]
    fn slow_child_fixture() {
        use std::io::Write;
        loop {
            let bytes = vec![b'x'; 65536];
            std::io::stdout().write_all(&bytes).unwrap();
            std::io::stderr().write_all(&bytes).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn cancellation_stops_an_active_child_and_drains_both_pipes() {
        let token = Arc::new(AtomicBool::new(false));
        let stop = token.clone();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            stop.store(true, Ordering::Release);
        });
        let start = std::time::Instant::now();
        let result = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "artwork_process::tests::slow_child_fixture",
                "--ignored",
                "--nocapture",
            ])
            .output_cancellable(Some(&token));
        canceller.join().unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
