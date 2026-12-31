//! One window per settings file: started again, `meetube <link>` hands the link to the window
//! already open and ends. Two would also save their histories over each other.

use std::sync::Mutex;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const LINK_MAX: usize = 2048;

/// What another start handed over, until the window takes it.
static LINK: Mutex<Option<String>> = Mutex::new(None);

/// The link to open, once.
pub fn link() -> Option<String> {
    LINK.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The pipe or socket that makes this the one running, or none when there can't be one.
#[cfg(unix)]
pub use unix::claim;
#[cfg(windows)]
pub use windows::claim;

/// Whether the one running took the link. It has 3 s to show it; a process that is suspended
/// says nothing at all.
fn answered(ask: impl FnOnce() -> std::io::Result<bool> + Send + 'static) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(ask().unwrap_or(false)));
    rx.recv_timeout(Duration::from_secs(5)).unwrap_or(false)
}

fn say(mut to: impl std::io::Read + std::io::Write, link: &str) -> std::io::Result<bool> {
    to.write_all(format!("{link}\n").as_bytes())?;
    to.read_exact(&mut [0])?;
    Ok(true)
}

/// Reads a link, has the window open it, and says so once it did.
async fn take(from: &mut (impl AsyncRead + AsyncWrite + Unpin), ctx: &egui::Context) -> std::io::Result<()> {
    let mut line = Vec::new();
    while !line.ends_with(b"\n") && line.len() < LINK_MAX {
        if from.read_buf(&mut line).await? == 0 {
            return Ok(());
        }
    }
    let set = |v| *LINK.lock().unwrap_or_else(|e| e.into_inner()) = v;
    set(Some(String::from_utf8_lossy(&line).trim().to_owned()));
    for cmd in [egui::ViewportCommand::Minimized(false), egui::ViewportCommand::Focus] {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, cmd);
    }
    // Focus does nothing on Wayland. This asks the compositor, which raises the window or marks it.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
    }
    for _ in 0..60 {
        ctx.request_repaint_of(egui::ViewportId::ROOT);
        tokio::time::sleep(Duration::from_millis(50)).await;
        if LINK.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            from.write_all(b"1").await?;
            return from.flush().await;
        }
    }
    set(None);
    Ok(())
}

#[cfg(unix)]
mod unix {
    use std::fs::File;
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::time::Duration;

    use tokio::net::UnixListener;

    pub struct Server {
        socket: UnixListener,
        /// Held while the app runs. The system lets go of it however the app ends, so a socket
        /// left by a crash is never taken for a running app.
        _lock: File,
    }

    /// This process as the one for `data`; none if another is and took `link` (empty: only come
    /// to the front). One that doesn't answer is hung or closing, so this one opens anyway.
    pub fn claim(data: &Path, link: &str) -> Option<Option<Server>> {
        // Beside the settings: whoever can't write there can't connect either.
        let socket = data.with_extension("sock");
        let own = || -> std::io::Result<Option<Server>> {
            if let Some(dir) = data.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let lock = File::options().create(true).truncate(false).write(true).open(data.with_extension("lock"))?;
            match lock.try_lock() {
                Ok(()) => {}
                Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
                Err(std::fs::TryLockError::Error(e)) => return Err(e),
            }
            _ = std::fs::remove_file(&socket);
            Ok(Some(Server { socket: UnixListener::bind(&socket)?, _lock: lock }))
        };
        match own() {
            Ok(Some(server)) => Some(Some(server)),
            Ok(None) => {
                let link: String = link.chars().take(super::LINK_MAX / 4).collect();
                let took = super::answered(move || {
                    // The other may have the lock and be about to open its socket.
                    let mut to = UnixStream::connect(&socket);
                    for _ in 0..20 {
                        if to.is_ok() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                        to = UnixStream::connect(&socket);
                    }
                    super::say(to?, &link)
                });
                if took { None } else { Some(None) }
            }
            // ponytail: a settings path over some 100 bytes is too long for a socket; two windows then.
            Err(e) => {
                log::warn!("links from other starts open a window of their own: {e}");
                Some(None)
            }
        }
    }

    impl Server {
        /// Takes links for as long as the app runs.
        pub async fn serve(self, ctx: egui::Context) {
            loop {
                match self.socket.accept().await {
                    Ok((mut from, _)) => _ = tokio::time::timeout(Duration::from_secs(4), super::take(&mut from, &ctx)).await,
                    Err(e) => {
                        log::warn!("a link from another start: {e}");
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        #[tokio::test(flavor = "multi_thread")]
        async fn a_second_start_hands_its_link_over() {
            let dir = std::env::temp_dir().join(format!("meetube-instance-{}", std::process::id()));
            let data = dir.join("app.ron");
            let server = super::claim(&data, "").unwrap().expect("the first one runs");
            let ctx = egui::Context::default();
            let serving = tokio::spawn(server.serve(ctx));
            let window = tokio::spawn(async {
                loop {
                    if let Some(l) = crate::instance::link() {
                        return l;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            });
            assert!(super::claim(&data, "https://youtu.be/aaaaaaaaaaa").is_none());
            assert_eq!(window.await.unwrap(), "https://youtu.be/aaaaaaaaaaa");
            // Once it ended, the socket it left is in nobody's way.
            serving.abort();
            _ = serving.await;
            assert!(dir.join("app.sock").exists());
            assert!(super::claim(&data, "").unwrap().is_some());
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::path::Path;
    use std::time::Duration;

    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    pub struct Server {
        name: String,
        pipe: NamedPipeServer,
    }

    /// This process as the one for `data`; none if another is and took `link` (empty: only come
    /// to the front). One that doesn't answer is hung or closing, so this one opens anyway.
    pub fn claim(data: &Path, link: &str) -> Option<Option<Server>> {
        let name = format!(r"\\.\pipe\meetube-{}", sha1_smol::Sha1::from(data.to_string_lossy().to_lowercase()).digest());
        match ServerOptions::new().first_pipe_instance(true).create(&name) {
            Ok(pipe) => Some(Some(Server { name, pipe })),
            Err(_) if hand_over(name, link.chars().take(super::LINK_MAX / 4).collect()) => None,
            Err(_) => Some(None),
        }
    }

    fn hand_over(name: String, link: String) -> bool {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn AllowSetForegroundWindow(pid: u32) -> i32;
        }
        // SAFETY: a plain call. Windows lets the process just started come to the front, and that
        // one may pass it on (u32::MAX: to any).
        unsafe { AllowSetForegroundWindow(u32::MAX) };
        super::answered(move || super::say(std::fs::OpenOptions::new().read(true).write(true).open(&name)?, &link))
    }

    impl Server {
        /// Takes links for as long as the app runs.
        pub async fn serve(mut self, ctx: egui::Context) {
            loop {
                if self.pipe.connect().await.is_ok() {
                    let _ = tokio::time::timeout(Duration::from_secs(4), super::take(&mut self.pipe, &ctx)).await;
                }
                // The next one's pipe before this one goes: the name is never free.
                match ServerOptions::new().create(&self.name) {
                    Ok(next) => self.pipe = next,
                    Err(e) => return log::warn!("no more links from other starts: {e}"),
                }
            }
        }
    }
}
