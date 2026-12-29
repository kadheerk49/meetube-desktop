//! Ask about this video, as in MeeTube on the phone: Gemini answers with the person's own API key. It reads the
//! transcript, each line with its time, and cites those times; one clicked seeks the video. A video without captions
//! goes as its YouTube link, which Gemini watches itself, at a low resolution to stay inside the free limits.

use serde_json::{Value, json};
use std::ops::Range;
use std::sync::Mutex;

use super::*;

const GEMINI: &str = "https://generativelanguage.googleapis.com/v1beta/models/";
const KEY_PAGE: &str = "https://aistudio.google.com/apikey";
/// Overload and the free limits hit one model at a time, so another usually answers.
const MODELS: [&str; 3] = ["gemini-flash-latest", "gemini-2.5-flash", "gemini-flash-lite-latest"];
/// How long each took on average, in seconds, and until when it is left alone.
static PACE: Mutex<[(f64, Option<Instant>); MODELS.len()]> = Mutex::new([(0.0, None); MODELS.len()]);
/// About an hour and a half of talk; of a longer transcript goes this much around what plays, in letters.
const TRANSCRIPT_MAX: usize = 100_000;
/// What a watched video may cost of the free 250k tokens a minute: a second is 32 of sound and 66 a frame.
const WATCH_TOKENS: f64 = 200_000.0;
const MIN_FPS: f64 = 0.1;
/// The longest part it can watch, in seconds.
const WATCH_MAX: f64 = WATCH_TOKENS / (32.0 + 66.0 * MIN_FPS);
const RULES: &str = "You answer questions about one YouTube video. You are given its title, description and transcript, where each line starts with its time, or the video itself. Be concise: short paragraphs, '- ' bullets for lists, **bold** for the key terms. After each claim cite where in the video it comes from as times in parentheses, like (1:23) or (1:23 - 2:05), using the transcript's times. If the video does not cover the question, say so in one line. Answer in the language of the question unless asked for another.";
/// What the field and the note under the chat take.
const FOOT_H: f32 = 84.0;

/// The chat about one video: kept while it stays open, and on disk once saved.
#[derive(Default)]
pub(super) struct Chat {
    /// The questions and their answers.
    turns: Vec<(String, String)>,
    draft: String,
    /// The question that waits for its answer, and whether it was sent.
    out: Option<(String, bool)>,
    /// The one that got none, and why.
    failed: Option<(String, String)>,
    /// What a viewer might ask, by Gemini; asked for once.
    ideas: Vec<String>,
    thought: bool,
    opened: bool,
    saved: bool,
    /// The last question comes into view.
    look: bool,
    /// So does the whole of it, where the page scrolls.
    pub(super) show: bool,
    given: Arc<tokio::sync::Mutex<Given>>,
}

/// What a question is about.
struct About {
    id: String,
    title: String,
    description: String,
    captions: Option<String>,
    at: f64,
    length: f64,
}

/// The video as Gemini has it.
#[derive(Default)]
struct Given {
    parts: Option<Value>,
    /// As its link.
    watched: bool,
    /// Gemini didn't open the link: the title and description do from then on.
    refused: bool,
    /// The part of a long one: once what plays leaves it, another goes.
    part: Option<Range<f64>>,
}

/// Gemini's own no.
#[derive(Debug)]
struct Refused {
    code: u16,
    reason: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Gemini: {} {}", self.code, self.reason)
    }
}
impl std::error::Error for Refused {}

impl Chat {
    pub(super) fn answered(&mut self, id: &str, q: String, a: Result<String, String>) {
        (self.out, self.look) = (None, true);
        match a {
            Ok(a) => {
                self.turns.push((q, a));
                if self.saved {
                    self.keep(id);
                }
            }
            Err(e) => self.failed = Some((q, e)),
        }
    }

    pub(super) fn thought(&mut self, ideas: Vec<String>) {
        self.ideas = ideas;
    }

    fn ask(&mut self, q: String) {
        (self.out, self.failed, self.look) = (Some((q, false)), None, true);
    }

