//! Google's own sign-in page in a window of its own: `meetube --sign-in` on Windows (`window`), and a
//! program beside this one on Linux (`linux-signin`), as the app has to start without the browser that
//! one needs. That browser is kept in the app's folder until signing out, as only it can renew the
//! session (see `session::browser`): `--renew` opens youtube.com in it, unseen. All that is taken from
//! it is youtube.com's cookies, handed to the app that started it over a pipe. The password never leaves
//! Google's page.

// On Linux the other program uses the rest.
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod page;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use window::run;

/// Opens the window from the app. The `Cookie` header; none when it was closed.
pub fn ask() -> anyhow::Result<Option<String>> {
    // Another account may have been in it.
    if let Some(b) = crate::session::browser().filter(|b| b.exists())
        && let Err(e) = std::fs::remove_dir_all(b)
    {
        log::warn!("the last sign-in's browser couldn't be removed: {e}");
    }
    start("--sign-in")
}

/// Has the browser that signed in renew the session. The `Cookie` header; none when it is signed out.
pub fn renew() -> anyhow::Result<Option<String>> {
    start("--renew")
}

fn start(how: &str) -> anyhow::Result<Option<String>> {
    let me = std::env::current_exe()?;
    #[cfg(windows)]
    let mut window = {
        use std::os::windows::process::CommandExt;
        const NO_CONSOLE: u32 = 0x0800_0000;
        let mut c = std::process::Command::new(me);
        c.creation_flags(NO_CONSOLE);
        c
    };
    #[cfg(target_os = "linux")]
    let mut window = {
        let mut c = std::process::Command::new(me.with_file_name("meetube-signin"));
        // WebKit's faster way to draw leaves the window empty with some graphics drivers.
        c.env("WEBKIT_DISABLE_DMABUF_RENDERER", "1").env("MEETUBE_BROWSER", crate::session::browser().unwrap_or_default());
        c
    };
    let out = window.args([how, crate::lang::tr("Sign in to YouTube")]).stderr(std::process::Stdio::inherit()).output().inspect_err(|e| log::warn!("the sign-in window: {e}"));
    match out.as_ref().ok().and_then(|o| o.status.code()) {
        Some(0) => Ok(Some(String::from_utf8(out?.stdout)?).filter(|s| !s.is_empty())),
        Some(page::LATE) => anyhow::bail!("youtube.com didn't open in time"),
        Some(page::REFUSED) => anyhow::bail!("Google didn't accept the sign in. Try again."),
        _ if cfg!(windows) => anyhow::bail!("The sign in window couldn't open. It needs Microsoft's WebView2 Runtime."),
        _ => anyhow::bail!("The sign in window couldn't open. It needs WebKitGTK 4.1."),
    }
}
