use std::{
    io::Read,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

/// 后台子进程执行错误
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessError {
    NotFound,
    Failed,
    Timeout,
}

/// 命令执行捕获结果
#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
}

/// 为跨平台后台子进程配置无弹窗与完整 PATH 环境
pub fn configure_background_command(command: &mut Command) {
    command.stdin(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(not(windows))]
    {
        // macOS / Linux 从桌面启动器拉起时可能缺少用户 Shell PATH，显式补全常见 CLI 目录。
        let mut entries: Vec<String> = Vec::new();
        if let Some(home) = dirs::home_dir() {
            for rel in [".gemini/bin", ".local/bin", ".volta/bin", ".npm-global/bin"] {
                entries.push(home.join(rel).to_string_lossy().into_owned());
            }
        }
        for sys in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
            entries.push(sys.to_string());
        }
        if let Ok(existing) = std::env::var("PATH") {
            for part in existing.split(':').filter(|part| !part.is_empty()) {
                let text = part.to_string();
                if !entries.contains(&text) {
                    entries.push(text);
                }
            }
        }
        command.env("PATH", entries.join(":"));
    }
}

/// 带超时与输出上限（512KB）的静默子进程执行器
pub fn run_command_with_timeout(
    executable: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandOutput, ProcessError> {
    let mut command = Command::new(executable);
    command.args(args);
    configure_background_command(&mut command);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = command.spawn().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
            ProcessError::NotFound
        }
        _ => ProcessError::Failed,
    })?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let (sender, receiver) = mpsc::channel();

    // 在独立线程中并发排空 stdout/stderr，避免子进程因管道缓冲区写满而死锁。
    let reader_handle = std::thread::spawn(move || {
        let stdout = read_pipe(stdout_pipe);
        let stderr = read_pipe(stderr_pipe);
        (stdout, stderr)
    });

    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let (stdout, stderr) = reader_handle.join().unwrap_or_default();
                let _ = sender.send(());
                let _ = receiver.try_recv();
                return Ok(CommandOutput {
                    stdout,
                    stderr,
                    success: status.success(),
                });
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ProcessError::Timeout);
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProcessError::Failed);
            }
        }
    }
}

fn read_pipe<R: Read>(pipe: Option<R>) -> String {
    let Some(pipe) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = pipe.take(512 * 1024).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}
