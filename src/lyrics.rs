//! A song's lyrics for MeeTune, from the services the phone app finds most of them at.

use std::time::Duration;

use serde_json::{Value, json};

use crate::yt::{Yt, str_at, text, walk};
use crate::yt_music::{Song, list, queue};

const AGENT: &str = "MeeTube (https://github.com/yashoncode/meetube)";
/// Fewer lines than this are a stub someone left, not lyrics.
const FEWEST: usize = 4;
/// How many seconds a recording's length can be off for its times to be this song's too.
const SAME: f64 = 5.0;
/// What is written in an upload's title and is no part of the song's name, the longest first.
const LABELS: [&str; 17] = [
    "official music video", "official lyric video", "official lyrical video", "official video song", "full video song", "full audio song", "official video", "official audio",
    "music video", "lyric video", "lyrical video", "video song", "audio song", "full song", "lyrics", "lyric", "lyrical",
];
/// What a bracket starts with when it is no part of the name either. "(Remix)" and "(Live)" are.
const ASIDES: [&str; 14] = ["from", "feat", "ft", "featuring", "with", "official", "lyric", "lyrics", "lyrical", "video", "audio", "full", "hd", "4k"];

/// A word as a service has it, and from when to when it is sung.
type Said = (String, f64, f64);

/// When a word of a line is sung, and the letter of the line it goes up to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Word {
    pub start: f64,
    pub end: f64,
    pub upto: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    /// Each line and when it is sung, which is 0 unless `timed`. None: the song has no lyrics.
    pub lines: Vec<(f64, String)>,
    pub timed: bool,
    /// Where they were found.
    pub from: &'static str,
    /// Each line's words, where the service times those too: as many as `lines`, or none at all.
    pub words: Vec<Vec<Word>>,
}

impl Lyrics {
    /// Lines of a recording `length` long, for a song of `secs`. The times of another cut would run
    /// ahead of it or behind, so only its words are kept.
    fn new(from: &'static str, mut lines: Vec<(f64, String)>, timed: bool, length: Option<f64>, secs: f64) -> Self {
        if lines.iter().filter(|l| !l.1.is_empty()).count() < FEWEST {
            return Self::default();
        }
        let timed = timed && (secs == 0.0 || length.is_some_and(|l| (l - secs).abs() <= SAME));
        if timed {
            lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        } else {
            lines.iter_mut().for_each(|l| l.0 = 0.0);
        }
        Self { lines, timed, from, words: Vec::new() }
    }

    /// With `said`: what is sung from when to when, by the time its line has (a whole line's end is the next's start).
    fn in_words(mut self, said: &[(f64, Vec<Said>)]) -> Self {
        if !self.timed || said.iter().all(|s| s.1.is_empty()) {
            return self;
        }
        let mut said = said.iter().peekable();
        self.words = self.lines.iter().map(|(at, line)| {
            let Some((_, parts)) = said.find(|s| s.0 == *at) else { return Vec::new() };
            let line: Vec<char> = line.chars().collect();
            let (mut from, mut out) = (0, Vec::<Word>::new());
            for (text, start, end) in parts {
                let text: Vec<char> = text.trim().trim_start_matches('(').trim_end_matches(')').chars().collect();
                let Some(i) = line[from..].windows(text.len().max(1)).position(|w| w == text) else { continue };
                from += i + text.len();
                out.push(Word { start: *start, end: end.max(start + 0.05), upto: from });
            }
            out
        }).collect();
        self
    }

    fn plain(from: &'static str, words: &str) -> Self {
        Self::new(from, words.trim().lines().map(|l| (0.0, l.trim().to_owned())).collect(), false, None, 0.0)
    }
}

impl Yt {
    /// A song's lyrics, in time if a service has them so. No lines when none has any.
    pub async fn lyrics(&self, song: &Song, secs: f64) -> anyhow::Result<Lyrics> {
        let (found, sure) = self.find_lyrics(song, secs).await;
        if sure {
            return found;
        }
        // The one that failed may be the one that has them.
        tokio::time::sleep(Duration::from_secs(1)).await;
        self.find_lyrics(song, secs).await.0
    }

