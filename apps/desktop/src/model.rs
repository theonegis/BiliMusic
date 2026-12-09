pub(crate) use bilimusic_core::Track;
use bilimusic_core::{Engine, ThemeAccent};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

pub(crate) const LIKED_PLAYLIST_ID: i64 = 1;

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
    #[serde(default)]
    current: Option<QueueEntry>,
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
        self.current
            .as_ref()
            .filter(|entry| entry.id == id)
            .or_else(|| self.queue.iter().find(|entry| entry.id == id))
    }

    pub fn has_queued(&self, track: &Track) -> bool {
        self.queue
            .iter()
            .any(|entry| entry.track.same_recording(track))
    }

    pub fn is_favorite(&self, track: &Track) -> bool {
        self.playlists.iter().any(|list| {
            list.id == LIKED_PLAYLIST_ID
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
    #[serde(default)]
    pub cached: bool,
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
    #[serde(default)]
    pub cached_path: Option<std::path::PathBuf>,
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
