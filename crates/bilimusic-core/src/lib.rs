mod activity;
mod audio_cache;
mod auth;
mod creators;
mod favorites;
mod lan;
mod lan_library;
mod localization;
pub mod lyrics;
mod model;
mod provider;
mod remote_library;
mod session;
mod storage;

pub use auth::AccountStore;
pub use localization::localize_message;
pub use model::{ThemeAccent, Track, UiLanguage};

use std::path::Path;
use std::sync::{Arc, Mutex};

use model::Request;
use remote_library::{LibrarySession, account_changed};
use serde_json::{Value, json};
use storage::Storage;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    NotFound(&'static str),
    #[error("{0}")]
    Source(&'static str),
    #[error("该内容当前没有可用的音频流")]
    NoAudio,
    #[error("该内容当前没有可用的音频流")]
    NoAudioCandidate,
    #[error("{0}")]
    Permission(&'static str),
    #[error("{0}")]
    Account(&'static str),
    #[error("{0}")]
    Lan(&'static str),
    #[error("歌单数据过大，无法同步")]
    LanSize,
    #[error("配对已失效，请在两端解除配对后重新连接")]
    LanUnpaired,
    #[error("无法连接哔哩哔哩，请检查网络后重试")]
    Network,
    #[error("哔哩哔哩暂时限制了此请求，请稍后重试")]
    RateLimited,
    #[error("音乐库由较新版本创建，请使用较新版本打开")]
    NewerDatabase,
    #[error("音乐库暂时不可用")]
    Storage(#[from] rusqlite::Error),
    #[error("音乐库数据读取失败")]
    Serialization(#[from] serde_json::Error),
    #[error("无法打开应用数据目录")]
    Io(#[from] std::io::Error),
    #[error("系统安全存储暂时不可用")]
    SecureStorage,
}

impl CoreError {
    fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid_input",
            Self::NotFound(_) => "not_found",
            Self::Source(_) => "source_unavailable",
            Self::NoAudio => "no_audio",
            Self::NoAudioCandidate => "no_audio_candidate",
            Self::Permission(_) => "permission",
            Self::Account(_) => "account_required",
            Self::Lan(_) => "lan_sync",
            Self::LanSize => "lan_size",
            Self::LanUnpaired => "lan_unpaired",
            Self::Network => "network",
            Self::RateLimited => "rate_limited",
            Self::SecureStorage => "secure_storage",
            Self::Storage(_) | Self::Serialization(_) | Self::Io(_) | Self::NewerDatabase => {
                "storage"
            }
        }
    }
}

/// Per-device music library and playback session shared by the desktop and mobile clients.
#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

struct Inner {
    storage: Mutex<Storage>,
    provider: provider::Bilibili,
    audio_cache: audio_cache::AudioCache,
    lan: lan::Lan,
    lyric_dir: std::path::PathBuf,
}

impl Engine {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    pub fn lan_library_revision(&self) -> u64 {
        self.inner.lan.host_revision()
    }

    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, CoreError> {
        #[cfg(target_os = "ios")]
        let vault: Option<Arc<dyn AccountStore>> = Some(Arc::new(auth::IosKeychain));
        #[cfg(not(target_os = "ios"))]
        let vault = None;
        Self::open_inner(data_dir.as_ref(), vault)
    }

    pub fn open_with_account_store(
        data_dir: impl AsRef<Path>,
        store: Arc<dyn AccountStore>,
    ) -> Result<Self, CoreError> {
        Self::open_inner(data_dir.as_ref(), Some(store))
    }

    fn open_inner(
        data_dir: &Path,
        store: Option<Arc<dyn AccountStore>>,
    ) -> Result<Self, CoreError> {
        let engine = Self {
            inner: Arc::new(Inner {
                storage: Mutex::new(Storage::open(data_dir)?),
                provider: provider::Bilibili::new(store)?,
                audio_cache: audio_cache::AudioCache::new(data_dir),
                lan: lan::Lan::default(),
                lyric_dir: data_dir.join("lyrics"),
            }),
        };
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        engine.inner.lan.restore(&engine.inner);
        Ok(engine)
    }

    /// Restore a credential supplied by the native platform's secure storage.
    pub fn restore_account(&self, value: &str) -> Result<(), CoreError> {
        self.inner.provider.auth.restore(value)
    }

    /// Export a credential to the native platform's secure storage.
    pub fn export_account(&self) -> Result<Option<String>, CoreError> {
        self.inner.provider.auth.export()
    }

    /// Dispatches a JSON command. Source commands may block on HTTP and must run off the UI thread.
    pub fn call(&self, request: &str) -> String {
        let response = serde_json::from_str(request)
            .map_err(|_| CoreError::Invalid("操作或请求参数无效"))
            .and_then(|request| self.dispatch(request));
        match response {
            Ok(data) => json!({ "ok": true, "data": data }),
            Err(error) => {
                let message = error.to_string();
                let language = self
                    .inner
                    .storage
                    .lock()
                    .ok()
                    .and_then(|storage| storage.snapshot().ok())
                    .map_or_else(UiLanguage::default, |state| state.ui_language());
                json!({
                    "ok": false, "error": {
                        "code": error.code(), "message": localize_message(&message, language)
                    }
                })
            }
        }
        .to_string()
    }

    fn dispatch(&self, request: Request) -> Result<Value, CoreError> {
        match request {
            Request::AuthStatus => self.inner.provider.account_status(),
            Request::AuthTryLegacy => {
                self.inner.provider.auth.try_legacy_login()?;
                self.inner.provider.account_status()
            }
            Request::AuthStart => self.inner.provider.account_start(),
            Request::AuthPoll { attempt_id } => self.inner.provider.account_poll(&attempt_id),
            Request::AuthCancel { attempt_id } => self.inner.provider.auth.cancel(&attempt_id),
            Request::AuthLogout => self.inner.provider.account_logout(),
            Request::RemoteFollowing { page, revision } => self
                .remote_read(revision, |provider, session| {
                    provider.following(session, page)
                }),
            Request::RemoteSaveCreator {
                mid,
                name,
                id,
                revision,
            } => self.save_creator(mid, name, id, revision),
            Request::RemoteFavoriteFolders => self.remote_read(None, |provider, session| {
                provider.remote_favorite_folders(session)
            }),
            Request::RemoteFavoriteItems { id, page, revision } => self
                .remote_read(revision, |provider, session| {
                    provider.remote_favorite_items(session, id, page)
                }),
            Request::RemoteFavoriteTracks { id, revision } => self
                .remote_read(Some(revision), |provider, session| {
                    provider.remote_favorite_tracks(session, id)
                }),
            Request::RemoteWatchLater { cursor, revision } => self
                .remote_read(revision, |provider, session| {
                    provider.remote_watch_later(session, cursor)
                }),
            Request::RemoteHistory { cursor, revision } => self
                .remote_read(revision, |provider, session| {
                    provider.remote_history(session, cursor)
                }),
            Request::RemoteResolve { item, revision } => {
                let provider = &self.inner.provider;
                let session = provider.library_session()?;
                if session.revision != revision {
                    return Err(account_changed());
                }
                let track = provider.resolve_library_item_for(&session, &item)?;
                Ok(json!({"track": track, "position_ms": item.position_ms.max(0)}))
            }
            Request::Search { query, page } => self.search(&query, page),
            Request::Detail {
                input,
                prefer_cached,
            } => {
                let cached = self.inner.audio_cache.detail(input.trim());
                if prefer_cached && let Some(detail) = cached {
                    return Ok(detail);
                }
                self.inner
                    .provider
                    .detail(&input)
                    .or_else(|error| cached.ok_or(error))
            }
            Request::Stream { track, skip } => {
                track.validate()?;
                if let Some(stream) = self.inner.audio_cache.stream(&track) {
                    if skip == 0 {
                        return Ok(stream);
                    }
                    return self.inner.provider.stream(&track, skip - 1);
                }
                self.inner.provider.stream(&track, skip)
            }
            Request::CacheAudio { bvid, cid } => self.cache_audio(&bvid, cid),
            Request::AudioCacheList => self.inner.audio_cache.list(),
            Request::ClearAudioCache { bvids, tracks } => {
                self.inner
                    .audio_cache
                    .clear(bvids.as_deref(), tracks.as_deref())?;
                self.inner.audio_cache.list()
            }
            Request::VideoStream { track } => self.inner.provider.video_stream(&track),
            Request::Lyrics { track } => {
                track.validate()?;
                let lyrics = lyrics::find(&self.inner.lyric_dir, &track, || true)
                    .map_err(|_| CoreError::Source("歌词暂时无法获取，请稍后重试"))?;
                Ok(json!({"lyrics": lyrics}))
            }
            Request::LanStatus
            | Request::LanStart { .. }
            | Request::LanStop
            | Request::LanInvite
            | Request::LanPair { .. }
            | Request::LanSync
            | Request::LanForget { .. } => self.inner.lan.dispatch(&self.inner, request),
            state_request => self.update_library(state_request),
        }
    }

    fn search(&self, query: &str, page: u32) -> Result<Value, CoreError> {
        let cache = &self.inner.audio_cache;
        let mut result = self
            .inner
            .provider
            .search(query, page)
            .or_else(|error| cache.search(query, page).ok_or(error))?;
        if let Some(videos) = result["videos"].as_array_mut() {
            for video in videos {
                let cached = video["bvid"]
                    .as_str()
                    .is_some_and(|bvid| cache.contains(bvid));
                video["cached"] = json!(cached);
            }
        }
        Ok(result)
    }

    fn cache_audio(&self, bvid: &str, cid: Option<i64>) -> Result<Value, CoreError> {
        if !model::is_bvid(bvid) || cid.is_some_and(|cid| cid <= 0) {
            return Err(CoreError::Invalid("这首歌没有可用的 B 站视频编号"));
        }
        let cache = &self.inner.audio_cache;
        let (cid, first_segment) = cache.ensure(bvid, cid, || {
            let detail = self.inner.provider.detail(bvid)?;
            let tracks: Vec<Track> = serde_json::from_value(detail["tracks"].clone())?;
            let (index, track) = tracks
                .into_iter()
                .enumerate()
                .find(|(_, track)| {
                    track.bvid == bvid
                        && track.local_path.is_none()
                        && cid.is_none_or(|cid| track.cid == cid)
                })
                .ok_or(CoreError::Source("没有找到可缓存的音频"))?;
            let stream = self.inner.provider.stream(&track, 0)?;
            Ok((track, stream, index == 0))
        })?;
        Ok(json!({"bvid": bvid, "cid": cid, "cached": true, "first_segment": first_segment}))
    }

    fn remote_read(
        &self,
        revision: Option<u64>,
        fetch: impl FnOnce(&provider::Bilibili, &LibrarySession) -> Result<Value, CoreError>,
    ) -> Result<Value, CoreError> {
        let provider = &self.inner.provider;
        let session = provider.library_session()?;
        if revision.is_some_and(|revision| revision != session.revision) {
            return Err(account_changed());
        }
        let mut result = fetch(provider, &session)?;
        provider.check_library_session(&session)?;
        result["revision"] = json!(session.revision);
        Ok(result)
    }

    fn update_library(&self, request: Request) -> Result<Value, CoreError> {
        let revision = match &request {
            Request::ReplaceQueue { revision, .. } | Request::PlayNow { revision, .. } => *revision,
            Request::AppendTracks { revision, .. } => Some(*revision),
            _ => None,
        };
        let apply = || {
            let mut storage = self
                .inner
                .storage
                .lock()
                .map_err(|_| CoreError::Source("音乐库暂时无法读取，请重启应用"))?;
            let state = match request {
                Request::Snapshot => storage.snapshot()?,
                mutation => storage.apply(mutation)?,
            };
            Ok(state.public_snapshot())
        };
        if let Some(revision) = revision {
            self.inner
                .provider
                .auth
                .with_library_revision(revision, apply)
        } else {
            apply()
        }
    }
}