    /// What was found, and whether that is all there is: not when nothing was and someone failed.
    async fn find_lyrics(&self, song: &Song, secs: f64) -> (anyhow::Result<Lyrics>, bool) {
        // In English: other languages may have the artist's name translated, and lyrics are filed under the real one.
        let next = tokio::time::timeout(Duration::from_secs(5), self.music_in("en", "next", json!({"videoId": song.id}))).await;
        let next = next.ok().and_then(Result::ok);
        let mut sure = next.is_some();
        let next = next.unwrap_or_default();
        let real = queue(&next).0.into_iter().find(|s| s.id == song.id);
        let song = real.as_ref().unwrap_or(song);
        let mut all = Vec::new();
        for (title, artist) in names(&song.title, &song.artist) {
            // Most songs are done here, and no one else is told of them.
            let lastwave = self.lastwave(&title, &artist, secs).await;
            if lastwave.as_ref().is_ok_and(|l| l.timed) {
                return (lastwave, true);
            }
            let (own, lrclib, plus) = (self.own_lyrics(&next), self.lrclib(&title, &artist, secs), self.lyrics_plus(&title, &artist, secs));
            tokio::pin!(own, lrclib, plus);
            // YouTube Music's words are surely this song's, so they come before anyone else's untimed.
            let mut got = [None, Some(lastwave), None, None];
            loop {
                let (i, r) = tokio::select! {
                    r = &mut own, if got[0].is_none() => (0, r),
                    r = &mut lrclib, if got[2].is_none() => (2, r),
                    r = &mut plus, if got[3].is_none() => (3, r),
                    else => break,
                };
                if r.as_ref().is_ok_and(|l| l.timed) {
                    return (r, true);
                }
                got[i] = Some(r);
            }
            let mut got: Vec<_> = got.into_iter().flatten().collect();
            for e in got.iter().filter_map(|r| r.as_ref().err()) {
                log::warn!("lyrics: {e:#}");
                sure = false;
            }
            if let Some(i) = got.iter().position(|r| r.as_ref().is_ok_and(|l| !l.lines.is_empty())) {
                return (got.swap_remove(i), true);
            }
            all.extend(got.into_iter().skip(1));
        }
        // It has none only if someone could say so.
        let i = all.iter().position(Result::is_ok).unwrap_or(0);
        (all.swap_remove(i), sure)
    }

    async fn ask_lyrics(&self, url: &str, query: &[(&str, &str)]) -> anyhow::Result<Value> {
        let r = self.http.get(url).query(query).header("User-Agent", AGENT).timeout(Duration::from_secs(5)).send().await?;
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(Value::Null);
        }
        Ok(r.error_for_status()?.json().await?)
    }

    async fn lastwave(&self, title: &str, artist: &str, secs: f64) -> anyhow::Result<Lyrics> {
        let r = self.ask_lyrics("https://clashgram.org/v1/lyrics", &[("title", title), ("artist", artist), ("duration", &format!("{secs:.0}"))]).await?;
        Ok(lastwave(&r, artist, secs))
    }

    async fn lrclib(&self, title: &str, artist: &str, secs: f64) -> anyhow::Result<Lyrics> {
        let r = self.ask_lyrics("https://lrclib.net/api/search", &[("track_name", title), ("artist_name", first(artist))]).await?;
        Ok(lrclib(&r, artist, secs))
    }

    async fn lyrics_plus(&self, title: &str, artist: &str, secs: f64) -> anyhow::Result<Lyrics> {
        let r = self.ask_lyrics("https://lyricsplus.binimum.org/v2/lyrics/get", &[("title", title), ("artist", artist), ("duration", &format!("{secs:.0}"))]).await?;
        Ok(lyrics_plus(&r, artist, secs))
    }

    /// The Lyrics tab YouTube Music itself has for the song `next` is about.
    async fn own_lyrics(&self, next: &Value) -> anyhow::Result<Lyrics> {
        let mut id = String::new();
        walk(next, &mut |k, v| {
            let to = &v["endpoint"]["browseEndpoint"];
            if k == "tabRenderer" && v["unselectable"] != true && to.to_string().contains("MUSIC_PAGE_TYPE_TRACK_LYRICS") {
                id = str_at(&to["browseId"]);
            }
        });
        if id.is_empty() {
            return Ok(Lyrics::default());
        }
        let r = tokio::time::timeout(Duration::from_secs(6), self.music_in("en", "browse", json!({"browseId": id}))).await??;
        let mut words = String::new();
        walk(&r, &mut |k, v| {
            if k == "musicDescriptionShelfRenderer" {
                words = text(&v["description"]);
            }
        });
        Ok(Lyrics::plain("YouTube Music", &words))
    }
}

