//! Lyrics in another language or in Latin letters, from Google Translate the way Aeri by
//! @grapedjuice asks it: all lines at once, with a mark between them that comes back as it was.

use std::time::Duration;

use serde_json::Value;

use crate::yt::Yt;

/// (address, client): the second when the first doesn't answer.
const FROM: [(&str, &str); 2] = [("https://translate.googleapis.com/translate_a/single", "gtx"), ("https://clients5.google.com/translate_a/single", "dict-chrome-ex")];

impl Yt {
    async fn google(&self, query: &[(&str, &str)], q: &str) -> anyhow::Result<Value> {
        let mut last = None;
        for (url, client) in FROM {
            let r = self.http.post(url).query(&[("client", client)]).query(query).form(&[("q", q)]).timeout(Duration::from_secs(10)).send().await.and_then(|r| r.error_for_status());
            match r {
                Ok(r) => return Ok(r.json().await?),
                Err(e) => last = Some(e),
            }
        }
        Err(last.map_or_else(|| anyhow::anyhow!("nobody to ask"), Into::into))
    }

    /// Each of `lines` in the language `to`; empty where that says nothing new.
    pub async fn translate(&self, lines: &[String], to: &str) -> anyhow::Result<Vec<String>> {
        let r = self.google(&[("sl", "auto"), ("tl", to), ("dt", "t")], &lines.join("\n\n;\n\n")).await?;
        let all: String = parts(&r).filter_map(|p| p[0].as_str()).collect();
        fit(lines, split(&all, lines.len()))
    }

    /// Each of `lines` as it sounds, in Latin letters; empty where they are Latin already.
    pub async fn romanize(&self, lines: &[String]) -> anyhow::Result<Vec<String>> {
        let Some(from) = script(&lines.concat()) else { return Ok(vec![String::new(); lines.len()]) };
        let mut mark = "0000".to_owned();
        while lines.iter().any(|l| l.contains(&mark)) {
            mark.push('0');
        }
        let r = self.google(&[("sl", from), ("tl", &format!("{from}-Latn")), ("dt", "t"), ("dt", "rm")], &lines.join(&format!(" {mark} "))).await?;
        let all: String = parts(&r).filter_map(|p| p[3].as_str().or(p[2].as_str())).collect();
        fit(lines, all.split(&mark).map(|l| l.trim().to_owned()).collect())
    }
}

fn parts(r: &Value) -> impl Iterator<Item = &Value> {
    r[0].as_array().into_iter().flatten()
}

/// The mark can lose its empty lines, or itself, on the way.
fn split(all: &str, n: usize) -> Vec<String> {
    let by = |mark: &str| all.split(mark).map(|l| l.trim().to_owned()).collect::<Vec<_>>();
    let mut got = by("\n\n;\n\n");
    if got.len() != n {
        got = by(";");
    }
    if got.len() != n {
        got = by("\n").into_iter().filter(|l| !l.is_empty() && l != ";").collect();
    }
    got
}

/// One for each line, or none at all: beside another line they would be worse than nothing.
fn fit(lines: &[String], got: Vec<String>) -> anyhow::Result<Vec<String>> {
    anyhow::ensure!(got.len() == lines.len(), "{} lines came back of {}", got.len(), lines.len());
    Ok(got.into_iter().zip(lines).map(|(g, l)| if g.to_lowercase() == l.trim().to_lowercase() { String::new() } else { g }).collect())
}

/// The language most of the letters in `s` are of, when those aren't Latin.
fn script(s: &str) -> Option<&'static str> {
    const SCRIPTS: [(&str, &[(u32, u32)]); 21] = [
        ("ja", &[(0x3040, 0x30FF)]), ("ko", &[(0x1100, 0x11FF), (0xAC00, 0xD7AF)]), ("zh", &[(0x4E00, 0x9FFF), (0x3400, 0x4DBF)]), ("ru", &[(0x0400, 0x04FF)]), ("hi", &[(0x0900, 0x097F)]),
        ("ar", &[(0x0600, 0x06FF)]), ("th", &[(0x0E00, 0x0E7F)]), ("el", &[(0x0370, 0x03FF)]), ("he", &[(0x0590, 0x05FF)]), ("bn", &[(0x0980, 0x09FF)]), ("ta", &[(0x0B80, 0x0BFF)]),
        ("te", &[(0x0C00, 0x0C7F)]), ("ml", &[(0x0D00, 0x0D7F)]), ("kn", &[(0x0C80, 0x0CFF)]), ("gu", &[(0x0A80, 0x0AFF)]), ("pa", &[(0x0A00, 0x0A7F)]), ("si", &[(0x0D80, 0x0DFF)]),
        ("my", &[(0x1000, 0x109F)]), ("ka", &[(0x10A0, 0x10FF)]), ("km", &[(0x1780, 0x17FF)]), ("lo", &[(0x0E80, 0x0EFF)]),
    ];
    let count = |of: &[(u32, u32)]| s.chars().filter(|c| of.iter().any(|(from, to)| (*from..=*to).contains(&(*c as u32)))).count();
    // Japanese has Chinese characters too, and more of them than of its own at times.
    if count(SCRIPTS[0].1) > 0 {
        return Some("ja");
    }
    SCRIPTS.iter().map(|(l, of)| (count(of), *l)).max_by_key(|c| c.0).filter(|c| c.0 > 0).map(|c| c.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_come_back_one_for_one_or_not_at_all() {
        let lines = ["Hola", "Oh", "Adiós"].map(String::from);
        assert_eq!(fit(&lines, split("Hello\n\n;\n\noh\n\n;\n\nBye", 3)).unwrap(), ["Hello", "", "Bye"]);
        assert_eq!(split("Hello ; oh ; Bye", 3).len(), 3);
        assert_eq!(split("Hello\noh\n\nBye", 3), ["Hello", "oh", "Bye"]);
        assert!(fit(&lines, split("Hello", 3)).is_err());
        assert_eq!([script("hello"), script("東京の夜"), script("안녕 hello"), script("你好"), script("Привет")], [None, Some("ja"), Some("ko"), Some("zh"), Some("ru")]);
    }

    #[tokio::test]
    #[ignore = "asks Google"]
    async fn google_answers() {
        let yt = Yt::new();
        let lines = ["君が好きだと叫びたい", "", "明日を変えてみよう"].map(String::from);
        println!("{:?}\n{:?}", yt.translate(&lines, "en").await.unwrap(), yt.romanize(&lines).await.unwrap());
    }
}
