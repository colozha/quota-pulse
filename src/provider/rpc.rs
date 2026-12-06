use super::{Error, Result};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, Command},
    sync::{Mutex, mpsc, oneshot},
    task::JoinHandle,
};

pub struct Reply {
    pub value: Value,
    pub sequence: u64,
}

pub enum Notice {
    AuthUpdated,
    LoginCompleted { id: Option<String>, success: bool },
    Usage { value: Value, sequence: u64 },
    Disconnected(Error),
}

pub struct ProviderNotice {
    pub connection: u64,
    pub notice: Notice,
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Reply>>>>>;

pub struct Rpc {
    input: Arc<Mutex<ChildStdin>>,
    pending: Pending,
    child: Mutex<Child>,
    pid: AtomicU32,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
    tasks: Vec<JoinHandle<()>>,
    timeout: Duration,
}

impl Rpc {
    pub async fn start(
        executable: &Path,
        home: &Path,
        connection: u64,
        notices: mpsc::Sender<ProviderNotice>,
        timeout: Duration,
    ) -> Result<Self> {
        let mut command = Command::new(executable);
        if executable.is_absolute() {
            let mut paths = vec![
                executable
                    .parent()
                    .unwrap_or(Path::new("/usr/bin"))
                    .to_path_buf(),
            ];
            paths.extend(std::env::split_paths(
                &std::env::var_os("PATH").unwrap_or_default(),
            ));
            if let Ok(path) = std::env::join_paths(paths) {
                command.env("PATH", path);
            }
        }
        command
            .args([
                "app-server",
                "--listen",
                "stdio://",
                "-c",
                "model_provider=\"openai\"",
            ])
            .env("CODEX_HOME", home)
            .current_dir(
                home.parent()
                    .filter(|path| path.is_dir())
                    .unwrap_or(Path::new("/")),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .process_group(0);
        // Use the CLI's saved ChatGPT session, without API-key environment overrides.
        for key in std::env::vars_os().map(|(key, _)| key).filter(|key| {
            key.to_str()
                .is_some_and(|key| key.starts_with("CODEX_") && key != "CODEX_CA_CERTIFICATE")
        }) {
            command.env_remove(key);
        }
        for key in ["OPENAI_API_KEY", "OPENAI_BASE_URL", "OPENAI_ORGANIZATION"] {
            command.env_remove(key);
        }
        command.env("CODEX_HOME", home);
        let mut child = command.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::MissingCli
            } else {
                Error::Spawn
            }
        })?;
        let pid = child.id().ok_or(Error::Spawn)?;
        let input = Arc::new(Mutex::new(child.stdin.take().ok_or(Error::Spawn)?));
        let output = child.stdout.take().ok_or(Error::Spawn)?;
        let stderr = child.stderr.take().ok_or(Error::Spawn)?;
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));
        let (reader_pending, reader_closed, reader_input) =
            (pending.clone(), closed.clone(), input.clone());
        let reader = tokio::spawn(async move {
            let mut output = BufReader::new(output);
            let mut sequence = 0;
            let failure = loop {
                let mut bytes = Vec::new();
                match (&mut output)
                    .take(1024 * 1024 + 1)
                    .read_until(b'\n', &mut bytes)
                    .await
                {
                    Ok(0) | Err(_) => break Error::Transport,
                    Ok(_) if bytes.len() > 1024 * 1024 => break Error::Protocol,
                    Ok(_) => (),
                }
                let Ok(message) = serde_json::from_slice::<Value>(&bytes) else {
                    break Error::Protocol;
                };
                sequence += 1;
                if let Some(method) = message.get("method").and_then(Value::as_str) {
                    if let Some(id) = message.get("id") {
                        // The monitor never starts agent turns or grants tool execution.
                        let response = json!({"id": id, "error": {"code": -32601, "message": "Unsupported client method"}});
                        if write_message(&reader_input, &response).await.is_err() {
                            break Error::Transport;
                        }
                        continue;
                    }
                    let params = &message["params"];
                    let notice = match method {
                        "account/updated" => Some(Notice::AuthUpdated),
                        "account/login/completed" => Some(Notice::LoginCompleted {
                            id: params["loginId"].as_str().map(str::to_owned),
                            success: params["success"].as_bool().unwrap_or(false),
                        }),
                        "account/rateLimits/updated" => Some(Notice::Usage {
                            value: params.clone(),
                            sequence,
                        }),
                        _ => None,
                    };
                    if let Some(notice) = notice {
                        if notices
                            .send(ProviderNotice { connection, notice })
                            .await
                            .is_err()
                        {
                            break Error::Transport;
                        }
                    }
                } else if let Some(id) = message["id"].as_u64() {
                    if let Some(sender) = reader_pending.lock().await.remove(&id) {
                        let result = if let Some(error) = message.get("error") {
                            Err(classify_error(error))
                        } else if let Some(value) = message.get("result") {
                            Ok(Reply {
                                value: value.clone(),
                                sequence,
                            })
                        } else {
                            Err(Error::Protocol)
                        };
                        let _ = sender.send(result);
                    }
                } else {
                    break Error::Protocol;
                }
            };
            if !reader_closed.swap(true, Ordering::SeqCst) {
                for (_, sender) in reader_pending.lock().await.drain() {
                    let _ = sender.send(Err(failure.clone()));
                }
                let _ = notices
                    .send(ProviderNotice {
                        connection,
                        notice: Notice::Disconnected(failure),
                    })
                    .await;
            }
        });
        // Drain stderr without forwarding raw provider output (it can contain secrets).
        let drain = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut BufReader::new(stderr), &mut tokio::io::sink()).await;
        });
        Ok(Self {
            input,
            pending,
            child: Mutex::new(child),
            pid: AtomicU32::new(pid),
            next_id: AtomicU64::new(1),
            closed,
            tasks: vec![reader, drain],
            timeout,
        })
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Reply> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(Error::Transport);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(id, sender);
        let result = tokio::time::timeout(self.timeout, async {
            write_message(
                &self.input,
                &json!({"id": id, "method": method, "params": params}),
            )
            .await?;
            receiver.await.map_err(|_| Error::Transport)?
        })
        .await
        .unwrap_or(Err(Error::Timeout));
        self.pending.lock().await.remove(&id);
        result
    }

    pub async fn notify(&self, method: &str) -> Result<()> {
        tokio::time::timeout(
            self.timeout,
            write_message(&self.input, &json!({"method": method, "params": {}})),
        )
        .await
        .map_err(|_| Error::Timeout)?
    }

    pub async fn stop(&self) {
        self.closed.store(true, Ordering::SeqCst);
        for (_, sender) in self.pending.lock().await.drain() {
            let _ = sender.send(Err(Error::Transport));
        }
        let pid = self.pid.swap(0, Ordering::SeqCst);
        if pid == 0 {
            return;
        }
        signal_group(pid, libc::SIGTERM);
        let mut child = self.child.lock().await;
        if tokio::time::timeout(Duration::from_secs(2), child.wait())
            .await
            .is_err()
        {
            signal_group(pid, libc::SIGKILL);
            let _ = child.wait().await;
        }
        // A wrapper can exit before its descendants; ensure the whole owned group is gone.
        signal_group(pid, libc::SIGKILL);
        for task in &self.tasks {
            task.abort();
        }
    }
}

