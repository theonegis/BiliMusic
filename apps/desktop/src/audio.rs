//! Rodio is owned by a dedicated thread. Network and decoder setup use a
//! separate worker so a canceled download never delays controls or cutover.
use crate::model::{ServiceError, Stream, Track, call};
use bilimusic_core::Engine;
use rodio::{OutputStream, OutputStreamHandle, Sink, Source, source::SeekError};
use serde_json::json;
use std::{
    fs::File,
    io::{Cursor, ErrorKind, Read},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{Decoder, DecoderOptions},
    errors::Error as DecodeError,
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
    io::{MediaSource, MediaSourceStream},
    meta::MetadataOptions,
    probe::Hint,
    units::TimeBase,
};

const MEDIA_LIMIT: usize = 96 * 1024 * 1024;
pub(super) const DEFAULT_VOLUME: f32 = 0.72;

pub(crate) type Generation = u64;

// Symphonia needs the actual container length for fragmented MP4.
// Read the File/Cursor directly, then feed interleaved PCM into Rodio.
struct AudioSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    duration: Option<Duration>,
    sample_rate: u32,
    channels: u16,
    samples: Option<SampleBuffer<f32>>,
    consumed: usize,
    failed: Arc<AtomicBool>,
}

impl AudioSource {
    fn refill(&mut self) -> Result<bool, DecodeError> {
        let mut recoverable_errors = 0;
        loop {
            let packet = match self.format.next_packet() {
                Err(DecodeError::IoError(error)) if error.kind() == ErrorKind::UnexpectedEof => {
                    return Ok(false);
                }
                Err(error) => return Err(error),
                Ok(packet) => packet,
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let frame = match self.decoder.decode(&packet) {
                Ok(frame) => frame,
                Err(DecodeError::DecodeError(_)) if recoverable_errors < 3 => {
                    recoverable_errors += 1;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let spec = *frame.spec();
            let channels = spec.channels.count();
            let sample_count = frame.capacity().saturating_mul(channels);
            if self
                .samples
                .as_ref()
                .is_none_or(|samples| samples.capacity() < sample_count)
            {
                self.samples = Some(SampleBuffer::new(frame.capacity() as u64, spec));
            }
            let samples = self.samples.as_mut().expect("allocated sample buffer");
            samples.copy_interleaved_ref(frame);
            self.channels = channels as u16;
            self.sample_rate = spec.rate;
            self.consumed = 0;
            if !samples.samples().is_empty() {
                return Ok(true);
            }
        }
    }
}

impl Iterator for AudioSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let remaining = self
            .samples
            .as_ref()
            .and_then(|samples| samples.samples().get(self.consumed));
        if remaining.is_none() {
            match self.refill() {
                Ok(true) => {}
                Ok(false) => return None,
                Err(_) => {
                    self.failed.store(true, Ordering::Relaxed);
                    return None;
                }
            }
        }
        let sample = *self.samples.as_ref()?.samples().get(self.consumed)?;
        self.consumed += 1;
        Some(sample)
    }
}

impl Source for AudioSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), SeekError> {
        let position = self
            .duration
            .map_or(position, |duration| position.min(duration));
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: position.into(),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|error| SeekError::Other(Box::new(error)))?;
        self.decoder.reset();
        self.samples = None;
        self.consumed = 0;
        if !self
            .refill()
            .map_err(|error| SeekError::Other(Box::new(error)))?
        {
            return Ok(());
        }
        if let Some(time_base) = self.time_base {
            let difference = u128::from(seeked.required_ts.saturating_sub(seeked.actual_ts));
            let samples = difference
                * u128::from(time_base.numer)
                * u128::from(self.sample_rate)
                * u128::from(self.channels)
                / u128::from(time_base.denom);
            if samples > 0 {
                let _ = self.nth((samples - 1).min(usize::MAX as u128) as usize);
            }
        }
        Ok(())
    }
}

struct Prepared {
    source: AudioSource,
    duration_ms: i64,
    quality: String,
}

