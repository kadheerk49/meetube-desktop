//! What MeeTune learnt from Aeri by @grapedjuice: one song fading into the next, silence and parts
//! that aren't music left out, a part over and over, lyrics in another language, ListenBrainz, the
//! list of commands (Ctrl+K), and the player as the whole screen or as a small window.

use super::browse::setting;
use super::meetune::{Act, Got, MeeTune, Repeat, View};
use super::*;
use crate::lyrics::Lyrics;
use crate::yt::Segment;
use crate::yt_music::{Item, Page as Music, Shelf, Song};

/// Where MeeTune can open.
pub(super) const OPENS: [&str; 3] = ["Home", "Explore", "Library"];
/// What of a song is left out, as SponsorBlock calls it.
const NOT_MUSIC: &str = r#"["music_offtopic","sponsor","selfpromo","interaction"]"#;
/// How far a press moves the lyrics, in seconds.
const NUDGE: f64 = 0.25;

/// The choices, kept with the queue.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Extra {
    /// Silence is skipped.
    pub(super) quiet: bool,
    /// Parts that aren't music are skipped.
    pub(super) parts: bool,
    /// How many seconds a song fades into the next one; 0: not at all.
    pub(super) fade: u8,
    /// Explicit songs aren't shown.
    pub(super) clean: bool,
    /// The language the lyrics are also shown in; none: "".
    pub(super) translate: String,
    /// The lyrics are also shown in Latin letters.
    pub(super) roman: bool,
    /// How much later than they say the lyrics of a song are, in seconds.
    pub(super) shift: HashMap<String, f64>,
    /// A place in [`OPENS`].
    pub(super) opens: usize,
    /// The window opens with MeeTune.
    pub(super) first: bool,
    /// The ListenBrainz token.
    pub(super) brainz: String,
}

impl Default for Extra {
    fn default() -> Self {
        Self { quiet: false, parts: true, fade: 0, clean: false, translate: String::new(), roman: false, shift: HashMap::new(), opens: 0, first: false, brainz: String::new() }
    }
}

/// The song that is fading out.
struct Tail {
    player: mpv::Player,
    since: Instant,
    /// In seconds.
    long: f64,
}

/// What it knows while it runs.
#[derive(Default)]
pub(super) struct More {
    /// The player the next song fades in on.
    spare: Option<mpv::Player>,
    tail: Option<Tail>,
    /// This libmpv can leave silence out.
    pub(super) silence: bool,
    /// The parts of the song that aren't music, and until when a skip is on its way.
    parts: Option<(String, Vec<Segment>)>,
    skip: Option<Instant>,
    /// The part that is played over and over.
    pub(super) again: (Option<f64>, Option<f64>),
    /// Under each line of the song `0`: what it means, how it sounds.
    said: Option<(String, Vec<[String; 2]>)>,
    /// The song ListenBrainz knows is playing, and whether it has it as listened to.
    told: (String, bool),
    /// What is typed in the list of commands, while that is open, and the one that is picked.
    pub(super) palette: Option<(String, usize)>,
    /// A playlist of the account that is being renamed or deleted: its id and its name.
    pub(super) list: Option<(String, String, bool)>,
}

/// How loud the two songs are `t` of the way through the fade, as mpv's volume, which is cubic:
/// their power together stays the same.
fn cross(t: f64) -> (f64, f64) {
    let (new, old) = (t.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2).sin_cos();
    (new.max(0.0).cbrt(), old.max(0.0).cbrt())
}

/// Where to go on from at `pos`, if that is in a part to leave out.
fn past(parts: &[Segment], pos: f64) -> Option<f64> {
    let mut to = pos;
    // One can begin where another ends.
    while let Some(s) = parts.iter().find(|s| s.start <= to && to < s.end - 0.3) {
        to = s.end;
    }
    (to > pos).then_some(to)
}

/// `new` after every third of `songs`.
fn mixed(songs: Vec<Song>, new: Vec<Song>) -> Vec<Song> {
    let had: HashSet<String> = songs.iter().map(|s| s.id.clone()).collect();
    let mut new = new.into_iter().filter(|s| !had.contains(&s.id));
    let mut out = Vec::new();
    for (i, s) in songs.into_iter().enumerate() {
        out.push(s);
        if i % 3 == 2 {
            out.extend(new.next());
        }
    }
    out
}

/// What a link pasted into MeeTune's search opens.
pub(super) fn linked(q: &str) -> Option<Act> {
    let q = q.trim();
    if !q.contains("youtube.com/") && !q.contains("youtu.be/") {
        return None;
    }
    let page = |id: String| Act::Open(View::Page { id, params: String::new(), title: String::new() });
    if let Some(id) = q.split_once("/browse/").map(|(_, r)| r.split(['?', '&', '/', '#']).next().unwrap_or_default()).filter(|id| !id.is_empty()) {
        return Some(page(id.to_owned()));
    }
    match browse::target(q) {
        Page::Watch(v) | Page::Short(v) => Some(Act::Song(Song { id: v.id, ..Default::default() })),
        Page::Playlist { id, .. } => Some(page(format!("VL{id}"))),
        Page::Channel { id, .. } if id.starts_with("UC") => Some(page(id)),
        _ => None,
    }
}