    /// The one saved with the video.
    fn open(&mut self, id: &str) {
        self.opened = true;
        if let Some(turns) = file(id).and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()) {
            (self.turns, self.saved, self.look) = (turns, true, true);
        }
    }

    /// Writes it down, or takes it away.
    fn keep(&self, id: &str) {
        let Some(f) = file(id) else { return };
        let done = if self.saved { f.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&f, json!(self.turns).to_string())) } else { std::fs::remove_file(&f) };
        if let Err(e) = done {
            log::warn!("the chat about {id}: {e}");
        }
    }
}

fn file(id: &str) -> Option<std::path::PathBuf> {
    // Ids come from links too.
    let named = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    named.then(|| Some(crate::session::data_dir()?.join("ask").join(format!("{id}.json"))))?
}

impl App {
    /// What stands over the chat; whether it was closed.
    pub(in crate::app) fn ask_head(&mut self, ui: &mut Ui, id: &str) -> bool {
        let g = Glass::of(ui);
        let chat = &mut self.panel.ask;
        let mut closed = false;
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            closed = g.icon_button(ui, icon::CLOSE, 36.0, false, "Close").clicked();
            if !chat.turns.is_empty() {
                let (icon, tip) = if chat.saved { (icon::BOOKMARK_FILL, "Remove the saved chat") } else { (icon::BOOKMARK, "Save this chat with the video") };
                if g.icon_button(ui, icon, 36.0, false, tip).clicked() {
                    chat.saved = !chat.saved;
                    chat.keep(id);
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(tr("Ask about this video")).font(glass::bold(16.0)).color(g.text)).truncate());
            });
        });
        closed
    }

    /// The chat, and the field under it, which takes the key first. `max_h`: how tall it may be.
    pub(in crate::app) fn ask_view(&mut self, ui: &mut Ui, video: &Video, max_h: f32) {
        let g = Glass::of(ui);
        let keyed = !self.gemini.is_empty();
        if !self.panel.ask.opened {
            self.panel.ask.open(&video.id);
        }
        if keyed {
            self.ask_out(video);
        }
        let chat = &mut self.panel.ask;
        if std::mem::take(&mut chat.show) && max_h.is_finite() {
            ui.scroll_to_rect(Rect::from_min_size(ui.cursor().min, vec2(1.0, max_h)), None);
        }
        let (mut ask, mut seek) = (None, None);
        let room = (if max_h.is_finite() { max_h } else { ui.available_height() } - FOOT_H).max(60.0);
        egui::ScrollArea::vertical().id_salt(("ask", &video.id)).auto_shrink([false, max_h.is_finite()]).min_scrolled_height(room).max_height(room).show(ui, |ui| {
            if !keyed {
                ui.label(RichText::new(tr("Answers come from Gemini with your own free API key. Get one from Google AI Studio, then paste it below.")).size(14.0).color(g.text));
                ui.add_space(8.0);
                if g.tonal(ui, None, "Get a free key").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(KEY_PAGE));
                }
                return;
            }
            if chat.turns.is_empty() && chat.out.is_none() && chat.failed.is_none() {
                ui.spacing_mut().item_spacing.y = 8.0;
                for q in [tr("Summarize the video"), tr("What are the key points?")].into_iter().chain(chat.ideas.iter().map(String::as_str)) {
                    if idea(ui, &g, q) {
                        ask = Some(q.to_owned());
                    }
                }
                return;
            }
            let last = chat.turns.len() + usize::from(chat.out.is_some() || chat.failed.is_some()) - 1;
            for (i, (q, a)) in chat.turns.iter().enumerate() {
                question(ui, &g, q, chat.look && i == last);
                seek = seek.or(answer(ui, a));
                ui.add_space(20.0);
            }
            if let Some((q, _)) = &chat.out {
                question(ui, &g, q, chat.look);
                ui.horizontal(|ui| {
                    crate::loader::show(ui, 24.0);
                    ui.label(RichText::new(tr("Thinking…")).color(g.weak));
                });
            } else if let Some((q, e)) = &chat.failed {
                question(ui, &g, q, chat.look);
                if failed(ui, e) {
                    ask = Some(q.clone());
                }
            }
            chat.look = false;
            ui.add_space(12.0);
        });
        ui.add_space(8.0);
        let (field, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        ui.painter().rect_filled(field, 22.0, g.surf);
        let edit = egui::TextEdit::singleline(&mut chat.draft).password(!keyed).hint_text(tr(if keyed { "Ask a question…" } else { "Paste your Gemini API key" }));
        let edit = ui.put(Rect::from_min_max(field.min + vec2(16.0, 4.0), field.max - vec2(48.0, 4.0)), edit.frame(egui::Frame::NONE).align(Align2::LEFT_CENTER));
        let button = Rect::from_center_size(pos2(field.right() - 22.0, field.center().y), vec2(36.0, 36.0));
        let sent = g.icon_button(&mut ui.new_child(UiBuilder::new().id_salt("ask-send").max_rect(button)), icon::UP, 36.0, !chat.draft.trim().is_empty(), "Send").clicked();
        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) || sent {
            edit.request_focus();
            let text = chat.draft.trim();
            if !keyed {
                self.gemini = text.to_owned();
                crate::session::keep_gemini(&mut self.gemini);
                chat.draft.clear();
            } else if !text.is_empty() && chat.out.is_none() {
                ask = Some(std::mem::take(&mut chat.draft).trim().to_owned());
            }
        }
        ui.add(egui::Label::new(RichText::new(tr("AI can make mistakes, so double check it.")).size(12.0).color(g.weak)).truncate());
        if let Some(q) = ask {
            chat.ask(q);
        }
        if let Some(to) = seek {
            self.follow(Go::Seek(to));
        }
    }

    /// Sends what waits, once it is known what the video is and says.
    fn ask_out(&mut self, video: &Video) {
        let (Some(w), true) = (self.watches.get(&video.id), self.streams.contains_key(&video.id)) else { return };
        let chat = &self.panel.ask;
        let q = chat.out.as_ref().filter(|q| !q.1).map(|q| q.0.clone());
        let think = !chat.thought && chat.turns.is_empty() && chat.out.is_none();
        if q.is_none() && !think {
            return;
        }
        let playing = self.position_in(&video.id);
        let about = About {
            id: video.id.clone(),
            title: w.as_ref().map_or_else(|_| video.title.clone(), |w| filled(video, w).title),
            description: w.as_ref().map(|w| w.extra.description.text.clone()).unwrap_or_default(),
            captions: self.captions(&video.id).map(|c| c.url.clone()),
            at: playing.unwrap_or(0.0),
            length: playing.and(self.player.as_ref()).and_then(|p| Some(p.as_ref().ok()?.duration())).unwrap_or(0.0),
        };
        let (yt, key, given, turns) = (self.yt.clone(), self.gemini.clone(), chat.given.clone(), chat.turns.clone());
        let chat = &mut self.panel.ask;
        if let Some(q) = q {
            chat.out = Some((q.clone(), true));
            self.spawn(async move {
                let a = gemini(&yt, GEMINI, &key, &about, &given, &turns, &q, false).await;
                if let Err(e) = &a {
                    log::warn!("ask: {e:#}");
                }
                Msg::Panel(about.id, Got::Answer(q, a.map_err(|e| in_words(&e))))
            });
        } else {
            chat.thought = true;
            let language = crate::lang::all().find(|l| l.0 == crate::lang::hl()).map_or("English", |l| l.1);
            let q = format!("Write 3 short questions (at most 8 words each) a viewer might ask about this video, in {language}. Reply with only a JSON array of strings.");
            self.spawn(async move {
                let a = gemini(&yt, GEMINI, &key, &about, &given, &[], &q, true).await;
                let ideas = a.and_then(|a| Ok(serde_json::from_str::<Vec<String>>(a.trim())?));
                if let Err(e) = &ideas {
                    log::warn!("ask, questions: {e:#}");
                }
                Msg::Panel(about.id, Got::Ideas(ideas.unwrap_or_default().into_iter().filter(|q| !q.trim().is_empty()).take(3).collect()))
            });
        }
    }
}

