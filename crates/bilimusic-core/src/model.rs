use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

use crate::CoreError;
use crate::remote_library::RemoteItem;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Track {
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

    pub(crate) fn validate(&self) -> Result<(), CoreError> {
        let valid_source = match &self.local_path {
            Some(path) => self.bvid.starts_with("local:") && Path::new(path).is_absolute(),
            None => is_bvid(&self.bvid),
        };
        if valid_source && self.cid > 0 && !self.title.trim().is_empty() && self.duration_ms >= 0 {
            Ok(())
        } else {
            Err(CoreError::Invalid("曲目信息无效"))
        }
    }

    pub(crate) fn matches(&self, bvid: &str, cid: i64) -> bool {
        self.bvid == bvid && self.cid == cid
    }
}

pub(crate) fn is_bvid(value: &str) -> bool {
    value.len() == 12
        && value.starts_with("BV")
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Video {
    pub bvid: String,
    pub title: String,
    pub artist: String,
    pub cover_url: String,
    pub duration_ms: i64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CacheTrack {
    pub bvid: String,
    pub cid: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct QueueEntry {
    pub id: i64,
    pub track: Track,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Playlist {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest_upload: Option<String>,
    pub id: i64,
    pub name: String,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    #[default]
    Order,
    RepeatAll,
    RepeatOne,
    Shuffle,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    ZhCn,
    En,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemeAccent {
    Red,
    Orange,
    Yellow,
    Green,
    #[default]
    Cyan,
    Blue,
    Purple,
    Violet,
    Black,
}

impl ThemeAccent {
    pub const ALL: [Self; 9] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Cyan,
        Self::Blue,
        Self::Purple,
        Self::Violet,
        Self::Black,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Red => "红色",
            Self::Orange => "橙色",
            Self::Yellow => "黄色",
            Self::Green => "绿色",
            Self::Cyan => "青色",
            Self::Blue => "蓝色",
            Self::Purple => "紫色",
            Self::Violet => "紫罗兰",
            Self::Black => "黑色",
        }
    }

    pub fn english_label(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Cyan => "Teal",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Violet => "Violet",
            Self::Black => "Black",
        }
    }

    pub fn rgb(self) -> u32 {
        match self {
            Self::Red => 0xdf5d68,
            Self::Orange => 0xeb8c43,
            Self::Yellow => 0xd9a91c,
            Self::Green => 0x49a86e,
            Self::Cyan => 0x087977,
            Self::Blue => 0x4e86d8,
            Self::Purple => 0x706bdd,
            Self::Violet => 0x9a67cd,
            Self::Black => 0x112831,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(crate) enum Request {
    Snapshot,
    LanStatus,
    LanStart {
        address: Option<String>,
    },
    LanStop,
    LanInvite,
    LanPair {
        code: String,
        name: String,
    },
    LanSync,
    LanForget {
        device_id: Option<String>,
    },
    AuthStatus,
    AuthTryLegacy,
    AuthStart,
    AuthPoll {
        attempt_id: String,
    },
    AuthCancel {
        attempt_id: String,
    },
    AuthLogout,
    RemoteFollowing {
        page: u32,
        revision: Option<u64>,
    },
    RemoteSaveCreator {
        mid: u64,
        name: String,
        id: Option<i64>,
        revision: Option<u64>,
    },
    #[serde(skip)]
    MergeCreator {
        mid: u64,
        name: String,
        id: Option<i64>,
        tracks: Vec<Track>,
    },
    RemoteFavoriteFolders,
    RemoteFavoriteItems {
        id: i64,
        #[serde(default = "first_page")]
        page: u32,
        #[serde(default)]
        revision: Option<u64>,
    },
    RemoteFavoriteTracks {
        id: i64,
        revision: u64,
    },
    RemoteWatchLater {
        #[serde(default)]
        cursor: Option<Value>,
        #[serde(default)]
        revision: Option<u64>,
    },
    RemoteHistory {
        #[serde(default)]
        cursor: Option<Value>,
        #[serde(default)]
        revision: Option<u64>,
    },
    RemoteResolve {
        item: RemoteItem,
        revision: u64,
    },
    Search {
        query: String,
        #[serde(default = "first_page")]
        page: u32,
    },
    Detail {
        input: String,
        #[serde(default)]
        prefer_cached: bool,
    },
    Stream {
        track: Track,
        #[serde(default)]
        skip: usize,
    },
    VideoStream {
        track: Track,
    },
    Lyrics {
        track: Track,
    },
    CacheAudio {
        bvid: String,
        cid: Option<i64>,
    },
    AudioCacheList,
    ClearAudioCache {
        bvids: Option<Vec<String>>,
        tracks: Option<Vec<CacheTrack>>,
    },
    PlayNow {
        track: Track,
        #[serde(default)]
        position_ms: i64,
        #[serde(default)]
        revision: Option<u64>,
    },
    PlayGroup {
        tracks: Vec<Track>,
    },
    ReplaceQueue {
        tracks: Vec<Track>,
        #[serde(default)]
        index: usize,
        #[serde(default)]
        position_ms: i64,
        #[serde(default)]
        revision: Option<u64>,
    },
    AppendTracks {
        tracks: Vec<Track>,
        revision: u64,
    },
    Append {
        track: Track,
    },
    PlayNext {
        track: Track,
    },
    Select {
        id: i64,
    },
    Remove {
        id: i64,
    },
    Move {
        id: i64,
        index: usize,
    },
    ClearQueue,
    Next {
        #[serde(default)]
        natural: bool,
    },
    SkipUnavailable {
        id: i64,
        failed_ids: Vec<i64>,
    },
    Previous,
    Progress {
        id: i64,
        position_ms: i64,
    },
    RecordPlay {
        id: i64,
    },
    SetMode {
        mode: Mode,
    },
    SetTheme {
        theme: Theme,
    },
    SetThemeAccent {
        accent: ThemeAccent,
    },
    SetUiLanguage {
        language: UiLanguage,
    },
    SetUiFont {
        family: Option<String>,
    },
    CreatePlaylist {
        name: String,
    },
    RenamePlaylist {
        id: i64,
        name: String,
    },
    DeletePlaylist {
        id: i64,
    },
    PlaylistAdd {
        id: i64,
        track: Track,
    },
    PlaylistRemove {
        id: i64,
        bvid: String,
        cid: i64,
    },
    PlaylistMove {
        id: i64,
        bvid: String,
        cid: i64,
        index: usize,
    },
    ToggleFavorite {
        track: Track,
    },
    ClearHistory,
    HistoryRemove {
        bvid: String,
        cid: i64,
    },
}

fn first_page() -> u32 {
    1
}
