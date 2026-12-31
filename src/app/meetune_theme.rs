//! MeeTune's themes, in the format of Aeri (GPL 3), whose themes these are; most of those began as
//! Better Lyrics' (see THIRD_PARTY.md). With none picked MeeTune has MeeTube's own glass.
//! A theme file has far more in it than is drawn here: what isn't known is left out.

use std::sync::{LazyLock, RwLock};

use serde::Deserialize;

use super::browse::section;
use super::customize::tiles;
use super::meetune_look::Skin;
use super::*;
use crate::kawarp::{Kawarp, Params};

macro_rules! bundled {
    ($($id:literal)*) => { [$(include_str!(concat!("../../assets/themes/", $id, ".json"))),*] };
}
const BUNDLED: [&str; 30] = bundled!(
    "aeri" "ad-nextgen" "apple-music" "apple-music-v3" "burn" "clarity-theme" "classic" "colorful-vocals" "darky" "dynamic-background" "eblp" "expressive" "fluent" "glassy-blur" "lucid"
    "lyric-glow" "material3" "minimal" "minimalism-music" "modern-player" "opacity-based-karaoke" "recover-theme" "spicy-for-ytm" "spinning-record" "spotifont" "spotlight" "sustain"
    "thejosueps-equal-tweaks-id" "wolfthee-theme-bytm" "youtube-tv-theme"
);
/// A theme file is a few kilobytes.
const LARGEST: u64 = 512 * 1024;

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Theme {
    pub(super) id: String,
    pub(super) name: String,
    creators: Vec<String>,
    accent: String,
    background: Ground,
    pub(super) lyrics: Words,
    pub(super) cover: Cover,
    pub(super) now_playing: Now,
    pub(super) chrome: Chrome,
    app: Pages,
}

#[derive(Clone, Deserialize)]
#[serde(default)]
struct Ground {
    mode: String,
    solid: String,
    solid_light: String,
    intensity: f32,
    saturation: f32,
    speed: f32,
    scale: f32,
    np_dim: f32,
    page_dim: f32,
    scrim: f32,
    overlays: Vec<Light>,
    crossfade_secs: f32,
}

impl Default for Ground {
    fn default() -> Self {
        Self { mode: "cover_static".into(), solid: "#030303".into(), solid_light: String::new(), intensity: 1.0, saturation: 1.5, speed: 1.0, scale: 1.2, np_dim: 0.25, page_dim: 0.5, scrim: 0.0, overlays: Vec::new(), crossfade_secs: 1.4 }
    }
}

/// A round light over the background, in parts of the window.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Light {
    color: String,
    alpha: f32,
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub(super) struct Words {
    align: String,
    rem: f32,
    font_rem: Vec<[f32; 2]>,
    /// How far down the line sung now is.
    pub(super) anchor: f32,
    /// "sweep", "word" or "line".
    pub(super) fill: String,
    pub(super) dim_alpha: f32,
    sung_color: String,
    /// How clear lines are and how blurred, by how far they are from the one sung now.
    pub(super) past: Vec<[f32; 2]>,
    pub(super) upcoming: Vec<[f32; 2]>,
    pub(super) rest_scale: f32,
    pub(super) active_scale: f32,
    pub(super) word_rise_px: f32,
    pub(super) word_bounce: Option<Bounce>,
    pub(super) letter_wave: Wave,
    pub(super) glow_alpha: f32,
    pub(super) glow_rem: f32,
    pub(super) instrumental: String,
}

impl Default for Words {
    fn default() -> Self {
        Self {
            align: "left".into(), rem: 10.0, font_rem: vec![[0.0, 3.0]], anchor: 0.37, fill: "sweep".into(), dim_alpha: 0.3, sung_color: "white".into(), past: Vec::new(), upcoming: Vec::new(),
            rest_scale: 0.95, active_scale: 1.0, word_rise_px: 0.0, word_bounce: None, letter_wave: Wave::default(), glow_alpha: 0.5, glow_rem: 0.8, instrumental: "note".into(),
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default)]
pub(super) struct Bounce {
    /// In parts of the letters' size.
    pub(super) lift: f32,
    pub(super) secs: f32,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default)]
pub(super) struct Wave {
    pub(super) on: bool,
    pub(super) crest: f32,
}

