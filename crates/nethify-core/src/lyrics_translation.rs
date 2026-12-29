//! Lyrics in the language of the listener: the translation that Spotify sent with them, or else one by
//! Google Translate, which gets the words of the song and nothing about the listener.

use crate::client::ApiClient;
use crate::error::SpotifyError;
use crate::lyrics::Lyrics;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::time::{Duration, Instant};

const ENDPOINT: &str = "https://translate.googleapis.com/translate_a/single";
const AGENT: &str = concat!("Nethify/", env!("CARGO_PKG_VERSION"));
/// The words go into the address, which must not get too long.
const MOST_BYTES: usize = 1200;
/// No song needs more requests than this.
const MOST_REQUESTS: usize = 40;
/// What came until then is shown, before the whole song counts as late.
const LONGEST: Duration = Duration::from_secs(25);
/// Google makes one sentence of short lines that follow each other. An empty line keeps them apart.
const BETWEEN: &str = "\n\n";

/// The code of a language for the translator, from a tag such as `tr-TR`.
fn code(tag: &str) -> &str {
    match tag {
        "zh-CN" | "zh-TW" | "pt-PT" => tag,
        _ => match tag.split('-').next().unwrap_or(tag) {
            "nb" => "no",
            "fil" => "tl",
            base => base,
        },
    }
}
fn same_language(a: &str, b: &str) -> bool {
    let known = |s: &str| {
        let s = s.replace('_', "-").to_ascii_lowercase();
        match s.as_str() {
            "zh" | "zh-hans" => "zh-cn".to_owned(),
            "zh-hant" | "zh-hk" => "zh-tw".to_owned(),
            "zh-cn" | "zh-tw" => s,
            _ => match s.split('-').next().unwrap_or(&s) {
                "iw" => "he",
                "nb" | "nn" => "no",
                "fil" => "tl",
                base => base,
            }
            .to_owned(),
        }
    };
    known(a) == known(b)
}

/// Lines with words, each of them once: a chorus is translated a single time.
fn to_translate(l: &Lyrics) -> Vec<&str> {
    let mut seen = HashSet::new();
    l.lines.iter().map(|l| l.words.trim()).filter(|w| w.chars().any(char::is_alphabetic) && seen.insert(*w)).collect()
}

/// What came with the lyrics, if it has most of the lines.
fn supplied(l: &Lyrics, tag: &str, lines: &[&str]) -> Option<HashMap<String, String>> {
    let found = &l.translations.iter().find(|(language, _)| same_language(language, tag))?.1;
    let known = lines.iter().filter(|w| found.contains_key(**w)).count();
    (known * 5 >= lines.len() * 4).then(|| found.clone())
}

fn batches<'a>(lines: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    let mut size = 0;
    for line in lines {
        if out.is_empty() || size + line.len() + BETWEEN.len() > MOST_BYTES {
            out.push(Vec::new());
            size = 0
        }
        size += line.len() + BETWEEN.len();
        out.last_mut().unwrap().push(line)
    }
    out
}

/// The translated lines and the language they were in. `None` if they do not match the `count` that was sent.
fn parse_answer(v: &Value, count: usize) -> Option<(Vec<String>, String)> {
    let text: String = v.get(0)?.as_array()?.iter().filter_map(|part| part.get(0)?.as_str()).collect();
    let lines: Vec<String> = match count {
        1 => vec![text.split_whitespace().collect::<Vec<_>>().join(" ")],
        _ => text.lines().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect(),
    };
    (lines.len() == count).then(|| (lines, v.get(2).and_then(Value::as_str).unwrap_or_default().to_owned()))
}

/// The translation of each line for the language `tag`. A line that has none, or says the same, is empty.
pub async fn translate(api: &ApiClient, l: &Lyrics, tag: &str) -> Result<Vec<String>, SpotifyError> {
    let lines = to_translate(l);
    let own = |found: &HashMap<String, String>| {
        l.lines
            .iter()
            .map(|l| found.get(l.words.trim()).filter(|t| t.to_lowercase() != l.words.trim().to_lowercase()).cloned().unwrap_or_default())
            .collect()
    };
    if let Some(found) = supplied(l, tag, &lines) {
        return Ok(own(&found));
    }
    let found = gather(batches(&lines), |batch| async move { ask(api, &batch, tag).await }).await?;
    Ok(own(&found))
}

