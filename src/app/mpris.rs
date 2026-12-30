//! Desktop media controls on the session bus. Only the app thread touches libmpv.
//! https://specifications.freedesktop.org/mpris-spec/latest/Player_Interface.html

use super::*;
use meetune::Act;
use tokio::sync::watch;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, Value};

const NAME: &str = "org.mpris.MediaPlayer2.meetube";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Debug, PartialEq)]
pub(super) enum Command {
    Play,
    Pause,
    Toggle,
    Stop,
    Next,
    Previous,
    Seek(i64),
    SetPosition(OwnedObjectPath, i64),
    Volume(f64),
    Rate(f64),
}

enum Item<'a> {
    Video(&'a Video),
    Song(&'a crate::yt_music::Song),
}

#[derive(PartialEq)]
struct Track {
    music: bool,
    id: String,
    path: OwnedObjectPath,
    title: String,
    artist: String,
    art: String,
}

#[derive(Clone, PartialEq)]
struct State {
    track: Option<Arc<Track>>,
    status: &'static str,
    position: i64,
    length: i64,
    restarts: u64,
    volume: f64,
    rate: f64,
    next: bool,
    previous: bool,
}

fn micros(seconds: f64) -> i64 {
    (seconds.max(0.0) * 1_000_000.0).round() as i64
}

impl State {
    fn stopped(volume: f64) -> Self {
        Self {
            track: None,
            status: "Stopped",
            position: 0,
            length: 0,
            restarts: 0,
            volume,
            rate: 1.0,
            next: false,
            previous: false,
        }
    }

    fn music(&self) -> bool {
        self.track.as_ref().is_some_and(|t| t.music)
    }

    // Reuse strings and artwork across frames, including while the clock advances.
    fn track_for(&self, item: Item<'_>) -> Option<Arc<Track>> {
        let (id, title, artist, pic) = match item {
            Item::Song(s) => (&s.id, &s.title, &s.artist, Some(&s.pic)),
            Item::Video(v) => (&v.id, &v.title, &v.channel, None),
        };
        let music = matches!(item, Item::Song(_));
        if let Some(t) = &self.track
            && t.music == music
            && t.id == *id
            && t.title == *title
            && t.artist == *artist
            && pic.is_none_or(|p| t.art == *p)
        {
            return Some(t.clone());
        }
        // YouTube IDs can contain '-' which isn't valid in a D-Bus object path.
        let kind = if music { "song" } else { "video" };
        let path = format!(
            "{PATH}/{kind}/id{}",
            id.replace('_', "_u").replace('-', "_h")
        );
        Some(Arc::new(Track {
            music,
            id: id.clone(),
            path: path.try_into().ok()?,
            title: title.clone(),
            artist: artist.clone(),
            art: match item {
                Item::Song(s) => s.pic.clone(),
                Item::Video(v) => v.thumb(),
            },
        }))
    }

    fn metadata(&self) -> HashMap<&'static str, Value<'static>> {
        let mut data = HashMap::new();
        if let Some(t) = &self.track {
            data.insert("mpris:trackid", Value::from(t.path.clone()));
            data.insert("xesam:title", Value::from(t.title.clone()));
            data.insert("xesam:artist", Value::from(vec![t.artist.clone()]));
            if !t.art.is_empty() {
                data.insert("mpris:artUrl", Value::from(t.art.clone()));
            }
            if self.length > 0 {
                data.insert("mpris:length", Value::from(self.length));
            }
        }
        data
    }

    fn changes(&self, old: &Self) -> HashMap<&'static str, Value<'static>> {
        let mut changes = HashMap::new();
        if self.track != old.track || self.length != old.length {
            changes.insert("Metadata", Value::from(self.metadata()));
        }
        if self.status != old.status {
            changes.insert("PlaybackStatus", Value::from(self.status));
        }
        if self.track.is_some() != old.track.is_some() {
            changes.insert("CanPlay", Value::from(self.track.is_some()));
            changes.insert("CanPause", Value::from(self.track.is_some()));
        }
        if (self.length > 0) != (old.length > 0) {
            changes.insert("CanSeek", Value::from(self.length > 0));
        }
        if self.next != old.next {
            changes.insert("CanGoNext", Value::from(self.next));
        }
        if self.previous != old.previous {
            changes.insert("CanGoPrevious", Value::from(self.previous));
        }
        if self.volume != old.volume {
            changes.insert("Volume", Value::from(self.volume));
        }
        if self.rate != old.rate {
            changes.insert("Rate", Value::from(self.rate));
        }
        if self.music() != old.music() {
            changes.insert("MinimumRate", Value::from(self.minimum_rate()));
            changes.insert("MaximumRate", Value::from(self.maximum_rate()));
        }
        changes
    }

    fn minimum_rate(&self) -> f64 {
        if self.music() { 1.0 } else { SPEEDS[0] }
    }

    fn maximum_rate(&self) -> f64 {
        if self.music() {
            1.0
        } else {
            SPEEDS[SPEEDS.len() - 1]
        }
    }
}

pub(super) struct Service(watch::Sender<State>);

impl App {
    pub(super) fn start_mpris(&mut self) {
        let (send, state) = watch::channel(State::stopped(self.media_volume()));
        self.mpris = Some(Service(send));
        let player = Player {
            state,
            tx: self.tx.clone(),
            ctx: self.ctx.clone(),
        };
        tokio::spawn(async move {
            if let Err(e) = player.serve().await {
                log::debug!("Desktop media controls unavailable: {e}");
            }
        });
    }

    fn media_volume(&self) -> f64 {
        if self.settings.muted {
            0.0
        } else {
            self.settings.volume / 100.0
        }
    }

    // A song can keep playing in the video window. Pausing it there must leave
    // Play pointing at the same song, even if there's a paused video too.
    fn media_state(&self, old: &State) -> State {
        let mut s = State::stopped(self.media_volume());
        let video = self
            .player
            .as_ref()
            .and_then(|p| p.as_ref().ok())
            .filter(|_| self.now.is_some());
        let music = self.tune.playing
            || self.tune.started
                && (self.tune.on
                    || video.is_none()
                    || old.music() && video.is_some_and(|p| p.paused()));
        let p = if music && let Some(song) = self.tune.song() {
            let k = &self.tune.kept;
            s.next = k.at + 1 < k.queue.len() || k.repeat == meetune::Repeat::All;
            s.previous = true; // Previous also restarts the first song.
            s.track = old.track_for(Item::Song(song));
            self.tune.player()
        } else if let (Some(n), Some(p)) = (&self.now, video) {
            let v = &n.video;
            let short = matches!(self.pages.last(), Some(Page::Short(_)));
            s.next = short || self.after().is_some();
            s.previous = short || !self.before.is_empty();
            s.rate = self.settings.speed;
            s.track = old.track_for(Item::Video(v));
            Some(p)
        } else {
            return s;
        };
        if let Some(p) = p {
            let (position, duration) = p.clock();
            s.position = micros(position);
            s.length = micros(duration);
            s.restarts = p.restarts;
            if p.error.is_none() && !p.ended() {
                s.status = if p.paused() { "Paused" } else { "Playing" };
            }
        } else if music {
            s.status = if self.tune.playing {
                "Playing"
            } else {
                "Paused"
            };
            let (position, duration) = self.tune.clock();
            s.position = micros(position);
            s.length = micros(duration);
        }
        s
    }

    pub(super) fn update_mpris(&self) {
        let Some(Service(send)) = &self.mpris else {
            return;
        };
        if send.is_closed() {
            return;
        }
        let old = send.borrow().clone();
        if old.track.is_none()
            && self.now.is_none()
            && !self.tune.started
            && old.volume == self.media_volume()
        {
            return;
        }
        let state = self.media_state(&old);
        send.send_if_modified(|old| {
            // Position is read on demand. Ordinary playback never wakes the bus task.
            old.position = state.position;
            if *old == state {
                return false;
            }
            *old = state;
            true
        });
    }

    pub(super) fn media_command(&mut self, cmd: Command) {
        use Command::*;
        let Some(Service(send)) = &self.mpris else {
            return;
        };
        let state = self.media_state(&send.borrow());
        let music = state.music();
        match cmd {
            Volume(v) if v.is_finite() => self.tune_acts(vec![Act::Volume(v * 100.0)]),
            Rate(0.0) => self.media_command(Pause),
            Rate(r) if !music && (state.minimum_rate()..=state.maximum_rate()).contains(&r) => {
                self.settings.speed = r;
                self.apply_audio();
            }
            _ if state.track.is_none() => return,
            Play | Pause | Toggle if music => {
                if matches!(cmd, Toggle) || matches!(cmd, Play) != self.tune.playing {
                    self.tune_acts(vec![Act::Toggle]);
                }
            }
            Toggle => self.toggle_play(),
            Play if state.status == "Stopped" => self.toggle_play(),
            Play | Pause => {
                if let Some(Ok(p)) = &self.player {
                    p.set_paused(matches!(cmd, Pause));
                }
            }
            Stop if music => {
                self.tune_pause();
                self.tune.started = false;
                self.tune.kept.pos = 0.0;
                if let Some(p) = self.tune.player().filter(|p| !p.ended()) {
                    p.seek(0.0);
                }
            }
            Stop => {
                self.countdown = None;
                self.leave_watch();
                self.stop();
            }
            Next if music => self.tune_acts(vec![Act::Next]),
            Previous if music => self.tune_acts(vec![Act::Prev]),
            Next => self.next_video(),
            Previous => self.prev_video(),
            Seek(offset) if state.length > 0 => {
                let to = state.position.saturating_add(offset).max(0);
                if to > state.length {
                    self.media_command(Next);
                } else {
                    self.media_seek(music, to);
                }
            }
            SetPosition(path, to)
                if state.length > 0
                    && (0..=state.length).contains(&to)
                    && state.track.is_some_and(|t| t.path == path) =>
            {
                self.media_seek(music, to)
            }
            _ => return,
        }
        self.ctx.request_repaint();
    }

    fn media_seek(&mut self, music: bool, to: i64) {
        let seconds = to as f64 / 1_000_000.0;
        if music {
            self.tune_acts(vec![Act::Seek(seconds)]);
        } else if let Some(Ok(p)) = &self.player {
            p.seek(seconds);
        }
    }
}

struct Root;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {}
    fn quit(&self) {}

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        "MeeTube"
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec![]
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec![]
    }
}

