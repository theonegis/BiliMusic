#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod account_store;
mod assets;
mod audio;
mod audio_cache;
mod chrome;
mod font_picker;
mod lan_sync;
mod login;
mod login_qr;
mod lyric_atmosphere;
mod media_session;
mod mini;
mod model;
mod remote_library;
mod tray;
mod ui_text;
mod video;
mod views;
mod window_settings;

use bilimusic_core::{Engine, ThemeAccent, UiLanguage, lyrics};
use font_picker::{FontPicker, InstalledFonts, SYSTEM_FONT};
use gpui::{
    App, Application, Context, Entity, FocusHandle, Global, KeyBinding, Menu, MenuItem,
    PathPromptOptions, PromptLevel, Render, ScrollHandle, ScrollStrategy, Subscription,
    TitlebarOptions, UniformListScrollHandle, WeakEntity, Window, WindowBounds, WindowOptions,
    actions, prelude::*, px, size,
};
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{InputEvent, InputState},
    slider::{SliderEvent, SliderState},
};
use model::{
    AudioCacheList, AudioCacheResult, AudioCacheTarget, Detail, LIKED_PLAYLIST_ID, PlayMode,
    SearchResult, ServiceError, Snapshot, Track, call,
};
use serde_json::{Value, json};
use souvlaki::{MediaControlEvent, SeekDirection};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use ui_text::tr;

actions!(
    bilimusic,
    [
        Quit,
        OpenFile,
        FocusSearch,
        ToggleMini,
        RestoreMain,
        PinMini,
        ImportLyrics,
        ToggleMiniPlayback,
        TogglePlayback,
        BlurInput
    ]
);

struct ActivePlayer(WeakEntity<Player>);
impl Global for ActivePlayer {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Search,
    Library,
    Settings,
}

#[derive(Clone, Debug)]
enum Lookup {
    Search { term: String, page: usize },
    Detail { input: String, play: bool },
    PlayResult { input: String },
}

enum LookupResult {
    Search(SearchResult),
    Detail(Detail),
}

enum Startup {
    File(PathBuf),
    Bilibili(String),
}

