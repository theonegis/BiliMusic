use crate::UiLanguage;
use crate::model::Track;
use opencc_fmmseg::OpenCC;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

mod online;

const FILE_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Line {
    pub time_ms: i64,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    simplified_text: Option<String>,
}

impl Line {
    pub fn display_text(&self, language: UiLanguage) -> &str {
        match language {
            UiLanguage::ZhCn => self.simplified_text.as_deref().unwrap_or(&self.text),
            UiLanguage::En => &self.text,
        }
    }
}

#[derive(serde::Serialize)]
pub struct Lyrics {
    lines: Vec<Line>,
    online: bool,
}

pub type TrackKey = (String, i64);

impl Lyrics {
    fn with_simplified_text(mut self) -> Self {
        // Kana in the lyrics identifies Japanese writing, including its kanji-only lines.
        if self.lines.iter().any(|line| {
            line.text.chars().any(|character| {
                matches!(character, '\u{3041}'..='\u{30fa}' | '\u{31f0}'..='\u{31ff}' | '\u{ff66}'..='\u{ff9f}')
            })
        }) {
            return self;
        }
        static CONVERTER: OnceLock<OpenCC> = OnceLock::new();
        for line in &mut self.lines {
            if line.text.chars().any(|character| {
                matches!(character, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{323af}')
            }) {
                let text = CONVERTER.get_or_init(OpenCC::new).t2s(&line.text, false);
                if text != line.text {
                    line.simplified_text = Some(text);
                }
            }
        }
        self
    }

    pub fn active(&self, position: i64) -> Option<usize> {
        self.lines
            .partition_point(|line| line.time_ms <= position)
            .checked_sub(1)
    }

    pub fn line(&self, index: usize) -> Option<&Line> {
        self.lines.get(index)
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_online(&self) -> bool {
        self.online
    }
}

pub fn key(track: &Track) -> TrackKey {
    (track.bvid.clone(), track.cid)
}

fn stored_file(root: &Path, track: &Track) -> PathBuf {
    let mut hash = Sha256::new();
    hash.update(track.bvid.as_bytes());
    hash.update(track.cid.to_be_bytes());
    root.join(format!("{:x}.lrc", hash.finalize()))
}

fn find_local(root: &Path, track: &Track) -> Result<Option<Lyrics>, String> {
    let saved = stored_file(root, track);
    if let Some(text) = read_optional(&saved)? {
        return parse(&text).map(Some);
    }

    if let Some(path) = &track.local_path {
        for extension in ["lrc", "LRC"] {
            let candidate = Path::new(path).with_extension(extension);
            if candidate != Path::new(path)
                && let Some(text) = read_optional(&candidate)?
            {
                return parse(&text).map(Some);
            }
        }
    }
    Ok(None)
}

pub fn find(
    root: &Path,
    track: &Track,
    is_current: impl Fn() -> bool,
) -> Result<Option<Lyrics>, String> {
    find_with(root, track, || online::search(track, &is_current))
        .map(|lyrics| lyrics.map(Lyrics::with_simplified_text))
}

fn find_with(
    root: &Path,
    track: &Track,
    fetch: impl FnOnce() -> Result<Option<(String, Lyrics)>, String>,
) -> Result<Option<Lyrics>, String> {
    if let Some(lyrics) = find_local(root, track)? {
        return Ok(Some(lyrics));
    }
    if track.local_path.is_some() {
        return Ok(None);
    }
    let cached = stored_file(&root.join("lrclib"), track);
    if let Ok(Some(text)) = read_optional(&cached)
        && let Ok(mut lyrics) = parse(&text)
    {
        lyrics.online = true;
        return Ok(Some(lyrics));
    }
    let Some((text, mut lyrics)) = fetch()? else {
        return Ok(None);
    };
    // A cache write failure should not prevent displaying lyrics already found.
    let _ = save(&cached, &text);
    lyrics.online = true;
    Ok(Some(lyrics))
}

pub fn attach(root: &Path, track: &Track, path: &Path) -> Result<Lyrics, String> {
    if !path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lrc"))
    {
        return Err("请选择 .lrc 歌词文件。".into());
    }
    let text = read_optional(path)?.ok_or("找不到选中的歌词文件。")?;
    let lyrics = parse(&text)?;
    save(&stored_file(root, track), &text)?;
    Ok(lyrics.with_simplified_text())
}

fn save(path: &Path, text: &str) -> Result<(), String> {
    if text.len() as u64 > FILE_LIMIT {
        return Err("歌词文件转换后超过 1 MB。".into());
    }
    let root = path.parent().ok_or("无法找到歌词文件夹。")?;
    fs::create_dir_all(root).map_err(|_| "无法创建本机歌词目录。")?;

    static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let temporary = root.join(format!(
        ".import-{}-{}.tmp",
        std::process::id(),
        TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed),
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|_| "无法保存当前曲目的歌词。")?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
        return Err("无法保存当前曲目的歌词。".into());
    }
    Ok(())
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    let access_error = || "无法读取歌词文件。".to_owned();
    let metadata = match path.metadata() {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(access_error()),
    };
    if !metadata.is_file() {
        return Err(access_error());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| access_error())?
        .take(FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| access_error())?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err("歌词文件超过 1 MB。".into());
    }
    let encoding_error = || "请使用 UTF-8 或 UTF-16 编码的歌词文件（.lrc）。".to_owned();
    for (bom, convert) in [
        ([0xff, 0xfe], u16::from_le_bytes as fn([u8; 2]) -> u16),
        ([0xfe, 0xff], u16::from_be_bytes as fn([u8; 2]) -> u16),
    ] {
        if let Some(content) = bytes.strip_prefix(&bom) {
            let chunks = content.chunks_exact(2);
            if !chunks.remainder().is_empty() {
                return Err(encoding_error());
            }
            let text = char::decode_utf16(chunks.map(|pair| convert([pair[0], pair[1]])))
                .collect::<Result<String, _>>()
                .map_err(|_| encoding_error())?;
            return Ok(Some(text));
        }
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| encoding_error())
}

