use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::CoreError;
use crate::remote_library::RemoteItem;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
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

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct QueueEntry {
    pub id: i64,
    pub track: Track,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Playlist {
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

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(crate) enum Request {
    Snapshot,
    AuthStatus,
    AuthStart,
    AuthPoll {
        attempt_id: String,
    },
    AuthCancel {
        attempt_id: String,
    },
    AuthLogout,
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
    },
    Stream {
        track: Track,
        #[serde(default)]
        skip: usize,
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
