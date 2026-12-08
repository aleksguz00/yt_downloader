//! Запуск внешних программ (yt-dlp, ffmpeg, deno) одинаково на Linux и Windows.

use std::ffi::OsStr;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::{Error, Result};

/// Команда без shell, без консольного окна на Windows,
/// процесс убивается, если задача отменена (Command удалён).
pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Запускает программу и возвращает её stdout. Ошибка — если программа не запустилась,
/// завершилась с ненулевым кодом или не уложилась в `timeout`.
pub async fn run_capture<I, S>(program: &Path, args: I, timeout: Duration) -> Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let name = program.display().to_string();
    let output = tokio::time::timeout(
        timeout,
        command(program)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output(),
    )
    .await
    .map_err(|_| Error::ToolFailed(format!("{name}: timed out after {timeout:?}")))?
    .map_err(|e| Error::ToolFailed(format!("{name}: cannot start: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();
        return Err(Error::ToolFailed(format!(
            "{name}: exited with {}: {}",
            output.status,
            stderr.lines().last().unwrap_or_default()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