/// `p` without its explicit songs.
pub(super) fn clean(p: &mut Music) {
    for s in &mut p.shelves {
        s.items.retain(|i| !matches!(i, Item::Song(s) if s.explicit));
    }
    p.shelves.retain(|s| !s.items.is_empty());
}

/// The songs of `p` that have `find` in them.
pub(super) fn found(p: &Music, find: &str) -> Vec<Shelf> {
    let find = find.trim().to_lowercase();
    let has = |i: &Item| match i {
        Item::Song(s) => s.title.to_lowercase().contains(&find) || s.artist.to_lowercase().contains(&find),
        Item::Card(c) | Item::Mood(c, _) => c.title.to_lowercase().contains(&find),
    };
    p.shelves.iter().map(|s| Shelf { items: s.items.iter().filter(|i| has(i)).cloned().collect(), ..s.clone() }).filter(|s| !s.items.is_empty()).collect()
}

impl MeeTune {
    /// How loud the song is of what it should be, while it fades in.
    pub(super) fn gain(&self) -> f64 {
        self.more.tail.as_ref().map_or(1.0, |t| cross(t.since.elapsed().as_secs_f64() / t.long).0)
    }

    pub(super) fn hush_tail(&mut self) {
        if let Some(mut t) = self.more.tail.take() {
            t.player.stop();
            self.more.spare = Some(t.player);
            self.heard = None;
        }
    }

    pub(super) fn destroy_more(&mut self, gl: Option<&glow::Context>) {
        for p in [self.more.spare.as_mut(), self.more.tail.as_mut().map(|t| &mut t.player)].into_iter().flatten() {
            p.destroy(gl);
        }
    }

    /// What is under the song's lines, once it is here.
    pub(super) fn under(&self, id: &str) -> &[[String; 2]] {
        self.more.said.as_ref().filter(|s| s.0 == self.said_key(id)).map_or(&[], |s| &s.1)
    }

    fn said_key(&self, id: &str) -> String {
        let e = &self.kept.extra;
        format!("said {id} {} {}", e.translate, e.roman)
    }

    /// How much later the song's lyrics are shown.
    pub(super) fn shift(&self, id: &str) -> f64 {
        self.kept.extra.shift.get(id).copied().unwrap_or(0.0)
    }

    /// A song of the queue to another place in it. What played stays where it is.
    pub(super) fn move_to(&mut self, from: usize, to: usize) {
        let k = &mut self.kept;
        let to = to.clamp(k.at + 1, k.queue.len().max(k.at + 1));
        if from > k.at && from < k.queue.len() {
            let s = k.queue.remove(from);
            k.queue.insert(if to > from { to - 1 } else { to }, s);
        }
    }

    /// Adds songs like the queue's among those still to come.
    pub(super) fn mix_in(&mut self, new: Vec<Song>) {
        let k = &mut self.kept;
        let mut rest = k.queue.split_off((k.at + 1).min(k.queue.len()));
        let had: HashSet<&str> = k.queue.iter().map(|s| s.id.as_str()).collect();
        let new: Vec<Song> = new.into_iter().filter(|s| !had.contains(s.id.as_str())).collect();
        rest = if rest.len() < 3 { rest.into_iter().chain(new).collect() } else { mixed(rest, new) };
        k.queue.extend(rest);
    }
}

impl App {
    /// The second player, once a song is to fade into the next. Like the first, it is made with the window.
    pub(super) fn tune_spare(&mut self, ctx: &egui::Context) {
        let m = &mut self.tune.more;
        if self.tune.kept.extra.fade > 0 && self.tune.playing && m.spare.is_none() && m.tail.is_none() && matches!(self.tune.player, Some(Ok(_))) {
            match mpv::Player::new(ctx) {
                Ok(p) => {
                    p.set("vid", "no");
                    m.spare = Some(p);
                }
                Err(e) => {
                    log::warn!("fading: {e}");
                    self.tune.kept.extra.fade = 0;
                }
            }
        }
    }

    /// Goes on with the fade that runs.
    pub(super) fn tune_fade(&mut self) {
        let Some(t) = &self.tune.more.tail else { return };
        let part = t.since.elapsed().as_secs_f64() / t.long;
        if part >= 1.0 || !self.tune.playing {
            self.tune.hush_tail();
            return self.tune_sound();
        }
        let (volume, (new, old)) = (self.settings.volume, cross(part));
        t.player.set("volume", &format!("{:.1}", volume * old));
        t.player.set("mute", if self.settings.muted { "yes" } else { "no" });
        if let Some(Ok(p)) = &self.tune.player {
            p.set("volume", &format!("{:.1}", volume * new));
        }
        self.ctx.request_repaint_after(Duration::from_millis(40));
    }

