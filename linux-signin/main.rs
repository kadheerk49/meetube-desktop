//! Google's sign-in page in a window of its own, for MeeTube on Linux: `src/signin.rs` starts it and
//! says what it is for. It is a program apart, so the app starts on systems without WebKitGTK too.

#[cfg(target_os = "linux")]
#[path = "../src/signin/page.rs"]
mod page;

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    let code = window().unwrap_or_else(|e| {
        eprintln!("sign in: {e}");
        1
    });
    std::process::exit(code)
}

#[cfg(target_os = "linux")]
fn window() -> Result<i32, Box<dyn std::error::Error>> {
    use std::os::unix::fs::DirBuilderExt;
    use std::time::{Duration, Instant};

    use gtk::prelude::*;
    use page::{LATE, OPENS, REFUSED, SETTLE, START};
    use wry::cookie::Cookie;
    use wry::{PageLoadEvent, WebContext, WebViewBuilder, WebViewBuilderExtUnix};

    const ORIGIN: &str = "https://www.youtube.com";
    enum Event {
        Page(String),
        Tick,
        Closed,
    }

    let mut args = std::env::args().skip(1);
    let unseen = args.next().as_deref() == Some("--renew");
    let title = args.next().unwrap_or_else(|| "Sign in to YouTube".into());
    let browser = std::path::PathBuf::from(std::env::var_os("MEETUBE_BROWSER").filter(|b| !b.is_empty()).ok_or("MeeTube starts this")?);
    // Google's cookies are in it.
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&browser)?;

    gtk::init()?;
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(&title);
    window.set_default_size(520, 720);
    window.set_icon(gtk::gdk_pixbuf::Pixbuf::from_read(&include_bytes!("../assets/icon.png")[..]).ok().as_ref());

    // Cookies can't be read from inside GTK's own calls, so those only tell the loop below.
    let (tell, events) = std::sync::mpsc::channel();
    let (closed, tick) = (tell.clone(), tell.clone());
    window.connect_delete_event(move |_, _| {
        let _ = closed.send(Event::Closed);
        gtk::glib::Propagation::Stop
    });
    gtk::glib::timeout_add_local(Duration::from_millis(500), move || {
        let _ = tick.send(Event::Tick);
        gtk::glib::ControlFlow::Continue
    });
    let mut context = WebContext::new(Some(browser));
    let web = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(if unseen { ORIGIN } else { START })
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = tell.send(Event::Page(url));
            }
        })
        .build_gtk(&window)?;
    if !unseen {
        window.show_all();
    }

    let cookies = || web.cookies_for_url(ORIGIN).unwrap_or_default();
    let token = |cookies: &[Cookie]| cookies.iter().find(|c| c.name() == "__Secure-1PSIDTS").map(|c| c.value().to_owned());
    // What it had when it was opened.
    let before = token(&cookies());
    // When it is over, whatever came.
    let mut until = unseen.then(|| Instant::now() + OPENS);
    // youtube.com is there.
    let mut opened = false;
    loop {
        gtk::main_iteration();
        while let Ok(event) = events.try_recv() {
            match event {
                Event::Closed => return Ok(0),
                Event::Page(url) => {
                    let Some(path) = url.strip_prefix(ORIGIN) else { continue };
                    if path.starts_with("/oops") {
                        return Ok(REFUSED);
                    }
                    let signed_in = cookies().iter().any(|c| matches!(c.name(), "SAPISID" | "__Secure-3PAPISID") && !c.value().is_empty());
                    if opened || !signed_in && !unseen {
                        continue;
                    }
                    if !signed_in {
                        // Nothing to hand over.
                        return Ok(0);
                    }
                    opened = true;
                    // The page still has to tie the session to this browser, or to renew it.
                    until = Some(Instant::now() + if unseen { SETTLE } else { SETTLE / 2 });
                    window.hide();
                }
                Event::Tick => {
                    let Some(until) = until else { continue };
                    let late = Instant::now() >= until;
                    if opened {
                        let cookies = cookies();
                        if unseen && token(&cookies) != before || late {
                            print!("{}", cookies.iter().map(|c| format!("{}={}", c.name(), c.value())).collect::<Vec<_>>().join("; "));
                            std::io::Write::flush(&mut std::io::stdout())?;
                            return Ok(0);
                        }
                    } else if late {
                        return Ok(LATE);
                    }
                }
            }
        }
    }
}
