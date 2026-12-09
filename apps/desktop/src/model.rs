use bilimusic_core::{Engine, ThemeAccent};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Track {
    pub bvid: String,
    pub cid: i64,
    pub title: String,
    pub artist: String,
    pub cover_url: String,
    pub duration_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
}

impl Track {
    pub fn same_recording(&self, other: &Self) -> bool {
        self.bvid == other.bvid && self.cid == other.cid
    }

    pub fn local(path: &Path, duration_ms: i64) -> Result<Self, String> {
        let path = path.to_str().ok_or("无法读取该文件路径。")?;
        let hash = Sha256::digest(path.as_bytes());
        let title = Path::new(path)
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("本地音频");
        Ok(Self {
            bvid: format!("local:{hash:x}"),
            cid: 1,
            title: title.to_string(),
            artist: "本地文件".to_string(),
            cover_url: String::new(),
            duration_ms,
            local_path: Some(path.to_string()),
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct QueueEntry {
    pub id: i64,
    pub track: Track,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Playlist {
    pub id: i64,
    pub name: String,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Copy, Default, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlayMode {
    #[default]
    Order,
    RepeatAll,
    RepeatOne,
    Shuffle,
}

impl PlayMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Order => "顺序播放",
            Self::RepeatAll => "列表循环",
            Self::RepeatOne => "单曲循环",
            Self::Shuffle => "随机播放",
        }
    }

    pub fn toggle_repeat(self) -> Self {
        match self {
            Self::RepeatAll => Self::RepeatOne,
            Self::RepeatOne => Self::Order,
            _ => Self::RepeatAll,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Snapshot {
    pub queue: Vec<QueueEntry>,
    pub current_id: Option<i64>,
    pub position_ms: i64,
    pub mode: PlayMode,
    pub history: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub theme: String,
    #[serde(default)]
    pub theme_accent: ThemeAccent,
}

impl Snapshot {
    pub fn current(&self) -> Option<&QueueEntry> {
        let id = self.current_id?;
        self.queue.iter().find(|entry| entry.id == id)
    }

    pub fn is_favorite(&self, track: &Track) -> bool {
        self.playlists.iter().any(|list| {
            list.id == 1
                && list
                    .tracks
                    .iter()
                    .any(|favorite| favorite.same_recording(track))
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Video {
    pub bvid: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: i64,
    pub cover_url: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SearchResult {
    pub videos: Vec<Video>,
    pub has_more: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Detail {
    pub tracks: Vec<Track>,
    pub selected_index: usize,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Stream {
    pub url: String,
    pub headers: std::collections::HashMap<String, String>,
    pub quality: String,
}

#[derive(Debug, Deserialize)]
struct Response<T> {
    ok: bool,
    data: Option<T>,
    error: Option<ServiceError>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ServiceError {
    pub code: String,
    pub message: String,
}

impl ServiceError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

pub(crate) fn call<T: DeserializeOwned>(
    engine: &Engine,
    request: Value,
) -> Result<T, ServiceError> {
    let response: Response<T> = serde_json::from_str(&engine.call(&request.to_string()))
        .map_err(|_| ServiceError::new("response", "无法读取播放器数据。"))?;
    let missing = || ServiceError::new("response", "播放器未返回当前操作的数据。");
    if response.ok {
        response.data.ok_or_else(missing)
    } else {
        Err(response.error.unwrap_or_else(missing))
    }
}

pub(crate) fn format_time(milliseconds: i64) -> String {
    let seconds = milliseconds.max(0) / 1_000;
    let hours = seconds / 3_600;
    let minutes = seconds / 60 % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{:02}", seconds % 60)
    } else {
        format!("{minutes:02}:{:02}", seconds % 60)
    }
}