    /// Near its end, the song fades and the next one starts on the other player. Whether it did.
    pub(super) fn tune_cross(&mut self) -> bool {
        let long = self.tune.kept.extra.fade as f64;
        // A device taken for one player alone has no room for two; and a part repeated has no end.
        if long == 0.0 || !self.tune.playing || self.tune.kept.repeat == Repeat::One || self.settings.sound.exclusive || self.sleep == Some(extras::Sleep::EndOfVideo) || self.tune.more.again.1.is_some() {
            return false;
        }
        let t = &mut self.tune;
        let Some(Ok(p)) = &t.player else { return false };
        let (dur, left) = (p.duration(), p.duration() - p.position());
        // A short one would be fading all the time.
        if dur < 4.0 * long || left < 0.5 || p.ended() {
            return false;
        }
        if left > long {
            if left < long + 30.0 {
                self.ctx.request_repaint_after(Duration::from_secs_f64((left - long).clamp(0.02, 0.5)));
            }
            return false;
        }
        let next = if t.kept.at + 1 < t.kept.queue.len() { t.kept.at + 1 } else { 0 };
        let Some(id) = t.kept.queue.get(next).map(|s| s.id.clone()).filter(|id| *id != t.loaded) else { return false };
        if !matches!(t.streams.get(&id), Some((_, Ok(_)))) || t.more.spare.is_none() || !t.step(1) {
            return false;
        }
        let Some(spare) = t.more.spare.take() else { return false };
        if let Some(Ok(player)) = t.player.replace(Ok(spare)) {
            t.more.tail = Some(Tail { player, since: Instant::now(), long: left });
        }
        t.loaded.clear();
        (t.heard, t.chain) = (None, None);
        self.ctx.request_repaint();
        true
    }

    /// Asks for the parts of the song that has just been loaded.
    pub(super) fn tune_parts(&mut self, id: &str) {
        self.tune.more.again = (None, None);
        if let Some(Ok(p)) = &self.tune.player {
            p.set("ab-loop-a", "no");
            p.set("ab-loop-b", "no");
        }
        if self.tune.kept.extra.parts && self.tune.more.parts.as_ref().is_none_or(|p| p.0 != id) {
            let (yt, id) = (self.yt.clone(), id.to_owned());
            self.spawn(async move { Msg::Tune(Got::Parts(id.clone(), yt.segments(&id, NOT_MUSIC).await.unwrap_or_default())) });
        }
    }

    pub(super) fn tune_parts_got(&mut self, id: String, parts: Vec<Segment>) {
        self.tune.more.parts = Some((id, parts));
    }

    /// Goes on past a part that isn't music. Whether it was the last of the song.
    pub(super) fn tune_skip(&mut self) -> bool {
        let t = &mut self.tune;
        if !t.kept.extra.parts || t.more.skip.is_some_and(|at| at.elapsed() < Duration::from_secs(2)) {
            return false;
        }
        let Some(Ok(p)) = &t.player else { return false };
        let Some((_, parts)) = t.more.parts.as_ref().filter(|p| p.0 == t.loaded) else { return false };
        let Some(to) = past(parts, p.position()) else { return false };
        t.more.skip = Some(Instant::now());
        if p.duration() > 0.0 && to >= p.duration() - 1.0 {
            return true;
        }
        p.seek(to);
        t.kept.pos = to;
        false
    }

    /// Plays from A to B over and over: the first press is A, the second B, the third ends it.
    pub(super) fn tune_again(&mut self) {
        let at = self.tune.clock().0;
        let Some(Ok(p)) = &self.tune.player else { return };
        let again = &mut self.tune.more.again;
        *again = match *again {
            (None, _) => (Some(at), None),
            (Some(a), None) if at > a + 0.5 => (Some(a), Some(at)),
            _ => (None, None),
        };
        for (name, at) in [("ab-loop-a", again.0), ("ab-loop-b", again.1)] {
            p.set(name, &at.map_or("no".into(), |t| format!("{t:.3}")));
        }
        // mpv goes back once it comes to B, which it is past by now.
        if let (Some(a), Some(_)) = *again {
            p.seek(a);
        }
    }

    // ------------------------------------------------------------------ lyrics

