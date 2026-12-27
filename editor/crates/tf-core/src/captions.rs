// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Subtitle files, word-timed transcripts and their mapping onto the timeline.

use crate::error::{CoreError, Result};
use crate::model::*;
use crate::time::{TICKS_PER_SECOND, Ticks};
use serde_json::Value;

const MS: i64 = TICKS_PER_SECOND / 1000;

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: Ticks,
    pub end: Ticks,
    pub text: String,
}

fn stamp(text: &str) -> Option<Ticks> {
    let clean = text.trim().replace(',', ".");
    let mut parts: Vec<&str> = clean.split(':').collect();
    let (secs, millis) = parts.pop()?.split_once('.')?;
    let ms: i64 = format!("{millis:0<3}").get(..3)?.parse().ok()?;
    let s: i64 = secs.parse().ok()?;
    let m: i64 = parts.pop()?.parse().ok()?;
    let h: i64 = parts.pop().map_or(Some(0), |h| h.parse().ok())?;
    (parts.is_empty() && h < 1000 && m < 60 && s < 60).then_some(((h * 3600 + m * 60 + s) * 1000 + ms) * MS)
}

/// Reads SRT and WebVTT. Markup inside cues is dropped.
pub fn parse_subtitles(text: &str) -> Result<Vec<Cue>> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = vec![];
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(at) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let (from, rest) = lines[at].split_once("-->").unwrap();
        let to = rest.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (stamp(from), stamp(to)) else {
            return Err(CoreError::new("bad_subtitles", format!("Cannot read cue times: {}", lines[at])));
        };
        let mut body = String::new();
        let mut tag = false;
        for ch in lines[at + 1..].join("\n").chars() {
            match ch {
                '<' => tag = true,
                '>' if tag => tag = false,
                c if !tag => body.push(c),
                _ => {}
            }
        }
        let body = body.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").trim().to_string();
        if end > start && !body.is_empty() {
            cues.push(Cue { start, end, text: body });
        }
    }
    if cues.is_empty() {
        return Err(CoreError::new("bad_subtitles", "No cues found. Expected SRT or WebVTT."));
    }
    cues.sort_by_key(|c| c.start);
    Ok(cues)
}

