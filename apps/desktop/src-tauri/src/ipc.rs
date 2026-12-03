//! Local-only IPC server/client (`AF_UNIX` on Unix, local `\\.\pipe\...` on Windows)
//! and single-instance process guard.

use std::path::{Path, PathBuf};

/// Commands accepted over the local-only IPC channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcCommand {
    Toggle,
    ShowMainWindow,
}

#[cfg(unix)]
mod imp {
    use std::fs;
    use std::io::{ErrorKind, Read, Write};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use super::IpcCommand;

    const MAX_IPC_LINE_BYTES: u64 = 64;

    /// Guard keeping ownership of the single-instance lock for the process lifetime.
    pub struct SingleInstanceGuard;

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

    fn send_command_to(path: &Path, cmd: &str) -> Result<(), String> {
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
            .write_all(format!("{cmd}\n").as_bytes())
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

    /// Send a `"toggle\n"` trigger to a running Push2Text instance over the local Unix socket.
    pub fn send_toggle_to(path: &Path) -> Result<(), String> {
        send_command_to(path, "toggle")
    }

    /// Send a `"show\n"` command to focus an already running Push2Text main window.
    pub fn send_show_to(path: &Path) -> Result<(), String> {
        send_command_to(path, "show")
    }

    /// Ensure only one Push2Text instance runs; if one is active, ask it to show its window.
    pub fn acquire_single_instance() -> Result<Option<SingleInstanceGuard>, String> {
        if send_show_to(&default_socket_path()).is_ok() {
            return Ok(None);
        }
        Ok(Some(SingleInstanceGuard))
    }

    /// Start the local `0600` Unix socket listener dispatching commands to `on_command`.
    pub fn start_ipc_server(
        socket_path: PathBuf,
        on_command: impl Fn(IpcCommand) + Send + 'static,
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
                            match cmd.trim() {
                                "toggle" => {
                                    on_command(IpcCommand::Toggle);
                                    let _ = stream.write_all(b"ok\n");
                                }
                                "show" => {
                                    on_command(IpcCommand::ShowMainWindow);
                                    let _ = stream.write_all(b"ok\n");
                                }
                                _ => {
                                    let _ = stream.write_all(b"err\n");
                                }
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

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use super::IpcCommand;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const ERROR_PIPE_CONNECTED: u32 = 535;
    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
    const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
    const PIPE_WAIT: u32 = 0x0000_0000;
    const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
    const INVALID_HANDLE_VALUE: *mut c_void = (-1isize) as *mut c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *const c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
        fn CreateNamedPipeW(
            lp_name: *const u16,
            dw_open_mode: u32,
            dw_pipe_mode: u32,
            n_max_instances: u32,
            n_out_buffer_size: u32,
            n_in_buffer_size: u32,
            n_default_time_out: u32,
            lp_security_attributes: *const c_void,
        ) -> *mut c_void;
        fn ConnectNamedPipe(h_named_pipe: *mut c_void, lp_overlapped: *mut c_void) -> i32;
        fn DisconnectNamedPipe(h_named_pipe: *mut c_void) -> i32;
        fn FlushFileBuffers(h_file: *mut c_void) -> i32;
        fn ReadFile(
            h_file: *mut c_void,
            lp_buffer: *mut u8,
            n_number_of_bytes_to_read: u32,
            lp_number_of_bytes_read: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;
        fn WriteFile(
            h_file: *mut c_void,
            lp_buffer: *const u8,
            n_number_of_bytes_to_write: u32,
            lp_number_of_bytes_written: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *const c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: *mut c_void,
        ) -> *mut c_void;
        fn WaitNamedPipeW(lp_named_pipe_name: *const u16, n_time_out: u32) -> i32;
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn default_pipe_name() -> String {
        let raw_user = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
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
        format!(r"\\.\pipe\push2text-desktop-{suffix}")
    }

    /// Guard owning the named Win32 single-instance mutex for the process lifetime.
    pub struct SingleInstanceGuard {
        handle: *mut c_void,
    }

    // SAFETY: Win32 mutex handles can be transferred across threads and closed via `CloseHandle`.
    unsafe impl Send for SingleInstanceGuard {}

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
                // SAFETY: `self.handle` was returned by `CreateMutexW` and is closed once on drop.
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
                self.handle = std::ptr::null_mut();
            }
        }
    }

    /// Guard managing the local Windows named-pipe IPC listener thread.
    pub struct IpcServerGuard {
        pipe_name: String,
        stop: Arc<AtomicBool>,
        worker: Option<JoinHandle<()>>,
    }

    impl Drop for IpcServerGuard {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            let _ = send_command_to_pipe(&self.pipe_name, "noop");
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
        }
    }