pub(crate) enum Event {
    Ready {
        duration_ms: i64,
        position_ms: i64,
        quality: String,
    },
    Position(i64),
    Finished,
    Failed(ServiceError),
    Notice(String),
}

enum Command {
    Clear,
    Install(Prepared),
    Playing(bool),
    Seek(i64),
    Volume(f32),
}

pub(crate) struct Audio {
    sender: Sender<(Generation, Command)>,
    events: Receiver<(Generation, Event)>,
    generation: Arc<AtomicU64>,
    replies: Sender<(Generation, Event)>,
    engine: Engine,
}

impl Audio {
    pub fn new(engine: Engine) -> Self {
        let (sender, commands) = mpsc::channel();
        let (replies, events) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let active = generation.clone();
        let updates = replies.clone();
        thread::spawn(move || audio_loop(commands, updates, active));
        Self {
            sender,
            events,
            generation,
            replies,
            engine,
        }
    }

    pub fn load(&self, track: Track, position: i64, playing: bool) -> Generation {
        let generation = self.clear();
        self.seek(position);
        self.set_playing(playing);
        let active = self.generation.clone();
        let engine = self.engine.clone();
        let sender = self.sender.clone();
        let replies = self.replies.clone();
        thread::spawn(move || {
            let result = prepare(&engine, &track, || {
                generation == active.load(Ordering::Relaxed)
            });
            if generation == active.load(Ordering::Relaxed) {
                match result {
                    Ok(prepared) => {
                        let _ = sender.send((generation, Command::Install(prepared)));
                    }
                    Err(error) => {
                        let _ = replies.send((generation, Event::Failed(error)));
                    }
                }
            }
        });
        generation
    }

    pub fn clear(&self) -> Generation {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.sender.send((generation, Command::Clear));
        generation
    }

    pub fn set_playing(&self, playing: bool) {
        self.send(Command::Playing(playing));
    }

    pub fn seek(&self, position_ms: i64) {
        self.send(Command::Seek(position_ms));
    }

    pub fn volume(&self, level: f32) {
        self.send(Command::Volume(level));
    }

    fn send(&self, command: Command) {
        let generation = self.generation.load(Ordering::Relaxed);
        let _ = self.sender.send((generation, command));
    }

    pub fn events(&self) -> Vec<Event> {
        let generation = self.generation.load(Ordering::Relaxed);
        self.events
            .try_iter()
            .filter_map(|(id, event)| (id == generation).then_some(event))
            .collect()
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.clear();
    }
}

fn decode(
    reader: impl MediaSource + 'static,
    quality: String,
    duration_ms: i64,
) -> Result<Prepared, ServiceError> {
    let error = || ServiceError::new("codec", "播放器不支持这种音频格式。");
    let source = MediaSourceStream::new(Box::new(reader), Default::default());
    let probed = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| error())?;
    let track = probed.format.default_track().ok_or_else(error)?;
    let params = &track.codec_params;
    let duration_ms = if duration_ms > 0 {
        duration_ms
    } else {
        container_duration(params.n_frames, params.time_base, params.sample_rate).unwrap_or(0)
    };
    let mut source = AudioSource {
        decoder: symphonia::default::get_codecs()
            .make(params, &DecoderOptions::default())
            .map_err(|_| error())?,
        track_id: track.id,
        time_base: params.time_base,
        format: probed.format,
        duration: (duration_ms > 0).then(|| Duration::from_millis(duration_ms as u64)),
        sample_rate: 0,
        channels: 0,
        samples: None,
        consumed: 0,
        failed: Arc::new(AtomicBool::new(false)),
    };
    if !source.refill().map_err(|_| error())? {
        return Err(error());
    }
    Ok(Prepared {
        source,
        duration_ms,
        quality,
    })
}

fn container_duration(
    frames: Option<u64>,
    base: Option<TimeBase>,
    sample_rate: Option<u32>,
) -> Option<i64> {
    let frames = u128::from(frames?);
    let milliseconds = if let Some(base) = base {
        frames * u128::from(base.numer) * 1_000 / u128::from(base.denom)
    } else {
        frames * 1_000 / u128::from(sample_rate?.max(1))
    };
    Some(milliseconds.min(i64::MAX as u128) as i64)
}

