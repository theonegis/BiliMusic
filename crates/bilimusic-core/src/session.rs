use rand::seq::{IndexedRandom, SliceRandom};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::CoreError;
use crate::lan_library::{LanLibrary, LanPlaylist, occurrence_keys, shared_track, track_key};
use crate::model::{Mode, Playlist, QueueEntry, Request, Theme, ThemeAccent, Track, UiLanguage};

const FAVORITES_ID: i64 = 1;
const HISTORY_LIMIT: usize = 500;

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Session {
    queue: Vec<QueueEntry>,
    current_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    temporary: Option<TemporaryPlayback>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    detached_queue_id: Option<i64>,
    #[serde(skip)]
    position_ms: i64,
    mode: Mode,
    history: Vec<Track>,
    playlists: Vec<Playlist>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    private_playlist_ids: Vec<i64>,
    theme: Theme,
    #[serde(default)]
    theme_accent: ThemeAccent,
    #[serde(default)]
    ui_language: UiLanguage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ui_font: Option<String>,
    next_id: i64,
    shuffle: Shuffle,
}

#[derive(Debug, Deserialize, Serialize)]
struct TemporaryPlayback {
    entries: Vec<QueueEntry>,
    resume_after: Option<i64>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            queue: Vec::new(),
            current_id: None,
            temporary: None,
            detached_queue_id: None,
            position_ms: 0,
            mode: Mode::Order,
            history: Vec::new(),
            playlists: vec![Playlist {
                creator_id: None,
                newest_upload: None,
                id: FAVORITES_ID,
                name: "喜欢".into(),
                tracks: Vec::new(),
            }],
            private_playlist_ids: Vec::new(),
            theme: Theme::System,
            theme_accent: ThemeAccent::default(),
            ui_language: UiLanguage::default(),
            ui_font: None,
            next_id: 2,
            shuffle: Shuffle::default(),
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize)]
struct Shuffle {
    seen: Vec<i64>,
    back: Vec<i64>,
    forward: Vec<i64>,
    #[serde(default)]
    priority: Vec<i64>,
}

impl Shuffle {
    fn forget(&mut self, id: i64) {
        self.seen.retain(|&entry| entry != id);
        self.back.retain(|&entry| entry != id);
        self.forward.retain(|&entry| entry != id);
        self.priority.retain(|&entry| entry != id);
    }

    fn visit(&mut self, id: i64) {
        if !self.seen.contains(&id) {
            self.seen.push(id);
        }
    }

    fn next(
        &mut self,
        queue: &[QueueEntry],
        current: Option<i64>,
        excluded: &HashSet<i64>,
    ) -> Option<i64> {
        self.priority.retain(|id| !excluded.contains(id));
        self.forward.retain(|id| !excluded.contains(id));
        if let Some(next) = self.priority.pop() {
            return Some(next);
        }
        if let Some(next) = self.forward.pop() {
            return Some(next);
        }
        let candidates = queue
            .iter()
            .map(|entry| entry.id)
            .filter(|id| !excluded.contains(id));
        let mut available: Vec<_> = candidates
            .clone()
            .filter(|id| !self.seen.contains(id))
            .collect();
        if available.is_empty() {
            self.seen.clear();
            available.extend(candidates.filter(|id| Some(*id) != current));
        }
        available
            .choose(&mut rand::rng())
            .copied()
            .or_else(|| current.filter(|id| !excluded.contains(id)))
    }
}

impl Session {
    pub(crate) fn creator(&self, mid: u64) -> Option<&Playlist> {
        self.playlists
            .iter()
            .find(|list| list.creator_id == Some(mid))
    }

    pub(crate) fn ui_language(&self) -> UiLanguage {
        self.ui_language
    }

