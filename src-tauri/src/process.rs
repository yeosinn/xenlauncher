use crate::presets::BuiltInvocation;
use serde::Serialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_ALL_ACCESS};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
pub struct TaskOutputEvent {
    pub task_id: String,
    pub stream: String,
    pub line: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct WarmProgressEvent {
    pub task_id: String,
    pub wave: Option<u32>,
    pub translated_so_far: u64,
    pub elapsed_secs: f64,
    pub done: bool,
    pub summary_line: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskFinishedEvent {
    pub task_id: String,
    pub kind: String,
    pub exit_code: i32,
    pub cancelled: bool,
    pub log_path: Option<String>,
}

struct SendJobHandle(isize);

impl Drop for SendJobHandle {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: valid Win32 Job Object handle owned solely by ActiveTask.
            unsafe {
                let _ = CloseHandle(HANDLE(self.0 as *mut _));
            }
        }
    }
}

pub struct ActiveTask {
    #[allow(dead_code)]
    pub task_id: String,
    pub kind: String,
    pub pid: Option<u32>,
    job: Option<SendJobHandle>,
    cancelled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveTaskStatus {
    pub busy: bool,
    pub kind: Option<String>,
    pub pid: Option<u32>,
    pub hung: bool,
}

#[derive(Default, Clone)]
pub struct ProcessManager {
    active: Arc<Mutex<Option<ActiveTask>>>,
}

impl ProcessManager {
    pub fn is_busy(&self) -> bool {
        self.active.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn active_status(&self) -> ActiveTaskStatus {
        let (kind, pid) = {
            let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
            match guard.as_ref() {
                Some(t) => (Some(t.kind.clone()), t.pid),
                None => (None, None),
            }
        };
        let hung = pid.is_some_and(crate::vram_monitor::is_process_window_hung);
        ActiveTaskStatus {
            busy: kind.is_some(),
            kind,
            pid,
            hung,
        }
    }

    pub fn cancel_active(&self) -> Result<bool, String> {
        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let Some(task) = guard.as_mut() else {
            return Ok(false);
        };
        task.cancelled = true;
        if let Some(job) = &task.job
            && job.0 != 0
        {
            // SAFETY: valid Job Object handle created for this child process tree.
            unsafe {
                TerminateJobObject(HANDLE(job.0 as *mut _), 1)
                    .map_err(|e| format!("No se pudo detener el proceso: {e}"))?;
            }
        }
        Ok(true)
    }
}

fn create_kill_on_close_job(pid: u32) -> Option<SendJobHandle> {
    // SAFETY: standard Win32 Job Object initialization bound to child PID.
    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .is_err()
        {
            let _ = CloseHandle(job);
            return None;
        }
        if let Ok(proc_handle) = OpenProcess(PROCESS_ALL_ACCESS, false, pid) {
            let assigned = AssignProcessToJobObject(job, proc_handle).is_ok();
            let _ = CloseHandle(proc_handle);
            if assigned {
                return Some(SendJobHandle(job.0 as isize));
            }
        }
        let _ = CloseHandle(job);
        None
    }
}

pub fn parse_warm_line(task_id: &str, line: &str) -> Option<WarmProgressEvent> {
    let trimmed = line.trim();
    if trimmed.starts_with("warm host") {
        let wave = trimmed
            .find("wave=")
            .and_then(|i| trimmed[i + 5..].split_whitespace().next())
            .and_then(|s| s.parse::<u32>().ok());
        return Some(WarmProgressEvent {
            task_id: task_id.to_owned(),
            wave,
            ..Default::default()
        });
    }
    if trimmed.starts_with("warm-up") && trimmed.contains("shaders so far") {
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        let count = parts.get(1).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let secs = trimmed
            .find("so far,")
            .and_then(|i| trimmed[i + 7..].split_whitespace().next())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        return Some(WarmProgressEvent {
            task_id: task_id.to_owned(),
            translated_so_far: count,
            elapsed_secs: secs,
            ..Default::default()
        });
    }
    if trimmed.starts_with("warm-up") && trimmed.contains("hashes asked") {
        let found_count = trimmed
            .find("found:")
            .and_then(|idx| trimmed[..idx].split_whitespace().last())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let secs = trimmed
            .rfind(" s ")
            .and_then(|idx| trimmed[..idx].split_whitespace().last())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        return Some(WarmProgressEvent {
            task_id: task_id.to_owned(),
            translated_so_far: found_count,
            elapsed_secs: secs,
            done: true,
            summary_line: Some(trimmed.to_owned()),
            ..Default::default()
        });
    }
    if trimmed.starts_with("pipelines") && trimmed.contains("recipes:") {
        return Some(WarmProgressEvent {
            task_id: task_id.to_owned(),
            done: true,
            summary_line: Some(trimmed.to_owned()),
            ..Default::default()
        });
    }
    // cool_fox `victory shaders`: "1000 shaders in the cache, 2 s" or "26000 shaders in the cache, 14 do not translate, 32 s"
    if trimmed.contains("shaders in the cache,") {
        let count = trimmed
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let secs = trimmed
            .rsplit(',')
            .next()
            .and_then(|tail| tail.split_whitespace().next())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let done = trimmed.contains("do not translate");
        return Some(WarmProgressEvent {
            task_id: task_id.to_owned(),
            translated_so_far: count,
            elapsed_secs: secs,
            done,
            summary_line: done.then(|| trimmed.to_owned()),
            ..Default::default()
        });
    }
    // cool_fox `victory warm`: "1000 of 1833, 12 s" or "1833 made in 45 s (...)"
    if trimmed.contains(" of ") && trimmed.ends_with(" s") {
        let mut parts = trimmed.split_whitespace();
        if let (Some(c), Some("of"), Some(_tot), Some(sec_s)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
            && let Ok(count) = c.parse::<u64>()
        {
            let secs = sec_s.trim_end_matches(',').parse::<f64>().unwrap_or(0.0);
            return Some(WarmProgressEvent {
                task_id: task_id.to_owned(),
                translated_so_far: count,
                elapsed_secs: secs,
                ..Default::default()
            });
        }
    }
    if trimmed.contains(" made in ") {
        let count = trimmed
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        return Some(WarmProgressEvent {
            task_id: task_id.to_owned(),
            translated_so_far: count,
            done: true,
            summary_line: Some(trimmed.to_owned()),
            ..Default::default()
        });
    }
    None
}

/// Passively guards `cache/pipelines/early-pipelines.txt` against truncation when running
/// older external forks during `--precompile`: restores only if non-empty before and zero-length after.
struct EarlyListGuard {
    path: PathBuf,
    backup: Option<Vec<u8>>,
}

impl EarlyListGuard {
    fn capture(cache_dir: &str) -> Self {
        let path = Path::new(cache_dir).join("pipelines").join("early-pipelines.txt");
        let backup = fs::read(&path).ok().filter(|b| !b.is_empty());
        Self { path, backup }
    }

    fn restore_if_wiped(&self) {
        let Some(prev) = &self.backup else {
            return;
        };
        let wiped = fs::read(&self.path)
            .map(|now| now.is_empty())
            .unwrap_or(false);
        if wiped {
            let _ = fs::write(&self.path, prev);
        }
    }
}

pub async fn run_invocation(
    app: AppHandle,
    manager: ProcessManager,
    task_id: String,
    kind: String,
    inv: BuiltInvocation,
    log_path: Option<PathBuf>,
    guard_early_list_cache: Option<String>,
    hide_console: bool,
) -> Result<(), String> {
    if manager.is_busy() {
        return Err("Ya hay un proceso de Victory en ejecucion".into());
    }

    let early_guard = guard_early_list_cache.as_deref().map(EarlyListGuard::capture);

    let mut log_file = match &log_path {
        Some(p) => {
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Error creando carpeta de logs {}: {e}", parent.display()))?;
            }
            Some(Arc::new(Mutex::new(
                File::create(p).map_err(|e| format!("No se pudo crear {}: {e}", p.display()))?,
            )))
        }
        None => None,
    };

    let mut cmd = Command::new(&inv.exe_path);
    cmd.args(&inv.args)
        .current_dir(&inv.working_dir)
        .env("NO_COLOR", "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    for k in &inv.removed_env {
        cmd.env_remove(k);
    }
    for (k, v) in &inv.env {
        cmd.env(k, v);
    }
    if hide_console {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo iniciar {}: {e}", inv.exe_path))?;

    let pid = child.id();
    let job = pid.and_then(create_kill_on_close_job);
    {
        let mut active = manager.active.lock().unwrap_or_else(|e| e.into_inner());
        *active = Some(ActiveTask {
            task_id: task_id.clone(),
            kind: kind.clone(),
            pid,
            job,
            cancelled: false,
        });
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let spawn_pump = |stream_name: &'static str,
                      reader: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>,
                      app_c: AppHandle,
                      task_c: String,
                      kind_c: String,
                      log_c: Option<Arc<Mutex<File>>>| {
        tokio::spawn(async move {
            let Some(reader) = reader else {
                return;
            };
            let mut lines = BufReader::new(reader).lines();
            while let Ok(Some(raw_line)) = lines.next_line().await {
                let line = crate::log_parser::strip_ansi(&raw_line);
                if let Some(lf) = &log_c
                    && let Ok(mut f) = lf.lock()
                {
                    let _ = writeln!(f, "{line}");
                }
                if kind_c == "warm"
                    && let Some(ev) = parse_warm_line(&task_c, &line)
                {
                    let _ = app_c.emit("victory-warm-progress", ev);
                }
                let _ = app_c.emit(
                    "victory-output",
                    TaskOutputEvent {
                        task_id: task_c.clone(),
                        stream: stream_name.to_owned(),
                        line,
                    },
                );
            }
        })
    };

    let t_out = spawn_pump(
        "stdout",
        stdout.map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        app.clone(),
        task_id.clone(),
        kind.clone(),
        log_file.clone(),
    );
    let t_err = spawn_pump(
        "stderr",
        stderr.map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        app.clone(),
        task_id.clone(),
        kind.clone(),
        log_file.take(),
    );

    let status = child.wait().await.map_err(|e| format!("Error esperando proceso: {e}"))?;
    let _ = t_out.await;
    let _ = t_err.await;

    let cancelled = {
        let mut active = manager.active.lock().unwrap_or_else(|e| e.into_inner());
        active.take().is_some_and(|t| t.cancelled)
    };

    if let Some(g) = early_guard {
        g.restore_if_wiped();
    }

    let code = status.code().unwrap_or(if cancelled { -1 } else { 1 });
    let _ = app.emit(
        "victory-task-finished",
        TaskFinishedEvent {
            task_id,
            kind,
            exit_code: code,
            cancelled,
            log_path: log_path.map(|p| p.to_string_lossy().into_owned()),
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_warm_progress_and_preserves_nonempty_early_list() {
        let ev1 = parse_warm_line("t1", "warm host    wave=32 view_limit=999999 group_sync=1").unwrap();
        assert_eq!(ev1.wave, Some(32));

        let ev2 = parse_warm_line("t1", "warm-up      17000 shaders so far, 104 s").unwrap();
        assert_eq!(ev2.translated_so_far, 17000);
        assert!((ev2.elapsed_secs - 104.0).abs() < 0.01);

        let dir = tempfile::tempdir().unwrap();
        let pipelines = dir.path().join("pipelines");
        fs::create_dir_all(&pipelines).unwrap();
        let early = pipelines.join("early-pipelines.txt");
        fs::write(&early, b"abc\ndef\n").unwrap();
        let guard = EarlyListGuard::capture(dir.path().to_str().unwrap());
        fs::write(&early, b"").unwrap();
        guard.restore_if_wiped();
        assert_eq!(fs::read_to_string(&early).unwrap(), "abc\ndef\n");
    }

    #[test]
    fn parses_cool_fox_shader_and_pipeline_progress_lines() {
        let shaders = parse_warm_line("t2", "  1024 shaders in the cache, 3.1 s").unwrap();
        assert_eq!(shaders.translated_so_far, 1024);
        assert!((shaders.elapsed_secs - 3.1).abs() < 0.01);

        let pipelines = parse_warm_line("t2", "  50 of 400, 12.3 s").unwrap();
        assert_eq!(pipelines.translated_so_far, 50);
        assert!((pipelines.elapsed_secs - 12.3).abs() < 0.01);
        assert!(!pipelines.done);
    }
}