/// The song an upload is, and who by. "Artist - Song" from someone else's channel can be read two
/// ways, the likelier first.
fn names(title: &str, artist: &str) -> Vec<(String, String)> {
    let name = clean(title);
    match name.split_once(" - ") {
        Some((who, song)) if same_artist(who, artist) => vec![(song.trim().to_owned(), artist.to_owned())],
        Some((who, song)) => vec![(name.clone(), artist.to_owned()), (song.trim().to_owned(), who.trim().to_owned())],
        None => vec![(name, artist.to_owned())],
    }
}

/// A title as lyrics are filed: "Ooroda Oththa Don Video Song | Baththa | 4K" is "Ooroda Oththa Don".
fn clean(title: &str) -> String {
    let word = |w: &str| w.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
    let mut rest = title.split(" | ").next().unwrap_or_default();
    let mut name = String::new();
    while let Some(i) = rest.find(['(', '[']) {
        let Some(end) = rest[i..].find([')', ']']).map(|n| i + n + 1) else { break };
        name.push_str(&rest[..i]);
        if !rest[i..end].split_whitespace().map(word).find(|w| !w.is_empty()).is_some_and(|w| ASIDES.contains(&w.as_str())) {
            name.push_str(&rest[i..end]);
        }
        rest = &rest[end..];
    }
    name.push_str(rest);
    let mut words: Vec<&str> = name.split_whitespace().collect();
    if let Some(i) = words.iter().skip(1).position(|w| ["feat", "ft", "featuring"].contains(&word(w).as_str())) {
        words.truncate(i + 1);
    }
    for label in LABELS {
        let label: Vec<&str> = label.split(' ').collect();
        while let Some(i) = words.windows(label.len()).position(|w| w.iter().zip(&label).all(|(a, b)| word(a) == *b)) {
            words.drain(i..i + label.len());
        }
    }
    let name = words.join(" ");
    let name = name.trim_end_matches([' ', '-', '–', '—', ',', ':']);
    if name.is_empty() { title.trim().to_owned() } else { name.to_owned() }
}

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn first(artist: &str) -> &str {
    artist.split([',', '&']).next().unwrap_or_default().trim()
}

/// Whether they have a name in common. Another artist's song of the same name is another song.
fn same_artist(theirs: &str, ours: &str) -> bool {
    let (all, one) = (letters(ours), letters(first(ours)));
    theirs.split([',', '&', '/']).map(letters).any(|t| !t.is_empty() && all.contains(&t)) || !one.is_empty() && letters(theirs).contains(&one)
}

/// A line with what the others sing behind it.
fn echoed(line: &str, echo: &str) -> String {
    let (line, echo) = (line.trim(), echo.trim().trim_start_matches('(').trim_end_matches(')'));
    if echo.is_empty() { line.to_owned() } else { format!("{line} ({echo})").trim().to_owned() }
}

