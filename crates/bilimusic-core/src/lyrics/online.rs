use reqwest::{StatusCode, blocking::Client, redirect::Policy};
use serde::Deserialize;
use std::{
    io::Read,
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use super::{FILE_LIMIT, Lyrics, parse};
use crate::model::Track;

const SEARCH_URL: &str = "https://lrclib.net/api/search";
const MAX_RESPONSE: u64 = 4 * FILE_LIMIT;
const TIME_TOLERANCE: f64 = 2.0;
const MIN_REQUEST_GAP: Duration = Duration::from_millis(250);

#[derive(Debug)]
struct Song<'a> {
    title: &'a str,
    credited_artist: Option<&'a str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    track_name: String,
    #[serde(default)]
    artist_name: String,
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    synced_lyrics: Option<String>,
}

pub(super) fn search(
    track: &Track,
    is_current: impl Fn() -> bool,
) -> Result<Option<(String, Lyrics)>, String> {
    search_with(track, |title| search_records(title, &is_current))
}

fn search_with(
    track: &Track,
    mut records: impl FnMut(&str) -> Result<Vec<Record>, String>,
) -> Result<Option<(String, Lyrics)>, String> {
    if track.local_path.is_some() {
        return Ok(None);
    }
    for song in song_guesses(&track.title) {
        let title = normalize(song.title);
        if title.is_empty() || song.title.chars().count() > 128 {
            continue;
        }
        if let Some(found) = select(&song, &title, track, records(song.title)?) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn search_records(title: &str, is_current: &impl Fn() -> bool) -> Result<Vec<Record>, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    static NEXT_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);
    let network_error = || "歌词服务暂时连不上，请检查网络后重试。".to_owned();
    let response_error = || "歌词服务暂时不可用，请稍后重试。".to_owned();
    let rate_error = || "歌词查询太频繁，请稍后重试。".to_owned();
    let client = CLIENT
        .get_or_init(|| {
            Client::builder()
                .user_agent(concat!(
                    "BiliMusic/",
                    env!("CARGO_PKG_VERSION"),
                    " (https://github.com/theonegis/BiliMusic)"
                ))
                .connect_timeout(Duration::from_secs(3))
                .timeout(Duration::from_secs(6))
                .redirect(Policy::none())
                .build()
                .map_err(|_| network_error())
        })
        .as_ref()
        .map_err(Clone::clone)?;

    // Multiple track changes can schedule searches. Cancel stale work before
    // sending a request and space out requests to LRCLIB.
    let mut next_request = NEXT_REQUEST.lock().map_err(|_| response_error())?;
    if !is_current() {
        return Ok(Vec::new());
    }
    if let Some(when) = *next_request {
        let wait = when.saturating_duration_since(Instant::now());
        if wait > MIN_REQUEST_GAP {
            return Err(rate_error());
        }
        thread::sleep(wait);
    }
    if !is_current() {
        return Ok(Vec::new());
    }
    *next_request = Some(Instant::now() + MIN_REQUEST_GAP);
    let response = client
        .get(SEARCH_URL)
        .query(&[("track_name", title)])
        .send()
        .map_err(|_| network_error())?;
    match response.status() {
        StatusCode::NOT_FOUND => return Ok(Vec::new()),
        StatusCode::TOO_MANY_REQUESTS => {
            let seconds = response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(15);
            *next_request = Some(
                Instant::now()
                    .checked_add(Duration::from_secs(seconds))
                    .unwrap_or_else(|| Instant::now() + Duration::from_secs(15)),
            );
            return Err(rate_error());
        }
        status if !status.is_success() => return Err(response_error()),
        _ => {}
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| network_error())?;
    if bytes.len() as u64 > MAX_RESPONSE {
        return Err(response_error());
    }
    serde_json::from_slice(&bytes).map_err(|_| response_error())
}