    pub fn default_socket_path() -> PathBuf {
        PathBuf::from(default_pipe_name())
    }

    fn send_command_to_pipe(pipe_name: &str, cmd: &str) -> Result<(), String> {
        let pipe_w = to_wide_null(pipe_name);
        // SAFETY: `pipe_w` is a valid null-terminated UTF-16 pipe name.
        unsafe {
            let _ = WaitNamedPipeW(pipe_w.as_ptr(), 500);
        }

        // SAFETY: Opens a local named-pipe client handle with read/write access.
        let handle = unsafe {
            CreateFileW(
                pipe_w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            // SAFETY: Queries the Win32 error code for the failed `CreateFileW` call above.
            let err = unsafe { GetLastError() };
            return Err(format!(
                "Push2Text is not running (pipe {pipe_name} unavailable, error {err})"
            ));
        }

        struct HandleGuard(*mut c_void);
        impl Drop for HandleGuard {
            fn drop(&mut self) {
                // SAFETY: Closes the valid client pipe handle opened above.
                unsafe {
                    let _ = CloseHandle(self.handle_ptr());
                }
            }
        }
        impl HandleGuard {
            fn handle_ptr(&self) -> *mut c_void {
                self.0
            }
        }
        let _guard = HandleGuard(handle);

        let msg = format!("{cmd}\n");
        let bytes = msg.as_bytes();
        let mut written: u32 = 0;
        // SAFETY: `bytes` and `written` are valid for the duration of `WriteFile`.
        let write_ok = unsafe {
            WriteFile(
                handle,
                bytes.as_ptr(),
                bytes.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if write_ok == 0 {
            // SAFETY: Queries the Win32 error code for the failed `WriteFile` call.
            let err = unsafe { GetLastError() };
            return Err(format!("failed to write to IPC pipe (error {err})"));
        }
        // SAFETY: Flushes buffered bytes on the valid client pipe handle.
        unsafe {
            let _ = FlushFileBuffers(handle);
        }

        let mut buf = [0u8; 64];
        let mut read_bytes: u32 = 0;
        // SAFETY: `buf` and `read_bytes` are valid for the duration of `ReadFile`.
        let read_ok = unsafe {
            ReadFile(
                handle,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut read_bytes,
                std::ptr::null_mut(),
            )
        };
        if read_ok == 0 {
            // SAFETY: Queries the Win32 error code for the failed `ReadFile` call.
            let err = unsafe { GetLastError() };
            return Err(format!("failed to read IPC pipe reply (error {err})"));
        }

        let reply = String::from_utf8_lossy(&buf[..read_bytes as usize]);
        if reply.trim() == "ok" {
            Ok(())
        } else {
            Err(format!("unexpected IPC reply: {}", reply.trim()))
        }
    }

    pub fn send_toggle_to(_path: &Path) -> Result<(), String> {
        send_command_to_pipe(&default_pipe_name(), "toggle")
    }

    pub fn send_show_to(_path: &Path) -> Result<(), String> {
        send_command_to_pipe(&default_pipe_name(), "show")
    }

    pub fn acquire_single_instance() -> Result<Option<SingleInstanceGuard>, String> {
        let mutex_name = to_wide_null(r"Local\org.push2text.desktop.single_instance");
        // SAFETY: `mutex_name` is a valid null-terminated UTF-16 string in the local session namespace.
        let handle = unsafe { CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr()) };
        if handle.is_null() {
            // SAFETY: Queries the Win32 error code for the failed `CreateMutexW` call.
            let err = unsafe { GetLastError() };
            return Err(format!("CreateMutexW failed with error {err}"));
        }
        // SAFETY: Checks whether the named mutex already existed in the user session.
        let last_err = unsafe { GetLastError() };
        if last_err == ERROR_ALREADY_EXISTS {
            // SAFETY: Closes duplicate handle to existing mutex before signaling the primary instance.
            unsafe {
                let _ = CloseHandle(handle);
            }
            let pipe_name = default_pipe_name();
            for _ in 0..3 {
                if send_command_to_pipe(&pipe_name, "show").is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(80));
            }
            return Ok(None);
        }

        Ok(Some(SingleInstanceGuard { handle }))
    }

    pub fn start_ipc_server(
        _socket_path: PathBuf,
        on_command: impl Fn(IpcCommand) + Send + 'static,
    ) -> Result<IpcServerGuard, String> {
        let pipe_name = default_pipe_name();
        let pipe_w = to_wide_null(&pipe_name);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);

        let worker = thread::Builder::new()
            .name("push2text-ipc".to_string())
            .spawn(move || {
                while !stop_clone.load(Ordering::Relaxed) {
                    // SAFETY: Creates a local-only duplex named pipe rejecting remote SMB clients.
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            pipe_w.as_ptr(),
                            PIPE_ACCESS_DUPLEX,
                            PIPE_TYPE_BYTE
                                | PIPE_READMODE_BYTE
                                | PIPE_WAIT
                                | PIPE_REJECT_REMOTE_CLIENTS,
                            PIPE_UNLIMITED_INSTANCES,
                            256,
                            256,
                            0,
                            std::ptr::null(),
                        )
                    };
                    if pipe.is_null() || pipe == INVALID_HANDLE_VALUE {
                        thread::sleep(Duration::from_millis(50));
                        continue;
                    }

                    // SAFETY: Waits synchronously for a local client connection on `pipe`.
                    let connect_res = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) };
                    // SAFETY: Checks whether the client connected between CreateNamedPipeW and ConnectNamedPipe.
                    let connected =
                        connect_res != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;

