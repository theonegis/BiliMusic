use super::*;
use serde::Deserialize;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Following,
    Favorites,
    WatchLater,
    History,
}

impl Source {
    pub(crate) const ALL: [Self; 4] = [
        Self::Favorites,
        Self::Following,
        Self::WatchLater,
        Self::History,
    ];

    pub(crate) fn title(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Following => tr(language, "我关注的 UP 主", "Following"),
            Self::Favorites => tr(language, "B 站收藏夹", "Bilibili Favorites"),
            Self::WatchLater => tr(language, "稍后再看", "Watch Later"),
            Self::History => tr(language, "B 站观看历史", "Bilibili Watch History"),
        }
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct Folder {
    pub id: i64,
    pub title: String,
    pub count: u64,
    pub cover_url: String,
}

#[derive(Clone, Deserialize, serde::Serialize)]
pub(crate) struct Item {
    pub bvid: String,
    pub cid: Option<i64>,
    pub page: Option<u32>,
    pub title: String,
    pub artist: String,
    pub cover_url: String,
    pub duration_ms: i64,
    pub position_ms: i64,
}

#[derive(Default, Deserialize)]
pub(crate) struct Listing {
    revision: u64,
    #[serde(default)]
    pub folders: Vec<Folder>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    has_more: bool,
    next_cursor: Option<Value>,
}

#[derive(Deserialize)]
pub(crate) struct Resolved {
    track: Track,
    position_ms: i64,
}

#[derive(Deserialize)]
pub(crate) struct WholeFolder {
    tracks: Vec<Track>,
    skipped: usize,
}

pub(crate) enum ResultData {
    CreatorSaved(Value),
    Listing(Listing, bool),
    Play(Resolved, u64),
    Append(WholeFolder, u64),
}

pub(crate) enum FolderNotice {
    Empty,
    Added { count: usize, skipped: usize },
}

#[derive(Default)]
pub(crate) struct RemoteLibrary {
    pub source: Option<Source>,
    pub folder: Option<Folder>,
    pub listing: Listing,
    pub busy: bool,
    pub error: Option<ServiceError>,
    pub message: Option<FolderNotice>,
    pub loaded: bool,
    page: u32,
    generation: u64,
}

impl RemoteLibrary {
    pub(crate) fn reset(&mut self, source: Option<Source>) {
        *self = Self {
            source,
            generation: self.generation.wrapping_add(1),
            ..Self::default()
        };
    }

    pub(crate) fn has_more(&self) -> bool {
        self.listing.has_more || self.listing.next_cursor.is_some()
    }
}

impl Player {
    pub(crate) fn choose_remote_source(&mut self, source: Option<Source>, cx: &mut Context<Self>) {
        self.audio_cache.open = false;
        self.remote.reset(source);
        self.library_scroll = ScrollHandle::new();
        self.load_remote(false, cx);
        cx.notify();
    }

    pub(crate) fn open_remote_folder(&mut self, folder: Folder, cx: &mut Context<Self>) {
        self.remote.folder = Some(folder);
        self.remote.listing.items.clear();
        self.remote.loaded = false;
        self.library_scroll = ScrollHandle::new();
        self.load_remote(false, cx);
    }

    pub(crate) fn load_remote(&mut self, append: bool, cx: &mut Context<Self>) {
        let state = &self.remote;
        if state.busy {
            return;
        }
        let page = if append { state.page + 1 } else { 1 };
        let request = match state.source {
            None => return,
            Some(Source::Following) => {
                json!({"op":"remote_following","page":page,"revision":append.then_some(state.listing.revision)})
            }
            Some(Source::Favorites) => match &state.folder {
                None => json!({"op":"remote_favorite_folders"}),
                Some(folder) => json!({
                    "op":"remote_favorite_items", "id":folder.id, "page":page,
                    "revision":state.listing.revision,
                }),
            },
            Some(source) => {
                let op = match source {
                    Source::WatchLater => "remote_watch_later",
                    _ => "remote_history",
                };
                json!({
                    "op":op,
                    "cursor":if append { state.listing.next_cursor.as_ref() } else { None },
                    "revision":append.then_some(state.listing.revision),
                })
            }
        };
        self.run_remote(cx, move |engine| {
            call(engine, request).map(|listing| ResultData::Listing(listing, append))
        });
    }

    pub(crate) fn save_creator(&mut self, folder: &Folder, cx: &mut Context<Self>) {
        let request = json!({"op":"remote_save_creator","mid":folder.id,"name":folder.title,"revision":self.remote.listing.revision});
        self.run_remote(cx, move |engine| {
            call(engine, request).map(ResultData::CreatorSaved)
        });
    }

