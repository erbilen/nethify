//! Lyrics in the language of the listener: the translation that Spotify sent with them, or else one by
//! Google Translate, which gets the words of the song and nothing about the listener.

use crate::client::ApiClient;
use crate::error::SpotifyError;
use crate::lyrics::Lyrics;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const ENDPOINT: &str = "https://translate.googleapis.com/translate_a/single";
const AGENT: &str = concat!("Nethify/", env!("CARGO_PKG_VERSION"));
/// The words go into the address, which must not get too long.
const MOST_BYTES: usize = 1200;
/// No song needs more requests than this.
const MOST_REQUESTS: usize = 12;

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
        if out.is_empty() || size + line.len() + 1 > MOST_BYTES {
            out.push(Vec::new());
            size = 0
        }
        size += line.len() + 1;
        out.last_mut().unwrap().push(line)
    }
    out.truncate(MOST_REQUESTS);
    out
}

/// The translated lines and the language they were in. `None` if they do not match the `count` that was sent.
fn parse_answer(v: &Value, count: usize) -> Option<(Vec<String>, String)> {
    let text: String = v.get(0)?.as_array()?.iter().filter_map(|part| part.get(0)?.as_str()).collect();
    let lines: Vec<String> = text.trim_end_matches('\n').split('\n').map(|s| s.trim().to_owned()).collect();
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
    let mut answers = Vec::new();
    for batch in batches(&lines) {
        let answer = ask(api, &batch, tag).await;
        // One that does not answer would not answer the next time either.
        let silent = matches!(&answer, Err(e) if !matches!(e, SpotifyError::Status { status: 200, .. }));
        answers.push(answer);
        if silent {
            break;
        }
    }
    Ok(own(&together(answers)?))
}

type Translated = HashMap<String, String>;

/// Part of a song is better than nothing. It has failed only if no part of it came.
fn together(answers: Vec<Result<Translated, SpotifyError>>) -> Result<Translated, SpotifyError> {
    let (mut found, mut came, mut failed) = (Translated::new(), answers.is_empty(), None);
    for answer in answers {
        match answer {
            Ok(lines) => {
                came = true;
                found.extend(lines)
            }
            Err(e) => failed = Some(e),
        }
    }
    match failed {
        Some(e) if !came => Err(e),
        _ => Ok(found),
    }
}

/// Translates some lines. There are none if they are in that language already.
async fn ask(api: &ApiClient, batch: &[&str], tag: &str) -> Result<Translated, SpotifyError> {
    let text = batch.join("\n");
    let query = [("client", "gtx"), ("sl", "auto"), ("tl", code(tag)), ("dt", "t"), ("q", &text)];
    let bad = |body: &str| SpotifyError::Status { status: 200, body: body.into() };
    let url = reqwest::Url::parse_with_params(ENDPOINT, query).map_err(|_| bad("translation address"))?;
    let bytes = api.get_public_bytes(url.as_str(), &[("User-Agent", AGENT)]).await?;
    // A page that asks for a captcha comes here too, and is no JSON.
    let answer: Value = serde_json::from_slice(&bytes).map_err(|_| bad("translation is not JSON"))?;
    let (said, from) = parse_answer(&answer, batch.len()).ok_or_else(|| bad("translation has other lines"))?;
    if same_language(&from, tag) {
        return Ok(Translated::new());
    }
    Ok(batch.iter().map(|w| w.to_string()).zip(said).collect())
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
    fn a_part_that_fails_leaves_the_others() {
        let bad = || Err(SpotifyError::Status { status: 200, body: String::new() });
        let part = |a: &str, b: &str| Ok(Translated::from([(a.to_owned(), b.to_owned())]));
        let found = together(vec![part("Hello", "Merhaba"), bad(), part("World", "Dünya")]).unwrap();
        assert_eq!((found.len(), found["World"].as_str()), (2, "Dünya"));
        assert!(together(vec![bad(), bad()]).is_err());
        assert!(together(Vec::new()).unwrap().is_empty(), "a song without words has nothing to fail");
        assert!(together(vec![Ok(Translated::new()), bad()]).is_ok(), "a part was in that language already");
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