// ---------------------------------------------------------------------- Gemini

/// Its answer to `q`, after what was said before; as JSON, or in words.
async fn gemini(yt: &Yt, base: &str, key: &str, about: &About, given: &tokio::sync::Mutex<Given>, turns: &[(String, String)], q: &str, as_json: bool) -> anyhow::Result<String> {
    let (parts, watched) = give(yt, about, given).await;
    let a = any_model(yt, base, key, &body(&parts, watched, turns, q, as_json), watched).await;
    // Some links it can't open (premieres, long streams, restricted videos), with the same code as for a bad key.
    let closed = |e: &anyhow::Error| e.downcast_ref::<Refused>().is_some_and(|r| r.code == 400 && !r.reason.contains("API key"));
    if !watched || !a.as_ref().is_err_and(closed) {
        return a;
    }
    *given.lock().await = Given { refused: true, ..Default::default() };
    let (parts, watched) = give(yt, about, given).await;
    any_model(yt, base, key, &body(&parts, watched, turns, q, as_json), watched).await
}

/// The video for Gemini, and whether that is its link.
async fn give(yt: &Yt, about: &About, given: &tokio::sync::Mutex<Given>) -> (Value, bool) {
    let mut g = given.lock().await;
    if let Some(p) = &g.parts && g.part.as_ref().is_none_or(|r| r.contains(&about.at)) {
        return (p.clone(), g.watched);
    }
    (g.part, g.watched) = (None, false);
    let (words, now) = (format!("Title: {}\n\nDescription:\n{}", about.title, about.description), hms(about.at));
    let lines = match &about.captions {
        Some(url) => yt.transcript(url).await.unwrap_or_else(|e| {
            log::warn!("ask, transcript: {e:#}");
            Vec::new()
        }),
        None => Vec::new(),
    };
    let parts = if !lines.is_empty() {
        let r = around(&lines, about.at, TRANSCRIPT_MAX);
        let mut note = String::new();
        if r.len() < lines.len() {
            g.part = Some(if r.start == 0 { 0.0 } else { lines[r.start].at }..lines.get(r.end).map_or(f64::INFINITY, |l| l.at));
            note = format!("\n\nThe video is long: this is only the part of its transcript around where the viewer is now ({now}). If a question needs another part, say so.");
        }
        let said: Vec<_> = lines[r].iter().map(|l| format!("{} {}", hms(l.at), l.text)).collect();
        json!([{"text": format!("{words}{note}\n\nTranscript:\n{}", said.join("\n"))}])
    } else if g.refused {
        json!([{"text": words}])
    } else {
        g.watched = true;
        let mut file = json!({"fileData": {"fileUri": format!("https://www.youtube.com/watch?v={}", about.id)}});
        let mut note = String::new();
        let fps = watch_fps(about.length.min(WATCH_MAX));
        if fps < 1.0 {
            file["videoMetadata"]["fps"] = json!(fps);
        }
        if about.length > WATCH_MAX {
            let from = (about.at - WATCH_MAX / 2.0).clamp(0.0, about.length - WATCH_MAX).floor();
            let to = from + WATCH_MAX.floor();
            (file["videoMetadata"]["startOffset"], file["videoMetadata"]["endOffset"]) = (json!(format!("{from}s")), json!(format!("{to}s")));
            note = format!("\n\nThe video is {} long: you see only {} to {}, around where the viewer is now ({now}). Cite times of the whole video. If a question needs another part, say so.", hms(about.length), hms(from), hms(to));
            g.part = Some(from..if to + 1.0 >= about.length { f64::INFINITY } else { to });
        }
        json!([file, {"text": words + &note}])
    };
    g.parts = Some(parts.clone());
    (parts, g.watched)
}