                    if stop_clone.load(Ordering::Relaxed) {
                        // SAFETY: Closes pipe handle on shutdown.
                        unsafe {
                            let _ = DisconnectNamedPipe(pipe);
                            let _ = CloseHandle(pipe);
                        }
                        break;
                    }

                    if connected {
                        let mut buf = [0u8; 64];
                        let mut n: u32 = 0;
                        // SAFETY: `buf` and `n` are valid for reading from the connected client pipe.
                        let ok = unsafe {
                            ReadFile(
                                pipe,
                                buf.as_mut_ptr(),
                                buf.len() as u32,
                                &mut n,
                                std::ptr::null_mut(),
                            )
                        };
                        let reply: &[u8] = if ok != 0 {
                            let cmd = String::from_utf8_lossy(&buf[..n as usize]);
                            match cmd.trim() {
                                "toggle" => {
                                    on_command(IpcCommand::Toggle);
                                    b"ok\n"
                                }
                                "show" => {
                                    on_command(IpcCommand::ShowMainWindow);
                                    b"ok\n"
                                }
                                _ => b"err\n",
                            }
                        } else {
                            b"err\n"
                        };

                        let mut written: u32 = 0;
                        // SAFETY: `reply` and `written` are valid for writing the short IPC response.
                        unsafe {
                            let _ = WriteFile(
                                pipe,
                                reply.as_ptr(),
                                reply.len() as u32,
                                &mut written,
                                std::ptr::null_mut(),
                            );
                            let _ = FlushFileBuffers(pipe);
                            let _ = DisconnectNamedPipe(pipe);
                        }
                    }

