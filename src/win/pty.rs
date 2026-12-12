//! Runs the shell inside a ConPTY (the pseudo console built into Windows 10+).

use crate::shell::{ShellSpec, common_env};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::path::PathBuf;

pub struct Pty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

/// Start where mittens was launched from, unless that's just the Start menu or
/// Explorer (System32 / the exe's own folder): then start in the user's home.
fn start_dir() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from));
    let windows_dir = std::env::var_os("SystemRoot").map(PathBuf::from);
    let boring = cwd.as_ref().is_none_or(|c| {
        Some(c) == exe_dir.as_ref() || windows_dir.as_ref().is_some_and(|w| c.starts_with(w))
    });
    if boring {
        std::env::var_os("USERPROFILE").map(PathBuf::from).or(cwd)
    } else {
        cwd
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl crate::session::Child for Pty {
    fn write(&mut self, bytes: &[u8]) {
        Pty::write(self, bytes)
    }
    fn kill(&mut self) {
        Pty::kill(self)
    }
}

impl Pty {
    /// Start `spec`. `on_output` runs on a reader thread for every chunk the
    /// shell prints; `on_exit` runs once when the shell process ends.
    pub fn spawn(
        spec: &ShellSpec,
        cols: u16,
        rows: u16,
        mut on_output: impl FnMut(Vec<u8>) + Send + 'static,
        on_exit: impl FnOnce(u32) + Send + 'static,
    ) -> Result<Pty, String> {
        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(|e| e.to_string())?;

        let mut cmd = CommandBuilder::new(&spec.program);
        cmd.args(&spec.args);
        for (k, v) in common_env() {
            cmd.env(k, v);
        }
        for k in &spec.env_remove {
            cmd.env_remove(k);
        }
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        if let Some(dir) = spec.cwd.clone().or_else(start_dir) {
            cmd.cwd(dir);
        }

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("could not start {}: {e}", spec.program.display()))?;
        // The child has its own handles now; ours would keep the console alive.
        drop(pair.slave);

        let killer = child.clone_killer();
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

        std::thread::Builder::new()
            .name("pty-reader".into())
            .spawn(move || {
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => on_output(buf[..n].to_vec()),
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        // ConPTY doesn't close the output pipe when the shell exits, so wait
        // on the process itself to know when to close the window.
        std::thread::Builder::new()
            .name("pty-wait".into())
            .spawn(move || {
                let code = child.wait().map(|s| s.exit_code()).unwrap_or(1);
                on_exit(code);
            })
            .map_err(|e| e.to_string())?;

        Ok(Pty {
            master: pair.master,
            writer,
            killer,
        })
    }

    pub fn write(&mut self, bytes: &[u8]) {
        if self.writer.write_all(bytes).is_ok() {
            let _ = self.writer.flush();
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.master.resize(size(cols, rows));
    }

    pub fn kill(&mut self) {
        let _ = self.killer.kill();
    }
}