impl Default for Wave {
    fn default() -> Self {
        Self { on: true, crest: 0.05 }
    }
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub(super) struct Cover {
    shape: String,
    radius: f32,
    radius_pct: Option<f32>,
    size: f32,
    pub(super) shadow: f32,
    pub(super) outline: [f32; 2],
}

impl Default for Cover {
    fn default() -> Self {
        Self { shape: "rounded".into(), radius: 3.0, radius_pct: None, size: 1.0, shadow: 0.0, outline: [0.0; 2] }
    }
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub(super) struct Now {
    title_align: String,
    title_px: f32,
    pub(super) show_title: bool,
}

impl Default for Now {
    fn default() -> Self {
        Self { title_align: "center".into(), title_px: 24.0, show_title: true }
    }
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub(super) struct Chrome {
    /// "docked" or "floating".
    player_bar: String,
    bar_height: f32,
    bar_radius: f32,
    bar_color: String,
    bar_max_px: Option<f32>,
    bar_border_alpha: Option<f32>,
    bar_layout: String,
    /// "top" or "bottom" of the bar, or "above_transport".
    progress_at: String,
    progress_px: f32,
    progress_color: String,
    progress_gradient: Vec<String>,
    play_button: String,
}

impl Default for Chrome {
    fn default() -> Self {
        Self {
            player_bar: "docked".into(), bar_height: 72.0, bar_radius: 18.0, bar_color: String::new(), bar_max_px: None, bar_border_alpha: None, bar_layout: "song_left".into(), progress_at: "top".into(), progress_px: 3.0,
            progress_color: "accent".into(), progress_gradient: Vec::new(), play_button: "disc".into(),
        }
    }
}

#[derive(Clone, Deserialize)]
#[serde(default)]
struct Pages {
    /// "same" as the large player's, "static", "accent" or "solid".
    page_bg: String,
    page_dim: Option<f32>,
    sidebar: String,
    nav: String,
    nav_item: Item,
    card_radius: f32,
    menu_color: String,
    text_dim: String,
    text_color: String,
    accent_controls: bool,
}

impl Default for Pages {
    fn default() -> Self {
        Self { page_bg: "solid".into(), page_dim: None, sidebar: "transparent".into(), nav: "pill".into(), nav_item: Item::default(), card_radius: 3.0, menu_color: String::new(), text_dim: "#aaaaaa".into(), text_color: String::new(), accent_controls: false }
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Item {
    radius: Option<f32>,
}

/// "#rgb", "#rrggbb" or with what is see-through after it, which is left out.
fn hex(s: &str) -> Option<Color32> {
    let s = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(s.get(..6).or(s.get(..3))?, 16).ok()?;
    let c = if s.len() >= 6 { [v >> 16, v >> 8, v] } else { [(v >> 8 & 15) * 17, (v >> 4 & 15) * 17, (v & 15) * 17] };
    Some(Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8))
}

/// Where the seek bar is.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Seek {
    Under,
    Top,
    Bottom,
}

impl Theme {
    fn parse(json: &str) -> anyhow::Result<Self> {
        let mut t: Self = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
        t.id = t.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect();
        t.name = t.name.trim().chars().take(40).collect();
        anyhow::ensure!(!t.id.is_empty() && !t.name.is_empty(), "no id or name");
        Ok(t)
    }

    pub(super) fn by(&self) -> String {
        self.creators.join(", ")
    }

    /// Its accent, or `cover`'s; one on which `INK` reads.
    fn accent(&self, dark: bool, cover: Color32) -> Color32 {
        // White, on a light window, is no accent.
        let own = hex(&self.accent).filter(|c| dark || glass::contrast(*c, Color32::WHITE) > 1.5).unwrap_or(cover);
        let [r, g, b] = glass::readable([own.r(), own.g(), own.b()]);
        Color32::from_rgb(r, g, b)
    }