    pub(crate) fn refresh_creator(&mut self, id: i64) {
        let Some(list) = self.snapshot.playlists.iter().find(|list| list.id == id) else {
            return;
        };
        let Some(mid) = list.creator_id else { return };
        if !self.refreshing_creators.insert(id) {
            return;
        }
        let request = json!({"op":"remote_save_creator","mid":mid,"name":list.name,"id":id});
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Reply::CreatorUpdated(id, call(&engine, request)));
        });
    }

    pub(crate) fn play_remote(&mut self, item: Item, cx: &mut Context<Self>) {
        let revision = self.remote.listing.revision;
        self.run_remote(cx, move |engine| {
            call(
                engine,
                json!({"op":"remote_resolve","item":item,"revision":revision}),
            )
            .map(|track| ResultData::Play(track, revision))
        });
    }

    pub(crate) fn append_remote_folder(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = &self.remote.folder else {
            return;
        };
        let (id, revision) = (folder.id, self.remote.listing.revision);
        self.run_remote(cx, move |engine| {
            call(
                engine,
                json!({"op":"remote_favorite_tracks","id":id,"revision":revision}),
            )
            .map(|tracks| ResultData::Append(tracks, revision))
        });
    }

    fn run_remote(
        &mut self,
        cx: &mut Context<Self>,
        run: impl FnOnce(&Engine) -> Result<ResultData, ServiceError> + Send + 'static,
    ) {
        if self.remote.busy {
            return;
        }
        self.remote.busy = true;
        self.remote.error = None;
        self.remote.message = None;
        self.remote.generation = self.remote.generation.wrapping_add(1);
        let generation = self.remote.generation;
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Reply::Remote(generation, run(&engine)));
        });
        cx.notify();
    }

    pub(crate) fn receive_remote(
        &mut self,
        generation: u64,
        result: Result<ResultData, ServiceError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(&result, Ok(ResultData::CreatorSaved(_))) {
            self.command(json!({"op":"snapshot"}), cx);
        }
        if self.remote.generation != generation || self.page != Page::Library {
            return;
        }
        self.remote.busy = false;
        match result {
            Ok(ResultData::CreatorSaved(data)) => {
                self.selected_list = data["id"].as_i64();
                self.choose_remote_source(None, cx);
            }
            Ok(ResultData::Listing(mut listing, append)) => {
                if append {
                    let mut folders = std::mem::take(&mut self.remote.listing.folders);
                    folders.append(&mut listing.folders);
                    listing.folders = folders;
                    let mut items = std::mem::take(&mut self.remote.listing.items);
                    items.append(&mut listing.items);
                    listing.items = items;
                }
                self.remote.listing = listing;
                self.remote.loaded = true;
                self.remote.page = if append { self.remote.page + 1 } else { 1 };
            }
            Ok(ResultData::Play(resolved, revision)) => {
                let previous = self.snapshot.current_id;
                self.flush(true);
                match call(
                    &self.engine,
                    json!({
                        "op":"play_now", "track":resolved.track,
                        "position_ms":resolved.position_ms, "revision":revision,
                    }),
                ) {
                    Ok(snapshot) => {
                        self.snapshot = snapshot;
                        if self.snapshot.current_id == previous {
                            self.start_playback(cx);
                        } else {
                            self.apply_selection(true, window, cx);
                        }
                    }
                    Err(error) => self.remote_error(error),
                }
            }
            Ok(ResultData::Append(folder, revision)) => {
                let count = folder.tracks.len();
                if count == 0 {
                    self.remote.message = Some(FolderNotice::Empty);
                } else {
                    match call(
                        &self.engine,
                        json!({
                            "op":"append_tracks", "tracks":folder.tracks, "revision":revision,
                        }),
                    ) {
                        Ok(snapshot) => {
                            self.snapshot = snapshot;
                            self.cache_queue_tracks(&folder.tracks, cx);
                            self.remote.message = Some(FolderNotice::Added {
                                count,
                                skipped: folder.skipped,
                            });
                        }
                        Err(error) => self.remote_error(error),
                    }
                }
            }
            Err(error) => self.remote_error(error),
        }
        cx.notify();
    }

    fn remote_error(&mut self, error: ServiceError) {
        if error.code == "account_required" {
            self.remote.reset(self.remote.source);
        }
        self.remote.error = Some(error);
    }
}