fn song_guesses(title: &str) -> Vec<Song<'_>> {
    let title = title.trim();
    if let Some((prefix, quoted)) = title.split_once('《')
        && let Some((name, suffix)) = quoted.split_once('》')
        && !name.trim().is_empty()
    {
        let singer = artist_credit(prefix)
            .or_else(|| artist_credit(suffix))
            .map(|(_, artist)| artist)
            .or_else(|| {
                prefix
                    .trim_end()
                    .strip_suffix(['-', '–', '—', '·'])
                    .map(without_leading_badge)
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
            });
        return vec![Song {
            title: name.trim(),
            credited_artist: singer,
        }];
    }

    let title = without_leading_badge(title);
    for separator in [" - ", " – ", " — "] {
        if let Some((left, right)) = title.split_once(separator)
            && !left.trim().is_empty()
            && !right.trim().is_empty()
        {
            return vec![
                Song {
                    title: without_description(right),
                    credited_artist: Some(left.trim()),
                },
                Song {
                    title: left.trim(),
                    credited_artist: Some(without_description(right)),
                },
                Song {
                    title,
                    credited_artist: None,
                },
            ];
        }
    }
    let (before_credit, credited_artist) = artist_credit(title)
        .filter(|(prefix, _)| !prefix.trim().is_empty())
        .map_or((title, None), |(prefix, artist)| (prefix, Some(artist)));
    vec![Song {
        title: without_description(before_credit.trim()),
        credited_artist,
    }]
}

fn artist_credit(text: &str) -> Option<(&str, &str)> {
    ["演唱", "歌手", "原唱", "Artist", "artist"]
        .iter()
        .find_map(|label| {
            let (prefix, remainder) = text.split_once(label)?;
            let person = remainder.trim_start().strip_prefix([':', '：'])?;
            let person = person
                .split(['|', '｜', '】', '）', ')', '《', '，'])
                .next()?
                .trim();
            let prefix = prefix.trim_end_matches(|c: char| {
                c.is_whitespace() || matches!(c, '|' | '｜' | '【' | '(' | '（')
            });
            (!person.is_empty()).then_some((prefix, person))
        })
}

fn without_leading_badge(title: &str) -> &str {
    let title = title.trim();
    title
        .strip_prefix('【')
        .and_then(|title| title.split_once('】'))
        .map(|(_, rest)| rest.trim())
        .filter(|rest| !rest.is_empty())
        .unwrap_or(title)
}

fn without_description(title: &str) -> &str {
    let title = title.trim();
    for (opening, closing) in [('(', ')'), ('（', '）'), ('【', '】')] {
        let Some((song, descriptor)) = title
            .strip_suffix(closing)
            .and_then(|s| s.rsplit_once(opening))
        else {
            continue;
        };
        let descriptor = normalize(descriptor);
        if !song.trim().is_empty()
            && matches!(
                descriptor.as_str(),
                "officialmusicvideo"
                    | "officialvideo"
                    | "officialaudio"
                    | "lyrics"
                    | "lyricvideo"
                    | "officiallyricvideo"
                    | "歌词版"
                    | "动态歌词"
                    | "字幕版"
            )
        {
            return song.trim();
        }
    }
    title
}

fn normalize(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(ch as u32 - 0xfee0).unwrap_or(ch),
            _ => ch,
        })
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn artist_matches(candidate: &str, reference: &str) -> bool {
    let reference = normalize(reference);
    !reference.is_empty()
        && (normalize(candidate) == reference
            || candidate
                .split(['/', '／', '、', '&', '＆', ',', '，', ';', '；'])
                .any(|artist| normalize(artist) == reference))
}