fn to_ms(duration: Duration) -> i64 {
    duration.as_millis().min(i64::MAX as u128) as i64
}

pub(crate) fn local_track(path: &Path) -> Result<Track, String> {
    let path = path.canonicalize().map_err(|_| "找不到这个音频文件。")?;
    let audio = read_file(&path).map_err(|error| error.message)?;
    Track::local(&path, audio.duration_ms)
}

fn read_file(path: &Path) -> Result<Prepared, ServiceError> {
    if !path.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err(ServiceError::new(
            "file",
            "本地音频不可访问，请重新选择文件。",
        ));
    }
    let file = File::open(path)
        .map_err(|_| ServiceError::new("file", "本地音频不可访问，请重新选择文件。"))?;
    decode(file, "本地文件".to_string(), 0)
}

fn prepare(
    engine: &Engine,
    track: &Track,
    active: impl Fn() -> bool,
) -> Result<Prepared, ServiceError> {
    if let Some(path) = &track.local_path {
        return read_file(Path::new(path));
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(40))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            let trusted = url.scheme() == "https"
                && url.username().is_empty()
                && url.password().is_none()
                && url.port().is_none()
                && url.host_str().is_some_and(|host| {
                    ["bilivideo.com", "bilivideo.cn", "bilibili.com", "akamaized.net"]
                        .iter()
                        .any(|domain| host == *domain || host.strip_suffix(domain).is_some_and(|prefix| prefix.ends_with('.')))
                });
            if attempt.previous().len() < 5 && trusted {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| ServiceError::new("network", "无法初始化音频连接。"))?;
    try_streams(
        |skip| call::<Stream>(engine, json!({"op":"stream","track":track,"skip":skip})),
        |stream| fetch(&client, stream, track.duration_ms, &active),
        &active,
    )
}

fn try_streams<T>(
    mut resolve: impl FnMut(usize) -> Result<Stream, ServiceError>,
    mut load: impl FnMut(&Stream) -> Result<T, ServiceError>,
    active: impl Fn() -> bool,
) -> Result<T, ServiceError> {
    let mut previous_error = None;
    for skip in 0..3 {
        if !active() {
            break;
        }
        let mut stream = match resolve(skip) {
            Ok(stream) => stream,
            Err(error) if error.code == "no_audio_candidate" => {
                return Err(previous_error.unwrap_or(error));
            }
            Err(error) => return Err(error),
        };
        let mut result = load(&stream);
        if result.as_ref().is_err_and(|error| error.code == "expired") {
            if !active() {
                break;
            }
            stream = resolve(skip)?;
            result = load(&stream);
        }
        let error = match result {
            Ok(prepared) => return Ok(prepared),
            Err(error) => error,
        };
        if stream.cached_path.is_none() && error.code != "codec" && error.code != "redirect" {
            return Err(error);
        }
        previous_error = Some(error);
    }
    if !active() {
        return Err(ServiceError::new("canceled", "已取消加载。"));
    }
    Err(previous_error.unwrap_or_else(|| ServiceError::new("canceled", "已取消加载。")))
}