fn format_stamp(t: Ticks, sep: char) -> String {
    let ms = (t + MS / 2) / MS;
    format!("{:02}:{:02}:{:02}{sep}{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn write_subtitles(captions: &[Caption], vtt: bool) -> String {
    let sep = if vtt { '.' } else { ',' };
    let mut out = String::from(if vtt { "WEBVTT\n\n" } else { "" });
    for (i, c) in captions.iter().enumerate() {
        if !vtt {
            out += &format!("{}\n", i + 1);
        }
        out += &format!("{} --> {}\n{}\n\n", format_stamp(c.start, sep), format_stamp(c.end, sep), c.text);
    }
    out
}

/// Words from subtitle cues: each cue's time is shared out by word length.
pub fn words_from_cues(cues: &[Cue]) -> Vec<Word> {
    let mut words = vec![];
    for cue in cues {
        let list: Vec<&str> = cue.text.split_whitespace().collect();
        let total: usize = list.iter().map(|w| w.chars().count() + 1).sum();
        let mut done = 0;
        for w in list {
            let at = |n: usize| cue.start + (cue.end - cue.start) * n as i64 / total as i64;
            let next = done + w.chars().count() + 1;
            words.push(Word { start: at(done), end: at(next), text: w.into() });
            done = next;
        }
    }
    words
}

/// Reads word-timed JSON as speech tools write it: a list of words, `{words: []}` or
/// `{segments: [{words: []}]}`, each word with `start`/`end` in seconds and `word` or `text`.
pub fn parse_words(json: &Value) -> Result<Vec<Word>> {
    let bad = |m: &str| CoreError::new("bad_transcript", m);
    let collect = |v: &Value| v.as_array().cloned();
    let list = collect(json)
        .or_else(|| collect(&json["words"]))
        .or_else(|| Some(json["segments"].as_array()?.iter().filter_map(|s| collect(&s["words"])).flatten().collect()))
        .ok_or_else(|| bad("Expected a list of words with start, end and text"))?;
    let mut words = vec![];
    for w in &list {
        let text = w["word"].as_str().or(w["text"].as_str()).ok_or_else(|| bad("A word has no text"))?.trim().to_string();
        let time = |k: &str| w[k].as_f64().filter(|s| (0.0..=1e6).contains(s)).map(crate::time::from_seconds);
        let (Some(start), Some(end)) = (time("start"), time("end")) else { return Err(bad("A word has no start or end")) };
        if !text.is_empty() {
            words.push(Word { start, end: end.max(start + MS), text });
        }
    }
    if words.is_empty() {
        return Err(bad("The transcript is empty"));
    }
    words.sort_by_key(|w| w.start);
    Ok(words)
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimelineWord<'a> {
    pub start: Ticks,
    pub end: Ticks,
    pub text: &'a str,
    pub clip_id: &'a str,
}

/// Transcript words as heard on the timeline between `start` and `end`.
pub fn words_on_timeline<'a>(p: &'a Project, seq: &'a Sequence, start: Ticks, end: Ticks) -> Vec<TimelineWord<'a>> {
    let mut words = vec![];
    // Sound carries the speech. A picture clip counts only when its linked sound is not on the timeline.
    for track in &seq.tracks {
        // Nobody understands words played backwards.
        for clip in track.clips.iter().filter(|c| c.start < end && c.end() > start && !c.reverse && c.speed > 0.0) {
            if track.kind == TrackKind::Video && seq.linked(&clip.id).len() > 1 {
                continue;
            }
            let Some(t) = clip.asset_id().and_then(|a| p.transcript(a)) else { continue };
            for w in &t.words {
                // The middle of the word decides which side of a cut it belongs to.
                let middle = clip.plays((w.start + w.end) / 2, w.end).0;
                if clip.contains(middle) && middle >= start && middle < end {
                    let (from, to) = clip.plays(w.start, w.end);
                    let within = |t: Ticks| t.clamp(clip.start, clip.end());
                    words.push(TimelineWord { start: within(from), end: within(to), text: &w.text, clip_id: &clip.id });
                }
            }
        }
    }
    words.sort_by_key(|w| w.start);
    words
}

/// Breaks words into readable cues.
pub fn group_words(words: &[TimelineWord], max_chars: usize, max_gap: Ticks) -> Vec<Cue> {
    let mut cues: Vec<Cue> = vec![];
    for w in words {
        let fits = cues.last().is_some_and(|c| {
            let ended = c.text.ends_with(['.', '!', '?', '…']);
            !ended && w.start - c.end <= max_gap && c.text.chars().count() + 1 + w.text.chars().count() <= max_chars
        });
        if fits {
            let c = cues.last_mut().unwrap();
            c.text.push(' ');
            c.text.push_str(w.text);
            c.end = w.end;
        } else {
            cues.push(Cue { start: w.start, end: w.end, text: w.text.into() });
        }
    }
    cues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_srt_and_vtt_and_writes_them_back() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\nCześć <i>wszystkim</i>\r\n\r\n2\r\n00:01:00,000 --> 00:01:02,250\r\nDwie\r\nlinie\r\n";
        let cues = parse_subtitles(srt).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!((cues[0].start, cues[0].end, cues[0].text.as_str()), (1500 * MS, 3000 * MS, "Cześć wszystkim"));
        assert_eq!(cues[1].text, "Dwie\nlinie");
        let vtt = "WEBVTT\n\nintro\n00:01.500 --> 00:03.000 line:90%\nHi &amp; bye\n";
        assert_eq!(parse_subtitles(vtt).unwrap()[0], Cue { start: 1500 * MS, end: 3000 * MS, text: "Hi & bye".into() });
        let captions = [Caption { id: "x1".into(), start: 1500 * MS, end: 3000 * MS, text: "Hi".into() }];
        assert_eq!(write_subtitles(&captions, false), "1\n00:00:01,500 --> 00:00:03,000\nHi\n\n");
        assert!(write_subtitles(&captions, true).starts_with("WEBVTT\n\n00:00:01.500 --> "));
        assert!(parse_subtitles("nothing here").is_err());
    }

    #[test]
    fn reads_the_usual_word_timing_shapes() {
        let flat = serde_json::json!([{ "word": " Hej", "start": 0.1, "end": 0.4 }]);
        let nested = serde_json::json!({ "segments": [{ "words": [{ "text": "Hej", "start": 0.1, "end": 0.4 }] }] });
        assert_eq!(parse_words(&flat).unwrap(), parse_words(&nested).unwrap());
        assert!(parse_words(&serde_json::json!({ "words": [{ "text": "x" }] })).is_err());
        assert!(parse_words(&serde_json::json!("x")).is_err());
    }
}