/// The lines around `at` that have `max` letters between them.
fn around(lines: &[Line], at: f64, max: usize) -> Range<usize> {
    let size = |i: usize| lines[i].text.chars().count() + 9;
    let here = lines.iter().rposition(|l| l.at <= at).unwrap_or(0);
    let (mut from, mut to, mut left) = (here, here, max);
    loop {
        let was = (from, to);
        if to < lines.len() && size(to) <= left {
            left -= size(to);
            to += 1;
        }
        if from > 0 && size(from - 1) <= left {
            from -= 1;
            left -= size(from);
        }
        if was == (from, to) {
            return from..to;
        }
    }
}

/// Frames a second for `secs` of video: 1 where that fits.
fn watch_fps(secs: f64) -> f64 {
    ((WATCH_TOKENS / secs.max(1.0) - 32.0) / 66.0).clamp(MIN_FPS, 1.0)
}

fn body(parts: &Value, watched: bool, turns: &[(String, String)], q: &str, as_json: bool) -> Value {
    let turn = |role: &str, text: &str| json!({"role": role, "parts": [{"text": text}]});
    let mut contents = vec![json!({"role": "user", "parts": parts}), turn("model", "I have the video. Ask away.")];
    contents.extend(turns.iter().flat_map(|(q, a)| [turn("user", q), turn("model", a)]));
    contents.push(turn("user", q));
    let mut config = json!({"temperature": 0.4});
    if as_json {
        config["responseMimeType"] = json!("application/json");
    }
    if watched {
        config["mediaResolution"] = json!("MEDIA_RESOLUTION_LOW");
    }
    json!({"systemInstruction": {"parts": [{"text": RULES}]}, "contents": contents, "generationConfig": config})
}