type Translated = HashMap<String, String>;

/// Asks for each part. One whose lines were joined is asked for again in two halves, down to single lines.
/// Part of a song is better than nothing, so it has failed only if no part of it came.
async fn gather<'a, F>(parts: Vec<Vec<&'a str>>, ask: impl Fn(Vec<&'a str>) -> F) -> Result<Translated, SpotifyError>
where
    F: Future<Output = Result<Option<Translated>, SpotifyError>>,
{
    let start = Instant::now();
    let mut parts = VecDeque::from(parts);
    let (mut found, mut came) = (Translated::new(), false);
    for _ in 0..MOST_REQUESTS {
        let Some(part) = parts.pop_front().filter(|_| start.elapsed() < LONGEST) else { break };
        match ask(part.clone()).await {
            Ok(Some(lines)) => {
                came = true;
                found.extend(lines)
            }
            Ok(None) if part.len() > 1 => {
                let (a, b) = part.split_at(part.len() / 2);
                parts.push_front(b.to_vec());
                parts.push_front(a.to_vec())
            }
            Ok(None) => {}
            // One that refuses would refuse the next time too.
            Err(_) if came => break,
            Err(e) => return Err(e),
        }
    }
    Ok(found)
}

/// Translates some lines. There are none if they are in that language already, and `None` if it is not
/// clear which translation belongs to which line.
async fn ask(api: &ApiClient, batch: &[&str], tag: &str) -> Result<Option<Translated>, SpotifyError> {
    let text = batch.join(BETWEEN);
    let query = [("client", "gtx"), ("sl", "auto"), ("tl", code(tag)), ("dt", "t"), ("q", &text)];
    let bad = |body: &str| SpotifyError::Status { status: 200, body: body.into() };
    let url = reqwest::Url::parse_with_params(ENDPOINT, query).map_err(|_| bad("translation address"))?;
    let bytes = api.get_public_bytes(url.as_str(), &[("User-Agent", AGENT)]).await?;
    // A page that asks for a captcha comes here too, and is no JSON.
    let answer: Value = serde_json::from_slice(&bytes).map_err(|_| bad("translation is not JSON"))?;
    let Some((said, from)) = parse_answer(&answer, batch.len()) else { return Ok(None) };
    if same_language(&from, tag) {
        return Ok(Some(Translated::new()));
    }
    Ok(Some(batch.iter().map(|w| w.to_string()).zip(said).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::{parse_lyrics, LyricLine};
    use serde_json::json;

    fn song(lines: &[&str]) -> Lyrics {
        Lyrics { lines: lines.iter().map(|w| LyricLine { words: w.to_string(), ..Default::default() }).collect(), ..Default::default() }
    }

    #[test]
    fn a_chorus_is_sent_once_and_notes_never() {
        let l = song(&["Hello", "♪", "", "World ", "Hello"]);
        assert_eq!(to_translate(&l), ["Hello", "World"]);
    }

    #[test]
    fn long_songs_go_in_parts_that_keep_every_line() {
        let line = "a line of a song ".repeat(6);
        let lines = vec![line.as_str(); 40];
        let parts = batches(&lines);
        assert!(parts.len() > 1 && parts.iter().all(|p| p.iter().map(|l| l.len() + 1).sum::<usize>() <= MOST_BYTES));
        assert_eq!(parts.concat(), lines);
        assert!(batches(&[]).is_empty());
    }

    #[test]
    fn answers_keep_their_lines_or_are_left_out() {
        let v = json!([[["Merhaba\n", "Hello\n"], ["Dün", "World"], [null, null, "x"]], null, "en"]);
        assert_eq!(parse_answer(&v, 2), Some((vec!["Merhaba".into(), "Dün".into()], "en".into())));
        assert_eq!(parse_answer(&v, 3), None);
        assert_eq!(parse_answer(&json!({}), 1), None);
    }

    #[test]
    fn lines_that_google_joined_are_not_taken_for_one() {
        // What it answered to "Hello\nWorld".
        let v = json!([[["Selam Dünya", "Hello\nWorld", null, null, 10]], null, "en"]);
        assert_eq!(parse_answer(&v, 2), None);
        assert_eq!(parse_answer(&v, 1).unwrap().0, ["Selam Dünya"]);
        let v = json!([[["Merhaba\n\n", "Hello\n\n"], ["Dünya", "World"]], null, "en"]);
        assert_eq!(parse_answer(&v, 2).unwrap().0, ["Merhaba", "Dünya"]);
    }

    #[tokio::test]
    async fn joined_lines_are_asked_for_in_smaller_parts() {
        let refused = || SpotifyError::Status { status: 429, body: String::new() };
        let say = |part: &[&str]| part.iter().map(|w| (w.to_string(), w.to_uppercase())).collect::<Translated>();
        let asked = std::cell::Cell::new(0);
        // It joins "c" with whatever follows.
        let joins = |part: Vec<&'static str>| {
            asked.set(asked.get() + 1);
            async move { Ok((!part.windows(2).any(|w| w[0] == "c")).then(|| say(&part))) }
        };
        let found = gather(vec![vec!["a", "b", "c", "d"], vec!["e", "f"]], joins).await.unwrap();
        assert_eq!((found.len(), found["c"].as_str(), found["f"].as_str()), (6, "C", "F"));
        assert_eq!(asked.get(), 6);
        // Refused later on, it keeps what it has. Refused at once, it has failed and does not insist.
        let found = gather(vec![vec!["a"], vec!["b"]], |p| async move { if p[0] == "a" { Ok(Some(say(&p))) } else { Err(refused()) } }).await;
        assert_eq!(found.unwrap().len(), 1);
        asked.set(0);
        let refuses = |_| {
            asked.set(asked.get() + 1);
            async move { Err(refused()) }
        };
        assert!(gather(vec![vec!["a", "b"], vec!["c"]], refuses).await.is_err());
        assert_eq!(asked.get(), 1);
        assert!(gather(Vec::new(), |_| async { Ok(None) }).await.unwrap().is_empty(), "a song without words has nothing to fail");
    }

    #[test]
    fn languages_have_the_codes_of_the_translator() {
        for (tag, wanted) in [("tr-TR", "tr"), ("nb-NO", "no"), ("fil-PH", "tl"), ("zh-TW", "zh-TW"), ("pt-BR", "pt"), ("pt-PT", "pt-PT")] {
            assert_eq!(code(tag), wanted);
        }
        assert!(same_language("iw", "he-IL") && same_language("no", "nb-NO") && same_language("zh", "zh-CN"));
        assert!(!same_language("zh-CN", "zh-TW") && !same_language("en", "tr-TR"));
    }

    #[test]
    fn what_spotify_translated_is_used_for_lyrics_from_elsewhere_too() {
        let v = json!({"lyrics": {"syncType": "LINE_SYNCED", "lines": [{"words": "Hello"}, {"words": "World"}],
            "alternatives": [{"language": "tr", "lines": ["Merhaba", "Dünya"]}, {"language": "de", "lines": ["Hallo"]}]}});
        let spotify = parse_lyrics(&v).unwrap();
        assert_eq!(spotify.translations.len(), 1, "one has another number of lines");
        let mut other = song(&["World", "Hello", "Hello"]);
        other.translations = spotify.translations;
        let lines = to_translate(&other);
        assert_eq!(supplied(&other, "tr-TR", &lines).unwrap()["World"], "Dünya");
        assert!(supplied(&other, "de-DE", &lines).is_none());
        let mut longer = song(&["World", "Hello", "Something else"]);
        longer.translations = other.translations.clone();
        assert!(supplied(&longer, "tr-TR", &to_translate(&longer)).is_none(), "too much would be missing");
    }
}
