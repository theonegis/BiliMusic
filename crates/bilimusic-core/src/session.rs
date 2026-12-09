use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};

use crate::CoreError;
use crate::model::{Mode, Playlist, QueueEntry, Request, Theme, ThemeAccent, Track};

const FAVORITES_ID: i64 = 1;
const HISTORY_LIMIT: usize = 500;

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Session {
    queue: Vec<QueueEntry>,
    current_id: Option<i64>,
    #[serde(skip)]
    position_ms: i64,
    mode: Mode,
    history: Vec<Track>,
    playlists: Vec<Playlist>,
    theme: Theme,
    #[serde(default)]
    theme_accent: ThemeAccent,
    next_id: i64,
    shuffle: Shuffle,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            queue: Vec::new(),
            current_id: None,
            position_ms: 0,
            mode: Mode::Order,
            history: Vec::new(),
            playlists: vec![Playlist {
                id: FAVORITES_ID,
                name: "喜欢".into(),
                tracks: Vec::new(),
            }],
            theme: Theme::System,
            theme_accent: ThemeAccent::default(),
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

    fn next(&mut self, queue: &[QueueEntry], current: Option<i64>) -> Option<i64> {
        if let Some(next) = self.priority.pop() {
            return Some(next);
        }
        if let Some(next) = self.forward.pop() {
            return Some(next);
        }
        let mut available: Vec<_> = queue
            .iter()
            .map(|entry| entry.id)
            .filter(|id| !self.seen.contains(id))
            .collect();
        if available.is_empty() {
            self.seen.clear();
            available.extend(
                queue
                    .iter()
                    .map(|entry| entry.id)
                    .filter(|id| Some(*id) != current),
            );
        }
        available.choose(&mut rand::rng()).copied().or(current)
    }
}

impl Session {
    pub(crate) fn apply(&mut self, request: Request) -> Result<(), CoreError> {
        match request {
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
                self.reset_shuffle();
            }
            Request::AppendTracks { tracks, .. } => {
                for track in &tracks {
                    track.validate()?;
                }
                for track in tracks {
                    let entry = self.entry(track);
                    self.queue.push(entry);
                }
            }
            Request::Append { track } => {
                let entry = self.new_entry(track)?;
                self.queue.push(entry);
            }
            Request::PlayNext { track } => {
                let entry = self.new_entry(track)?;
                let index = self.current_index().map_or(0, |index| index + 1);
                if self.mode == Mode::Shuffle {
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
                self.queue.insert(index.min(self.queue.len()), entry);
            }
            Request::ClearQueue => {
                self.queue.clear();
                self.set_current(None);
                self.reset_shuffle();
            }
            Request::Next { natural } => self.next(natural),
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
            Request::CreatePlaylist { name } => {
                let name = playlist_name(&name)?;
                let id = self.allocate_id();
                self.playlists.push(Playlist {
                    id,
                    name,
                    tracks: Vec::new(),
                });
            }
            Request::RenamePlaylist { id, name } => {
                editable_playlist(id)?;
                self.playlist(id)?.name = playlist_name(&name)?;
            }
            Request::DeletePlaylist { id } => {
                editable_playlist(id)?;
                self.playlist(id)?;
                self.playlists.retain(|list| list.id != id);
            }
            Request::PlaylistAdd { id, track } => {
                track.validate()?;
                let tracks = &mut self.playlist(id)?.tracks;
                if !tracks
                    .iter()
                    .any(|item| item.matches(&track.bvid, track.cid))
                {
                    tracks.push(track);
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
        Ok(())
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

    fn new_entry(&mut self, track: Track) -> Result<QueueEntry, CoreError> {
        track.validate()?;
        Ok(self.entry(track))
    }

    fn current_index(&self) -> Option<usize> {
        self.queue
            .iter()
            .position(|entry| Some(entry.id) == self.current_id)
    }

    fn current_track(&self) -> Option<&Track> {
        self.current_index().map(|index| &self.queue[index].track)
    }

    fn queue_index(&self, id: i64) -> Result<usize, CoreError> {
        self.queue
            .iter()
            .position(|entry| entry.id == id)
            .ok_or(CoreError::NotFound("播放列表中找不到这首歌"))
    }

    fn set_current(&mut self, id: Option<i64>) {
        self.current_id = id;
        self.position_ms = 0;
    }

    fn reset_shuffle(&mut self) {
        self.shuffle = Shuffle::default();
        if self.mode == Mode::Shuffle
            && let Some(current) = self.current_id
        {
            self.shuffle.visit(current);
        }
    }

    fn advance_to(&mut self, id: Option<i64>) {
        if let Some(next) = id {
            self.shuffle.priority.retain(|&queued| queued != next);
        }
        if self.mode == Mode::Shuffle && self.current_id != id {
            if let Some(current) = self.current_id {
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
        let next = match self.mode {
            Mode::Shuffle => self.shuffle.next(&self.queue, self.current_id),
            _ => {
                let index = self.current_index().map_or(0, |index| index + 1);
                self.queue
                    .get(index)
                    .or_else(|| {
                        (self.mode == Mode::RepeatAll)
                            .then(|| self.queue.first())
                            .flatten()
                    })
                    .map(|entry| entry.id)
            }
        };
        self.advance_to(next);
    }

    fn previous(&mut self) {
        if self.mode == Mode::Shuffle {
            if let Some(previous) = self.shuffle.back.pop() {
                if let Some(current) = self.current_id {
                    self.shuffle.forward.push(current);
                }
                self.set_current(Some(previous));
            }
            return;
        }
        let index = match self.current_index() {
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
        serde_json::json!({
            "queue": self.queue, "current_id": self.current_id, "position_ms": self.position_ms,
            "mode": self.mode, "history": self.history, "playlists": self.playlists,
            "theme": self.theme, "theme_accent": self.theme_accent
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

fn playlist_name(name: &str) -> Result<String, CoreError> {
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
