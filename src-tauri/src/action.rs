use crate::config::{parse_cursor_output, Action, CursorPoint};
use crate::logger::log_path;
use crate::log_info;
use std::fs::OpenOptions;
use std::io::{Read, Result as IoResult};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;
use wait_timeout::ChildExt;

const CURSOR_COMMAND_TIMEOUT: Duration = Duration::from_millis(400);

/// Build the platform shell command used by `run` and `cursor_command`.
///
/// Unix (Linux/macOS): `sh -c <script>`.
/// Windows: `powershell -NoProfile -Command <script>`.
#[cfg(unix)]
pub fn shell_command(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.arg("-c").arg(script);
    command
}

#[cfg(windows)]
pub fn shell_command(script: &str) -> Command {
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-Command", script]);
    command
}

/// Execute one configured action. `run`/`app`/`url` are started in the background;
/// this function returns as soon as spawning has succeeded.
pub fn execute_action(action: &Action, workdir: &Path) -> Result<(), String> {
    match action {
        Action::Run(script) => {
            let command = shell_command(script);
            let pid = spawn_detached(command, workdir).map_err(|e| format!("run '{script}': {e}"))?;
            log_info!("started run action (pid {pid}): {script}");
            Ok(())
        }
        Action::App(app) => spawn_app(app, workdir),
        Action::Url(url) => {
            open::that_detached(url).map_err(|e| format!("url '{url}': {e}"))?;
            log_info!("opened url: {url}");
            Ok(())
        }
    }
}

#[cfg(target_os = "linux")]
fn spawn_app(app: &str, workdir: &Path) -> Result<(), String> {
    let command = Command::new(app);
    let pid = spawn_detached(command, workdir).map_err(|e| format!("app '{app}': {e}"))?;
    log_info!("started app (pid {pid}): {app}");
    Ok(())
}

#[cfg(target_os = "macos")]
fn spawn_app(app: &str, workdir: &Path) -> Result<(), String> {
    let mut command = Command::new("open");
    command.arg("-a").arg(app);
    let pid = spawn_detached(command, workdir).map_err(|e| format!("app '{app}': {e}"))?;
    log_info!("started app via open -a (pid {pid}): {app}");
    Ok(())
}

#[cfg(windows)]
fn spawn_app(app: &str, workdir: &Path) -> Result<(), String> {
    let _ = workdir;
    // ShellExecuteW underneath, matching Explorer's "start" behaviour.
    open::that_detached(app).map_err(|e| format!("app '{app}': {e}"))?;
    log_info!("started app via ShellExecute: {app}");
    Ok(())
}

fn spawn_detached(mut command: Command, workdir: &Path) -> IoResult<u32> {
    command
        .current_dir(workdir)
        .stdin(Stdio::null());
    let (stdout, stderr) = child_log_stdio();
    command.stdout(stdout).stderr(stderr);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Put the child in its own process group so a terminal Ctrl+C for the
        // launcher does not take the spawned action down with it.
        command.process_group(0);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }

    let mut child = command.spawn()?;
    let pid = child.id();
    let _ = thread::Builder::new()
        .name("rotary-reaper".to_string())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(pid)
}

fn child_log_stdio() -> (Stdio, Stdio) {
    let path = log_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => match file.try_clone() {
            Ok(clone) => (Stdio::from(file), Stdio::from(clone)),
            Err(_) => (Stdio::null(), Stdio::null()),
        },
        Err(_) => (Stdio::null(), Stdio::null()),
    }
}

/// Run `general.cursor_command`, with a short timeout so a broken external
/// command cannot stall the launcher indefinitely.
pub fn run_cursor_command(command: &str, workdir: &Path) -> Result<CursorPoint, String> {
    let mut cmd = shell_command(command);
    cmd.current_dir(workdir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot spawn cursor_command '{command}': {e}"))?;

    let status = child
        .wait_timeout(CURSOR_COMMAND_TIMEOUT)
        .map_err(|e| format!("cursor_command '{command}' failed: {e}"))?;

    let mut output = match status {
        Some(status) => {
            let stdout = read_pipe(child.stdout.take());
            let stderr = read_pipe(child.stderr.take());
            if !status.success() {
                return Err(format!(
                    "cursor_command '{command}' exited with {status}: {}",
                    String::from_utf8_lossy(&stderr).trim()
                ));
            }
            stdout
        }
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "cursor_command '{command}' timed out after {}ms",
                CURSOR_COMMAND_TIMEOUT.as_millis()
            ));
        }
    };
    output.push(b'\n');
    let text = String::from_utf8_lossy(&output);
    parse_cursor_output(&text)
}

fn read_pipe<R: Read>(pipe: Option<R>) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        let _ = pipe.read_to_end(&mut bytes);
    }
    bytes
}

/// Kill a `Child` that is no longer needed, ignoring errors. Kept for tests.
#[allow(dead_code)]
fn kill_child(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Action;
    use std::time::Instant;

    fn wait_for_file(path: &Path) {
        for _ in 0..100 {
            if path.exists() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("file was not created: {}", path.display());
    }

    #[test]
    fn run_action_uses_config_dir_as_workdir_and_does_not_block() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("marker.txt");
        let started = Instant::now();
        execute_action(
            &Action::Run(format!("printf 'rotary-ok' > {}", marker.display())),
            dir.path(),
        )
        .unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "spawning should return quickly"
        );
        wait_for_file(&marker);
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "rotary-ok");
    }

    #[test]
    fn run_action_is_detached_from_child_wait() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("slow.txt");
        let started = Instant::now();
        execute_action(
            &Action::Run(format!(
                "sleep 0.4; printf done > {}",
                marker.display()
            )),
            dir.path(),
        )
        .unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(!marker.exists(), "spawn should not wait for the shell command");
        wait_for_file(&marker);
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "done");
    }

    #[test]
    fn cursor_command_parses_json() {
        let dir = tempfile::tempdir().unwrap();
        let point = run_cursor_command(
            r#"printf '{"x":12.5,"y":34,"monitor":"eDP-1"}'"#,
            dir.path(),
        )
        .unwrap();
        assert_eq!(point.x, 12.5);
        assert_eq!(point.y, 34.0);
        assert_eq!(point.monitor.as_deref(), Some("eDP-1"));
    }

    #[test]
    fn cursor_command_reports_nonzero_and_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let err = run_cursor_command("exit 7", dir.path()).unwrap_err();
        assert!(err.contains("exited with"));
        let started = Instant::now();
        let err = run_cursor_command("sleep 5", dir.path()).unwrap_err();
        assert!(err.contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn shell_command_uses_sh_on_unix() {
        let command = shell_command("echo hi");
        let debug = format!("{command:?}");
        #[cfg(unix)]
        assert!(debug.contains("\"sh\""));
        #[cfg(windows)]
        assert!(debug.contains("powershell"));
    }
}