impl Drop for Rpc {
    fn drop(&mut self) {
        let pid = self.pid.load(Ordering::SeqCst);
        if pid != 0 {
            signal_group(pid, libc::SIGKILL);
        }
        for task in &self.tasks {
            task.abort();
        }
    }
}

fn signal_group(pid: u32, signal: i32) {
    // SAFETY: the child was created with process_group(0); only its owned group is targeted.
    unsafe {
        libc::kill(-(pid as i32), signal);
    }
}

async fn write_message(input: &Mutex<ChildStdin>, value: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec(value).map_err(|_| Error::Protocol)?;
    bytes.push(b'\n');
    let mut input = input.lock().await;
    input
        .write_all(&bytes)
        .await
        .map_err(|_| Error::Transport)?;
    input.flush().await.map_err(|_| Error::Transport)
}

pub fn classify_error(error: &Value) -> Error {
    let code = error["code"].as_i64().unwrap_or(-1);
    let message = error["message"].as_str().unwrap_or("").to_ascii_lowercase();
    // Inspect for classification only. Never return/log server-provided strings or data.
    if code == -32601 {
        Error::Incompatible
    } else if code == 401
        || message.contains("unauthorized")
        || message.contains("not authenticated")
        || message.contains("authentication required")
        || message.contains("token expired")
        || message.contains("refresh token")
        || message.contains("not logged in")
    {
        Error::AuthRequired
    } else if message.contains("network")
        || message.contains("connection")
        || message.contains("unavailable")
    {
        Error::Unavailable
    } else {
        Error::Rpc(code)
    }
}
