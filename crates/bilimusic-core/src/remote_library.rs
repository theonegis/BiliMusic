use serde::{Deserialize, Serialize};

use crate::{CoreError, auth::Cookies, model::is_bvid};

pub(crate) struct LibrarySession {
    pub uid: u64,
    pub(crate) revision: u64,
    pub(crate) cookies: Cookies,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct RemoteItem {
    pub bvid: String,
    pub title: String,
    pub artist: String,
    pub cover_url: String,
    pub duration_ms: i64,
    pub cid: Option<i64>,
    pub page: Option<u32>,
    pub position_ms: i64,
}

impl RemoteItem {
    pub fn is_playable(&self) -> bool {
        is_bvid(&self.bvid)
    }
}

pub(crate) fn account_changed() -> CoreError {
    CoreError::Account("哔哩哔哩登录状态已变更，请重新打开列表")
}