    pub(crate) fn apply(&mut self, request: Request) -> Result<(), CoreError> {
        match request {
            Request::PlayNow {
                track, position_ms, ..
            } => {
                self.play_now(track, position_ms)?;
            }
            Request::PlayGroup { mut tracks } => {
                for track in &tracks {
                    track.validate()?;
                }
                if !tracks.is_empty() {
                    if self.mode == Mode::Shuffle {
                        tracks[1..].shuffle(&mut rand::rng());
                    }
                    self.play_temporarily(tracks);
                }
            }
            Request::ReplaceQueue {
                tracks,
                index,
                position_ms,
                ..
            } => {
                for track in &tracks {
                    track.validate()?;
                }
                self.queue = tracks.into_iter().map(|track| self.entry(track)).collect();
                self.set_current(
                    self.queue
                        .get(index)
                        .or(self.queue.first())
                        .map(|entry| entry.id),
                );
                if let Some(track) = self.current_track() {
                    self.position_ms = clamp_position(position_ms, track.duration_ms);
                }
                self.deduplicate_queue();
                self.reset_shuffle();
            }
            Request::AppendTracks { tracks, .. } => {
                for track in &tracks {
                    track.validate()?;
                }
                for track in tracks {
                    self.append(track);
                }
            }
            Request::Append { track } => {
                track.validate()?;
                self.append(track);
            }
            Request::PlayNext { track } => {
                track.validate()?;
                if self
                    .current_track()
                    .is_some_and(|current| current.matches(&track.bvid, track.cid))
                {
                    return Ok(());
                }
                let entry = match self.queued_track_index(&track) {
                    Some(index) => self.queue.remove(index),
                    None => self.entry(track),
                };
                let index = self.queue_reference_index().map_or(0, |index| index + 1);
                if self.mode == Mode::Shuffle || self.temporary.is_some() {
                    self.shuffle.priority.retain(|&id| id != entry.id);
                    self.shuffle.priority.push(entry.id);
                }
                self.queue.insert(index, entry);
            }
            Request::Select { id } => {
                self.queue_index(id)?;
                self.shuffle.forward.clear();
                self.advance_to(Some(id));
            }
            Request::Remove { id } => self.remove(id)?,
            Request::Move { id, index } => {
                let from = self.queue_index(id)?;
                let entry = self.queue.remove(from);
                let to = self
                    .queue
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| Some(entry.id) != self.detached_queue_id)
                    .nth(index)
                    .map_or(self.queue.len(), |(index, _)| index);
                self.queue.insert(to, entry);
            }
            Request::ClearQueue => {
                self.queue.clear();
                self.set_current(None);
                self.reset_shuffle();
            }
            Request::Next { natural } => self.next(natural),
            Request::SkipUnavailable { id, failed_ids } => self.skip_unavailable(id, failed_ids),
            Request::Previous => self.previous(),
            Request::Progress { id, position_ms } => {
                if self.current_id == Some(id) {
                    let duration = self.current_track().map_or(0, |track| track.duration_ms);
                    self.position_ms = clamp_position(position_ms, duration);
                }
            }
            Request::RecordPlay { id } => {
                if self.current_id == Some(id)
                    && let Some(track) = self.current_track().cloned()
                {
                    self.history
                        .retain(|item| !item.matches(&track.bvid, track.cid));
                    self.history.insert(0, track);
                    self.history.truncate(HISTORY_LIMIT);
                }
            }
            Request::SetMode { mode } => {
                if self.mode != mode {
                    self.mode = mode;
                    self.reset_shuffle();
                }
            }
            Request::SetTheme { theme } => self.theme = theme,
            Request::SetThemeAccent { accent } => self.theme_accent = accent,
            Request::SetUiLanguage { language } => self.ui_language = language,
            Request::SetUiFont { family } => {
                self.ui_font = family
                    .map(|family| {
                        let family = family.trim();
                        if family.is_empty()
                            || family.len() > 256
                            || family.chars().any(char::is_control)
                        {
                            return Err(CoreError::Invalid("界面字体名称无效"));
                        }
                        Ok(family.to_owned())
                    })
                    .transpose()?;
            }
            Request::MergeCreator {
                mid,
                name,
                id,
                mut tracks,
            } => {
                for track in &tracks {
                    track.validate()?;
                }
                let existing = self.creator(mid).map(|list| list.id);
                if id.is_some() && existing != id {
                    return Err(CoreError::Invalid("歌单已变更，请重新打开"));
                }
                let list_id = if let Some(id) = existing {
                    id
                } else {
                    let name = playlist_name(&name)?;
                    let id = self.allocate_id();
                    self.playlists.push(Playlist {
                        id,
                        name,
                        creator_id: Some(mid),
                        newest_upload: None,
                        tracks: vec![],
                    });
                    id
                };
                let list = self.playlist(list_id)?;
                let mut known: HashSet<_> = list.tracks.iter().map(|t| t.bvid.clone()).collect();
                if let Some(first) = tracks.first() {
                    list.newest_upload = Some(first.bvid.clone());
                }
                tracks.retain(|t| known.insert(t.bvid.clone()));
                list.tracks.splice(0..0, tracks);
            }
            Request::CreatePlaylist { name } => {
                let name = playlist_name(&name)?;
                let id = self.allocate_id();
                self.playlists.push(Playlist {
                    creator_id: None,
                    newest_upload: None,
                    id,
                    name,
                    tracks: Vec::new(),
                });
            }
            Request::RenamePlaylist { id, name } => {
                editable_playlist(id)?;
                self.playlist(id)?.name = playlist_name(&name)?;
                self.private_playlist_ids.retain(|&local| local != id);
            }
            Request::DeletePlaylist { id } => {
                editable_playlist(id)?;
                self.playlist(id)?;
                self.playlists.retain(|list| list.id != id);
                self.private_playlist_ids.retain(|&local| local != id);
            }
            Request::PlaylistAdd { id, track } => {
                track.validate()?;
                let shared = track.local_path.is_none();
                let tracks = &mut self.playlist(id)?.tracks;
                if !tracks
                    .iter()
                    .any(|item| item.matches(&track.bvid, track.cid))
                {
                    tracks.push(track);
                }
                if shared {
                    self.private_playlist_ids.retain(|&local| local != id);
                }
            }
            Request::PlaylistRemove { id, bvid, cid } => {
                self.playlist(id)?
                    .tracks
                    .retain(|track| !track.matches(&bvid, cid));
            }
            Request::PlaylistMove {
                id,
                bvid,
                cid,
                index,
            } => {
                let tracks = &mut self.playlist(id)?.tracks;
                let from = tracks
                    .iter()
                    .position(|track| track.matches(&bvid, cid))
                    .ok_or(CoreError::NotFound("歌单中找不到这首曲目"))?;
                let track = tracks.remove(from);
                tracks.insert(index.min(tracks.len()), track);
            }
            Request::ToggleFavorite { track } => {
                track.validate()?;
                let tracks = &mut self.playlist(FAVORITES_ID)?.tracks;
                match tracks
                    .iter()
                    .position(|item| item.matches(&track.bvid, track.cid))
                {
                    Some(index) => {
                        tracks.remove(index);
                    }
                    None => tracks.push(track),
                }
            }
            Request::ClearHistory => self.history.clear(),
            Request::HistoryRemove { bvid, cid } => {
                self.history.retain(|track| !track.matches(&bvid, cid));
            }
            _ => return Err(CoreError::Invalid("无法执行此播放操作")),
        }
        if let Some(id) = self.detached_queue_id
            && self.current_id != Some(id)
        {
            self.queue.retain(|entry| entry.id != id);
            self.shuffle.forget(id);
            self.detached_queue_id = None;
        }
        Ok(())
    }

    pub(crate) fn lan_library(&self) -> LanLibrary {
        LanLibrary {
            queue: self
                .queue
                .iter()
                .filter(|entry| Some(entry.id) != self.detached_queue_id)
                .filter_map(|entry| shared_track(&entry.track))
                .collect(),
            favorites: self
                .playlists
                .iter()
                .find(|list| list.id == FAVORITES_ID)
                .map(|list| list.tracks.iter().filter_map(shared_track).collect())
                .unwrap_or_default(),
            playlists: self
                .playlists
                .iter()
                .filter(|list| {
                    list.id != FAVORITES_ID && !self.private_playlist_ids.contains(&list.id)
                })
                .map(|list| LanPlaylist {
                    name: list.name.clone(),
                    tracks: list.tracks.iter().filter_map(shared_track).collect(),
                })
                .collect(),
        }
    }

    pub(crate) fn apply_lan_library(&mut self, library: LanLibrary) {
        let (shared, mut local): (Vec<_>, Vec<_>) = std::mem::take(&mut self.queue)
            .into_iter()
            .enumerate()
            .partition(|(_, entry)| {
                entry.track.local_path.is_none() && Some(entry.id) != self.detached_queue_id
            });
        let keys = occurrence_keys(&shared, |(_, entry)| track_key(&entry.track));
        let mut shared: HashMap<_, _> = keys.into_iter().zip(shared).collect();
        let keys = occurrence_keys(&library.queue, track_key);
        let mut queue = Vec::with_capacity(keys.len() + local.len());
        for (key, track) in keys.into_iter().zip(library.queue) {
            queue.push(
                shared
                    .remove(&key)
                    .map_or_else(|| self.entry(track), |(_, entry)| entry),
            );
        }
        for (_, (index, entry)) in shared {
            if Some(entry.id) == self.current_id {
                self.detached_queue_id = Some(entry.id);
                local.push((index, entry));
            } else {
                self.shuffle.forget(entry.id);
            }
        }
        restore_private(&mut queue, local);
        self.queue = queue;
        self.deduplicate_queue();

        let mut playlists = std::mem::take(&mut self.playlists);
        let favorite_index = playlists.iter().position(|list| list.id == FAVORITES_ID);
        let mut favorites = favorite_index
            .map(|index| playlists.remove(index))
            .unwrap_or_else(|| Playlist {
                creator_id: None,
                newest_upload: None,
                id: FAVORITES_ID,
                name: "喜欢".into(),
                tracks: Vec::new(),
            });
        let (shared, mut local): (Vec<_>, Vec<_>) = playlists
            .into_iter()
            .enumerate()
            .partition(|(_, list)| !self.private_playlist_ids.contains(&list.id));
        let keys = occurrence_keys(&shared, |(_, list)| list.name.clone());
        let mut old: HashMap<_, _> = keys.into_iter().zip(shared).collect();
        let keys = occurrence_keys(&library.playlists, |list| list.name.clone());
        let mut playlists = Vec::with_capacity(keys.len() + 1);
        for (key, synced) in keys.into_iter().zip(library.playlists) {
            let mut list = old
                .remove(&key)
                .map(|(_, list)| list)
                .unwrap_or_else(|| Playlist {
                    creator_id: None,
                    newest_upload: None,
                    id: self.allocate_id(),
                    name: synced.name,
                    tracks: Vec::new(),
                });
            replace_shared_tracks(&mut list.tracks, synced.tracks);
            playlists.push(list);
        }
        // Keep local songs accessible even when a paired device removes their playlist.
        local.extend(old.into_values().filter_map(|(index, mut list)| {
            list.tracks.retain(|track| track.local_path.is_some());
            if list.tracks.is_empty() {
                return None;
            }
            self.private_playlist_ids.push(list.id);
            Some((index, list))
        }));
        restore_private(&mut playlists, local);
        replace_shared_tracks(&mut favorites.tracks, library.favorites);
        playlists.insert(0, favorites);
        self.playlists = playlists;
    }

    fn allocate_id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn entry(&mut self, track: Track) -> QueueEntry {
        QueueEntry {
            id: self.allocate_id(),
            track,
        }
    }

    fn queued_track_index(&self, track: &Track) -> Option<usize> {
        self.queue.iter().position(|entry| {
            Some(entry.id) != self.detached_queue_id && entry.track.matches(&track.bvid, track.cid)
        })
    }

    pub(crate) fn deduplicate_queue(&mut self) -> bool {
        let length = self.queue.len();
        let mut positions = HashMap::<_, usize>::new();
        let mut kept = Vec::<QueueEntry>::with_capacity(length);
        for entry in std::mem::take(&mut self.queue) {
            if Some(entry.id) == self.detached_queue_id {
                kept.push(entry);
                continue;
            }
            let key = track_key(&entry.track);
            let Some(&index) = positions.get(&key) else {
                positions.insert(key, kept.len());
                kept.push(entry);
                continue;
            };
            let removed = if Some(entry.id) == self.current_id {
                std::mem::replace(&mut kept[index], entry)
            } else {
                entry
            };
            if let Some(temporary) = self.temporary.as_mut()
                && temporary.resume_after == Some(removed.id)
            {
                temporary.resume_after = Some(kept[index].id);
            }
            self.shuffle.forget(removed.id);
        }
        self.queue = kept;
        self.queue.len() != length
    }

    fn append(&mut self, track: Track) {
        if self.queued_track_index(&track).is_some() {
            return;
        }
        if self.detached_queue_id.is_some()
            && self
                .current_track()
                .is_some_and(|current| current.matches(&track.bvid, track.cid))
        {
            self.detached_queue_id = None;
            return;
        }
        let entry = self.entry(track);
        self.queue.push(entry);
    }

    fn play_now(&mut self, track: Track, position_ms: i64) -> Result<(), CoreError> {
        track.validate()?;
        if !self
            .current_track()
            .is_some_and(|current| current.matches(&track.bvid, track.cid))
        {
            let duration = track.duration_ms;
            if let Some(index) = self.queued_track_index(&track) {
                self.shuffle.forward.clear();
                self.advance_to(Some(self.queue[index].id));
            } else {
                self.play_temporarily(vec![track]);
            }
            self.position_ms = clamp_position(position_ms, duration);
        }
        Ok(())
    }

    fn play_temporarily(&mut self, tracks: Vec<Track>) {
        let resume_after = self.queue_reference_id();
        let entries: Vec<_> = tracks.into_iter().map(|track| self.entry(track)).collect();
        self.set_current(entries.first().map(|entry| entry.id));
        self.temporary = Some(TemporaryPlayback {
            entries,
            resume_after,
        });
    }

    fn queue_reference_id(&self) -> Option<i64> {
        match &self.temporary {
            Some(temporary) => temporary
                .resume_after
                .filter(|&id| Some(id) != self.detached_queue_id && self.queue_index(id).is_ok()),
            None => self.current_id,
        }
    }

    fn queue_reference_index(&self) -> Option<usize> {
        self.queue_reference_id()
            .and_then(|id| self.queue_index(id).ok())
    }

    fn current_entry(&self) -> Option<&QueueEntry> {
        let id = self.current_id?;
        self.temporary
            .as_ref()
            .into_iter()
            .flat_map(|temporary| &temporary.entries)
            .chain(&self.queue)
            .find(|entry| entry.id == id)
    }

    fn current_track(&self) -> Option<&Track> {
        self.current_entry().map(|entry| &entry.track)
    }

    fn queue_index(&self, id: i64) -> Result<usize, CoreError> {
        self.queue
            .iter()
            .position(|entry| entry.id == id)
            .ok_or(CoreError::NotFound("播放列表中找不到这首歌"))
    }

    fn set_current(&mut self, id: Option<i64>) {
        if self
            .temporary
            .as_ref()
            .is_some_and(|temporary| !temporary.entries.iter().any(|entry| Some(entry.id) == id))
        {
            self.temporary = None;
        }
        self.current_id = id;
        self.position_ms = 0;
    }

    fn reset_shuffle(&mut self) {
        self.shuffle = Shuffle::default();
        if self.mode == Mode::Shuffle
            && let Some(current) = self.queue_reference_id()
        {
            self.shuffle.visit(current);
        }
    }

    fn advance_to(&mut self, id: Option<i64>) {
        if let Some(next) = id {
            self.shuffle.priority.retain(|&queued| queued != next);
        }
        let previous = self.queue_reference_id();
        if self.mode == Mode::Shuffle && previous != id {
            if let Some(current) = previous {
                self.shuffle.back.push(current);
                if self.shuffle.back.len() > HISTORY_LIMIT {
                    self.shuffle.back.remove(0);
                }
            }
            if let Some(next) = id {
                self.shuffle.visit(next);
            }
        }
        self.set_current(id);
    }

    fn remove(&mut self, id: i64) -> Result<(), CoreError> {
        let index = self.queue_index(id)?;
        self.queue.remove(index);
        self.shuffle.forget(id);
        if self.current_id == Some(id) {
            let successor = self.queue.get(index).map(|entry| entry.id);
            self.current_id = None;
            self.advance_to(successor);
        }
        Ok(())
    }

    fn next(&mut self, natural: bool) {
        if self.mode == Mode::RepeatOne && natural && self.current_id.is_some() {
            self.position_ms = 0;
            return;
        }
        if self.temporary.is_some()
            && let Some(id) = self.shuffle.priority.pop()
        {
            self.advance_to(Some(id));
            return;
        }
        if let Some(id) = self.neighboring_temporary_track(1) {
            self.set_current(Some(id));
            return;
        }
        let reference = self.queue_reference_id();
        let next = match self.mode {
            Mode::Shuffle => self.shuffle.next(&self.queue, reference, &HashSet::new()),
            _ => self.next_in_order(&HashSet::new()),
        };
        self.advance_to(next.filter(|id| Some(*id) != self.detached_queue_id));
    }

    fn skip_unavailable(&mut self, id: i64, failed_ids: Vec<i64>) {
        if self.current_id != Some(id) {
            return;
        }
        let mut excluded: HashSet<_> = failed_ids.into_iter().collect();
        excluded.insert(id);
        excluded.extend(self.detached_queue_id);
        if let Some(temporary) = &self.temporary {
            if let Some(next) = self
                .shuffle
                .priority
                .iter()
                .rev()
                .find(|candidate| !excluded.contains(*candidate))
                .copied()
            {
                self.advance_to(Some(next));
                return;
            }
            if let Some(next) = temporary
                .entries
                .iter()
                .skip_while(|entry| entry.id != id)
                .find(|entry| !excluded.contains(&entry.id))
            {
                self.set_current(Some(next.id));
                return;
            }
        }
        let reference = self.queue_reference_id();
        let next = match self.mode {
            Mode::Shuffle => self.shuffle.next(&self.queue, reference, &excluded),
            _ => self.next_in_order(&excluded),
        };
        if let Some(next) = next {
            self.advance_to(Some(next));
            if self.shuffle.back.last() == Some(&id) {
                self.shuffle.back.pop();
            }
        }
    }

    fn neighboring_temporary_track(&self, offset: isize) -> Option<i64> {
        let temporary = self.temporary.as_ref()?;
        let index = temporary
            .entries
            .iter()
            .position(|entry| Some(entry.id) == self.current_id)?;
        temporary
            .entries
            .get(index.checked_add_signed(offset)?)
            .map(|entry| entry.id)
    }

    fn next_in_order(&self, excluded: &HashSet<i64>) -> Option<i64> {
        let index = self.queue_reference_index().map_or(0, |index| index + 1);
        let available = |entry: &&QueueEntry| {
            Some(entry.id) != self.detached_queue_id && !excluded.contains(&entry.id)
        };
        self.queue
            .iter()
            .skip(index)
            .find(available)
            .or_else(|| {
                (self.mode == Mode::RepeatAll)
                    .then(|| self.queue.iter().find(available))
                    .flatten()
            })
            .map(|entry| entry.id)
    }

    fn previous(&mut self) {
        if self.temporary.is_some() {
            let previous = self
                .neighboring_temporary_track(-1)
                .or_else(|| self.queue_reference_id())
                .or_else(|| self.queue.first().map(|entry| entry.id));
            self.set_current(previous);
            return;
        }
        if self.mode == Mode::Shuffle {
            if let Some(previous) = self.shuffle.back.pop() {
                if let Some(current) = self.current_id {
                    self.shuffle.forward.push(current);
                }
                self.set_current(Some(previous));
            }
            return;
        }
        let index = match self.queue_reference_index() {
            Some(0) if self.mode == Mode::RepeatAll => self.queue.len().saturating_sub(1),
            Some(index) => index.saturating_sub(1),
            None => 0,
        };
        self.set_current(self.queue.get(index).map(|entry| entry.id));
    }

    fn playlist(&mut self, id: i64) -> Result<&mut Playlist, CoreError> {
        self.playlists
            .iter_mut()
            .find(|list| list.id == id)
            .ok_or(CoreError::NotFound("歌单不存在"))
    }

    pub(crate) fn position_ms(&self) -> i64 {
        self.position_ms
    }

    pub(crate) fn restore_position(&mut self, position_ms: i64) {
        self.position_ms = position_ms;
    }

    pub(crate) fn public_snapshot(&self) -> serde_json::Value {
        let queue: Vec<_> = self
            .queue
            .iter()
            .filter(|entry| Some(entry.id) != self.detached_queue_id)
            .collect();
        serde_json::json!({
            "queue": queue, "current_id": self.current_id, "position_ms": self.position_ms,
            "current": self.current_entry(),
            "next_list_id": self.temporary.as_ref().and_then(|_| self.next_in_order(&HashSet::new())),
            "mode": self.mode, "history": self.history, "playlists": self.playlists,
            "theme": self.theme, "theme_accent": self.theme_accent,
            "ui_language": self.ui_language, "ui_font": self.ui_font,
        })
    }
}

fn clamp_position(position_ms: i64, duration_ms: i64) -> i64 {
    if duration_ms > 0 {
        position_ms.clamp(0, duration_ms)
    } else {
        position_ms.max(0)
    }
}

fn restore_private<T>(items: &mut Vec<T>, mut private: Vec<(usize, T)>) {
    private.sort_unstable_by_key(|(index, _)| *index);
    for (index, value) in private {
        items.insert(index.min(items.len()), value);
    }
}

fn replace_shared_tracks(existing: &mut Vec<Track>, mut shared: Vec<Track>) {
    let local = std::mem::take(existing)
        .into_iter()
        .enumerate()
        .filter(|(_, track)| track.local_path.is_some())
        .collect();
    restore_private(&mut shared, local);
    *existing = shared;
}

pub(crate) fn playlist_name(name: &str) -> Result<String, CoreError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(CoreError::Invalid("请输入 1 到 80 个字符的歌单名称"));
    }
    Ok(name.to_owned())
}

fn editable_playlist(id: i64) -> Result<(), CoreError> {
    if id == FAVORITES_ID {
        return Err(CoreError::Invalid("「喜欢」是内置歌单"));
    }
    Ok(())
}