    /// Asks for the lyrics' other language and letters.
    pub(super) fn tune_said(&mut self, id: &str) {
        let (to, roman) = (self.tune.kept.extra.translate.clone(), self.tune.kept.extra.roman);
        let key = self.tune.said_key(id);
        if to.is_empty() && !roman || self.tune.more.said.as_ref().is_some_and(|s| s.0 == key) {
            return;
        }
        let Some((_, Some(Lyrics { lines, .. }))) = self.tune.lyrics.as_ref().filter(|l| l.0 == id) else { return };
        let lines: Vec<String> = lines.iter().map(|l| l.1.clone()).collect();
        if lines.is_empty() || !self.tune.asked.insert(key.clone()) {
            return;
        }
        let yt = self.yt.clone();
        self.spawn(async move {
            let none = || vec![String::new(); lines.len()];
            let means = async { if to.is_empty() { Ok(none()) } else { yt.translate(&lines, &to).await } };
            let sounds = async { if roman { yt.romanize(&lines).await } else { Ok(none()) } };
            let (means, sounds) = tokio::join!(means, sounds);
            let ok = |r: anyhow::Result<Vec<String>>| r.inspect_err(|e| log::warn!("lyrics: {e:#}")).unwrap_or_else(|_| none());
            let both = ok(means).into_iter().zip(ok(sounds)).map(|(a, b)| [a, b]).collect();
            Msg::Tune(Got::Said(key, both))
        });
    }

    pub(super) fn tune_said_got(&mut self, key: String, both: Vec<[String; 2]>) {
        self.tune.asked.remove(&key);
        self.tune.more.said = Some((key, both));
        // The lines have moved apart: the one that is sung comes back to its place.
        self.tune.line = None;
    }