fn lastwave(r: &Value, artist: &str, secs: f64) -> Lyrics {
    if r["artist"].as_str().is_some_and(|a| !same_artist(a, artist)) {
        return Lyrics::default();
    }
    let (mut lines, mut timed, mut said) = (Vec::<(f64, String)>::new(), true, Vec::<(f64, Vec<_>)>::new());
    let s = |v: &Value| v.as_f64().map(|ms| ms / 1000.0);
    for l in list(&r["lines"]) {
        let words = l["text"].as_str().unwrap_or_default();
        // A word lasts until the next one, the last to the end of the line.
        let each = list(&l["words"]);
        let parts = each.iter().enumerate().filter_map(|(i, w)| {
            let start = s(&w["start"])?;
            let end = s(each.get(i + 1).map_or(&l["end"], |n| &n["start"]));
            Some((w["text"].as_str()?.to_owned(), start, end.unwrap_or(start + 0.4)))
        });
        match (lines.last_mut(), said.last_mut()) {
            (Some(last), Some(said)) if l["isBg"] == true => {
                last.1 = echoed(&last.1, words);
                said.1.extend(parts);
            }
            _ => {
                timed &= l["start"].is_number();
                let at = s(&l["start"]).unwrap_or_default();
                said.push((at, parts.collect()));
                lines.push((at, words.trim().to_owned()));
            }
        }
    }
    said.sort_by(|a, b| a.0.total_cmp(&b.0));
    Lyrics::new("Lastwave", lines, timed, s(&r["durationMs"]), secs).in_words(&said)
}

fn lrclib(r: &Value, artist: &str, secs: f64) -> Lyrics {
    let off = |v: &Value| (v["duration"].as_f64().unwrap_or(f64::MAX) - secs).abs();
    let mut hits: Vec<&Value> = list(r).iter().filter(|v| same_artist(v["artistName"].as_str().unwrap_or_default(), artist)).collect();
    hits.sort_by(|a, b| off(a).total_cmp(&off(b)));
    let synced = |v: &&Value| Lyrics::new("LRCLIB", lrc(v["syncedLyrics"].as_str().unwrap_or_default()), true, v["duration"].as_f64(), secs);
    let words = |v: &&Value| Lyrics::plain("LRCLIB", v["plainLyrics"].as_str().unwrap_or_default());
    hits.iter().map(synced).find(|l| l.timed).or_else(|| hits.iter().map(words).find(|l| !l.lines.is_empty())).unwrap_or_default()
}

fn lyrics_plus(r: &Value, artist: &str, secs: f64) -> Lyrics {
    let about = &r["processingTime"]["selectedSongMetadata"];
    if !same_artist(about["artist"].as_str().or(r["metadata"]["artist"].as_str()).unwrap_or_default(), artist) {
        return Lyrics::default();
    }
    let s = |v: &Value| v.as_f64().unwrap_or_default() / 1000.0;
    let mut said: Vec<(f64, Vec<_>)> = list(&r["lyrics"]).iter().map(|l| {
        let mut parts: Vec<&Value> = list(&l["syllabus"]).iter().filter(|p| p["time"].is_number()).collect();
        // In the line, what is sung behind it comes last.
        parts.sort_by_key(|p| p["isBackground"] == true);
        (s(&l["time"]), parts.iter().map(|p| (str_at(&p["text"]), s(&p["time"]), s(&p["time"]) + s(&p["duration"]))).collect())
    }).collect();
    said.sort_by(|a, b| a.0.total_cmp(&b.0));
    let lines = list(&r["lyrics"]).iter().map(|l| {
        let part = |behind: bool| list(&l["syllabus"]).iter().filter(|s| (s["isBackground"] == true) == behind).filter_map(|s| s["text"].as_str()).collect::<String>();
        let (lead, echo) = (part(false), part(true));
        let words = if lead.is_empty() && echo.is_empty() { str_at(&l["text"]).trim().to_owned() } else { echoed(&lead, &echo) };
        (s(&l["time"]), words)
    });
    let timed = r["type"].as_str().is_some_and(|t| ["Word", "Line", "Syllable"].contains(&t));
    Lyrics::new("LyricsPlus", lines.collect(), timed, about["duration"].as_f64(), secs).in_words(&said)
}