fn select(
    song: &Song<'_>,
    title: &str,
    track: &Track,
    records: Vec<Record>,
) -> Option<(String, Lyrics)> {
    let seconds = (track.duration_ms > 0).then_some(track.duration_ms as f64 / 1000.0);
    let mut candidates: Vec<_> = records
        .into_iter()
        .filter_map(|record| {
            if record.instrumental || normalize(&record.track_name) != title {
                return None;
            }
            let artist_known = artist_matches(
                &record.artist_name,
                song.credited_artist.unwrap_or(&track.artist),
            );
            if song.credited_artist.is_some() && !artist_known {
                return None;
            }
            let distance = if let Some(expected) = seconds {
                let duration = record
                    .duration
                    .filter(|duration| *duration > 0.0 && duration.is_finite())?;
                let distance = (duration - expected).abs();
                if distance > TIME_TOLERANCE {
                    return None;
                }
                distance
            } else if artist_known {
                0.0
            } else {
                return None;
            };
            let text = record
                .synced_lyrics
                .filter(|text| text.len() as u64 <= FILE_LIMIT)?;
            let lyrics = parse(&text).ok()?;
            if seconds.is_some_and(|seconds| {
                lyrics.lines.iter().any(|line| {
                    !line.text.is_empty()
                        && line.time_ms as f64 > (seconds + TIME_TOLERANCE) * 1000.0
                })
            }) {
                return None;
            }
            Some((
                artist_known,
                distance,
                normalize(&record.artist_name),
                text,
                lyrics,
            ))
        })
        .collect();

    candidates.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.total_cmp(&right.1))
    });
    let (known, _, artist, text, _) = candidates.first()?;
    if candidates.iter().skip(1).any(|other| {
        other.0 == *known && other.3 != *text && (seconds.is_none() || other.2 != *artist)
    }) {
        return None;
    }
    let (_, _, _, text, lyrics) = candidates.into_iter().next()?;
    Some((text, lyrics))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str, duration_ms: i64) -> Track {
        Track {
            bvid: "BV1GJ411x7h7".into(),
            cid: 1,
            title: title.into(),
            artist: artist.into(),
            cover_url: String::new(),
            duration_ms,
            local_path: None,
        }
    }

    fn record(artist: &str, duration: f64, lrc: &str) -> Record {
        Record {
            track_name: "示例歌曲".into(),
            artist_name: artist.into(),
            duration: Some(duration),
            instrumental: false,
            synced_lyrics: Some(lrc.into()),
        }
    }

    #[test]
    fn quoted_title_uses_song_artist_and_duration_over_the_uploader() {
        let track = track("【收藏】《示例歌曲》演唱：示例歌手 | MV", "上传者", 180_000);
        let result = search_with(&track, |query| {
            assert_eq!(query, "示例歌曲");
            Ok(vec![
                record("另一位歌手", 180.0, "[00:08]不匹配"),
                record("示例歌手", 212.0, "[00:01]版本不同"),
                record("示例歌手", 181.0, "[00:05.1]匹配"),
            ])
        })
        .unwrap()
        .unwrap()
        .1;
        assert_eq!(result.active(5_099), None);
        assert_eq!(
            result.line(result.active(5_100).unwrap()).unwrap().text,
            "匹配"
        );
    }

    #[test]
    fn only_an_unambiguous_timed_record_can_match_without_a_singer() {
        let track = track("《示例歌曲》翻唱", "视频作者", 180_000);
        let matched = search_with(&track, |_| {
            Ok(vec![
                record("同一位歌手", 179.9, "[00:03]第一句"),
                record("同一位歌手", 180.0, "[00:04]第一句"),
                record("另一位歌手", 183.0, "[00:03]其他版本"),
            ])
        })
        .unwrap()
        .unwrap();
        assert_eq!(matched.1.line(0).unwrap().time_ms, 4_000);

        assert!(
            search_with(&track, |_| Ok(vec![
                record("第一位歌手", 180.0, "[00:03]一种歌词"),
                record("第二位歌手", 180.2, "[00:03]另一种歌词"),
            ]))
            .unwrap()
            .is_none()
        );

        assert!(
            search_with(&track, |_| Ok(vec![
                record("歌手", 180.0, "没有时间轴"),
                record("歌手", 180.0, "[15:00]超过歌曲时长"),
            ]))
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn artist_title_orders_and_video_suffixes_are_supported() {
        for title in [
            "示例歌手 - 示例歌曲 (Official Video)",
            "示例歌曲 - 示例歌手",
            "示例歌曲 原唱：示例歌手",
        ] {
            let track = track(title, "上传者", 180_000);
            let found = search_with(&track, |query| {
                Ok(if query == "示例歌曲" {
                    vec![record("示例歌手", 180.0, "[00:03]歌词")]
                } else {
                    vec![]
                })
            })
            .unwrap();
            assert!(found.is_some(), "{title}");
        }
    }

    #[test]
    #[ignore = "requires network access to LRCLIB"]
    fn finds_timed_lyrics_from_lrclib() {
        let track = track("《稻香》", "周杰伦", 223_000);
        let (_, lyrics) = search(&track, || true)
            .unwrap()
            .expect("timed LRCLIB lyrics");
        assert!(lyrics.len() > 4);
    }
}