    /// The window's colours and shapes in it.
    pub(super) fn look(&self, dark: bool, cover: Color32) -> glass::Dress {
        let own = glass::own(dark);
        let accent = self.accent(dark, cover);
        let base = hex(if dark { &self.background.solid } else { &self.background.solid_light }).unwrap_or_else(|| {
            // Near white, with a trace of the dark one's hue.
            let tint = |c: u8| 243 + (c as u32 * 9 / 255) as u8;
            hex(&self.background.solid).filter(|_| !dark).map_or(own.base, |c| Color32::from_rgb(tint(c.r()), tint(c.g()), tint(c.b())))
        });
        let ink = |c: &str, own: Color32, least: f32| hex(c).filter(|c| dark && glass::contrast(*c, base) >= least).unwrap_or(own);
        let solid = hex(&self.app.menu_color).filter(|_| dark).unwrap_or_else(|| if dark { glass::mix(base, Color32::WHITE, 0.08) } else { own.solid });
        let clear = self.app.sidebar == "glass";
        let glass = Glass {
            base,
            solid,
            text: ink(&self.app.text_color, own.text, 7.0),
            weak: ink(&self.app.text_dim, own.weak, 4.5),
            sheen: if clear { own.sheen } else { Color32::TRANSPARENT },
            rim: if clear { own.rim } else { own.line },
            accent,
            ..own
        };
        // White, where that is what the text is.
        let seek = |c: &str| match c {
            "white" => glass.text,
            "accent" | "cover" => accent,
            c => hex(c).filter(|c| glass::contrast(*c, solid) >= 1.5).unwrap_or(accent),
        };
        // A very light cover's colour is no line on a white bar.
        let seek = |c: &str| Some(seek(c)).filter(|c| glass::contrast(*c, solid) >= 1.2).unwrap_or(glass.text);
        let gradient = <[String; 3]>::try_from(self.chrome.progress_gradient.clone()).ok().map(|c| c.map(|c| seek(&c)));
        glass::Dress {
            glass,
            radius: self.app.card_radius.clamp(0.0, 28.0),
            seek: seek(&self.chrome.progress_color),
            gradient,
            line: self.chrome.progress_px.clamp(2.0, 8.0),
            nav: match self.app.nav.as_str() {
                "text" => glass::Nav::Text,
                "bar" => glass::Nav::Bar,
                "inverse" => glass::Nav::Inverse,
                "accent" => glass::Nav::Accent,
                _ => glass::Nav::Pill,
            },
            nav_radius: self.app.nav_item.radius.unwrap_or(22.0).clamp(0.0, 22.0),
        }
    }

    // What of it `Skin` has too, which a pick sets.

    /// How large the words are, in a window `w` wide.
    pub(super) fn words_size(&self, w: f32) -> f32 {
        let l = &self.lyrics;
        l.rem * l.font_rem.iter().rfind(|s| s[0] <= w).or(l.font_rem.first()).map_or(3.0, |s| s[1])
    }

    pub(super) fn centred(&self) -> bool {
        self.lyrics.align == "center"
    }

    /// The cover is a record: with a rim?
    pub(super) fn record(&self) -> Option<bool> {
        match self.cover.shape.as_str() {
            "record" => Some(true),
            "circle" => Some(false),
            _ => None,
        }
    }

    // The bar.

    pub(super) fn floats(&self) -> bool {
        self.chrome.player_bar == "floating"
    }

    pub(super) fn bar_width(&self) -> f32 {
        self.chrome.bar_max_px.unwrap_or(1100.0).clamp(560.0, 1600.0)
    }

    pub(super) fn bar_height(&self) -> f32 {
        // With the seek bar under the buttons it is as high as MeeTune's own.
        if self.seek_at() == Seek::Under { 80.0 } else { self.chrome.bar_height.clamp(60.0, 92.0) }
    }

    pub(super) fn bar_radius(&self) -> f32 {
        if self.floats() { self.chrome.bar_radius.clamp(0.0, self.bar_height() / 2.0) } else { 0.0 }
    }

    pub(super) fn seek_at(&self) -> Seek {
        match self.chrome.progress_at.as_str() {
            "top" => Seek::Top,
            "bottom" => Seek::Bottom,
            _ => Seek::Under,
        }
    }

    /// The song is in the middle of the bar, and the buttons before it.
    pub(super) fn song_middle(&self) -> bool {
        self.chrome.bar_layout == "song_middle"
    }

    pub(super) fn bar(&self, p: &egui::Painter, g: &Glass, bar: Rect, r: f32) {
        // Solid, whatever it says: nothing here blurs what scrolls by behind it.
        p.rect_filled(bar, r, hex(&self.chrome.bar_color).filter(|_| g.dark).unwrap_or(g.solid));
        let edge = egui::Stroke::new(1.0, self.chrome.bar_border_alpha.map_or(g.line, |a| g.text.gamma_multiply(a.clamp(0.0, 1.0))));
        if self.floats() {
            p.rect_stroke(bar, r, edge, egui::StrokeKind::Inside);
        } else {
            p.hline(bar.x_range(), bar.top(), edge);
        }
    }