fn lrc(s: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for line in s.lines() {
        let (mut rest, mut at) = (line.trim(), Vec::new());
        while let Some((stamp, r)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            rest = r.trim();
            if let Some((m, s)) = stamp.split_once(':')
                && let (Ok(m), Ok(s)) = (m.parse::<f64>(), s.parse::<f64>())
            {
                at.push(m * 60.0 + s);
                at.retain(|t| t.is_finite() && *t >= 0.0);
            }
        }
        out.extend(at.into_iter().map(|t| (t, rest.to_owned())));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_lrc_is_lines_in_time() {
        assert_eq!(lrc("[ar: Who]\n[00:12.50] One\n[01:02.00][00:01.00]Two\nno time\n[00:nan] x\n[-1:00] y"), [(1.0, "Two".to_owned()), (12.5, "One".into()), (62.0, "Two".into())]);
    }

    #[test]
    fn a_title_is_read_as_lyrics_are_filed() {
        for (title, name) in [
            ("Ooroda Oththa Don Video Song | Baththa | 4K", "Ooroda Oththa Don"),
            ("Song (Official Video) [4K]", "Song"),
            ("Vaathi Coming (From \"Master\")", "Vaathi Coming"),
            ("Song (Remix) feat. Someone", "Song (Remix)"),
            ("(What) Now", "(What) Now"),
            ("Lyrics", "Lyrics"),
            ("Song (cut", "Song (cut"),
        ] {
            assert_eq!(clean(title), name);
        }
        let pair = |t: &str, a: &str| (t.to_owned(), a.to_owned());
        assert_eq!(names("Rick Astley - Never (Official Video)", "Rick Astley"), [pair("Never", "Rick Astley")]);
        assert_eq!(names("Radiohead - Creep (Lyrics)", "7clouds"), [pair("Radiohead - Creep", "7clouds"), pair("Creep", "Radiohead")]);
        assert!(same_artist("Aadhavan, Sai Abhyankkar", "Sai Abhyankkar & Gana Muthu") && same_artist("Кино", "КИНО") && !same_artist("Another", "Who") && !same_artist("", "Who"));
    }

    #[test]
    fn another_cuts_words_are_kept_without_its_times() {
        let r = |ms: u32| json!({"artist": "Who", "durationMs": ms, "lines": [{"start": 9000, "text": "Two"}, {"start": 1000, "text": "One"}, {"start": 1500, "text": "(ooh)", "isBg": true}, {"start": 12000, "text": "Three"}, {"start": 15000, "text": "Four"}]});
        let l = lastwave(&r(200_000), "Who", 203.0);
        assert_eq!((l.timed, &l.lines[0], &l.lines[1]), (true, &(1.0, "One (ooh)".into()), &(9.0, "Two".into())));
        let l = lastwave(&r(200_000), "Who", 240.0);
        assert_eq!((l.timed, l.lines.len(), l.lines[3].0), (false, 4, 0.0));
        assert_eq!(lastwave(&r(200_000), "Else", 200.0), Lyrics::default());
        assert_eq!(lastwave(&Value::Null, "Who", 200.0), Lyrics::default());
    }

    #[test]
    fn words_have_their_own_times_where_a_service_has_them() {
        let line = |at: u32| json!({"start": at, "end": at + 900, "text": "I've been", "words": [{"text": "I've ", "start": at}, {"text": "been", "start": at + 300}]});
        let echo = json!({"start": 1400, "end": 1800, "text": "(oh)", "isBg": true, "words": [{"text": "(oh)", "start": 1400}]});
        let r = json!({"artist": "Who", "durationMs": 200_000, "lines": [line(1000), echo, line(3000), line(5000), {"start": 7000, "text": "No words"}]});
        let l = lastwave(&r, "Who", 200.0);
        let word = |start: f64, end: f64, upto: usize| Word { start, end, upto };
        assert_eq!((l.lines[0].1.as_str(), l.words.len()), ("I've been (oh)", 4));
        assert_eq!(l.words[0], [word(1.0, 1.3, 4), word(1.3, 1.9, 9), word(1.4, 1.8, 13)]);
        assert!(l.words[2].len() == 2 && l.words[3].is_empty());
        assert!(lastwave(&r, "Who", 300.0).words.is_empty(), "another cut's times are no use");
        let line = |t: u32| json!({"time": t, "text": "ab c", "syllabus": [{"text": "a", "time": t, "duration": 200}, {"text": "b ", "time": t + 200, "duration": 200}, {"text": "(c)", "time": t + 100, "duration": 100, "isBackground": true}]});
        let r = json!({"type": "Word", "processingTime": {"selectedSongMetadata": {"artist": "Who", "duration": 200}}, "lyrics": [line(1000), line(2000), line(3000), line(4000)]});
        assert_eq!(lyrics_plus(&r, "Who", 200.0).words[1].iter().map(|w| w.upto).collect::<Vec<_>>(), [1, 2, 5]);
    }

    #[test]
    fn a_service_is_asked_for_its_nearest_cut_by_the_artist() {
        let hit = |who: &str, d: f64, w: &str| json!({"artistName": who, "duration": d, "plainLyrics": format!("{w}\n\nb\nc\nd"), "syncedLyrics": format!("[00:01.00]{w}\n[00:02.00]b\n[00:03.00]c\n[00:04.00]d")});
        let r = json!([hit("Else", 200.0, "else"), hit("Who", 150.0, "far"), hit("Who", 202.0, "near")]);
        let (l, far) = (lrclib(&r, "Who", 200.0), lrclib(&r, "Who", 300.0));
        assert_eq!((l.timed, l.lines[0].1.as_str()), (true, "near"));
        assert_eq!((far.timed, far.lines[0].1.as_str(), far.lines[1].1.as_str()), (false, "near", ""));
        let line = |t: u32| json!({"time": t, "text": "ab c", "syllabus": [{"text": "a"}, {"text": "b "}, {"text": "(c)", "isBackground": true}]});
        let r = json!({"type": "Word", "processingTime": {"selectedSongMetadata": {"artist": "Who", "duration": 200.4}}, "lyrics": [line(1000), line(2000), line(3000), line(4000)]});
        let l = lyrics_plus(&r, "Who", 200.0);
        assert_eq!((l.timed, &l.lines[0]), (true, &(1.0, "ab (c)".into())));
        assert_eq!(lyrics_plus(&r, "Else", 200.0), Lyrics::default());
    }

    /// Finds real songs' lyrics: `cargo test lyrics_answer -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "asks YouTube and the lyrics services"]
    async fn lyrics_answer() {
        let yt = Yt::new();
        let mut none = 0;
        for (q, filter) in [
            ("god mode sai abhyankkar", 1), ("oru devathai yuvan", 1), ("naan erikarai ilaiyaraaja", 1), ("punchiri malayalam", 1), ("группа крови кино", 1), ("ref:rain aimer", 1), ("kesariya arijit singh", 1),
            ("taylor swift blank space lyrics", 2), ("radiohead creep lyrics", 2), ("vaathi coming video song", 2), ("295 sidhu moose wala", 2), ("naatu naatu telugu video", 2),
        ] {
            let found = yt.music_search(q, filter).await.unwrap();
            let Some(s) = found.shelves.into_iter().flat_map(|s| s.items).find_map(|i| if let crate::yt_music::Item::Song(s) = i { Some(s) } else { None }) else { continue };
            let secs = s.length.split(':').fold(0.0, |n, p| n * 60.0 + p.parse::<f64>().unwrap_or_default());
            let at = std::time::Instant::now();
            let l = yt.lyrics(&s, secs).await;
            none += usize::from(!l.as_ref().is_ok_and(|l| !l.lines.is_empty()));
            println!("{} | {} | {secs} | {:.1}s | {:?}", s.title, s.artist, at.elapsed().as_secs_f64(), l.map(|l| (l.from, l.timed, l.lines.len(), l.lines.iter().map(|l| l.1.clone()).find(|l| !l.is_empty()))));
            tokio::time::sleep(Duration::from_millis(1500)).await;
        }
        assert!(none < 2, "{none} without");
    }
}