fn fetch(
    client: &reqwest::blocking::Client,
    stream: &Stream,
    duration_ms: i64,
    active: &impl Fn() -> bool,
) -> Result<Prepared, ServiceError> {
    if !active() {
        return Err(ServiceError::new("canceled", "已取消加载。"));
    }
    if let Some(path) = &stream.cached_path {
        let file =
            File::open(path).map_err(|_| ServiceError::new("file", "本机音频缓存不可用。"))?;
        return decode(file, stream.quality.clone(), duration_ms);
    }
    let url = reqwest::Url::parse(&stream.url)
        .map_err(|_| ServiceError::new("media_url", "音频链接无效。"))?;
    if url.scheme() != "https" {
        return Err(ServiceError::new("media_url", "音频来源须使用 HTTPS。"));
    }
    let mut request = client.get(url);
    for (key, value) in &stream.headers {
        request = request.header(key, value);
    }
    let mut response = request
        .send()
        .map_err(|_| ServiceError::new("network", "音频载入失败，请检查网络后重试。"))?;
    if matches!(response.status().as_u16(), 401 | 403 | 404 | 410) {
        return Err(ServiceError::new("expired", "音频链接已经失效。"));
    }
    if response.status().is_redirection() {
        return Err(ServiceError::new("redirect", "音频来源暂不可用。"));
    }
    if !response.status().is_success() {
        return Err(ServiceError::new("network", "音频来源暂不可用。"));
    }
    if response
        .content_length()
        .is_some_and(|size| size > MEDIA_LIMIT as u64)
    {
        return Err(ServiceError::new("limit", "音频超出本次播放的缓冲容量。"));
    }
    let mut data = Vec::new();
    let mut chunk = [0; 64 * 1024];
    while active() {
        let count = response
            .read(&mut chunk)
            .map_err(|_| ServiceError::new("network", "音频下载中断，请重试。"))?;
        if count == 0 {
            return decode(Cursor::new(data), stream.quality.clone(), duration_ms);
        }
        if data.len() + count > MEDIA_LIMIT {
            return Err(ServiceError::new("limit", "音频超出本次播放的缓冲容量。"));
        }
        data.extend_from_slice(&chunk[..count]);
    }
    Err(ServiceError::new("canceled", "已取消加载。"))
}

struct Output {
    _stream: OutputStream,
    handle: OutputStreamHandle,
}

impl Output {
    fn open() -> Result<Self, String> {
        let (stream, handle) =
            OutputStream::try_default().map_err(|_| "无法开启系统的音频输出设备。".to_string())?;
        Ok(Self {
            _stream: stream,
            handle,
        })
    }
}

#[derive(Default)]
struct AudioState {
    sink: Option<Sink>,
    playing: bool,
    position: i64,
    decode_failed: Option<Arc<AtomicBool>>,
}

impl AudioState {
    fn clear(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
        self.playing = false;
        self.position = 0;
        self.decode_failed = None;
    }

    fn install(
        &mut self,
        prepared: Prepared,
        output: &Output,
        volume: f32,
    ) -> Result<Event, String> {
        let sink =
            Sink::try_new(&output.handle).map_err(|_| "无法启动当前音频设备。".to_string())?;
        sink.set_volume(volume);
        sink.pause();
        self.decode_failed = Some(prepared.source.failed.clone());
        sink.append(prepared.source);
        let mut position_ms = self.position;
        if position_ms > 0 && !seek_sink(&sink, position_ms) {
            position_ms = 0;
        }
        if self.playing {
            sink.play();
        }
        self.sink = Some(sink);
        self.position = position_ms;
        Ok(Event::Ready {
            duration_ms: prepared.duration_ms,
            position_ms,
            quality: prepared.quality,
        })
    }
}

fn seek_sink(sink: &Sink, position_ms: i64) -> bool {
    sink.try_seek(Duration::from_millis(position_ms.max(0) as u64))
        .is_ok()
}