    /// What is behind play, and the ink on it.
    pub(super) fn play(&self, p: &egui::Painter, g: &Glass, r: Rect) -> Color32 {
        let (fill, ink) = match self.chrome.play_button.as_str() {
            "bare" => return g.text,
            "ghost" => (g.surf, g.text),
            "accent" => (g.accent, INK),
            _ if self.app.accent_controls => (g.accent, INK),
            _ => (g.text, g.base),
        };
        p.circle_filled(r.center(), r.height() / 2.0, fill);
        ink
    }

    pub(super) fn bare_play(&self) -> bool {
        self.chrome.play_button == "bare"
    }

    // The large player.

    pub(super) fn cover_radius(&self, size: f32) -> f32 {
        self.cover.radius_pct.map_or(self.cover.radius, |p| p * size).clamp(0.0, 40.0)
    }

    pub(super) fn cover_size(&self) -> f32 {
        self.cover.size.clamp(0.6, 1.2)
    }

    pub(super) fn title_px(&self) -> f32 {
        self.now_playing.title_px.clamp(18.0, 34.0)
    }

    pub(super) fn title_centred(&self) -> bool {
        self.now_playing.title_align != "left"
    }

    /// The colour of what has been sung.
    pub(super) fn sung(&self, g: &Glass) -> Color32 {
        let own = match self.lyrics.sung_color.as_str() {
            "accent" | "cover" => Some(g.accent),
            c => hex(c),
        };
        own.filter(|c| glass::contrast(*c, g.base) >= 2.5).unwrap_or(g.text)
    }
}

/// The bundled ones, then those that were added.
static THEMES: LazyLock<RwLock<Vec<Arc<Theme>>>> = LazyLock::new(|| {
    let read = |json: &str| Theme::parse(json).inspect_err(|e| log::warn!("a theme: {e}")).ok().map(Arc::new);
    let mut all: Vec<_> = BUNDLED.iter().filter_map(|t| read(t)).collect();
    let files = folder().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path());
    let mut added: Vec<_> = files.filter(|f| f.extension().is_some_and(|e| e == "json")).filter_map(|f| read(&load(&f).ok()?)).collect();
    added.sort_by(|a, b| a.name.cmp(&b.name));
    added.into_iter().for_each(|t| put(&mut all, t));
    RwLock::new(all)
});

/// Adds it, in place of the one of the same id.
fn put(all: &mut Vec<Arc<Theme>>, t: Arc<Theme>) {
    match all.iter_mut().find(|a| a.id == t.id) {
        Some(a) => *a = t,
        None => all.push(t),
    }
}

fn folder() -> Option<std::path::PathBuf> {
    crate::session::data_dir().map(|d| d.join("themes"))
}

fn load(file: &std::path::Path) -> anyhow::Result<String> {
    anyhow::ensure!(file.metadata()?.len() <= LARGEST, "too large");
    Ok(std::fs::read_to_string(file)?)
}

pub(super) fn find(id: &str) -> Option<Arc<Theme>> {
    if id.is_empty() {
        return None;
    }
    THEMES.read().unwrap().iter().find(|t| t.id == id).cloned()
}

#[cfg(test)]
pub(super) fn ids() -> Vec<String> {
    THEMES.read().unwrap().iter().map(|t| t.id.clone()).collect()
}

/// Keeps the theme in `file` beside the settings, in place of one of the same id. Its id.
fn add(file: &std::path::Path) -> anyhow::Result<String> {
    let json = load(file)?;
    let t = Theme::parse(&json)?;
    let to = folder().ok_or_else(|| anyhow::anyhow!("no folder"))?;
    std::fs::create_dir_all(&to)?;
    std::fs::write(to.join(format!("{}.json", t.id)), &json)?;
    let id = t.id.clone();
    put(&mut THEMES.write().unwrap(), Arc::new(t));
    Ok(id)
}

/// The background, from one frame to the next.
#[derive(Default)]
pub(super) struct Back {
    kawarp: Kawarp,
    /// The song whose cover it has, and since when.
    song: String,
    since: f64,
    /// Its own clock: it stands still while nothing plays.
    time: f32,
    last: f64,
    /// It is over the window's own ground.
    pub(super) over: bool,
}

impl Back {
    pub(super) fn destroy(&self, gl: &glow::Context) {
        self.kawarp.destroy(gl);
    }
}

impl App {
    /// Puts the theme's colours on while MeeTune has the window, and the app's own back after it.
    pub(super) fn tune_theme(&mut self) {
        let dark = self.ctx.theme() == egui::Theme::Dark;
        let theme = self.tune.kept.skin.theme().filter(|_| self.tune.on).map(|t| {
            let cover = self.tune.wash.as_ref().and_then(|w| glass::vivid(&w.1)).map_or_else(glass::own_accent, |[r, g, b]| Color32::from_rgb(r, g, b));
            t.look(dark, cover)
        });
        if glass::set_theme(theme) {
            glass::style(&self.ctx);
        }
    }

