use std::path::PathBuf;
use std::time::Duration;

use bytes::Bytes;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_OUTPUT: usize = 5 * 1024 * 1024;
const STDERR_CAP: usize = 64 * 1024;

pub struct WhelpExec {
    whelp_path: PathBuf,
}

#[derive(Debug)]
pub struct WhelpResponse {
    pub ttl: u64,
    pub status: u16,
    pub meta: String,
    pub body: Bytes,
}

#[derive(Debug, thiserror::Error)]
pub enum WhelpError {
    #[error("whelp spawn failed: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("whelp timed out")]
    Timeout,
    #[error("whelp output too large")]
    TooLarge,
    #[error("whelp exit code {0}")]
    NonZeroExit(i32),
    #[error("whelp produced malformed output: {0}")]
    Malformed(&'static str),
}

enum CollectOutcome {
    Done(Vec<u8>, Vec<u8>, std::process::ExitStatus),
    TooLarge,
}

impl WhelpExec {
    pub fn new(whelp_path: PathBuf) -> Self {
        Self { whelp_path }
    }

    pub async fn run(
        &self,
        request: &crate::protocol::Request,
    ) -> Result<WhelpResponse, WhelpError> {
        let mut cmd = Command::new(&self.whelp_path);
        cmd.arg("serve")
            .arg(&request.url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);

        if let Some(fp) = request.peer_cert_fingerprint.clone() {
            cmd.env("GEMINI_CLIENT_CERT_FINGERPRINT", fp);
        };

        let mut child = cmd.spawn()?;
        let stdout_handle = child.stdout.take().expect("piped");
        let stderr_handle = child.stderr.take().expect("piped");

        // Drain stderr in a background task so that a child that fills the
        // stderr pipe before writing stdout cannot deadlock the stdout read.
        let stderr_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = stderr_handle
                .take(STDERR_CAP as u64 + 1)
                .read_to_end(&mut buf)
                .await;
            buf
        });

        let collect = async {
            let mut stdout_buf = Vec::new();
            stdout_handle
                .take(MAX_OUTPUT as u64 + 1)
                .read_to_end(&mut stdout_buf)
                .await?;

            if stdout_buf.len() > MAX_OUTPUT {
                // Kill the child so stderr_task can finish (pipe closes).
                let _ = child.kill().await;
                let _ = child.wait().await;
                let _ = stderr_task.await;
                return Ok::<_, std::io::Error>(CollectOutcome::TooLarge);
            }

            let mut stderr_buf = stderr_task.await.unwrap_or_default();
            if stderr_buf.len() > STDERR_CAP {
                stderr_buf.truncate(STDERR_CAP);
            }
            let status = child.wait().await?;
            Ok(CollectOutcome::Done(stdout_buf, stderr_buf, status))
        };

        let outcome = match tokio::time::timeout(TIMEOUT, collect).await {
            Ok(Ok(o)) => o,
            Ok(Err(e)) => return Err(WhelpError::Spawn(e)),
            Err(_) => {
                let _ = child.kill().await;
                return Err(WhelpError::Timeout);
            }
        };

        let (stdout_buf, stderr_buf, status) = match outcome {
            CollectOutcome::TooLarge => return Err(WhelpError::TooLarge),
            CollectOutcome::Done(out, err, st) => (out, err, st),
        };

        if !stderr_buf.is_empty() {
            tracing::debug!(stderr = %String::from_utf8_lossy(&stderr_buf), "whelp stderr");
        }

        if !status.success() {
            return Err(WhelpError::NonZeroExit(status.code().unwrap_or(-1)));
        }

        parse_response(&stdout_buf)
    }
}

fn parse_response(stdout: &[u8]) -> Result<WhelpResponse, WhelpError> {
    let mut cursor = 0usize;

    let line1_end = memchr::memchr(b'\n', &stdout[cursor..])
        .ok_or(WhelpError::Malformed("missing TTL line"))?
        + cursor;
    let line1 = std::str::from_utf8(&stdout[cursor..line1_end])
        .map_err(|_| WhelpError::Malformed("TTL line not utf8"))?;
    let ttl: u64 = line1
        .strip_prefix("TTL: ")
        .ok_or(WhelpError::Malformed("missing 'TTL: ' prefix"))?
        .parse()
        .map_err(|_| WhelpError::Malformed("TTL not a number"))?;
    cursor = line1_end + 1;

    let line2_end = memchr::memchr(b'\n', &stdout[cursor..])
        .ok_or(WhelpError::Malformed("missing gemini header line"))?
        + cursor;
    let line2 = std::str::from_utf8(&stdout[cursor..line2_end])
        .map_err(|_| WhelpError::Malformed("gemini header not utf8"))?;
    let (status_str, meta) = line2
        .split_once(' ')
        .ok_or(WhelpError::Malformed("gemini header missing space"))?;
    let status: u16 = status_str
        .parse()
        .map_err(|_| WhelpError::Malformed("status not a u16"))?;
    cursor = line2_end + 1;

    if !stdout[cursor..].starts_with(b"---\n") {
        return Err(WhelpError::Malformed("missing --- separator"));
    }
    cursor += 4;

    let body = Bytes::copy_from_slice(&stdout[cursor..]);

    Ok(WhelpResponse {
        ttl,
        status,
        meta: meta.to_owned(),
        body,
    })
}
