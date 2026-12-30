//! Windows' own media controls: the media keys, and the panel with what plays.

use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::{MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton as Button, SystemMediaTransportControlsButtonPressedEventArgs as Pressed};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::HSTRING;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::meetune::{Act, Repeat};
use super::*;

/// What the panel says; told to Windows only when it changes.
#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    song: bool,
    title: String,
    by: String,
    pic: String,
    playing: bool,
    next: bool,
    prev: bool,
}

#[derive(Default)]
pub(super) struct Media {
    /// None within: this Windows has none to give.
    to: Option<Option<SystemMediaTransportControls>>,
    told: Told,
}

impl App {
    /// Tells Windows what plays, once there is something.
    pub(super) fn tell_windows(&mut self, frame: &eframe::Frame) {
        let now = self.media_now();
        if now == self.media.told {
            return;
        }
        if self.media.to.is_none() {
            let Some(window) = frame.winit_window() else { return };
            let to = controls(window, self.tx.clone(), self.ctx.clone());
            if let Err(e) = &to {
                log::warn!("Windows gave no media controls: {e}");
            }
            self.media.to = Some(to.ok());
        }
        let old = std::mem::replace(&mut self.media.told, now);
        if let Some(Some(to)) = &self.media.to
            && let Err(e) = tell(to, &old, &self.media.told)
        {
            log::debug!("Windows' media controls: {e}");
        }
    }

    /// The song when it plays, or was paused last; the video otherwise.
    fn media_now(&self) -> Told {
        let video = self.now.as_ref().zip(self.player.as_ref().and_then(|p| p.as_ref().ok()));
        let runs = video.is_some_and(|(_, p)| !p.paused() && !p.ended());
        let song = self.tune.playing || self.tune.started && !runs && (self.tune.on || self.media.told.song || video.is_none());
        if song && let Some(s) = self.tune.song() {
            let k = &self.tune.kept;
            return Told { song: true, title: s.title.clone(), by: s.artist.clone(), pic: s.pic.clone(), playing: self.tune.playing, next: k.at + 1 < k.queue.len() || k.repeat == Repeat::All, prev: true };
        }
        let Some((now, _)) = video else { return Told::default() };
        let short = matches!(self.pages.last(), Some(Page::Short(_)));
        let v = &now.video;
        Told { song: false, title: v.title.clone(), by: v.channel.clone(), pic: v.thumb(), playing: runs, next: short || self.after().is_some(), prev: short || !self.before.is_empty() }
    }

    pub(super) fn media_key(&mut self, b: Button) {
        let told = self.media_now();
        if told == Told::default() {
            return;
        }
        match b {
            Button::Play | Button::Pause if (b == Button::Play) == told.playing => {}
            Button::Play | Button::Pause if told.song => self.tune_acts(vec![Act::Toggle]),
            Button::Play | Button::Pause => self.toggle_play(),
            Button::Next if told.song => self.tune_acts(vec![Act::Next]),
            Button::Previous if told.song => self.tune_acts(vec![Act::Prev]),
            Button::Next => self.next_video(),
            Button::Previous => self.prev_video(),
            _ => {}
        }
    }
}

fn controls(window: &winit::window::Window, tx: Sender<Msg>, ctx: egui::Context) -> anyhow::Result<SystemMediaTransportControls> {
    let RawWindowHandle::Win32(h) = window.window_handle()?.as_raw() else { anyhow::bail!("no window") };
    let interop = windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    // SAFETY: the handle is this program's own window, which outlives the call.
    let to: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(h.hwnd.get() as *mut _)) }?;
    to.SetIsPlayEnabled(true)?;
    to.SetIsPauseEnabled(true)?;
    to.ButtonPressed(&TypedEventHandler::new(move |_, e: windows::core::Ref<'_, Pressed>| {
        if let Some(e) = e.as_ref() {
            let _ = tx.send(Msg::Key(e.Button()?));
            ctx.request_repaint();
        }
        Ok(())
    }))?;
    Ok(to)
}

fn tell(to: &SystemMediaTransportControls, old: &Told, now: &Told) -> windows::core::Result<()> {
    to.SetIsEnabled(!now.title.is_empty())?;
    to.SetIsNextEnabled(now.next)?;
    to.SetIsPreviousEnabled(now.prev)?;
    to.SetPlaybackStatus(match now.playing {
        _ if now.title.is_empty() => MediaPlaybackStatus::Stopped,
        true => MediaPlaybackStatus::Playing,
        false => MediaPlaybackStatus::Paused,
    })?;
    if (&old.title, &old.by, &old.pic) == (&now.title, &now.by, &now.pic) {
        return Ok(());
    }
    let d = to.DisplayUpdater()?;
    d.ClearAll()?;
    if !now.title.is_empty() {
        d.SetType(MediaPlaybackType::Music)?;
        let m = d.MusicProperties()?;
        m.SetTitle(&HSTRING::from(&now.title))?;
        m.SetArtist(&HSTRING::from(&now.by))?;
        if now.pic.starts_with("https:") {
            d.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&Uri::CreateUri(&HSTRING::from(&now.pic))?)?)?;
        }
    }
    d.Update()
}