    /// The theme's background over all of `win`, if it has one here.
    pub(super) fn tune_back_drop(&mut self, ui: &Ui, g: &Glass, win: Rect) {
        let open = self.tune.open;
        let still = glass::tune().still;
        let playing = self.tune.playing;
        let theme = self.tune.kept.skin.theme().filter(|_| self.tune.on);
        let b = &mut self.tune.back;
        b.over = false;
        let Some(t) = theme else { return };
        let ground = &t.background;
        let now = ui.input(|i| i.time);
        if let Some((id, img)) = self.tune.wash.as_ref().filter(|w| w.0 != b.song) {
            b.kawarp.set(img);
            (b.song, b.since) = (id.clone(), now);
        }
        let mode = match (open, t.app.page_bg.as_str()) {
            _ if !self.tune.kept.skin.colours => "solid",
            (true, _) | (false, "same") => ground.mode.as_str(),
            (_, "static") => "cover_static",
            (_, "accent") => "accent_gradient",
            _ => "solid",
        };
        let p = ui.painter();
        let mut whole = Rect::NOTHING;
        match mode {
            "solid" => {}
            "accent_gradient" => {
                whole = win;
                glass::fade(p, win.with_max_y(win.top() + win.height() * 0.7), 0.0, glass::mix(g.base, g.accent, if g.dark { 0.3 } else { 0.22 }), g.base);
            }
            // The cover as it is, for as much of the window as it fills.
            "cover_fullbleed" => {
                if let Some(s) = self.tune.kept.queue.get(self.tune.kept.at).filter(|s| !s.pic.is_empty()) {
                    whole = win;
                    if let (Some(tex), shown) = browse::texture(ui, &s.pic, win) {
                        p.image(tex, win, shorts::cover(ui, &s.pic, win), Color32::WHITE.gamma_multiply(shown * ground.np_dim.clamp(0.0, 0.4)));
                    }
                }
            }
            _ if b.song.is_empty() => {}
            _ => {
                whole = win;
                let moves = mode == "kawarp" && !still && playing;
                if moves {
                    b.time += (now - b.last).clamp(0.0, 0.1) as f32 * ground.speed.clamp(0.0, 8.0);
                }
                let blend = if still { 1.0 } else { ((now - b.since) as f32 / ground.crossfade_secs.max(0.05)).clamp(0.0, 1.0) };
                if moves || blend < 1.0 {
                    ui.ctx().request_repaint_after(Duration::from_millis(33));
                }
                let dim = if open { ground.np_dim } else { t.app.page_dim.unwrap_or(ground.page_dim) };
                b.kawarp.paint(p, win, Params {
                    time: b.time,
                    blend: blend * blend * (3.0 - 2.0 * blend),
                    intensity: if mode == "kawarp" { ground.intensity.clamp(0.0, 2.0) } else { 0.0 },
                    scale: ground.scale.clamp(1.0, 3.0),
                    saturation: ground.saturation.clamp(0.0, 4.0),
                    dim: (dim * (1.0 - ground.scrim)).clamp(0.0, 1.0),
                    // Black or white text is on it, the lighter kind of it on the pages.
                    most: match (g.dark, open) {
                        (true, true) => 0.34,
                        (true, false) => 0.24,
                        (false, true) => 0.28,
                        (false, false) => 0.2,
                    },
                    base: g.base,
                });
            }
        }
        b.last = now;
        for l in ground.overlays.iter().take(8).filter(|_| open) {
            whole = win;
            let Some(c) = hex(&l.color) else { continue };
            light(p, win.lerp_inside(vec2(l.x, l.y)), vec2(l.rx, l.ry) * win.size(), c.gamma_multiply(l.alpha.clamp(0.0, 0.5)));
        }
        b.over = whole.is_positive();
    }