                    // SAFETY: Closes this server pipe instance after serving the request.
                    unsafe {
                        let _ = CloseHandle(pipe);
                    }
                }
            })
            .map_err(|e| format!("failed to spawn IPC thread: {e}"))?;

        Ok(IpcServerGuard {
            pipe_name,
            stop,
            worker: Some(worker),
        })
    }
}

#[cfg(all(not(unix), not(target_os = "windows")))]
mod imp {
    use std::path::{Path, PathBuf};

    use super::IpcCommand;

    pub struct SingleInstanceGuard;
    pub struct IpcServerGuard;

    pub fn default_socket_path() -> PathBuf {
        std::env::temp_dir().join("push2text.sock")
    }

    pub fn send_toggle_to(_path: &Path) -> Result<(), String> {
        Err("Local IPC is not supported on this OS".to_string())
    }

    pub fn send_show_to(_path: &Path) -> Result<(), String> {
        Err("Local IPC is not supported on this OS".to_string())
    }

    pub fn acquire_single_instance() -> Result<Option<SingleInstanceGuard>, String> {
        Ok(Some(SingleInstanceGuard))
    }

    pub fn start_ipc_server(
        _socket_path: PathBuf,
        _on_command: impl Fn(IpcCommand) + Send + 'static,
    ) -> Result<IpcServerGuard, String> {
        Ok(IpcServerGuard)
    }
}

pub use imp::{IpcServerGuard, SingleInstanceGuard};

pub fn default_socket_path() -> PathBuf {
    imp::default_socket_path()
}

pub fn send_toggle_to(path: &Path) -> Result<(), String> {
    imp::send_toggle_to(path)
}

#[allow(dead_code)]
pub fn send_show_to(path: &Path) -> Result<(), String> {
    imp::send_show_to(path)
}

pub fn acquire_single_instance() -> Result<Option<SingleInstanceGuard>, String> {
    imp::acquire_single_instance()
}

pub fn start_ipc_server(
    socket_path: PathBuf,
    on_command: impl Fn(IpcCommand) + Send + 'static,
) -> Result<IpcServerGuard, String> {
    imp::start_ipc_server(socket_path, on_command)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;
    use std::sync::mpsc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn temp_sock_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() % 1_000_000_000)
            .unwrap_or(0);
        let pid = std::process::id();
        let tmp_root = if Path::new("/tmp").is_dir() {
            PathBuf::from("/tmp")
        } else {
            std::env::temp_dir()
        };
        tmp_root
            .join(format!("p2t-{label}-{pid}-{nanos}"))
            .join("s.sock")
    }

    #[test]
    fn ipc_server_sends_toggle_and_show_and_enforces_0600_and_cleans_up() {
        let sock = temp_sock_path("live");
        let parent = sock.parent().unwrap().to_path_buf();
        let (tx, rx) = mpsc::channel();

        let guard = start_ipc_server(sock.clone(), move |cmd| {
            let _ = tx.send(cmd);
        })
        .expect("IPC server should start");
        let mode = std::fs::metadata(&sock)
            .expect("socket should exist")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        send_toggle_to(&sock).expect("toggle should succeed");
        let ev = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("expected Toggle command");
        assert_eq!(ev, IpcCommand::Toggle);

        send_show_to(&sock).expect("show should succeed");
        let ev2 = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("expected ShowMainWindow command");
        assert_eq!(ev2, IpcCommand::ShowMainWindow);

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
        let guard = start_ipc_server(sock.clone(), move |cmd| {
            let _ = tx.send(cmd);
        })
        .expect("stale socket should be replaced");
        send_toggle_to(&sock).expect("toggle should work after stale cleanup");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            IpcCommand::Toggle
        );

        drop(guard);
        let _ = std::fs::remove_dir_all(parent);
    }
}