/// The answer of the fastest model that gives one.
async fn any_model(yt: &Yt, base: &str, key: &str, body: &Value, watched: bool) -> anyhow::Result<String> {
    let mut last = None;
    for i in route() {
        let start = Instant::now();
        let e = match one_model(yt, &format!("{base}{}:generateContent", MODELS[i]), key, body, watched).await {
            Ok(a) => {
                let (took, p) = (start.elapsed().as_secs_f64(), &mut PACE.lock().unwrap()[i]);
                *p = (if p.0 == 0.0 { took } else { (p.0 * 2.0 + took) / 3.0 }, None);
                return Ok(a);
            }
            Err(e) => e,
        };
        // Overloaded, one sometimes takes the question and never answers.
        let slow = e.downcast_ref::<reqwest::Error>().is_some_and(|e| e.is_timeout() && !e.is_connect());
        let e = if slow { Refused { code: 504, reason: String::new() }.into() } else { e };
        // The key or the question: another model would say the same.
        if !e.downcast_ref::<Refused>().is_some_and(|r| r.code == 429 || r.code == 404 || r.code >= 500) {
            return Err(e);
        }
        log::info!("ask: {} is busy", MODELS[i]);
        PACE.lock().unwrap()[i].1 = Some(Instant::now() + Duration::from_secs(60));
        last = Some(e);
    }
    Err(last.expect("there are models"))
}

/// The models, the fastest first, those never timed before them, and those busy a moment ago last.
fn route() -> [usize; MODELS.len()] {
    let (pace, now) = (*PACE.lock().unwrap(), Instant::now());
    let wait = |i: usize| pace[i].1.map_or(Duration::ZERO, |t| t.saturating_duration_since(now));
    let mut order = std::array::from_fn(|i| i);
    order.sort_by(|a, b| wait(*a).cmp(&wait(*b)).then(pace[*a].0.total_cmp(&pace[*b].0)));
    order
}

async fn one_model(yt: &Yt, url: &str, key: &str, body: &Value, watched: bool) -> anyhow::Result<String> {
    let mut key = reqwest::header::HeaderValue::from_str(key)?;
    key.set_sensitive(true);
    let r = yt.http.post(url).header("x-goog-api-key", key).timeout(Duration::from_secs(if watched { 120 } else { 30 })).json(body).send().await?;
    let code = r.status();
    let text = r.text().await?;
    let v: Value = serde_json::from_str(&text).unwrap_or_default();
    if !code.is_success() {
        return Err(Refused { code: code.as_u16(), reason: v["error"]["message"].as_str().unwrap_or_default().to_owned() }.into());
    }
    let parts = v["candidates"][0]["content"]["parts"].as_array();
    let said: String = parts.into_iter().flatten().filter(|p| p["thought"] != true).filter_map(|p| p["text"].as_str()).collect();
    anyhow::ensure!(!said.trim().is_empty(), "an answer without words");
    Ok(said)
}

