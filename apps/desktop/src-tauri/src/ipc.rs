//! Local-only `AF_UNIX` IPC server and client for `--toggle` hotkey triggers (Wayland/X11).

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use platform::HotkeyEvent;

#[cfg(unix)]
mod imp {
    use std::fs;
    use std::io::{ErrorKind, Read, Write};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use platform::HotkeyEvent;

    const MAX_IPC_LINE_BYTES: u64 = 64;

    /// Guard managing the lifetime and cleanup of the local `0600` Unix IPC socket.
    pub struct IpcServerGuard {
        socket_path: PathBuf,
        stop: Arc<AtomicBool>,
        worker: Option<JoinHandle<()>>,
    }

    impl Drop for IpcServerGuard {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
            let _ = fs::remove_file(&self.socket_path);
        }
    }

    /// Resolve the local socket path (`$XDG_RUNTIME_DIR/push2text.sock` or `/tmp/push2text-<user>/push2text.sock`).
    pub fn default_socket_path() -> PathBuf {
        if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
            let trimmed = runtime_dir.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("push2text.sock");
            }
        }

        let raw_user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_else(|_| "user".to_string());
        let safe_user: String = raw_user
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let suffix = if safe_user.is_empty() {
            "user"
        } else {
            &safe_user
        };

        std::env::temp_dir()
            .join(format!("push2text-{suffix}"))
            .join("push2text.sock")
    }

    /// Send a `"toggle\n"` trigger to a running Push2Text instance over the local Unix socket.
    pub fn send_toggle_to(path: &Path) -> Result<(), String> {
        let mut stream = UnixStream::connect(path).map_err(|e| {
            format!(
                "Push2Text is not running (socket {} unavailable): {e}",
                path.display()
            )
        })?;

        let timeout = Some(Duration::from_secs(2));
        let _ = stream.set_read_timeout(timeout);
        let _ = stream.set_write_timeout(timeout);

        stream
            .write_all(b"toggle\n")
            .map_err(|e| format!("failed to write to IPC socket: {e}"))?;
        let _ = stream.flush();

        let mut buf = Vec::with_capacity(64);
        stream
            .take(MAX_IPC_LINE_BYTES)
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed to read IPC reply: {e}"))?;

        let reply = String::from_utf8_lossy(&buf);
        if reply.trim() == "ok" {
            Ok(())
        } else {
            Err(format!("unexpected IPC reply: {}", reply.trim()))
        }
    }

    /// Start the local `0600` Unix socket listener dispatching `--toggle` events to `hotkey_tx`.
    pub fn start_ipc_server(
        socket_path: PathBuf,
        hotkey_tx: mpsc::Sender<HotkeyEvent>,
    ) -> Result<IpcServerGuard, String> {
        if let Some(parent) = socket_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create IPC socket dir failed: {e}"))?;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }

        if socket_path.exists() {
            if UnixStream::connect(&socket_path).is_ok() {
                return Err(format!(
                    "another Push2Text instance is already listening on {}",
                    socket_path.display()
                ));
            }
            fs::remove_file(&socket_path)
                .map_err(|e| format!("failed to remove stale socket: {e}"))?;
        }

        let listener = UnixListener::bind(&socket_path)
            .map_err(|e| format!("failed to bind IPC socket {}: {e}", socket_path.display()))?;
        fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("chmod 0600 on IPC socket failed: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("set_nonblocking failed on IPC socket: {e}"))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);

        let worker = thread::Builder::new()
            .name("push2text-ipc".to_string())
            .spawn(move || {
                while !stop_clone.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _addr)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));

                            let mut buf = [0u8; 64];
                            let n = stream.read(&mut buf).unwrap_or(0);
                            let cmd = String::from_utf8_lossy(&buf[..n]);
                            if cmd.trim() == "toggle" {
                                let _ = hotkey_tx.send(HotkeyEvent::ToggleRecording);
                                let _ = stream.write_all(b"ok\n");
                            } else {
                                let _ = stream.write_all(b"err\n");
                            }
                        }
                        Err(err) if err.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(40));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to spawn IPC thread: {e}"))?;

        Ok(IpcServerGuard {
            socket_path,
            stop,
            worker: Some(worker),
        })
    }
}

#[cfg(not(unix))]
mod imp {
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;

    use platform::HotkeyEvent;

    pub struct IpcServerGuard;

    pub fn default_socket_path() -> PathBuf {
        std::env::temp_dir().join("push2text.sock")
    }

    pub fn send_toggle_to(_path: &Path) -> Result<(), String> {
        Err("Unix socket IPC is only supported on Unix systems".to_string())
    }

    pub fn start_ipc_server(
        _socket_path: PathBuf,
        _hotkey_tx: mpsc::Sender<HotkeyEvent>,
    ) -> Result<IpcServerGuard, String> {
        Ok(IpcServerGuard)
    }
}

pub use imp::IpcServerGuard;

pub fn default_socket_path() -> PathBuf {
    imp::default_socket_path()
}

pub fn send_toggle_to(path: &Path) -> Result<(), String> {
    imp::send_toggle_to(path)
}

pub fn start_ipc_server(
    socket_path: PathBuf,
    hotkey_tx: mpsc::Sender<HotkeyEvent>,
) -> Result<IpcServerGuard, String> {
    imp::start_ipc_server(socket_path, hotkey_tx)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn temp_sock_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("push2text-ipc-test-{label}-{nanos}"))
            .join("push2text.sock")
    }

    #[test]
    fn ipc_server_sends_toggle_and_enforces_0600_and_cleans_up() {
        let sock = temp_sock_path("live");
        let parent = sock.parent().unwrap().to_path_buf();
        let (tx, rx) = mpsc::channel();

        let guard = start_ipc_server(sock.clone(), tx).expect("IPC server should start");
        let mode = std::fs::metadata(&sock)
            .expect("socket should exist")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        send_toggle_to(&sock).expect("toggle should succeed");
        let ev = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("expected ToggleRecording event");
        assert_eq!(ev, HotkeyEvent::ToggleRecording);

        drop(guard);
        assert!(!sock.exists(), "socket file should be removed on drop");
        let _ = std::fs::remove_dir_all(parent);
    }

    #[test]
    fn ipc_server_replaces_stale_socket_file() {
        let sock = temp_sock_path("stale");
        let parent = sock.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&parent).unwrap();
        std::fs::write(&sock, b"stale").unwrap();

        let (tx, rx) = mpsc::channel();
        let guard = start_ipc_server(sock.clone(), tx).expect("stale socket should be replaced");
        send_toggle_to(&sock).expect("toggle should work after stale cleanup");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            HotkeyEvent::ToggleRecording
        );

        drop(guard);
        let _ = std::fs::remove_dir_all(parent);
    }
}