    /// The themes to pick from, at the top of MeeTune's settings.
    pub(super) fn tune_themes(&mut self, ui: &mut Ui, g: &Glass) {
        let dropped = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path()).find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))).map(|p| p.to_path_buf()));
        let mut picked = None;
        if let Some(file) = dropped.or_else(|| customize::picked("json")) {
            match add(&file) {
                Ok(id) => picked = Some(id),
                Err(e) => {
                    log::warn!("{}: {e}", file.display());
                    self.say("This isn't a theme");
                }
            }
        }
        let all = THEMES.read().unwrap().clone();
        let now = self.tune.kept.skin.theme();
        let win = ui.ctx().content_rect().width();
        section(ui, g, "Themes", |ui| {
            let names: Vec<&str> = std::iter::once("MeeTune").chain(all.iter().map(|t| t.name.as_str())).collect();
            let at = now.as_ref().and_then(|n| all.iter().position(|t| t.id == n.id)).map_or(0, |i| i + 1);
            let pick = ui.push_id("themes", |ui| tiles(ui, g, &names, at, 150.0, 118.0, |ui, i, r| small(ui, i.checked_sub(1).map(|i| &*all[i]), r))).inner;
            if let Some(i) = pick {
                picked = Some(i.checked_sub(1).map_or_else(String::new, |i| all[i].id.clone()));
            }
            ui.add_space(10.0);
            let by = now.map(|t| t.by()).filter(|b| !b.is_empty()).map_or_else(String::new, |by| trf!("By {}", by));
            let about = if by.is_empty() { tr("A theme file for Aeri works here too. Drop it on this page.").to_owned() } else { by };
            browse::setting(ui, g, "Your own theme", &about, 130.0, |ui| {
                if cfg!(windows) && g.tonal(ui, None, tr("Choose…")).clicked() {
                    customize::browse_file(ui.ctx().clone(), "Themes (JSON)", "*.json", "Choose a theme");
                }
            });
        });
        if let Some(id) = picked {
            self.tune.kept.wear(find(&id), win);
        }
    }
}

impl super::meetune::Kept {
    /// Puts a theme on, or MeeTune's own look back as it was.
    pub(super) fn wear(&mut self, t: Option<Arc<Theme>>, win: f32) {
        match t {
            Some(t) => {
                let was = std::mem::take(&mut self.skin);
                if was.theme().is_none() {
                    self.own = Some(was.clone());
                }
                self.skin = Skin::of(&t, win);
                self.skin.colours = was.colours;
            }
            None => self.skin = self.own.take().unwrap_or_default(),
        }
    }
}

/// A soft round light.
fn light(p: &egui::Painter, c: egui::Pos2, r: egui::Vec2, ink: Color32) {
    const N: u32 = 48;
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, ink);
    for i in 0..=N {
        let to = egui::Vec2::angled(i as f32 / N as f32 * std::f32::consts::TAU) * r;
        m.colored_vertex(c + 0.5 * to, ink.gamma_multiply(0.4));
        m.colored_vertex(c + to, Color32::TRANSPARENT);
        if i > 0 {
            let k = 2 * i;
            m.add_triangle(0, k - 1, k + 1);
            m.add_triangle(k - 1, k, k + 1);
            m.add_triangle(k, k + 1, k + 2);
        }
    }
    p.add(m);
}