/// Why there is no answer. Gemini's own words where it has some: the key, a region it isn't in.
fn in_words(e: &anyhow::Error) -> String {
    match e.downcast_ref::<Refused>() {
        Some(Refused { code: 429 | 504, .. }) => tr("The free Gemini limit is used up for now. Try again in a minute.").to_owned(),
        Some(r) if !r.reason.is_empty() && !r.reason.contains("API key") => format!("Gemini: {}", r.reason),
        None if !e.is::<reqwest::header::InvalidHeaderValue>() => tr("Gemini didn't answer. Check your connection and try again.").to_owned(),
        _ => tr("That Gemini key didn't work. Paste a new one in Settings, Playback, Gemini API key.").to_owned(),
    }
}

// ---------------------------------------------------------------------- what it looks like

/// A question to start from.
fn idea(ui: &mut Ui, g: &Glass, q: &str) -> bool {
    let w = ui.available_width();
    let galley = ui.painter().layout(q.to_owned(), glass::semibold(14.0), g.text, w - 60.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, galley.size().y + 26.0), Sense::click());
    ui.painter().rect_filled(rect, 16.0, g.surf);
    g.state(ui.painter(), rect, 16.0, g.text, &resp);
    paint_icon(ui, icon::ASK, pos2(rect.left() + 24.0, rect.center().y), 18.0, g.text);
    ui.painter().galley(rect.min + vec2(46.0, 13.0), galley, g.text);
    named(resp, q).clicked()
}

/// What was asked, at the right; `look`: it comes to the top.
fn question(ui: &mut Ui, g: &Glass, q: &str, look: bool) {
    let w = ui.available_width();
    let galley = ui.painter().layout(q.to_owned(), FontId::proportional(14.0), g.text, w * 0.85 - 28.0);
    let (row, resp) = ui.allocate_exact_size(vec2(w, galley.size().y + 20.0), Sense::hover());
    let bubble = row.with_min_x(row.right() - galley.size().x - 28.0);
    ui.painter().rect_filled(bubble, 18.0, g.hov);
    ui.painter().galley(bubble.min + vec2(14.0, 10.0), galley, g.text);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, q));
    if look {
        ui.scroll_to_rect(row, Some(Align::TOP));
    }
    ui.add_space(8.0);
}

/// Gemini's markdown, the little of it that answers use: headings, bullets and bold. The time clicked.
fn answer(ui: &mut Ui, md: &str) -> Option<f64> {
    let g = Glass::of(ui);
    let mut to = None;
    for line in md.lines().filter(|l| !l.trim().is_empty()) {
        let s = Said::of(line);
        let mut job = LayoutJob::default();
        let mut cuts: Vec<usize> = s.bold.iter().flat_map(|r| [r.start, r.end]).chain(s.links.iter().flat_map(|l| [l.0.start, l.0.end])).chain([0, s.text.len()]).collect();
        cuts.sort_unstable();
        for c in cuts.windows(2).filter(|c| c[0] < c[1]) {
            let font = if s.bold.iter().any(|r| r.contains(&c[0])) { glass::semibold(14.0) } else { FontId::proportional(14.0) };
            let ink = if s.links.iter().any(|l| l.0.contains(&c[0])) { link_ink(&g) } else { g.text };
            job.append(&s.text[c[0]..c[1]], 0.0, egui::TextFormat::simple(font, ink));
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if let Some(deep) = s.bullet {
                let (r, _) = ui.allocate_exact_size(vec2(if deep { 30.0 } else { 14.0 }, 18.0), Sense::hover());
                ui.painter().circle_filled(pos2(r.right() - 10.0, r.top() + 9.0), 2.0, g.text);
            }
            ui.vertical(|ui| {
                if let (Some(Go::Seek(at)), _) = linked(ui, job, &s.text, &s.links, 14.0) {
                    to = Some(at);
                }
            });
        });
    }
    to
}