fn parse(source: &str) -> Result<Lyrics, String> {
    let mut lines = Vec::new();
    let mut offset = 0_i64;
    for raw in source.trim_start_matches('\u{feff}').lines() {
        let mut text = raw.trim();
        let mut timestamps = Vec::new();
        while let Some((tag, remainder)) =
            text.strip_prefix('[').and_then(|rest| rest.split_once(']'))
        {
            if let Some(value) = tag.strip_prefix("offset:") {
                if let Ok(value) = value.trim().parse::<i64>() {
                    offset = value;
                }
            } else if let Some(timestamp) = timestamp(tag) {
                timestamps.push(timestamp);
            } else if !timestamps.is_empty() {
                break;
            }
            text = remainder;
        }
        for time_ms in timestamps {
            lines.push(Line {
                time_ms,
                text: text.trim().to_owned(),
                simplified_text: None,
            });
        }
    }
    if lines.iter().all(|line| line.text.is_empty()) {
        return Err("歌词文件缺少歌词文字或每句对应的时间。".into());
    }
    for line in &mut lines {
        line.time_ms = line.time_ms.saturating_add(offset).max(0);
    }
    lines.sort_by_key(|line| line.time_ms);
    let mut unique: Vec<Line> = Vec::with_capacity(lines.len());
    for line in lines {
        if let Some(previous) = unique.last_mut()
            && previous.time_ms == line.time_ms
        {
            if !line.text.is_empty() && previous.text != line.text {
                if !previous.text.is_empty() {
                    previous.text.push_str(" / ");
                }
                previous.text.push_str(&line.text);
            }
        } else {
            unique.push(line);
        }
    }
    Ok(Lyrics {
        lines: unique,
        online: false,
    })
}