    /// The lyrics' own menu: another language, Latin letters, earlier and later.
    pub(super) fn lyrics_menu(&mut self, ui: &mut Ui, g: &Glass, id: &str) {
        let r = g.icon_button(ui, icon::LANGUAGE, 36.0, false, "Lyrics options");
        let shift = self.tune.shift(id);
        let e = &mut self.tune.kept.extra;
        egui::Popup::menu(&r).style(glass::menu).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_menu(|ui| {
            let name = crate::lang::all().find(|l| l.0 == e.translate).map_or(tr("Off"), |l| l.1);
            g.menu_flyout(ui, icon::LANGUAGE, &trf!("Translation    {}", name), |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (code, name) in std::iter::once(("", tr("Off"))).chain(crate::lang::all()) {
                        if glass::menu_option(ui, e.translate == code, name).clicked() {
                            e.translate = code.to_owned();
                        }
                    }
                });
            });
            if g.menu_switch(ui, icon::LYRICS, tr("Latin letters"), e.roman).clicked() {
                e.roman = !e.roman;
            }
            let mut to = shift;
            g.menu_flyout(ui, icon::SPEED, &trf!("Timing    {} s", format!("{shift:+.2}")), |ui| {
                for (text, by) in [("Lyrics sooner", -NUDGE), ("Lyrics later", NUDGE)] {
                    if ui.button(tr(text)).clicked() {
                        to += by;
                    }
                }
                if ui.button(tr("Reset")).clicked() {
                    to = 0.0;
                }
            });
            if to == 0.0 {
                e.shift.remove(id);
            } else {
                e.shift.insert(id.to_owned(), to);
            }
        });
    }

    // ------------------------------------------------------------------ menus and settings

    /// What is done with the queue as a whole.
    pub(super) fn queue_menu(&mut self, ui: &mut Ui, g: &Glass, acts: &mut Vec<Act>) {
        let r = g.icon_button(ui, icon::MORE, 36.0, false, "More options");
        let (sleep, again, k) = (self.sleep, self.tune.more.again, &self.tune.kept);
        egui::Popup::menu(&r).style(glass::menu).show_menu(|ui| {
            if ui.add(g.menu_row(icon::MEETUNE, tr("Mix in songs like these"))).clicked() {
                acts.push(Act::Mix);
            }
            if account::CAN_SIGN_IN && ui.add(g.menu_row(icon::PLAYLIST, tr("Save the queue as a playlist"))).clicked() {
                acts.push(Act::Save(k.queue.iter().map(|s| s.id.clone()).collect(), String::new()));
            }
            if k.queue.len() > k.at + 1 && ui.add(g.menu_row(icon::CLOSE, tr("Clear what comes next"))).clicked() {
                acts.push(Act::Clear);
            }
            acts.extend(extras::sleep_menu(ui, g, sleep, "End of the song").map(Act::Sleep));
            let text = match again {
                (None, _) => tr("Repeat a part: from here").to_owned(),
                (Some(a), None) => trf!("Repeat from {} to here", player::hms(a)),
                (Some(_), Some(_)) => tr("Stop repeating the part").to_owned(),
            };
            if ui.add(g.menu_row(icon::REPEAT, &text)).clicked() {
                acts.push(Act::Again);
            }
            if ui.add(g.menu_row(icon::MINI, tr("Mini player    P"))).clicked() {
                acts.push(Act::Mini);
            }
            if ui.add(g.menu_row(icon::FULLSCREEN, tr("Full screen    F"))).clicked() {
                acts.push(Act::Full);
            }
        });
    }

    /// The rows of "Playback" in MeeTune's settings.
    pub(super) fn more_settings(&mut self, ui: &mut Ui, g: &Glass) {
        let can = self.tune.more.silence || !matches!(self.tune.player, Some(Ok(_)));
        let e = &mut self.tune.kept.extra;
        let was = (e.quiet, e.clean);
        setting(ui, g, "Crossfade", "A song fades into the next one", 330.0, |ui| {
            const LONG: [u8; 5] = [0, 3, 6, 9, 12];
            if let Some(i) = g.track(ui, &["Off", "3 s", "6 s", "9 s", "12 s"], LONG.iter().position(|l| *l == e.fade).unwrap_or(0)) {
                e.fade = LONG[i];
            }
        });
        if can {
            setting(ui, g, "Skip silence", "Quiet gaps longer than a second are cut short", 60.0, |ui| {
                g.switch(ui, &mut e.quiet, "Skip silence");
            });
        }
        setting(ui, g, "Skip what isn't music", "Talk, sketches and ads in a music video, as SponsorBlock's users marked them", 60.0, |ui| {
            g.switch(ui, &mut e.parts, "Skip what isn't music");
        });
        setting(ui, g, "Hide explicit songs", "Songs marked E aren't shown or played", 60.0, |ui| {
            g.switch(ui, &mut e.clean, "Hide explicit songs");
        });
        setting(ui, g, "MeeTune opens on", "", 300.0, |ui| {
            e.opens = g.track(ui, &OPENS, e.opens).unwrap_or(e.opens);
        });
        setting(ui, g, "Start in MeeTune", "The window opens with your music instead of videos", 60.0, |ui| {
            g.switch(ui, &mut e.first, "Start in MeeTune");
        });
        setting(ui, g, "ListenBrainz", "Paste your user token, and what you listen to is kept in your profile there", 240.0, |ui| {
            ui.add(egui::TextEdit::singleline(&mut e.brainz).password(true).hint_text(tr("User token")).desired_width(220.0));
        });
        let now = (e.quiet, e.clean);
        if now.0 != was.0 {
            self.tune.heard = None;
        }
        if now.1 != was.1 {
            self.tune.views.iter_mut().for_each(|v| v.page = None);
        }
    }

    /// What people say about the song.
    pub(super) fn tune_comments(&mut self, ui: &mut Ui, s: &Song, end: f32) {
        self.panel_for(&s.id);
        self.fetch_about(&s.id);
        egui::ScrollArea::vertical().id_salt(("tune-comments", &s.id)).auto_shrink(false).show(ui, |ui| {
            match self.watches.get(&s.id) {
                Some(Ok(_)) => {
                    ui.set_max_width(ui.available_width() - 12.0);
                    let was = self.page();
                    self.comments_view(ui, &s.video());
                    // Someone's channel, or a video they link to.
                    if self.page() != was
                        && let Some(page) = self.pages.pop()
                    {
                        self.tune_leave_for(page);
                    }
                }
                Some(Err(e)) => {
                    let why = e.to_string();
                    if browse::notice(ui, &Glass::of(ui), "This didn't load", &why, Some("Try again")) {
                        self.watches.remove(&s.id);
                    }
                }
                None => {
                    ui.add_space(80.0);
                    ui.vertical_centered(|ui| crate::loader::show(ui, 44.0));
                }
            }
            ui.add_space(end);
        });
    }

    /// The large player as the whole screen.
    pub(super) fn tune_full(&mut self, ui: &mut Ui, g: &Glass, win: Rect) {
        self.light(ui, g, win, false);
        bare(ui, "full", win.shrink2(vec2(GAP, 2.0 * GAP)).with_max_y(win.bottom()), |ui| self.tune_page(ui));
        self.tune_bar(&ui.ctx().clone(), win);
        // It was closed, or left for a page.
        if !self.tune.open {
            self.set_fullscreen(false);
        }
    }

    /// The song as a small window over the others, moved by dragging it.
    pub(super) fn tune_mini(&mut self, ui: &mut Ui, win: Rect) {
        let g = Glass::of(ui);
        let Some(s) = self.tune.song().cloned() else { return self.toggle_pip() };
        let resp = ui.interact(win, ui.scope_id().with("mini"), Sense::click_and_drag());
        if resp.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        self.light(ui, &g, win, false);
        let mut acts = Vec::new();
        if resp.double_clicked() {
            acts.push(Act::Mini);
        }
        let side = (win.height() - 24.0).max(48.0);
        let pic = Rect::from_min_size(win.min + vec2(12.0, 12.0), vec2(side, side));
        meetune_ui::cover(ui, &s.pic, pic, 10);
        let (left, right) = (pic.right() + 14.0, win.right() - 12.0);
        meetune_ui::line(ui, pos2(left, win.top() + 14.0), right - left - 72.0, &s.title, glass::semibold(14.5), g.text);
        meetune_ui::line(ui, pos2(left, win.top() + 35.0), right - left - 72.0, &s.artist, FontId::proportional(13.0), g.weak);
        let mut spot = |ui: &mut Ui, i: Icon, at: egui::Pos2, size: f32, tip: &str, act: Act| {
            if meetune_ui::button(ui, &g, i, at, size, false, tip) {
                acts.push(act);
            }
        };
        spot(ui, icon::EXPAND, pos2(right - 48.0, win.top() + 26.0), 30.0, "Back to the window (P)", Act::Mini);
        let close = pos2(right - 14.0, win.top() + 26.0);
        let shut = meetune_ui::button(ui, &g, icon::CLOSE, close, 30.0, false, "Close");
        let (mid, y) = ((left + right) / 2.0, win.bottom() - 34.0);
        spot(ui, icon::PREV, pos2(mid - 48.0, y), 36.0, "Previous", Act::Prev);
        spot(ui, if self.tune.playing { icon::PAUSE } else { icon::PLAY }, pos2(mid, y), 40.0, "Play or pause", Act::Toggle);
        spot(ui, icon::NEXT, pos2(mid + 48.0, y), 36.0, "Next", Act::Next);
        spot(ui, if s.liked { icon::HEART } else { icon::HEART_LINE }, pos2(right - 14.0, y), 32.0, "Like", Act::Like(s.id.clone()));
        let (at, dur) = self.tune.clock();
        if dur > 0.0 {
            let r = Rect::from_min_max(pos2(win.left(), win.bottom() - 3.0), win.max);
            ui.painter().rect_filled(r, 0.0, g.hov);
            ui.painter().rect_filled(r.with_max_x(r.left() + r.width() * (at / dur).clamp(0.0, 1.0) as f32), 0.0, glass::seek());
        }
        if shut {
            self.tune_pause();
            self.toggle_pip();
        }
        self.tune_acts(acts);
    }

    // ------------------------------------------------------------------ Ctrl+K

    /// All that the list of commands has: what it looks like, its name, what it does.
    fn commands(&self) -> Vec<(Icon, String, Act)> {
        let go = |i: Icon, name: &str, v: View| (i, tr(name).to_owned(), Act::Open(v));
        let mut out = vec![go(icon::HOME, "Home", View::Home), go(icon::EXPLORE, "Explore", View::Explore), go(icon::LIBRARY, "Library", View::Library), go(icon::SETTINGS, "Settings", View::Settings)];
        let mut add = |i: Icon, name: &str, act: Act| out.push((i, tr(name).to_owned(), act));
        if let Some(s) = self.tune.song() {
            add(if self.tune.playing { icon::PAUSE } else { icon::PLAY }, "Play or pause", Act::Toggle);
            add(icon::NEXT, "Next", Act::Next);
            add(icon::PREV, "Previous", Act::Prev);
            add(icon::SHUFFLE, "Shuffle", Act::Shuffle);
            add(icon::REPEAT, "Repeat", Act::Repeat);
            add(icon::HEART_LINE, "Like", Act::Like(s.id.clone()));
            add(icon::QUEUE, "Up next", Act::Player(0));
            add(icon::LYRICS, "Lyrics", Act::Player(1));
            add(icon::COMMENT, "Comments", Act::Player(2));
            add(icon::MEETUNE, "Start radio", Act::Song(s.clone()));
            add(icon::MEETUNE, "Mix in songs like these", Act::Mix);
            if account::CAN_SIGN_IN {
                add(icon::PLAYLIST, "Save to playlist", Act::Save(vec![s.id.clone()], String::new()));
            }
            add(icon::DOWNLOAD, "Download", Act::Keep(vec![s.clone()]));
            add(icon::FULLSCREEN, "Full screen", Act::Full);
            add(icon::MINI, "Mini player", Act::Mini);
        }
        add(icon::MUTE, "Mute", Act::Mute);
        add(icon::REPEAT, "Reload the page", Act::Refresh);
        add(icon::MEETUBE, "Go to MeeTube", Act::Flip);
        out
    }

    pub(super) fn tune_palette(&mut self, ctx: &egui::Context) {
        let Some((mut typed, mut at)) = self.tune.more.palette.take() else { return };
        let g = glass::of(ctx.global_style().visuals.dark_mode);
        let find = typed.trim().to_lowercase();
        let mut some: Vec<_> = self.commands().into_iter().filter(|c| find.is_empty() || c.1.to_lowercase().contains(&find)).collect();
        // What is no command is searched for.
        let search = !find.is_empty();
        if search {
            some.push((icon::SEARCH, trf!("Search for {}", typed.trim()), Act::Refresh));
        }
        at = at.min(some.len().saturating_sub(1));
        let tap = |k: Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let (down, up, enter) = (tap(Key::ArrowDown), tap(Key::ArrowUp), tap(Key::Enter));
        at = (at + some.len() + down as usize - up as usize) % some.len().max(1);
        let mut picked = enter.then_some(at);
        let r = egui::Modal::new(egui::Id::unique("tune-commands")).frame(egui::Frame::popup(&ctx.global_style()).inner_margin(12)).show(ctx, |ui| {
            ui.set_width(440.0);
            let field = ui.add(egui::TextEdit::singleline(&mut typed).desired_width(f32::INFINITY).margin(vec2(14.0, 11.0)).hint_text(tr("Type a command, a song or a link")));
            field.request_focus();
            if field.changed() {
                at = 0;
            }
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, (mark, name, _)) in some.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::CLICK);
                    let resp = named(resp, name);
                    if i == at {
                        ui.painter().rect_filled(rect, 10.0, g.surf);
                        if down || up {
                            resp.scroll_to_me(None);
                        }
                    }
                    g.state(ui.painter(), rect, 10.0, g.text, &resp);
                    paint_icon(ui, *mark, rect.left_center() + vec2(22.0, 0.0), 20.0, g.weak);
                    meetune_ui::line(ui, pos2(rect.left() + 46.0, rect.center().y - 9.0), rect.width() - 58.0, name, FontId::proportional(14.5), g.text);
                    if resp.clicked() {
                        picked = Some(i);
                    }
                }
            });
        });
        let Some(i) = picked.filter(|i| *i < some.len()) else {
            if !r.should_close() {
                self.tune.more.palette = Some((typed, at));
            }
            return;
        };
        if search && i + 1 == some.len() {
            return self.tune_search(&typed);
        }
        match some.swap_remove(i).2 {
            Act::Open(v @ (View::Home | View::Explore | View::Library | View::Settings)) => self.tune_go(v),
            act => self.tune_acts(vec![act]),
        }
    }

    /// Asks for a playlist's new name, or whether it is to go.
    pub(super) fn tune_list_box(&mut self, ctx: &egui::Context) {
        let Some((id, mut name, delete)) = self.tune.more.list.take() else { return };
        let g = glass::of(ctx.global_style().visuals.dark_mode);
        let (mut go, mut close) = (false, false);
        let r = egui::Modal::new(egui::Id::unique("tune-list")).frame(egui::Frame::popup(&ctx.global_style()).inner_margin(24)).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(tr(if delete { "Delete the playlist?" } else { "Rename" })).font(glass::bold(18.0)));
            ui.add_space(12.0);
            if delete {
                ui.label(RichText::new(trf!("{} goes from your YouTube account too.", name)).color(g.weak));
            } else {
                let field = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY).margin(vec2(12.0, 10.0)).hint_text(tr("Title")));
                go = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            }
            ui.add_space(16.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 44.0), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                go |= g.tonal(ui, None, if delete { "Delete" } else { "Save" }).clicked();
                close = g.tonal(ui, None, "Cancel").clicked();
            });
        });
        go &= !name.trim().is_empty();
        if !go {
            if !close && !r.should_close() {
                self.tune.more.list = Some((id, name, delete));
            }
            return;
        }
        // Here at once, wherever it is shown.
        let page = format!("VL{id}");
        for p in self.tune.views.iter_mut().filter_map(|v| v.page.as_mut()) {
            for s in &mut p.shelves {
                if delete {
                    s.items.retain(|i| !matches!(i, Item::Card(c) if c.id == page));
                }
                s.items.iter_mut().for_each(|i| {
                    if let Item::Card(c) = i
                        && c.id == page
                    {
                        name.clone_into(&mut c.title);
                    }
                });
            }
            if let Some(h) = p.head.as_mut().filter(|h| h.play == id) {
                name.clone_into(&mut h.title);
            }
        }
        if delete {
            self.tune_back();
        }
        let yt = self.yt.clone();
        self.spawn(async move { Msg::Changed(String::new(), if delete { yt.delete_playlist(&id).await } else { yt.rename_playlist(&id, &name).await }) });
    }

    // ------------------------------------------------------------------ ListenBrainz

    /// Tells ListenBrainz what plays, and after half of it, or four minutes, that it was listened to.
    pub(super) fn tune_told(&mut self) {
        let token = self.tune.kept.extra.brainz.trim().to_owned();
        let (at, dur) = self.tune.clock();
        let Some(s) = self.tune.song().filter(|s| !token.is_empty() && !s.title.is_empty() && !s.artist.is_empty()).cloned() else { return };
        let told = &mut self.tune.more.told;
        let new = told.0 != s.id;
        let enough = !told.1 && !new && dur > 30.0 && at >= (dur / 2.0).min(240.0);
        if !new && !enough {
            // From the top once more, it counts once more.
            if told.1 && at < 5.0 {
                told.1 = false;
            }
            return;
        }
        *told = (s.id.clone(), enough);
        let yt = self.yt.clone();
        tokio::spawn(async move {
            if let Err(e) = yt.listened(&token, &s, dur, enough.then_some(at)).await {
                log::warn!("ListenBrainz: {e:#}");
            }
        });
    }
}