/// A line of an answer: its words, what is bold, and the times in it.
struct Said {
    text: String,
    bold: Vec<Range<usize>>,
    links: Vec<(Range<usize>, Go)>,
    /// A bullet, and whether one under another.
    bullet: Option<bool>,
}

impl Said {
    fn of(line: &str) -> Self {
        let mut t = line.trim();
        let head = t.trim_start_matches('#');
        let heading = head.len() < t.len() && head.starts_with(' ');
        let mut bullet = None;
        if heading {
            t = head.trim_start();
        } else if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            (t, bullet) = (rest.trim_start(), Some(line.starts_with("  ") || line.starts_with('\t')));
        }
        let (mut text, mut bold) = (String::new(), Vec::new());
        for (i, piece) in t.split("**").enumerate() {
            let at = text.len();
            text += piece;
            if (heading || i % 2 == 1) && !piece.is_empty() {
                bold.push(at..text.len());
            }
        }
        let links = times(&text);
        Self { text, bold, links, bullet }
    }
}

/// The times in `text`: 1:23, 12:34 or 1:02:03.
fn times(text: &str) -> Vec<(Range<usize>, Go)> {
    let mut out = Vec::new();
    let mut at = 0;
    for run in text.split_inclusive(|c: char| !c.is_ascii_digit() && c != ':') {
        let word = run.trim_end_matches(|c: char| !c.is_ascii_digit());
        let parts: Vec<&str> = word.split(':').collect();
        if (2..=3).contains(&parts.len()) && (1..=2).contains(&parts[0].len()) && parts[1..].iter().all(|p| p.len() == 2) {
            let secs = parts.iter().fold(0, |s, p| s * 60 + p.parse::<u32>().unwrap_or(0));
            out.push((at..at + word.len(), Go::Seek(secs.into())));
        }
        at += run.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_as_it_is_meant() {
        let s = Said::of("  - **Baking** starts at (1:23 - 1:02:03), not 12:345 or 1:2.");
        assert_eq!((s.text.as_str(), s.bullet), ("Baking starts at (1:23 - 1:02:03), not 12:345 or 1:2.", Some(true)));
        assert!(s.bold.len() == 1 && s.bold[0] == (0..6));
        assert_eq!(s.links.iter().map(|l| (&s.text[l.0.clone()], l.1.clone())).collect::<Vec<_>>(), [("1:23", Go::Seek(83.0)), ("1:02:03", Go::Seek(3723.0))]);
        let s = Said::of("## In short: 0:05");
        assert!(s.text == "In short: 0:05" && s.bold.len() == 1 && s.links.len() == 1 && s.bullet.is_none());
        assert!(Said::of("#1 hit — 「3:04」").links == [(14..18, Go::Seek(184.0))]);
    }

    #[test]
    fn a_long_video_is_given_around_what_plays() {
        let lines: Vec<Line> = (0..100).map(|i| Line { at: i as f64, text: "x".into() }).collect();
        assert_eq!(around(&lines, 50.0, 1000), 0..100);
        assert_eq!(around(&lines, 50.0, 100), 45..55);
        assert_eq!(around(&lines, 0.0, 100), 0..10);
        assert_eq!(around(&lines, 99.0, 100), 90..100);
        assert!(watch_fps(0.0) == 1.0 && watch_fps(600.0) == 1.0 && (0.3..0.4).contains(&watch_fps(3600.0)) && watch_fps(WATCH_MAX) < 0.1001);
    }

    #[tokio::test]
    async fn another_model_answers_and_a_link_it_cant_open_goes_as_words() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let answers = [
                ("429 Too Many Requests", "{}"),
                ("400 Bad Request", r#"{"error": {"message": "Request contains an invalid argument."}}"#),
                ("200 OK", r#"{"candidates": [{"content": {"parts": [{"text": "Hm.", "thought": true}, {"text": "It bakes "}, {"text": "(1:23)."}]}}]}"#),
                ("400 Bad Request", r#"{"error": {"message": "API key not valid. Please pass a valid API key."}}"#),
            ];
            answers.map(|(status, body)| {
                let (mut s, _) = server.accept().unwrap();
                let (mut got, mut buf) = (Vec::new(), [0; 65536]);
                // The head, then as much as it says.
                loop {
                    let n = s.read(&mut buf).unwrap();
                    got.extend(&buf[..n]);
                    let text = String::from_utf8_lossy(&got).to_string();
                    if let Some((head, body)) = text.split_once("\r\n\r\n")
                        && let Some(len) = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ")?.parse::<usize>().ok())
                        && body.len() >= len
                    {
                        break;
                    }
                }
                write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                String::from_utf8_lossy(&got).to_string()
            })
        });
        let about = About { id: "v".into(), title: "Bread".into(), description: "How to".into(), captions: None, at: 0.0, length: 60.0 };
        let (yt, given) = (Yt::new(), Default::default());
        let turns = [("Who?".to_owned(), "Ann.".to_owned())];
        assert_eq!(gemini(&yt, &url, "k", &about, &given, &turns, "What?", false).await.unwrap(), "It bakes (1:23).");
        let e = gemini(&yt, &url, "k", &about, &given, &turns, "And?", false).await.unwrap_err();
        assert!(in_words(&e).contains("key didn't work"));
        let asked = asked.join().unwrap();
        let path = |i: usize| asked[i].split_whitespace().nth(1).unwrap().to_owned();
        assert!(path(0) != path(1), "the busy one was asked again");
        assert!(asked[1].contains("watch?v=v") && asked[1].contains("MEDIA_RESOLUTION_LOW"));
        assert!(!asked[2].contains("watch?v=v") && asked[2].contains("Title: Bread") && asked[2].contains("Ann.") && !asked[3].contains("watch?v=v"));
        assert!(asked[0].contains("x-goog-api-key: k") && !asked[0].contains("cookie"));
    }

    /// From no key to an answer, drawn as it is; and the next video starts without a chat, unasked.
    #[test]
    fn the_chat_goes_from_the_key_to_an_answer() {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let _enter = rt.enter();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
        let ctx = app.ctx.clone();
        let video = Video { id: "v".into(), ..Default::default() };
        app.panel_for("v");
        app.side_tab = ASK;
        app.gemini.clear();
        let mut now = 0.0;
        let mut draw = |app: &mut App, events: Vec<egui::Event>| {
            now += 0.1;
            let input = egui::RawInput { time: Some(now), screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(344.0, 700.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| app.side_panel(ui, &video));
            out.textures_delta.clear();
            out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_owned(), t.pos)) } else { None }).collect::<Vec<_>>()
        };
        let has = |shown: &[(String, egui::Pos2)], text: &str| shown.iter().any(|t| t.0.contains(text));
        draw(&mut app, vec![]);
        let shown = draw(&mut app, vec![]);
        assert!(has(&shown, "Get a free key") && !has(&shown, "Summarize"));
        app.gemini = "k".into();
        app.panel.ask.thought(vec!["Which flour?".into()]);
        let shown = draw(&mut app, vec![]);
        assert!(has(&shown, "Summarize the video") && has(&shown, "Which flour?"));
        let at = shown.iter().find(|t| t.0.contains("Which flour?")).unwrap().1 + vec2(10.0, 5.0);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        draw(&mut app, vec![egui::Event::PointerMoved(at)]);
        draw(&mut app, vec![button(true)]);
        draw(&mut app, vec![button(false)]);
        // It waits: nothing is known of the video yet.
        assert_eq!(app.panel.ask.out, Some(("Which flour?".into(), false)));
        assert!(has(&draw(&mut app, vec![]), "Thinking"));
        app.panel.take(Got::Answer("Which flour?".into(), Err("no".into())));
        assert!(has(&draw(&mut app, vec![]), "Try again"));
        app.panel.take(Got::Answer("Which flour?".into(), Ok("## Rye\n- **Dark**, from (1:23)".into())));
        app.panel.ask.failed = None;
        let shown = draw(&mut app, vec![]);
        assert!(has(&shown, "Dark, from (1:23)") && !shown.iter().any(|t| t.0.contains("**") || t.0.contains('#')));
        app.panel_for("next");
        assert!(app.side_tab == UP_NEXT && app.panel.ask.turns.is_empty());
    }
}
