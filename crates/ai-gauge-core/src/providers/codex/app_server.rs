use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

use ai_gauge_os::{cli_resolver, process::configure_background_command};
use serde_json::Value;
use thiserror::Error;

use super::protocol;

#[derive(Debug, Error)]
pub enum AppServerError {
    #[error("codex_not_found")]
    CommandNotFound,
    #[error("app_server_error")]
    AppServer,
}

pub struct CodexAppServer {
    child: Child,
    stdin: ChildStdin,
    responses: Receiver<Value>,
    next_id: u64,
}

impl CodexAppServer {
    pub fn start(command: &str) -> Result<Self, AppServerError> {
        let mut last_error = None;
        let mut child = None;
        for candidate in cli_resolver::codex_command_candidates(command) {
            match spawn_app_server(&candidate) {
                Ok(process) => {
                    child = Some(process);
                    break;
                }
                Err(error) => last_error = Some(error),
            }
        }

        let mut child =
            child.ok_or_else(|| last_error.unwrap_or(AppServerError::CommandNotFound))?;
        let stdin = child.stdin.take().ok_or(AppServerError::AppServer)?;
        let stdout = child.stdout.take().ok_or(AppServerError::AppServer)?;
        let (sender, responses) = mpsc::channel();

        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    let _ = sender.send(value);
                }
            }
        });

        Ok(Self {
            child,
            stdin,
            responses,
            next_id: 1,
        })
    }

    pub fn initialize(&mut self) -> Result<(), AppServerError> {
        let id = self.next_id();
        self.send(&protocol::initialize_request(id))?;
        self.read_response(id)?;
        self.send(&protocol::initialized_notification())
    }

    pub fn request(&mut self, method: &str) -> Result<Value, AppServerError> {
        let id = self.next_id();
        self.send(&protocol::method_request(id, method))?;
        self.read_response(id)
    }

    fn send(&mut self, value: &Value) -> Result<(), AppServerError> {
        let text = serde_json::to_string(value).map_err(|_| AppServerError::AppServer)?;
        self.stdin
            .write_all(text.as_bytes())
            .and_then(|_| self.stdin.write_all(b"\n"))
            .and_then(|_| self.stdin.flush())
            .map_err(|_| AppServerError::AppServer)
    }

    fn read_response(&self, id: u64) -> Result<Value, AppServerError> {
        loop {
            let value = self
                .responses
                .recv_timeout(Duration::from_secs(8))
                .map_err(|_| AppServerError::AppServer)?;
            if value.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if value.get("error").is_some() {
                return Err(AppServerError::AppServer);
            }
            return Ok(value);
        }
    }

    fn next_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

fn spawn_app_server(executable: &str) -> Result<Child, AppServerError> {
    let mut command = Command::new(executable);
    command.arg("app-server");
    configure_background_command(&mut command);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    command.spawn().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
            AppServerError::CommandNotFound
        }
        _ => AppServerError::AppServer,
    })
}

impl Drop for CodexAppServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