fn audio_loop(
    commands: Receiver<(Generation, Command)>,
    events: Sender<(Generation, Event)>,
    active: Arc<AtomicU64>,
) {
    let mut generation = 0;
    let mut output = None;
    let mut state = AudioState::default();
    let mut volume = DEFAULT_VOLUME;
    loop {
        let mut ready = None;
        match commands.recv_timeout(Duration::from_millis(120)) {
            Ok((id, command)) => {
                if id != active.load(Ordering::Relaxed) {
                    continue;
                }
                if id != generation {
                    state.clear();
                    generation = id;
                }
                match command {
                    Command::Clear => state.clear(),
                    Command::Install(prepared) => {
                        let result = (|| {
                            if output.is_none() {
                                output = Some(Output::open()?);
                            }
                            state.install(prepared, output.as_ref().expect("opened output"), volume)
                        })();
                        ready = Some(result.unwrap_or_else(|message| {
                            Event::Failed(ServiceError::new("output", message))
                        }));
                    }
                    Command::Playing(playing) => {
                        state.playing = playing;
                        if let Some(sink) = &state.sink {
                            if playing {
                                sink.play();
                            } else {
                                sink.pause();
                            }
                        }
                    }
                    Command::Seek(position) => {
                        if let Some(sink) = &state.sink {
                            if seek_sink(sink, position) {
                                state.position = position;
                                ready = Some(Event::Position(position));
                            } else {
                                ready = Some(Event::Notice("这段音频无法跳到所选位置。".into()));
                            }
                        } else {
                            state.position = position;
                        }
                    }
                    Command::Volume(level) => {
                        volume = level.clamp(0., 1.);
                        if let Some(sink) = &state.sink {
                            sink.set_volume(volume);
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if let Some(event) = ready {
            let _ = events.send((generation, event));
        }
        if let Some(sink) = &state.sink
            && state.playing
            && generation == active.load(Ordering::Relaxed)
        {
            if sink.empty() {
                let failed = state
                    .decode_failed
                    .as_ref()
                    .is_some_and(|error| error.load(Ordering::Relaxed));
                state.clear();
                let event = if failed {
                    Event::Failed(ServiceError::new("decode", "音频解码中断，请重试。"))
                } else {
                    Event::Finished
                };
                let _ = events.send((generation, event));
            } else {
                let position = to_ms(sink.get_pos());
                if state.position.abs_diff(position) >= 100 {
                    state.position = position;
                    let _ = events.send((generation, Event::Position(position)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_is_decoded_and_has_a_real_sample_duration() {
        let mut wave = b"RIFF\x34\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x10\x00\x00\x00".to_vec();
        wave.extend_from_slice(&[64; 16]);
        let mut audio = decode(Cursor::new(wave), "fixture".into(), 0).ok().unwrap();
        assert_eq!(audio.duration_ms, 1);
        assert_eq!(audio.source.sample_rate(), 8_000);
        assert_eq!(audio.source.by_ref().count(), 8);
        audio.source.try_seek(Duration::from_micros(500)).unwrap();
        assert_eq!(audio.source.count(), 4);
    }

    #[test]
    fn invalid_media_is_reported_as_a_codec_error() {
        let error = decode(Cursor::new(b"bad data"), "fixture".into(), 0)
            .err()
            .unwrap();
        assert_eq!(error.code, "codec");
    }

    fn stream() -> Stream {
        Stream {
            url: String::new(),
            headers: Default::default(),
            quality: String::new(),
            cached_path: None,
        }
    }

    #[test]
    fn expired_media_is_refreshed_once_at_the_same_quality() {
        let mut resolved = Vec::new();
        let mut loaded = 0;
        let error = try_streams::<()>(
            |index| {
                resolved.push(index);
                Ok(stream())
            },
            |_| {
                loaded += 1;
                Err(ServiceError::new("expired", "fixture"))
            },
            || true,
        )
        .unwrap_err();
        assert_eq!(resolved, [0, 0]);
        assert_eq!(loaded, 2);
        assert_eq!(error.code, "expired");
    }

    #[test]
    fn a_connection_failure_during_codec_fallback_stays_retryable() {
        let mut errors = ["codec", "network"].into_iter();
        let error = try_streams::<()>(
            |_| Ok(stream()),
            |_| Err(ServiceError::new(errors.next().unwrap(), "fixture")),
            || true,
        )
        .unwrap_err();
        assert_eq!(error.code, "network");
    }

    #[test]
    fn exhausted_candidates_report_the_unsupported_audio() {
        let error = try_streams::<()>(
            |index| match index {
                0 => Ok(stream()),
                _ => Err(ServiceError::new("no_audio_candidate", "fixture")),
            },
            |_| Err(ServiceError::new("codec", "fixture")),
            || true,
        )
        .unwrap_err();
        assert_eq!(error.code, "codec");
    }
}