struct Player {
    state: watch::Receiver<State>,
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Player {
    fn send(&self, cmd: Command) {
        _ = self.tx.send(Msg::Media(cmd));
        self.ctx.request_repaint();
    }

    async fn serve(self) -> zbus::Result<()> {
        let mut rx = self.state.clone();
        let mut old = rx.borrow_and_update().clone();
        let conn = zbus::connection::Builder::session()?
            .serve_at(PATH, Root)?
            .serve_at(PATH, self)?
            .name(NAME)?
            .build()
            .await?;
        let emitter = SignalEmitter::new(&conn, PATH)?;
        while rx.changed().await.is_ok() {
            let state = rx.borrow_and_update().clone();
            let changes = state.changes(&old);
            if !changes.is_empty() {
                zbus::fdo::Properties::properties_changed(
                    &emitter,
                    PLAYER.try_into()?,
                    changes,
                    Default::default(),
                )
                .await?;
            }
            if state.restarts != old.restarts && state.track.is_some() && old.track == state.track {
                Self::seeked(&emitter, state.position).await?;
            }
            old = state;
        }
        Ok(())
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player", spawn = false)]
impl Player {
    fn play(&self) {
        self.send(Command::Play);
    }
    fn pause(&self) {
        self.send(Command::Pause);
    }
    fn play_pause(&self) {
        self.send(Command::Toggle);
    }
    fn stop(&self) {
        self.send(Command::Stop);
    }
    fn next(&self) {
        self.send(Command::Next);
    }
    fn previous(&self) {
        self.send(Command::Previous);
    }
    fn seek(&self, offset: i64) {
        self.send(Command::Seek(offset));
    }
    fn set_position(&self, track_id: OwnedObjectPath, position: i64) {
        self.send(Command::SetPosition(track_id, position));
    }
    fn open_uri(&self, _uri: &str) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::NotSupported(
            "Opening URIs is not supported".into(),
        ))
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        self.state.borrow().status
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<&'static str, Value<'static>> {
        self.state.borrow().metadata()
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.state.borrow().position
    }
    // Setters enqueue work. Announce the resulting values from the app, since
    // zbus would otherwise immediately echo the old ones to listeners.
    #[zbus(property(emits_changed_signal = "false"))]
    fn volume(&self) -> f64 {
        self.state.borrow().volume
    }
    #[zbus(property)]
    fn set_volume(&mut self, value: f64) {
        self.send(Command::Volume(value));
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn rate(&self) -> f64 {
        self.state.borrow().rate
    }
    #[zbus(property)]
    fn set_rate(&mut self, value: f64) -> zbus::fdo::Result<()> {
        if value != 0.0 && !(self.minimum_rate()..=self.maximum_rate()).contains(&value) {
            return Err(zbus::fdo::Error::InvalidArgs(
                "Unsupported playback rate".into(),
            ));
        }
        self.send(Command::Rate(value));
        Ok(())
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        self.state.borrow().minimum_rate()
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        self.state.borrow().maximum_rate()
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.state.borrow().next
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.state.borrow().previous
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.state.borrow().track.is_some()
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.can_play()
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.state.borrow().length > 0
    }
    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yt_music::Song;

    #[test]
    fn metadata_and_position_follow_the_mpris_types() {
        let video = Video {
            id: "a-b_c".into(),
            title: "Title".into(),
            channel: "Channel".into(),
            ..Default::default()
        };
        let mut state = State::stopped(1.0);
        state.track = state.track_for(Item::Video(&video));
        state.length = micros(123.456);
        let data = state.metadata();
        assert!(matches!(data["mpris:trackid"], Value::ObjectPath(_)));
        assert_eq!(data["xesam:title"], Value::from("Title"));
        assert_eq!(data["xesam:artist"], Value::from(vec!["Channel"]));
        assert_eq!(data["mpris:artUrl"], Value::from(video.thumb()));
        assert_eq!(data["mpris:length"], Value::I64(123_456_000));
        let mut next = state.clone();
        next.position = micros(0.125);
        assert!(next.changes(&state).is_empty());
        next.status = "Playing";
        assert_eq!(next.changes(&state).len(), 1);
        next.length = 0;
        assert!(!next.metadata().contains_key("mpris:length"));
        assert_eq!(next.changes(&state)["CanSeek"], Value::Bool(false));
        assert!(State::stopped(1.0).metadata().is_empty());
    }

    #[test]
    fn music_controls_keep_the_queue_and_reject_stale_seeks() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let _enter = rt.enter();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(
            egui::Context::default(),
        ));
        let (send, state) = watch::channel(State::stopped(1.0));
        app.mpris = Some(Service(send));
        app.tune.kept.queue = ["a-b", "a_hb"]
            .map(|id| Song {
                id: id.into(),
                artist: "Artist".into(),
                length: "3:20".into(),
                ..Default::default()
            })
            .to_vec();
        app.tune.started = true;
        app.update_mpris();
        let first = state.borrow().track.as_ref().unwrap().path.clone();
        app.media_command(Command::Play);
        app.media_command(Command::Play);
        assert!(app.tune.playing);
        app.media_command(Command::Next);
        app.update_mpris();
        assert_eq!(app.tune.kept.at, 1);
        let second = state.borrow().track.as_ref().unwrap().path.clone();
        assert_ne!(first, second);
        app.media_command(Command::Pause);
        app.media_command(Command::Pause);
        assert!(!app.tune.playing);
        app.media_command(Command::SetPosition(first, micros(1.0)));
        app.media_command(Command::SetPosition(second.clone(), micros(201.0)));
        assert_eq!(app.tune.kept.pos, 0.0);
        app.media_command(Command::SetPosition(second, micros(1.25)));
        assert_eq!(app.tune.kept.pos, 1.25);
        app.media_command(Command::Seek(-2_000_000));
        assert_eq!(app.tune.kept.pos, 0.0);
        app.media_command(Command::Previous);
        assert_eq!(app.tune.kept.at, 0);
        app.media_command(Command::Stop);
        app.update_mpris();
        assert_eq!(state.borrow().status, "Stopped");
        assert!(state.borrow().track.is_none());
    }
}