fn timestamp(value: &str) -> Option<i64> {
    let (minutes, rest) = value.split_once(':')?;
    let (seconds, fraction) = rest.split_once(['.', ':']).unwrap_or((rest, ""));
    fn digits(value: &str) -> Option<i64> {
        if value.is_empty() || !value.bytes().all(|digit| digit.is_ascii_digit()) {
            return None;
        }
        value.parse().ok()
    }
    let minutes = digits(minutes)?;
    let seconds = digits(seconds).filter(|seconds| *seconds < 60)?;
    let millis = if fraction.is_empty() {
        0
    } else {
        if fraction.len() > 3 {
            return None;
        }
        digits(fraction)? * 10_i64.pow(3 - fraction.len() as u32)
    };
    minutes
        .checked_mul(60_000)?
        .checked_add(seconds * 1_000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("bilimusic-lyrics-{}-{stamp}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn playback_and_backward_seeks_follow_sorted_lrc_with_global_offset() {
        let lyrics = parse("\u{feff}[00:03.200]后\n[00:01.2][00:02:20]先\n[offset:-200]\n[00:03.200]译文\n[00:04.000]").unwrap();
        assert_eq!(lyrics.active(999), None);
        assert_eq!(
            lyrics.line(lyrics.active(3_500).unwrap()).unwrap().text,
            "后 / 译文"
        );
        assert_eq!(
            lyrics.line(lyrics.active(1_000).unwrap()).unwrap().text,
            "先"
        );
        assert_eq!(lyrics.line(lyrics.active(3_800).unwrap()).unwrap().text, "");
    }

    #[test]
    fn malformed_or_untimed_lyrics_are_rejected() {
        assert!(parse("[ar:例]\n只有歌词，缺少时间\n[12:60.05]错误").is_err());
    }

    #[test]
    fn cached_lyrics_offer_both_scripts_with_the_original_timestamps() {
        let fixture = Fixture::new();
        let track = Track {
            bvid: "BV1GJ411x7h7".into(),
            cid: 1,
            title: "Example".into(),
            artist: String::new(),
            cover_url: String::new(),
            duration_ms: 60_000,
            local_path: None,
        };
        let original = "[00:04.20]我欲乘風歸去\n[00:05.50]高處不勝寒\n[00:07]Hello";
        let cache = stored_file(&fixture.0.join("lyrics").join("lrclib"), &track);
        save(&cache, original).unwrap();
        let lyrics = find(&fixture.0.join("lyrics"), &track, || false)
            .unwrap()
            .unwrap();
        let first = lyrics.line(lyrics.active(4_200).unwrap()).unwrap();
        assert_eq!(first.display_text(UiLanguage::ZhCn), "我欲乘风归去");
        assert_eq!(first.display_text(UiLanguage::En), "我欲乘風歸去");
        assert_eq!(fs::read_to_string(cache).unwrap(), original);
        let engine = crate::Engine::open(&fixture.0).unwrap();
        let request = serde_json::json!({ "op": "lyrics", "track": track });
        let response: serde_json::Value =
            serde_json::from_str(&engine.call(&request.to_string())).unwrap();
        let lines = &response["data"]["lyrics"]["lines"];
        assert_eq!(response["data"]["lyrics"]["online"], true);
        assert_eq!(lines[1]["text"], "高處不勝寒");
        assert_eq!(lines[1]["simplified_text"], "高处不胜寒");
        assert_eq!(lines[1]["time_ms"], 5_500);
        assert!(lines[2].get("simplified_text").is_none());
    }

    #[test]
    fn japanese_lyrics_keep_their_kanji() {
        let lyrics = parse("[00:01.00]歴史\n[00:02.00]この聲が聞こえる")
            .unwrap()
            .with_simplified_text();
        assert_eq!(
            lyrics.line(1).unwrap().display_text(UiLanguage::ZhCn),
            "この聲が聞こえる"
        );
        assert_eq!(lyrics.line(0).unwrap().simplified_text, None);
    }

    #[test]
    fn attached_copy_overrides_local_sidecar_and_is_scoped_to_each_part() {
        let fixture = Fixture::new();
        let song = fixture.0.join("song.wav");
        fs::write(song.with_extension("LRC"), "[00:00]伴随文件").unwrap();
        let mut track = Track::local(&song, 60_000).unwrap();
        let store = fixture.0.join("store");
        assert_eq!(
            find(&store, &track, || true)
                .unwrap()
                .unwrap()
                .line(0)
                .unwrap()
                .text,
            "伴随文件"
        );

        let selected = fixture.0.join("选中的歌词.LRC");
        let utf16 = [0xff, 0xfe]
            .into_iter()
            .chain(
                "[00:00]已关联的歌词"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            )
            .collect::<Vec<_>>();
        fs::write(&selected, utf16).unwrap();
        attach(&store, &track, &selected).unwrap();
        fs::remove_file(&selected).unwrap();
        assert_eq!(
            find(&store, &track, || true)
                .unwrap()
                .unwrap()
                .line(0)
                .unwrap()
                .text,
            "已关联的歌词"
        );

        track.cid += 1;
        assert_eq!(
            find(&store, &track, || true)
                .unwrap()
                .unwrap()
                .line(0)
                .unwrap()
                .text,
            "伴随文件"
        );
    }

    #[test]
    fn online_match_is_cached_per_video_part_and_manual_lyrics_take_priority() {
        let fixture = Fixture::new();
        let root = fixture.0.join("lyrics");
        let mut track = Track::local(&fixture.0.join("sample.wav"), 60_000).unwrap();
        track.local_path = None;
        track.bvid = "BV1GJ411x7h7".into();
        let online = "[00:03]在线歌词";
        let first = find_with(&root, &track, || Ok(Some((online.into(), parse(online)?))))
            .unwrap()
            .unwrap();
        assert!(first.is_online());
        assert!(
            find_with(&root, &track, || panic!(
                "an on-disk hit should not search online"
            ))
            .unwrap()
            .unwrap()
            .is_online()
        );

        let imported = fixture.0.join("imported.lrc");
        fs::write(&imported, "[00:03]自选歌词").unwrap();
        attach(&root, &track, &imported).unwrap();
        let chosen = find_with(&root, &track, || {
            panic!("manual lyrics should take priority")
        })
        .unwrap()
        .unwrap();
        assert!(!chosen.is_online());
        assert_eq!(chosen.line(0).unwrap().text, "自选歌词");

        track.cid += 1;
        assert!(find_with(&root, &track, || Ok(None)).unwrap().is_none());
    }
}