/// The large player with `t` on, or in glass, very small.
fn small(ui: &Ui, t: Option<&Theme>, r: Rect) {
    let dark = ui.visuals().dark_mode;
    let own = glass::own_accent();
    let look = t.map(|t| t.look(dark, own));
    let g = look.map_or_else(|| glass::own(dark), |l| l.glass);
    let r = Rect::from_center_size(r.center(), vec2((r.width() - 16.0).min(190.0), 80.0));
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, 8.0, g.base);
    // As if the cover were in the accent.
    let depth = t.map_or(0.35, |t| if t.background.mode == "solid" { 0.0 } else { (t.background.np_dim * 0.6).clamp(0.12, 0.5) });
    glass::fade(&p, r, 8.0, glass::mix(g.base, g.accent, depth), glass::mix(g.base, own, depth * 0.4));
    let pic = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(36.0, 36.0));
    if t.is_some_and(|t| t.record().is_some()) {
        p.circle_filled(pic.center(), 18.0, INK);
        p.circle_filled(pic.center(), 11.0, g.accent);
    } else {
        p.rect_filled(pic, t.map_or(6.0, |t| (t.cover_radius(360.0) / 3.0).min(12.0)), g.accent);
    }
    let sung = t.map_or(g.text, |t| t.sung(&g));
    for (i, w) in [0.62f32, 0.8, 0.5].into_iter().enumerate() {
        let line = Rect::from_min_size(pos2(pic.right() + 14.0, pic.top() + 2.0 + 12.0 * i as f32), vec2((r.right() - pic.right() - 26.0) * w, 6.0));
        p.rect_filled(line, 3.0, if i == 1 { sung } else { g.text.gamma_multiply(0.35) });
    }
    let floats = t.is_none_or(|t| t.floats());
    let bar = if floats { Rect::from_min_max(pos2(r.left() + 8.0, r.bottom() - 21.0), r.max - vec2(8.0, 6.0)) } else { r.with_min_y(r.bottom() - 17.0) };
    let round = if floats { t.map_or(5.0, |t| t.bar_radius() / 5.0).min(7.0) } else { 0.0 };
    match t {
        Some(t) => t.bar(&p, &g, bar, round),
        None => g.glass(&p, bar, round, g.solid),
    }
    let line = Rect::from_center_size(bar.center() + vec2(0.0, 3.0), vec2(bar.width() - 24.0, 2.0));
    p.rect_filled(line, 1.0, g.hov);
    p.rect_filled(line.with_max_x(line.center().x), 1.0, look.map_or_else(|| own, |l| l.seek));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_reads_in_the_dark_and_the_light() {
        let all = THEMES.read().unwrap();
        assert!(all.len() >= BUNDLED.len());
        for (i, t) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|o| o.id != t.id), "{}", t.id);
            for dark in [true, false] {
                for cover in [Color32::BLACK, Color32::WHITE, Color32::from_rgb(0xF2, 0x1F, 0x2B)] {
                    let l = t.look(dark, cover);
                    let g = l.glass;
                    for (ink, on, least) in [(g.text, g.base, 7.0), (g.weak, g.base, 4.5), (g.text, g.solid, 7.0), (g.weak, g.solid, 4.5), (INK, g.accent, 4.5), (l.seek, g.solid, 1.2), (t.sung(&g), g.base, 2.5)] {
                        assert!(glass::contrast(ink, on) >= least, "{} {dark}: {ink:?} on {on:?}", t.id);
                    }
                    let c = g.least_on_glass();
                    assert!(c >= 4.5, "{} {dark}: {c:.2} on a glass menu", t.id);
                }
            }
            assert!((10.0..=80.0).contains(&t.words_size(1400.0)), "{}", t.id);
        }
    }

    #[test]
    fn a_theme_is_worn_and_taken_off() {
        let mut k = super::super::meetune::Kept::default();
        let own: Skin = serde_json::from_str(r#"{"style":2,"size":30}"#).unwrap();
        k.skin = own.clone();
        k.wear(find("spinning-record"), 1400.0);
        assert!(k.skin.disc() && k.skin.theme().is_some());
        k.wear(find("spicy-for-ytm"), 1400.0);
        assert!(!k.skin.disc() && k.own == Some(own.clone()));
        k.wear(None, 1400.0);
        assert!(k.skin == own && k.own.is_none());
        // One that is gone leaves MeeTune's own look.
        assert!(serde_json::from_str::<Skin>(r#"{"theme":"gone","style":4}"#).unwrap().theme().is_none());
    }

    #[test]
    fn a_theme_file_can_be_anything() {
        assert!(Theme::parse("{}").is_err() && Theme::parse("[]").is_err() && Theme::parse(r##"{"id":"../..","name":"x"}"##).is_err());
        let t = Theme::parse(r##"{"id":"../my theme","name":"My","new":1,"chrome":{"bar_height":1e9,"bar_radius":-5},"accent":"#12"}"##).unwrap();
        assert_eq!((t.id.as_str(), t.bar_height(), t.bar_radius()), ("mytheme", 92.0, 0.0));
        assert_eq!((hex("#fff"), hex("#0a0B0c80"), hex("#é"), hex("white")), (Some(Color32::WHITE), Some(Color32::from_rgb(10, 11, 12)), None, None));
    }
}