impl crate::yt::Yt {
    /// `heard`: for how long so far; none: it has only started.
    async fn listened(&self, token: &str, s: &Song, dur: f64, heard: Option<f64>) -> anyhow::Result<()> {
        let mut one = serde_json::json!({"track_metadata": {"artist_name": s.artist, "track_name": s.title, "additional_info": {
            "media_player": "MeeTune", "submission_client": "MeeTune", "music_service": "music.youtube.com", "origin_url": format!("https://music.youtube.com/watch?v={}", s.id), "duration_ms": (dur * 1000.0) as u64}}});
        if let Some(h) = heard {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
            one["listened_at"] = now.saturating_sub(h as u64).into();
        }
        let body = serde_json::json!({"listen_type": if heard.is_some() { "single" } else { "playing_now" }, "payload": [one]});
        self.http.post("https://api.listenbrainz.org/1/submit-listens").header("Authorization", format!("Token {token}")).json(&body).timeout(Duration::from_secs(10)).send().await?.error_for_status()?;
        Ok(())
    }

    /// An album or a playlist into the account's library, or out of it.
    pub async fn collect(&self, list: &str, on: bool) -> anyhow::Result<()> {
        self.change_with(if on { "like/like" } else { "like/removelike" }, serde_json::json!({"target": {"playlistId": list}})).await.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yt_music::Shape;

    fn song(id: &str) -> Song {
        Song { id: id.into(), title: format!("Song {id}"), ..Default::default() }
    }

    fn ids(songs: &[Song]) -> String {
        songs.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn a_fade_keeps_the_loudness() {
        assert_eq!((cross(0.0).0, cross(1.0).0, cross(9.0).0), (0.0, 1.0, 1.0));
        for i in 0..=10 {
            let (new, old) = cross(i as f64 / 10.0);
            // mpv's volume is a cube of the amplitude; power is that squared.
            assert!((new.powi(6) + old.powi(6) - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn parts_that_arent_music_are_passed_together() {
        let part = |start: f64, end: f64| Segment { start, end, category: String::new() };
        let parts = [part(0.0, 10.0), part(10.0, 12.0), part(100.0, 120.0)];
        assert_eq!([past(&parts, 0.0), past(&parts, 11.0), past(&parts, 12.0), past(&parts, 119.9)], [Some(12.0), Some(12.0), None, None]);
    }

    #[test]
    fn the_queue_moves_and_mixes() {
        let mut t = MeeTune::default();
        t.kept.queue = ["a", "b", "c", "d", "e"].map(song).to_vec();
        t.kept.at = 1;
        t.move_to(4, 2);
        assert_eq!(ids(&t.kept.queue), "abecd");
        t.move_to(2, 5);
        assert_eq!(ids(&t.kept.queue), "abcde");
        // Not before what plays, and what played doesn't move.
        t.move_to(3, 0);
        t.move_to(0, 4);
        assert_eq!(ids(&t.kept.queue), "abdce");
        t.mix_in(["a", "x", "c", "y"].map(song).to_vec());
        assert_eq!(ids(&t.kept.queue), "abdcex");
        assert_eq!(ids(&mixed(["a", "b", "c", "d"].map(song).to_vec(), ["x", "y"].map(song).to_vec())), "abcxd");
    }

    #[test]
    fn links_open_their_page_and_words_dont() {
        let id = |a: Option<Act>| match a {
            Some(Act::Open(View::Page { id, .. })) => id,
            Some(Act::Song(s)) => s.id,
            _ => String::new(),
        };
        assert_eq!(id(linked("https://music.youtube.com/watch?v=abcdefghijk&si=1")), "abcdefghijk");
        assert_eq!(id(linked("https://music.youtube.com/playlist?list=PL12&si=1")), "VLPL12");
        assert_eq!(id(linked("https://music.youtube.com/browse/MPREb_1?x")), "MPREb_1");
        assert_eq!(id(linked("https://music.youtube.com/channel/UC12")), "UC12");
        assert!(linked("abcdefghijk").is_none());
    }

    #[test]
    fn explicit_songs_go_and_the_find_field_narrows() {
        let list = |songs: Vec<Song>| Shelf { items: songs.into_iter().map(Item::Song).collect(), shape: Shape::List, ..Default::default() };
        let mut p = Music { shelves: vec![list(vec![song("a"), Song { explicit: true, ..song("b") }]), list(vec![Song { explicit: true, ..song("c") }])], ..Default::default() };
        assert_eq!(found(&p, " SONG B").iter().map(|s| s.items.len()).collect::<Vec<_>>(), [1]);
        clean(&mut p);
        assert_eq!((p.shelves.len(), p.shelves[0].items.len()), (1, 1));
    }
}