enum Reply {
    CloseWindow,
    MediaControl(MediaControlEvent),
    Auth(login::Reply),
    Lan(u64, Result<lan_sync::LanStatus, ServiceError>),
    CreatorUpdated(i64, Result<Value, ServiceError>),
    Remote(u64, Result<remote_library::ResultData, ServiceError>),
    Lookup(u64, Lookup, Result<LookupResult, ServiceError>),
    AppendSearchResult(Result<Detail, ServiceError>),
    AudioCacheLoaded(u64, Result<AudioCacheList, ServiceError>),
    AudioCacheCleared(Result<AudioCacheList, ServiceError>),
    AudioCached(AudioCacheTarget, Result<AudioCacheResult, ServiceError>),
    Files(Result<Vec<Track>, String>),
    LyricsLoaded(u64, Result<Option<lyrics::Lyrics>, String>),
    LyricsImported(lyrics::TrackKey, Result<lyrics::Lyrics, String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Playback {
    Paused,
    Loading,
    Playing,
    Failed,
}

#[derive(Clone, Copy)]
enum LibraryInput {
    Create,
    Rename(i64),
}

#[derive(Default)]
enum LyricStatus {
    #[default]
    Missing,
    Loading,
    Ready(lyrics::Lyrics),
    Failed(String),
}

struct Player {
    engine: Engine,
    login: login::Login,
    lan: lan_sync::LanSync,
    refreshing_creators: std::collections::HashSet<i64>,
    remote: remote_library::RemoteLibrary,
    mini: mini::Mini,
    window_settings: window_settings::WindowSettings,
    tray: Option<tray::Tray>,
    hidden_in_tray: bool,
    main_focus: FocusHandle,
    lyrics: LyricStatus,
    lyrics_open: bool,
    video: video::Video,
    position_observed: Instant,
    lyric_scroll: UniformListScrollHandle,
    lyric_scroll_line: Option<usize>,
    lyric_dir: PathBuf,
    lyric_key: Option<lyrics::TrackKey>,
    lyric_request: Arc<AtomicU64>,
    lyric_importing: bool,
    window_poll: Option<gpui::Task<()>>,
    audio: audio::Audio,
    media_session: media_session::MediaSession,
    snapshot: Snapshot,
    search_input: Entity<InputState>,
    name_input: Entity<InputState>,
    font_picker: Option<FontPicker>,
    seek_slider: Entity<SliderState>,
    volume_slider: Entity<SliderState>,
    volume_hint_until: Option<Instant>,
    page: Page,
    home_scroll: ScrollHandle,
    library_scroll: ScrollHandle,
    settings_scroll: ScrollHandle,
    queue_open: bool,
    narrow_queue_open: bool,
    selected_list: Option<i64>,
    name_editor: Option<LibraryInput>,
    lookup: Option<Lookup>,
    results: Option<SearchResult>,
    detail: Option<Detail>,
    result_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    query: String,
    search_page: usize,
    search_request: u64,
    search_loading: bool,
    search_error: Option<String>,
    audio_cache: audio_cache::CacheLibrary,
    play_state: Playback,
    unavailable_tracks: Vec<i64>,
    current_loaded: bool,
    recorded_play: bool,
    wants_play: bool,
    position: i64,
    duration: i64,
    quality: String,
    last_flush: Instant,
    last_saved_position: i64,
    error: Option<String>,
    error_is_playback: bool,
    tx: mpsc::Sender<Reply>,
    rx: mpsc::Receiver<Reply>,
    #[cfg(target_os = "macos")]
    _native_caption: Option<chrome::NativeControls>,
    _subscriptions: Vec<Subscription>,
}

impl Player {
    fn new(
        engine: Engine,
        data: &std::path::Path,
        initial: Option<Startup>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (snapshot, error) = match call::<Snapshot>(&engine, json!({"op":"snapshot"})) {
            Ok(snapshot) => (snapshot, None),
            Err(error) => (Snapshot::default(), Some(error.message)),
        };
        let position = snapshot.position_ms;
        let duration = snapshot
            .current()
            .map_or(0, |entry| entry.track.duration_ms);
        let language = snapshot.ui_language;
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(ui_text::search_placeholder(language))
        });
        let name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(ui_text::playlist_placeholder(language))
        });
        let audio = audio::Audio::new(engine.clone());
        let seek_slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(0.1)
                .default_value(ratio(position, duration))
        });
        let volume_slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(audio::DEFAULT_VOLUME * 100.)
        });
        let (tx, rx) = mpsc::channel();
        let mut player = Self {
            engine,
            login: login::Login::default(),
            lan: lan_sync::LanSync::default(),
            refreshing_creators: Default::default(),
            remote: remote_library::RemoteLibrary::default(),
            mini: mini::Mini::default(),
            window_settings: window_settings::WindowSettings::load(data),
            tray: None,
            hidden_in_tray: false,
            main_focus: cx.focus_handle(),
            lyrics: LyricStatus::default(),
            lyrics_open: false,
            video: video::Video::default(),
            position_observed: Instant::now(),
            lyric_scroll: UniformListScrollHandle::new(),
            lyric_scroll_line: None,
            lyric_dir: data.join("lyrics"),
            lyric_key: None,
            lyric_request: Arc::new(AtomicU64::new(0)),
            lyric_importing: false,
            window_poll: None,
            audio,
            media_session: media_session::MediaSession::default(),
            snapshot,
            search_input,
            name_input,
            font_picker: None,
            seek_slider,
            volume_slider,
            volume_hint_until: None,
            page: Page::Home,
            home_scroll: ScrollHandle::new(),
            library_scroll: ScrollHandle::new(),
            settings_scroll: ScrollHandle::new(),
            queue_open: true,
            narrow_queue_open: false,
            selected_list: Some(LIKED_PLAYLIST_ID),
            name_editor: None,
            lookup: None,
            results: None,
            detail: None,
            result_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            query: String::new(),
            search_page: 1,
            search_request: 0,
            search_loading: false,
            search_error: None,
            audio_cache: audio_cache::CacheLibrary::default(),
            play_state: Playback::Paused,
            unavailable_tracks: Vec::new(),
            current_loaded: false,
            recorded_play: false,
            wants_play: false,
            position,
            duration,
            quality: String::new(),
            last_flush: Instant::now(),
            last_saved_position: position,
            error,
            error_is_playback: false,
            tx,
            rx,
            #[cfg(target_os = "macos")]
            _native_caption: None,
            _subscriptions: Vec::new(),
        };
        player.load_audio_cache(cx);
        match initial {
            Some(Startup::File(path)) => player.load_files(vec![path]),
            Some(Startup::Bilibili(input)) => {
                player.start_lookup(Lookup::Detail { input, play: true }, cx)
            }
            None => {}
        }
        player
    }

    fn bind_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "windows")]
        {
            self.media_session = media_session::MediaSession::default();
        }
        sync_theme(&self.snapshot, window, cx);
        let language = self.snapshot.ui_language;
        sync_locale(language, cx);
        self.font_picker = None;
        #[cfg(target_os = "macos")]
        {
            self._native_caption =
                (!self.mini.active()).then(|| chrome::NativeControls::new(window));
        }
        if !self.mini.active() {
            self.font_picker = Some(FontPicker::new(&self.snapshot, window, cx));
        }
        if self.window_poll.is_some() && !self.mini.active() {
            let search = self.search_input.read(cx).value();
            let name = self.name_input.read(cx).value();
            // The component attaches focus, IME and context-menu observers to
            // its original window. Rebind the inputs while keeping their drafts.
            self.search_input = cx.new(|cx| {
                let mut input =
                    InputState::new(window, cx).placeholder(ui_text::search_placeholder(language));
                input.set_value(search, window, cx);
                input
            });
            self.name_input = cx.new(|cx| {
                let mut input = InputState::new(window, cx)
                    .placeholder(ui_text::playlist_placeholder(language));
                input.set_value(name, window, cx);
                input
            });
        }
        self.mini.focus = self.mini.active().then(|| {
            let focus = cx.focus_handle();
            focus.focus(window);
            focus
        });
        if !self.mini.active() {
            self.main_focus.focus(window);
        }
        self._subscriptions = vec![
            cx.observe_window_appearance(window, |player, window, cx| {
                if player.snapshot.theme == "system" {
                    sync_theme(&player.snapshot, window, cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(
                &self.search_input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit_search(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &self.name_input,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.save_playlist_name(window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &self.seek_slider,
                window,
                |this, _, event: &SliderEvent, _, cx| {
                    let SliderEvent::Change(value) = event;
                    this.seek(value.start(), cx);
                },
            ),
            cx.subscribe(&self.volume_slider, |this, _, event: &SliderEvent, cx| {
                let SliderEvent::Change(value) = event;
                this.set_volume(value.start() / 100., cx);
            }),
        ];
        #[cfg(target_os = "macos")]
        if !self.mini.active() {
            self._subscriptions
                .push(cx.observe_window_activation(window, |_, window, _| {
                    chrome::NativeControls::after_layout(window);
                }));
            self._subscriptions
                .push(cx.observe_window_bounds(window, |_, window, _| {
                    chrome::NativeControls::after_layout(window);
                }));
        }
        self.window_poll = Some(cx.spawn_in(window, async |view, cx| {
            let mut delay = Duration::from_millis(100);
            loop {
                cx.background_executor().timer(delay).await;
                let Ok(video) = view.update_in(cx, |this, window, cx| {
                    this.poll(window, cx);
                    this.video.enabled && !this.mini.active()
                }) else {
                    break;
                };
                delay = Duration::from_millis(if video { 33 } else { 100 });
            }
        }));
    }

    fn refresh_lyrics(&mut self) {
        let track = self.snapshot.current().map(|entry| entry.track.clone());
        let key = track.as_ref().map(lyrics::key);
        if key == self.lyric_key {
            return;
        }
        self.lyric_key = key;
        self.lyric_scroll = UniformListScrollHandle::new();
        self.lyric_scroll_line = None;
        let request = self
            .lyric_request
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        self.lyrics = LyricStatus::Missing;
        let Some(track) = track else {
            return;
        };
        self.lyrics = LyricStatus::Loading;
        let generation = self.lyric_request.clone();
        let tx = self.tx.clone();
        let root = self.lyric_dir.clone();
        thread::spawn(move || {
            let result = lyrics::find(&root, &track, || {
                generation.load(Ordering::Relaxed) == request
            });
            let _ = tx.send(Reply::LyricsLoaded(request, result));
        });
    }

    fn retry_lyrics(&mut self, cx: &mut Context<Self>) {
        self.lyric_key = None;
        self.refresh_lyrics();
        cx.notify();
    }

    fn toggle_lyrics_view(&mut self, cx: &mut Context<Self>) {
        self.lyrics_open = !self.lyrics_open;
        self.set_video(false, cx);
        if self.lyrics_open {
            self.refresh_lyrics();
            self.lyric_scroll_line = None;
            self.follow_lyrics(cx);
        }
        cx.notify();
    }

    fn set_video(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.video.enabled = enabled;
        self.refresh_video(cx);
        if !self.video.enabled {
            self.lyric_scroll_line = None;
            self.follow_lyrics(cx);
        }
        cx.notify();
    }

    fn refresh_video(&mut self, cx: &mut Context<Self>) {
        let track = self.snapshot.current().map(|entry| &entry.track);
        self.video.enabled &= track.is_some_and(|track| track.local_path.is_none());
        if self.video.enabled
            && let Some(track) = track
        {
            self.video
                .start(&self.engine, track.clone(), self.video_position(), cx);
        } else {
            self.video.clear(cx);
        }
    }

    fn video_position(&self) -> i64 {
        let elapsed = if self.play_state == Playback::Playing {
            self.position_observed.elapsed().as_millis().min(150) as i64
        } else {
            0
        };
        (self.position + elapsed).min(self.duration.max(self.position))
    }

    fn follow_lyrics(&mut self, cx: &mut Context<Self>) {
        if !self.lyrics_open || self.video.enabled {
            return;
        }
        let LyricStatus::Ready(lyrics) = &self.lyrics else {
            return;
        };
        let index = lyrics.active(self.position).unwrap_or(0);
        if self.lyric_scroll_line != Some(index) {
            self.lyric_scroll_line = Some(index);
            self.lyric_scroll
                .scroll_to_item_strict(index, ScrollStrategy::Center);
            cx.notify();
        }
    }

    fn import_lyrics(&mut self, cx: &mut Context<Self>) {
        if self.lyric_importing {
            return;
        }
        let Some(track) = self.snapshot.current().map(|entry| entry.track.clone()) else {
            self.fail("请先选择需要关联歌词的曲目。", false, cx);
            return;
        };
        self.lyric_importing = true;
        let chooser = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                tr(
                    self.snapshot.ui_language,
                    "选择这首歌的歌词文件（.lrc）",
                    "Choose an .lrc file for this track",
                )
                .into(),
            ),
        });
        let root = self.lyric_dir.clone();
        let replies = self.tx.clone();
        cx.notify();
        cx.spawn(async move |view, cx| match chooser.await {
            Ok(Ok(Some(paths))) if let Some(path) = paths.first().cloned() => {
                thread::spawn(move || {
                    let result = lyrics::attach(&root, &track, &path);
                    let _ = replies.send(Reply::LyricsImported(lyrics::key(&track), result));
                });
            }
            response => {
                let _ = view.update(cx, |player, cx| {
                    player.lyric_importing = false;
                    if response.is_err() || matches!(response, Ok(Err(_))) {
                        player.fail("无法打开歌词文件选择器。", false, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn fail(&mut self, message: impl Into<String>, playback: bool, cx: &mut Context<Self>) {
        self.error = Some(message.into());
        self.error_is_playback = playback;
        cx.notify();
    }

    fn command(&mut self, request: Value, cx: &mut Context<Self>) -> bool {
        match call::<Snapshot>(&self.engine, request) {
            Ok(snapshot) => {
                self.snapshot = snapshot;
                cx.notify();
                true
            }
            Err(error) => {
                self.fail(error.message, false, cx);
                false
            }
        }
    }

    fn play_tracks(&mut self, tracks: Vec<Track>, window: &mut Window, cx: &mut Context<Self>) {
        if let [track] = tracks.as_slice() {
            self.play_track(track, window, cx);
            return;
        }
        self.change_selection(
            json!({"op":"play_group","tracks":tracks}),
            true,
            true,
            window,
            cx,
        );
    }

    fn play_track(&mut self, track: &Track, window: &mut Window, cx: &mut Context<Self>) {
        self.change_selection(
            json!({"op":"play_now","track":track}),
            true,
            false,
            window,
            cx,
        );
    }

    fn append_to_queue(&mut self, track: &Track, cx: &mut Context<Self>) {
        if self.command(json!({"op":"append","track":track}), cx) && track.local_path.is_none() {
            self.cache_audio(AudioCacheTarget::for_track(track), cx);
        }
    }

    fn append_search_result(&self, input: String) {
        let engine = self.engine.clone();
        let replies = self.tx.clone();
        thread::spawn(move || {
            let result = call(
                &engine,
                json!({"op":"detail","input":input,"prefer_cached":true}),
            );
            let _ = replies.send(Reply::AppendSearchResult(result));
        });
    }

    fn change_selection(
        &mut self,
        command: Value,
        play: bool,
        reload_current: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.snapshot.current_id;
        self.unavailable_tracks.clear();
        self.flush(false);
        if self.command(command, cx) {
            if self.snapshot.current_id != previous || reload_current {
                self.apply_selection(play, window, cx);
            } else if play {
                self.start_playback(cx);
            }
        }
    }

    fn apply_selection(&mut self, play: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.audio.clear();
        self.current_loaded = false;
        self.recorded_play = false;
        self.wants_play = false;
        self.play_state = Playback::Paused;
        self.position = self.snapshot.position_ms;
        self.position_observed = Instant::now();
        self.last_saved_position = self.position;
        self.duration = self
            .snapshot
            .current()
            .map_or(0, |entry| entry.track.duration_ms);
        self.quality.clear();
        self.error = None;
        if self.mini.active() || self.lyrics_open {
            self.refresh_lyrics();
        }
        self.refresh_video(cx);
        self.set_slider(window, cx);
        if play {
            self.start_playback(cx);
        }
        cx.notify();
    }

    fn start_playback(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.snapshot.current() else {
            return;
        };
        self.wants_play = true;
        self.error = None;
        if self.current_loaded {
            self.audio.set_playing(true);
            self.position_observed = Instant::now();
            self.play_state = Playback::Playing;
            self.record_play(cx);
        } else if self.play_state != Playback::Loading {
            self.recorded_play = false;
            self.play_state = Playback::Loading;
            self.audio.load(entry.track.clone(), self.position, true);
        } else {
            self.audio.set_playing(true);
        }
        cx.notify();
    }

    fn toggle_playback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mini.active() {
            self.main_focus.focus(window);
        }
        self.set_playing(!self.wants_play, window, cx);
    }

    fn set_playing(&mut self, playing: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.wants_play == playing {
            return;
        }
        if playing {
            if self.snapshot.current_id.is_some() {
                self.start_playback(cx);
            } else if let Some(entry) = self.snapshot.queue.first() {
                self.change_selection(json!({"op":"select","id":entry.id}), true, true, window, cx);
            }
        } else {
            self.wants_play = false;
            self.audio.set_playing(false);
            if self.current_loaded {
                self.play_state = Playback::Paused;
            }
            self.flush(true);
            cx.notify();
        }
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.audio.volume(volume);
        #[cfg(target_os = "linux")]
        self.media_session.volume(volume);
        self.volume_hint_until = Some(Instant::now() + Duration::from_millis(1200));
        cx.notify();
    }

    fn apply_media_control(
        &mut self,
        event: MediaControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            MediaControlEvent::Play => self.set_playing(true, window, cx),
            MediaControlEvent::Pause | MediaControlEvent::Stop => {
                self.set_playing(false, window, cx);
            }
            MediaControlEvent::Toggle => self.toggle_playback(window, cx),
            MediaControlEvent::Next | MediaControlEvent::Previous => {
                if self.snapshot.current_id.is_some() {
                    let operation = if event == MediaControlEvent::Next {
                        "next"
                    } else {
                        "previous"
                    };
                    self.change_selection(json!({"op":operation}), true, true, window, cx);
                }
            }
            MediaControlEvent::SetPosition(position) => {
                self.seek(ratio(duration_ms(position.0), self.duration), cx);
            }
            MediaControlEvent::Seek(direction) => {
                self.seek_from_media(direction, Duration::from_secs(5), cx);
            }
            MediaControlEvent::SeekBy(direction, offset) => {
                self.seek_from_media(direction, offset, cx)
            }
            MediaControlEvent::SetVolume(level) if level.is_finite() => {
                let level = level.clamp(0., 1.) as f32;
                self.volume_slider
                    .update(cx, |slider, cx| slider.set_value(level * 100., window, cx));
                self.set_volume(level, cx);
            }
            MediaControlEvent::Raise => self.show_window(window, cx),
            MediaControlEvent::Quit => cx.quit(),
            _ => {}
        }
    }

    fn seek_from_media(
        &mut self,
        direction: SeekDirection,
        offset: Duration,
        cx: &mut Context<Self>,
    ) {
        let offset = duration_ms(offset);
        let position = match direction {
            SeekDirection::Forward => self.position.saturating_add(offset),
            SeekDirection::Backward => self.position.saturating_sub(offset),
        };
        self.seek(ratio(position, self.duration), cx);
    }

    fn record_play(&mut self, cx: &mut Context<Self>) {
        if self.recorded_play {
            return;
        }
        if let Some(id) = self.snapshot.current_id {
            self.recorded_play = self.command(json!({"op":"record_play","id":id}), cx);
        }
    }

    fn seek(&mut self, percent: f32, cx: &mut Context<Self>) {
        if self.snapshot.current_id.is_none() || self.duration <= 0 {
            return;
        }
        let position = (percent.clamp(0., 100.) / 100. * self.duration as f32) as i64;
        if self.current_loaded {
            self.audio.seek(position);
        } else {
            self.position = position;
            self.flush(true);
            if self.play_state == Playback::Loading {
                self.audio.seek(position);
            }
        }
        cx.notify();
    }

    fn set_slider(&self, window: &mut Window, cx: &mut Context<Self>) {
        let percent = ratio(self.position, self.duration);
        self.seek_slider
            .update(cx, |slider, cx| slider.set_value(percent, window, cx));
    }

    fn flush(&mut self, force: bool) {
        if self.position == self.last_saved_position
            || (!force && self.last_flush.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        if let Some(id) = self.snapshot.current_id
            && call::<Snapshot>(
                &self.engine,
                json!({"op":"progress","id":id,"position_ms":self.position}),
            )
            .is_ok()
        {
            self.last_saved_position = self.position;
            self.last_flush = Instant::now();
        }
    }

    fn submit_search(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value().trim().to_owned();
        if query.is_empty() {
            self.fail(
                "输入曲名、UP 主、视频编号（BV 号）或 B 站视频链接。",
                false,
                cx,
            );
            return;
        }
        if is_video_input(&query) {
            self.start_lookup(
                Lookup::Detail {
                    input: query,
                    play: false,
                },
                cx,
            );
        } else {
            self.start_lookup(
                Lookup::Search {
                    term: query,
                    page: 1,
                },
                cx,
            );
        }
    }

    fn start_lookup(&mut self, lookup: Lookup, cx: &mut Context<Self>) {
        self.search_request = self.search_request.wrapping_add(1);
        let id = self.search_request;
        self.search_loading = true;
        self.search_error = None;
        self.error = None;
        self.page = Page::Search;
        self.narrow_queue_open = false;
        if let Lookup::Search { term, page } = &lookup {
            if self.query != *term || *page != self.search_page {
                self.results = None;
                self.result_scroll = ScrollHandle::new();
            }
            self.query = term.clone();
            self.search_page = *page;
            self.detail = None;
        } else {
            self.detail = None;
            self.detail_scroll = ScrollHandle::new();
        }
        self.lookup = Some(lookup.clone());
        let engine = self.engine.clone();
        let replies = self.tx.clone();
        thread::spawn(move || {
            let result = match &lookup {
                Lookup::Search { term, page } => {
                    call(&engine, json!({"op":"search","query":term,"page":page}))
                        .map(LookupResult::Search)
                }
                Lookup::Detail { input, play } => call(
                    &engine,
                    json!({"op":"detail","input":input,"prefer_cached":play}),
                )
                .map(LookupResult::Detail),
                Lookup::PlayResult { input } => call(
                    &engine,
                    json!({"op":"detail","input":input,"prefer_cached":true}),
                )
                .map(LookupResult::Detail),
            };
            let _ = replies.send(Reply::Lookup(id, lookup, result));
        });
        cx.notify();
    }

    fn show_results(&mut self, cx: &mut Context<Self>) {
        self.search_request = self.search_request.wrapping_add(1);
        self.detail = None;
        self.search_loading = false;
        self.search_error = None;
        self.lookup = None;
        cx.notify();
    }

    fn pick_files(&mut self, cx: &mut Context<Self>) {
        let result = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(
                tr(
                    self.snapshot.ui_language,
                    "打开本地音频文件",
                    "Open a local audio file",
                )
                .into(),
            ),
        });
        cx.spawn(async move |view, cx| match result.await {
            Ok(Ok(Some(paths))) => {
                let _ = view.update(cx, |this, _| this.load_files(paths));
            }
            Ok(Ok(None)) => {}
            _ => {
                let _ = view.update(cx, |this, cx| this.fail("无法打开文件选择器。", false, cx));
            }
        })
        .detach();
    }

    fn load_files(&mut self, files: Vec<PathBuf>) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = files
                .iter()
                .map(|path| audio::local_track(path))
                .collect::<Result<Vec<_>, _>>();
            let _ = tx.send(Reply::Files(result));
        });
    }

    fn edit_playlist_name(
        &mut self,
        operation: LibraryInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial = match operation {
            LibraryInput::Create => String::new(),
            LibraryInput::Rename(id) => self
                .snapshot
                .playlists
                .iter()
                .find(|p| p.id == id)
                .map_or_else(String::new, |p| p.name.clone()),
        };
        self.name_editor = Some(operation);
        self.name_input.update(cx, |input, cx| {
            input.set_value(initial, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn open_library_history(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Library;
        self.selected_list = None;
        self.name_editor = None;
        self.error = None;
        self.choose_remote_source(None, cx);
    }

    fn save_playlist_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.name_editor else {
            return;
        };
        let name = self.name_input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.fail("请输入歌单名称。", false, cx);
            return;
        }
        let request = match editor {
            LibraryInput::Create => json!({"op":"create_playlist","name":name}),
            LibraryInput::Rename(id) => json!({"op":"rename_playlist","id":id,"name":name}),
        };
        if self.command(request, cx) {
            if matches!(editor, LibraryInput::Create) {
                self.selected_list = self
                    .snapshot
                    .playlists
                    .iter()
                    .find(|p| p.name == name)
                    .map(|p| p.id)
                    .or(Some(LIKED_PLAYLIST_ID));
            }
            self.name_editor = None;
            self.error = None;
            self.main_focus.focus(window);
            cx.notify();
        }
    }

    fn confirm_delete_list(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let language = self.snapshot.ui_language;
        let selection = window.prompt(
            PromptLevel::Warning,
            tr(language, "删除歌单", "Delete Playlist"),
            Some(tr(
                language,
                "确定要删除这个本机歌单吗？",
                "Delete this local playlist?",
            )),
            &[
                tr(language, "取消", "Cancel"),
                tr(language, "删除", "Delete"),
            ],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if selection.await == Ok(1) {
                let _ = view.update(cx, |this, cx| {
                    if this.command(json!({"op":"delete_playlist","id":id}), cx) {
                        if this.selected_list == Some(id) {
                            this.selected_list = Some(LIKED_PLAYLIST_ID);
                        }
                    }
                });
            }
        })
        .detach();
    }

    fn change_mode(&mut self, mode: PlayMode, cx: &mut Context<Self>) {
        self.command(json!({"op":"set_mode","mode":mode}), cx);
    }

    fn change_theme(&mut self, theme: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.command(json!({"op":"set_theme","theme":theme}), cx) {
            sync_theme(&self.snapshot, window, cx);
        }
    }

    fn change_theme_accent(
        &mut self,
        accent: ThemeAccent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if accent != self.snapshot.theme_accent
            && self.command(json!({"op":"set_theme_accent","accent":accent}), cx)
        {
            sync_theme(&self.snapshot, window, cx);
        }
    }

    fn change_ui_language(
        &mut self,
        language: UiLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if language == self.snapshot.ui_language
            || !self.command(json!({"op":"set_ui_language","language":language}), cx)
        {
            return;
        }
        sync_locale(language, cx);
        if let Some(tray) = &mut self.tray {
            tray.set_english(language == UiLanguage::En);
        }
        self.search_input.update(cx, |input, cx| {
            input.set_placeholder(ui_text::search_placeholder(language), window, cx);
        });
        self.name_input.update(cx, |input, cx| {
            input.set_placeholder(ui_text::playlist_placeholder(language), window, cx);
        });
        self.font_picker = Some(FontPicker::new(&self.snapshot, window, cx));
        window.refresh();
    }

    fn change_ui_font(
        &mut self,
        family: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.snapshot.ui_font != family
            && self.command(json!({"op":"set_ui_font","family":family}), cx)
        {
            sync_theme(&self.snapshot, window, cx);
        }
        let picker = FontPicker::new(&self.snapshot, window, cx);
        picker.state.update(cx, |state, cx| state.focus(window, cx));
        self.font_picker = Some(picker);
        cx.notify();
    }

    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(action) = self.tray.as_mut().and_then(|tray| tray.poll()) {
            match action {
                tray::Action::Show => self.show_window(window, cx),
                tray::Action::Unavailable if self.hidden_in_tray => self.show_window(window, cx),
                tray::Action::Unavailable => {}
                tray::Action::Quit => {
                    self.flush(true);
                    cx.quit();
                    return;
                }
            }
        }
        if self
            .volume_hint_until
            .is_some_and(|until| Instant::now() >= until)
        {
            self.volume_hint_until = None;
            cx.notify();
        }
        if self.page != Page::Library && self.remote.source.is_some() {
            self.remote.reset(None);
        }
        if self.mini.active() || self.lyrics_open {
            self.refresh_lyrics();
        }
        let account_changed = if self.page == Page::Settings && !self.mini.active() {
            self.login.tick(&self.engine, &self.tx)
        } else {
            self.login.cancel(&self.engine, &self.tx)
        };
        if account_changed {
            cx.notify();
        }
        self.poll_lan(cx);
        for reply in self.rx.try_iter().collect::<Vec<_>>() {
            match reply {
                Reply::CloseWindow => self.close_window(window, cx),
                Reply::MediaControl(event) => self.apply_media_control(event, window, cx),
                Reply::Lan(generation, result) => self.receive_lan(generation, result, cx),
                Reply::CreatorUpdated(id, result) => {
                    self.refreshing_creators.remove(&id);
                    match result {
                        Ok(_) => {
                            self.command(json!({"op":"snapshot"}), cx);
                        }
                        Err(error) => self.fail(error.message, false, cx),
                    }
                }
                Reply::Remote(generation, result) => {
                    self.receive_remote(generation, result, window, cx);
                }
                Reply::Auth(reply) => {
                    if self.login.receive(reply, &self.engine, &self.tx) {
                        cx.notify();
                    }
                }
                Reply::Lookup(id, lookup, result) if id == self.search_request => {
                    self.search_loading = false;
                    match result {
                        Ok(LookupResult::Search(search)) => self.results = Some(search),
                        Ok(LookupResult::Detail(detail)) => {
                            if matches!(lookup, Lookup::PlayResult { .. }) {
                                if let Some(track) = detail.selected_track() {
                                    self.play_track(track, window, cx);
                                    self.lookup = None;
                                } else {
                                    self.search_error = Some("该视频没有可播放的分段".into());
                                }
                            } else {
                                if matches!(lookup, Lookup::Detail { play: true, .. })
                                    && let Some(track) = detail.selected_track()
                                {
                                    self.play_track(track, window, cx);
                                }
                                self.detail = Some(detail);
                            }
                        }
                        Err(error) => self.search_error = Some(error.message),
                    }
                    cx.notify();
                }
                Reply::AppendSearchResult(Ok(detail)) => {
                    if let Some(track) = detail.selected_track() {
                        self.append_to_queue(track, cx);
                    } else {
                        self.fail("该视频没有可播放的分段", false, cx);
                    }
                }
                Reply::AppendSearchResult(Err(error)) => self.fail(error.message, false, cx),
                Reply::Files(Ok(tracks)) if !tracks.is_empty() => {
                    self.play_tracks(tracks, window, cx);
                }
                Reply::Files(Err(error)) => self.fail(error, false, cx),
                Reply::AudioCacheLoaded(generation, result) => {
                    self.receive_audio_cache(generation, result, cx);
                }
                Reply::AudioCacheCleared(result) => self.finish_clear_audio_cache(result, cx),
                Reply::AudioCached(target, result) => {
                    self.finish_cache_audio(target, result, cx);
                }
                Reply::LyricsLoaded(id, result)
                    if id == self.lyric_request.load(Ordering::Relaxed) =>
                {
                    self.lyrics = match result {
                        Ok(Some(lyrics)) => LyricStatus::Ready(lyrics),
                        Ok(None) => LyricStatus::Missing,
                        Err(message) => LyricStatus::Failed(message),
                    };
                    cx.notify();
                }
                Reply::LyricsImported(key, result) => {
                    self.lyric_importing = false;
                    match result {
                        Ok(lyrics)
                            if self
                                .snapshot
                                .current()
                                .is_some_and(|entry| lyrics::key(&entry.track) == key) =>
                        {
                            self.lyric_key = Some(key);
                            self.lyric_request.fetch_add(1, Ordering::Relaxed);
                            self.lyrics = LyricStatus::Ready(lyrics);
                            self.lyric_scroll_line = None;
                            self.error = None;
                        }
                        Ok(_) => {}
                        Err(message) => self.fail(message, false, cx),
                    }
                    cx.notify();
                }
                _ => {}
            }
        }
        for event in self.audio.events() {
            match event {
                audio::Event::Ready {
                    duration_ms,
                    position_ms,
                    quality,
                } => {
                    self.current_loaded = true;
                    self.unavailable_tracks.clear();
                    self.position = position_ms;
                    self.position_observed = Instant::now();
                    if duration_ms > 0 {
                        self.duration = duration_ms;
                    }
                    self.quality = quality;
                    self.play_state = if self.wants_play {
                        Playback::Playing
                    } else {
                        Playback::Paused
                    };
                    if self.wants_play {
                        self.record_play(cx);
                    }
                    self.set_slider(window, cx);
                    cx.notify();
                }
                audio::Event::Position(position) => {
                    self.position = position;
                    self.position_observed = Instant::now();
                    self.set_slider(window, cx);
                    cx.notify();
                }
                audio::Event::Finished => {
                    self.position = 0;
                    self.flush(true);
                    if self.wants_play {
                        self.change_selection(
                            json!({"op":"next","natural":true}),
                            true,
                            true,
                            window,
                            cx,
                        );
                    } else {
                        self.current_loaded = false;
                        self.play_state = Playback::Paused;
                        cx.notify();
                    }
                    self.set_slider(window, cx);
                }
                audio::Event::Failed(error) => {
                    self.flush(true);
                    let mut reason = error.message;
                    if self.wants_play
                        && matches!(
                            error.code.as_str(),
                            "permission" | "not_found" | "no_audio" | "codec"
                        )
                        && let Some(id) = self.snapshot.current_id
                    {
                        self.unavailable_tracks.push(id);
                        if self.command(
                            json!({"op":"skip_unavailable","id":id,"failed_ids":self.unavailable_tracks}),
                            cx,
                        ) {
                            if self.snapshot.current_id != Some(id) {
                                eprintln!("BiliMusic: skipping unavailable audio ({})", error.code);
                                self.apply_selection(true, window, cx);
                                break;
                            }
                            let language = self.snapshot.ui_language;
                            reason = format!(
                                "{} {}",
                                ui_text::message(language, &reason),
                                tr(language, "后续没有可播放的曲目。", "No playable tracks remain in the queue.")
                            );
                        }
                    }
                    self.unavailable_tracks.clear();
                    self.current_loaded = false;
                    self.wants_play = false;
                    self.play_state = Playback::Failed;
                    self.fail(reason, true, cx);
                }
                audio::Event::Notice(error) => {
                    self.set_slider(window, cx);
                    self.fail(error, false, cx);
                }
            }
        }
        if self.video.enabled && self.video.poll(self.video_position(), window, cx) {
            cx.notify();
        }
        self.media_session.publish(
            window,
            &self.tx,
            self.snapshot.current(),
            self.wants_play,
            self.position,
            self.duration,
        );
        self.follow_lyrics(cx);
        self.flush(false);
    }
}

fn duration_ms(value: Duration) -> i64 {
    value.as_millis().min(i64::MAX as u128) as i64
}

fn is_video_input(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    lower.contains("://")
        || lower.starts_with("www.bilibili.com/")
        || lower.starts_with("b23.tv/")
        || (lower.starts_with("bv")
            && lower.len() == 12
            && lower.bytes().all(|c| c.is_ascii_alphanumeric()))
        || lower
            .strip_prefix("av")
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
}

fn ratio(position: i64, duration: i64) -> f32 {
    if duration <= 0 {
        0.
    } else {
        (position as f32 / duration as f32 * 100.).clamp(0., 100.)
    }
}

fn sync_theme(snapshot: &Snapshot, window: &mut Window, cx: &mut App) {
    let mode = match snapshot.theme.as_str() {
        "dark" => ThemeMode::Dark,
        "light" => ThemeMode::Light,
        _ => match window.appearance() {
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark => ThemeMode::Dark,
            _ => ThemeMode::Light,
        },
    };
    Theme::change(mode, Some(window), cx);
    views::apply_component_theme(mode == ThemeMode::Dark, snapshot.theme_accent, cx);
    let font = cx
        .global::<InstalledFonts>()
        .available(snapshot.ui_font.as_deref())
        .unwrap_or(SYSTEM_FONT)
        .to_owned();
    Theme::global_mut(cx).font_family = font.into();
    window.refresh();
}

fn sync_locale(language: UiLanguage, cx: &App) {
    gpui_component::set_locale(tr(language, "zh-CN", "en"));
    cx.set_menus(vec![
        Menu {
            name: "BiliMusic".into(),
            items: vec![MenuItem::action(
                tr(language, "退出 BiliMusic", "Quit BiliMusic"),
                Quit,
            )],
        },
        Menu {
            name: tr(language, "文件", "File").into(),
            items: vec![
                MenuItem::action(tr(language, "打开本地音频…", "Open Local Audio…"), OpenFile),
                MenuItem::action(
                    tr(
                        language,
                        "为这首歌导入歌词…",
                        "Import Lyrics for This Track…",
                    ),
                    ImportLyrics,
                ),
            ],
        },
        Menu {
            name: tr(language, "窗口", "Window").into(),
            items: vec![MenuItem::action(
                tr(language, "切换迷你播放器", "Toggle Mini Player"),
                ToggleMini,
            )],
        },
    ]);
}

fn normal_options(bounds: WindowBounds) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("BiliMusic".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_background: chrome::WINDOW_BACKGROUND,
        window_bounds: Some(bounds),
        window_min_size: Some(size(px(700.), px(530.))),
        #[cfg(target_os = "linux")]
        app_id: Some("BiliMusic".into()),
        #[cfg(target_os = "linux")]
        window_decorations: Some(gpui::WindowDecorations::Client),
        ..Default::default()
    }
}

fn open_window(
    engine: Engine,
    data: PathBuf,
    initial: Option<Startup>,
    cx: &mut App,
) -> gpui::Result<()> {
    let options = normal_options(WindowBounds::centered(size(px(1280.), px(806.)), cx));
    cx.open_window(options, move |window, cx| {
        let player: Entity<Player> = cx.new(|cx| Player::new(engine, &data, initial, window, cx));
        player.update(cx, |player, _| {
            player.tray = tray::Tray::new(
                "BiliMusic",
                include_bytes!("../packaging/linux/hicolor/64x64/apps/BiliMusic.png"),
                player.snapshot.ui_language == UiLanguage::En,
            );
        });
        cx.set_global(ActivePlayer(player.downgrade()));
        mini::attach_window(&player, window, cx);
        cx.new(|cx| Root::new(player, window, cx))
    })?;
    Ok(())
}

fn main() {
    let data_override = std::env::var_os("BILIMUSIC_DATA_DIR");
    let data = data_override.as_ref().map(PathBuf::from).or_else(|| {
        directories::ProjectDirs::from("app", "BiliMusic", "BiliMusic")
            .map(|dirs| dirs.data_dir().to_owned())
    });
    let Some(data) = data else {
        eprintln!("BiliMusic 无法定位应用数据目录。");
        std::process::exit(1);
    };
    let opened = if data_override.is_some() {
        Engine::open(&data)
    } else {
        Engine::open_with_account_store(
            &data,
            Arc::new(account_store::DesktopAccountStore::new(&data)),
        )
    };
    let engine = match opened {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("BiliMusic 无法打开本机音乐库。{error}");
            std::process::exit(1);
        }
    };
    let mut args = std::env::args_os().skip(1);
    let initial = if args.next().as_deref() == Some(std::ffi::OsStr::new("--play")) {
        args.next().map(|arg| {
            if let Some(input) = arg.to_str().filter(|value| is_video_input(value)) {
                Startup::Bilibili(input.to_owned())
            } else {
                Startup::File(PathBuf::from(arg))
            }
        })
    } else {
        None
    };
    let reopen_engine = engine.clone();
    let reopen_data = data.clone();
    let app = Application::new().with_assets(assets::Assets);
    app.on_reopen(move |cx| {
        if let Some(window) = cx.windows().first().copied() {
            let _ = window.update(cx, |_, window, cx| {
                let player = cx.global::<ActivePlayer>().0.clone();
                let _ = player.update(cx, |player, cx| player.show_window(window, cx));
            });
        } else if let Err(error) = open_window(reopen_engine.clone(), reopen_data.clone(), None, cx)
        {
            eprintln!("{error}");
        }
    });
    app.run(move |cx| {
        gpui_component::init(cx);
        cx.set_global(InstalledFonts::discover(cx));
        let modifier = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        cx.bind_keys([
            KeyBinding::new(&format!("{modifier}-q"), Quit, None),
            KeyBinding::new(&format!("{modifier}-o"), OpenFile, None),
            KeyBinding::new(&format!("{modifier}-l"), FocusSearch, None),
            KeyBinding::new(&format!("{modifier}-shift-m"), ToggleMini, None),
            KeyBinding::new(&format!("{modifier}-shift-l"), ImportLyrics, None),
            KeyBinding::new("escape", RestoreMain, Some("MiniPlayer")),
            KeyBinding::new("space", ToggleMiniPlayback, Some("MiniPlayer")),
            KeyBinding::new("space", TogglePlayback, Some("MainWindow && !Input")),
            KeyBinding::new("escape", BlurInput, Some("MainWindow && Input")),
            KeyBinding::new(&format!("{modifier}-shift-p"), PinMini, Some("MiniPlayer")),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_app_quit(|cx| {
            if let Some(view) = cx
                .try_global::<ActivePlayer>()
                .map(|player| player.0.clone())
            {
                let _ = view.update(cx, |player, _| player.flush(true));
            }
            async {}
        })
        .detach();
        cx.on_window_closed(|cx| {
            if !cfg!(target_os = "macos") && cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        if let Err(error) = open_window(engine, data, initial, cx) {
            eprintln!("BiliMusic 无法打开桌面窗口。{error}");
            cx.quit();
        } else {
            cx.activate(true);
        }
    });
}

impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.mini.active() {
            self.mini_view(window, cx).into_any_element()
        } else {
            self.view(window, cx).into_any_element()
        }
    }
}
