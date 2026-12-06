//! Autostart is the installed user unit's state, never a second preference file.
use serde::{Deserialize, Serialize};
use std::{process::Stdio, time::Duration};
use tokio::process::Command;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Autostart {
    pub enabled: Option<bool>,
    pub busy: bool,
    pub message: Option<String>,
}

async fn command(
    executable: &std::path::Path,
    operation: &[&str],
    timeout: Duration,
) -> Option<std::process::Output> {
    tokio::time::timeout(
        timeout,
        Command::new(executable)
            .arg("--user")
            .args(operation)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()
}

async fn read_with(executable: &std::path::Path, timeout: Duration) -> Autostart {
    let output = command(
        executable,
        &[
            "show",
            "quota-pulse.service",
            "--property=UnitFileState",
            "--value",
        ],
        timeout,
    )
    .await;
    let enabled = output.filter(|o| o.status.success()).and_then(|o| {
        match std::str::from_utf8(&o.stdout).ok()?.trim() {
            "enabled" => Some(true),
            "disabled" => Some(false),
            _ => None,
        }
    });
    Autostart {
        enabled,
        busy: false,
        message: enabled
            .is_none()
            .then(|| "Autostart tidak tersedia. Periksa instalasi layanan Quota Pulse.".into()),
    }
}

pub async fn read() -> Autostart {
    read_with(std::path::Path::new("systemctl"), Duration::from_secs(5)).await
}

async fn set_with(executable: &std::path::Path, enabled: bool, timeout: Duration) -> Autostart {
    // No --now: changing the next desktop startup must not stop this session.
    let success = command(
        executable,
        &[
            if enabled { "enable" } else { "disable" },
            "quota-pulse.service",
        ],
        timeout,
    )
    .await
    .is_some_and(|o| o.status.success());
    let mut state = read_with(executable, timeout).await;
    if !success || state.enabled != Some(enabled) {
        state.message =
            Some("Perubahan autostart gagal. Periksa layanan lalu coba kembali.".into());
    }
    state
}

pub async fn set(enabled: bool) -> Autostart {
    set_with(
        std::path::Path::new("systemctl"),
        enabled,
        Duration::from_secs(5),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[tokio::test]
    async fn setting_reads_actual_state_and_recovers_from_errors_and_timeouts() {
        let temp = tempfile::tempdir().unwrap();
        let executable = temp.path().join("systemctl");
        fs::write(temp.path().join("state"), "enabled").unwrap();
        fs::write(
            &executable,
            r#"#!/usr/bin/python3
import pathlib,sys,time
root=pathlib.Path(__file__).parent
args=sys.argv[1:]
with (root/'calls').open('a') as log: log.write(' '.join(args)+'\n')
assert args[0]=='--user' and '--now' not in args
mode=(root/'mode').read_text() if (root/'mode').exists() else ''
if mode=='missing': sys.exit(4)
if mode=='timeout': time.sleep(10)
if args[1]=='show': print((root/'state').read_text())
elif mode=='failure': sys.exit(1)
else: (root/'state').write_text('enabled' if args[1]=='enable' else 'disabled')
"#,
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let timeout = Duration::from_millis(100);
        assert_eq!(read_with(&executable, timeout).await.enabled, Some(true));
        assert_eq!(
            set_with(&executable, false, timeout).await.enabled,
            Some(false)
        );
        assert_eq!(
            set_with(&executable, true, timeout).await.enabled,
            Some(true)
        );
        fs::write(temp.path().join("mode"), "failure").unwrap();
        let state = set_with(&executable, false, timeout).await;
        assert_eq!(state.enabled, Some(true));
        assert!(state.message.is_some());
        fs::write(temp.path().join("mode"), "missing").unwrap();
        assert!(read_with(&executable, timeout).await.enabled.is_none());
        fs::write(temp.path().join("mode"), "timeout").unwrap();
        let began = std::time::Instant::now();
        assert!(
            set_with(&executable, false, timeout)
                .await
                .message
                .is_some()
        );
        assert!(began.elapsed() < Duration::from_secs(1));
        let calls = fs::read_to_string(temp.path().join("calls")).unwrap();
        assert!(!calls.contains("--now") && !calls.contains("stop") && !calls.contains("logout"));
    }
}
