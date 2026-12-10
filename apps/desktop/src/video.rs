use crate::model::{ServiceError, Track, call};
use bilimusic_core::Engine;
use gpui::{
    App, Bounds, Corners, IntoElement, Pixels, RenderImage, Styled, canvas, point, px, size,
};
use image::{Frame, RgbaImage};
use mp4_track::{Codec, Mp4Reader, TrackKind};
use openh264::{
    OpenH264API,
    decoder::{DecodedYUV, Decoder, DecoderConfig, Flush},
    formats::YUVSource,
};
use reqwest::{
    StatusCode,
    blocking::Client,
    header::{CONTENT_RANGE, RANGE},
    redirect::Policy,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, VecDeque},
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

const BLOCK: u64 = 1024 * 1024;
const MAX_VIDEO_BYTES: u64 = 512 * BLOCK;
const MAX_FRAME_BYTES: u32 = 2 * 1024 * 1024;

type VideoResult<T> = Result<T, Box<dyn std::error::Error>>;
type FrameUpdate = Result<Arc<RenderImage>, String>;

pub(super) fn picture_view(image: Arc<RenderImage>) -> impl IntoElement {
    let pixels = image.size(0);
    let aspect = pixels.width.0 as f32 / pixels.height.0 as f32;
    canvas(
        |_, _, _| (),
        move |available, _, window, _| {
            let frame = fit_picture(available, aspect);
            if !frame.is_empty() {
                let radius = px(6.).min(frame.size.width.min(frame.size.height) * 0.5);
                let _ = window.paint_image(frame, Corners::all(radius), image, 0, false);
            }
        },
    )
    .flex_1()
    .min_h_0()
    .w_full()
}

fn fit_picture(available: Bounds<Pixels>, aspect: f32) -> Bounds<Pixels> {
    let width = available.size.width.min(available.size.height * aspect);
    let height = width / aspect;
    Bounds::new(
        available.origin
            + point(
                (available.size.width - width) * 0.5,
                (available.size.height - height) * 0.5,
            ),
        size(width, height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_frame_fits_available_space_in_both_orientations() {
        let wide = Bounds::new(point(px(20.), px(40.)), size(px(960.), px(640.)));
        assert_eq!(
            fit_picture(wide, 2.),
            Bounds::new(point(px(20.), px(120.)), size(px(960.), px(480.)))
        );
        assert_eq!(
            fit_picture(wide, 0.5),
            Bounds::new(point(px(340.), px(40.)), size(px(320.), px(640.)))
        );
        let narrow = Bounds::new(wide.origin, size(px(240.), px(640.)));
        assert_eq!(
            fit_picture(narrow, 0.5),
            Bounds::new(point(px(20.), px(120.)), size(px(240.), px(480.)))
        );
    }
}

#[derive(Default)]
pub(super) struct Video {
    pub enabled: bool,
    pub image: Option<Arc<RenderImage>>,
    pub error: Option<String>,
    worker: Option<Worker>,
}

impl Video {
    pub fn start(&mut self, engine: &Engine, track: Track, position: i64, cx: &mut App) {
        self.clear(cx);
        self.error = None;
        self.worker = Some(Worker::start(engine.clone(), track, position));
    }

    pub fn clear(&mut self, cx: &mut App) {
        self.worker = None;
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
        self.error = None;
    }

    pub fn poll(&mut self, position: i64, window: &mut gpui::Window, cx: &mut App) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        worker.position.store(position, Relaxed);
        let update = worker.frame.lock().ok().and_then(|mut frame| frame.take());
        match update {
            Some(Ok(image)) => {
                if self
                    .image
                    .as_ref()
                    .is_some_and(|old| Arc::ptr_eq(old, &image))
                {
                    return false;
                }
                if let Some(old) = self.image.replace(image) {
                    cx.drop_image(old, Some(window));
                }
                true
            }
            Some(Err(error)) => {
                if let Some(image) = self.image.take() {
                    cx.drop_image(image, Some(window));
                }
                self.error = Some(error);
                self.worker = None;
                true
            }
            None => false,
        }
    }
}

struct Worker {
    position: Arc<AtomicI64>,
    frame: Arc<Mutex<Option<FrameUpdate>>>,
    cancelled: Arc<AtomicBool>,
}

impl Worker {
    fn start(engine: Engine, track: Track, position: i64) -> Self {
        let worker = Self {
            position: Arc::new(AtomicI64::new(position)),
            frame: Arc::default(),
            cancelled: Arc::default(),
        };
        let clock = worker.position.clone();
        let output = worker.frame.clone();
        let cancelled = worker.cancelled.clone();
        thread::spawn(move || {
            let stream = call::<Stream>(&engine, json!({"op":"video_stream","track":track}));
            let result = match stream {
                Ok(stream) => {
                    decode_video(stream, &clock, &output, cancelled.clone()).map_err(|error| {
                        if !cancelled.load(Relaxed) {
                            eprintln!("Video playback failed: {error}");
                        }
                        "视频暂时无法播放。".to_owned()
                    })
                }
                Err(ServiceError { message, .. }) => Err(message),
            };
            if let Err(error) = result
                && !cancelled.load(Relaxed)
                && let Ok(mut frame) = output.lock()
            {
                *frame = Some(Err(error));
            }
        });
        worker
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Relaxed);
    }
}

#[derive(Deserialize)]
struct Stream {
    url: String,
    headers: HashMap<String, String>,
}

fn decode_video(
    stream: Stream,
    clock: &AtomicI64,
    output: &Mutex<Option<FrameUpdate>>,
    cancelled: Arc<AtomicBool>,
) -> VideoResult<()> {
    let mut reader = Mp4Reader::open(RemoteFile::open(stream, cancelled.clone())?)?;
    let track = reader
        .tracks()
        .iter()
        .find(|track| track.kind == TrackKind::Video)
        .ok_or("Missing video track")?;
    let Codec::H264 { config, .. } = &track.codec else {
        return Err("Unsupported video codec".into());
    };
    let id = track.id;
    let timescale = i64::from(track.timescale).max(1);
    let length_size = usize::from(config.nal_length_size);
    let config = annex_b(config.sps.iter().chain(&config.pps).map(Vec::as_slice));
    let samples: Vec<_> = reader.samples(id)?.collect();
    if samples.is_empty() || samples.iter().any(|sample| sample.size > MAX_FRAME_BYTES) {
        return Err("Invalid video samples".into());
    }
    let start = track
        .presentation_offset()
        .map(|pts| pts as i64)
        .unwrap_or_else(|| samples.iter().map(|sample| sample.pts).min().unwrap_or(0));
    let keyframes: Vec<_> = samples
        .iter()
        .enumerate()
        .filter_map(|(index, sample)| sample.is_sync.then_some((sample.pts, index)))
        .collect();
    let mut decoder = picture_decoder(&config)?;
    let mut pending_pts = BinaryHeap::new();
    let mut pictures = VecDeque::new();
    let mut next = 0;
    let mut previous_time = None;
    let mut ended = false;
    let mut packet = Vec::new();

    while !cancelled.load(Relaxed) {
        let position = clock.load(Relaxed).max(0);
        let media_time = start.saturating_add(position.saturating_mul(timescale) / 1000);
        let needs_seek = previous_time.is_none_or(|previous| {
            media_time < previous - timescale / 8 || media_time > previous + timescale
        });
        if needs_seek {
            let key = keyframes.partition_point(|&(pts, _)| pts <= media_time);
            next = key.checked_sub(1).map_or(0, |index| keyframes[index].1);
            if previous_time.is_some() {
                decoder = picture_decoder(&config)?;
            }
            pending_pts.clear();
            pictures.clear();
            ended = false;
        }
        previous_time = Some(media_time);

        // Feed decoding-order samples without draining the reorder buffer between frames.
        // The decoder emits pictures in display order, so match each to the earliest waiting PTS.
        let mut latest = None;
        while !cancelled.load(Relaxed) {
            if let Some((pts, _)) = pictures.front() {
                if *pts > media_time && !(needs_seek && latest.is_none()) {
                    break;
                }
                latest = pictures.pop_front().map(|(_, image)| image);
                continue;
            }
            if ended {
                break;
            }
            if let Some(info) = samples.get(next) {
                let sample = reader.read_sample(id, next as u32)?;
                encode_sample(&sample.data, length_size, &mut packet)?;
                pending_pts.push(Reverse(info.pts));
                next += 1;
                if let Some(picture) = decoder.decode(&packet)?
                    && let Some(Reverse(pts)) = pending_pts.pop()
                {
                    pictures.push_back((pts, render_image(&picture)?));
                }
            } else {
                for picture in decoder.flush_remaining()? {
                    if let Some(Reverse(pts)) = pending_pts.pop() {
                        pictures.push_back((pts, render_image(&picture)?));
                    }
                }
                ended = true;
            }
        }
        if let Some(image) = latest
            && let Ok(mut frame) = output.lock()
        {
            *frame = Some(Ok(image));
        }
        thread::sleep(Duration::from_millis(12));
    }
    Ok(())
}

fn picture_decoder(config: &[u8]) -> VideoResult<Decoder> {
    let mut decoder = Decoder::with_api_config(
        OpenH264API::from_source(),
        DecoderConfig::new().flush_after_decode(Flush::NoFlush),
    )?;
    decoder.decode(config)?;
    Ok(decoder)
}

fn render_image(picture: &DecodedYUV<'_>) -> VideoResult<Arc<RenderImage>> {
    let (width, height) = picture.dimensions();
    if !(1..=1080).contains(&width.min(height)) || width.max(height) > 1920 {
        return Err("Unsupported video size".into());
    }
    let mut rgba = vec![0; width * height * 4];
    picture.write_rgba8(&mut rgba);
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let image =
        RgbaImage::from_raw(width as u32, height as u32, rgba).ok_or("Invalid video frame")?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(image)])))
}

fn annex_b<'a>(nals: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
    nals.flat_map(|nal| [0, 0, 0, 1].into_iter().chain(nal.iter().copied()))
        .collect()
}

fn encode_sample(mut input: &[u8], length_size: usize, output: &mut Vec<u8>) -> VideoResult<()> {
    if !(1..=4).contains(&length_size) {
        return Err("Invalid NAL length field".into());
    }
    output.clear();
    while !input.is_empty() {
        let (size, remainder) = input
            .split_at_checked(length_size)
            .ok_or("Incomplete NAL size")?;
        let size = size
            .iter()
            .fold(0usize, |total, byte| (total << 8) | usize::from(*byte));
        let (nal, remainder) = remainder
            .split_at_checked(size)
            .ok_or("Incomplete NAL payload")?;
        if !nal.is_empty() {
            output.extend_from_slice(&[0, 0, 0, 1]);
            output.extend_from_slice(nal);
        }
        input = remainder;
    }
    Ok(())
}

struct RemoteFile {
    client: Client,
    stream: Stream,
    length: u64,
    position: u64,
    blocks: VecDeque<(u64, Vec<u8>)>,
    cancelled: Arc<AtomicBool>,
}

impl RemoteFile {
    fn open(stream: Stream, cancelled: Arc<AtomicBool>) -> io::Result<Self> {
        let client = Client::builder()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(io::Error::other)?;
        let mut file = Self {
            client,
            stream,
            length: 0,
            position: 0,
            blocks: VecDeque::new(),
            cancelled,
        };
        let first = file.fetch(0)?;
        file.blocks.push_front((0, first));
        Ok(file)
    }

    fn fetch(&mut self, start: u64) -> io::Result<Vec<u8>> {
        if self.cancelled.load(Relaxed) {
            return Err(io::Error::other("Video cancelled"));
        }
        let end = start + BLOCK - 1;
        let mut request = self
            .client
            .get(self.stream.url.clone())
            .header(RANGE, format!("bytes={start}-{end}"));
        for (key, value) in &self.stream.headers {
            request = request.header(key, value);
        }
        let response = request.send().map_err(io::Error::other)?;
        let content_range = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|value| value.to_str().ok());
        let (span, total) = content_range
            .and_then(|value| value.strip_prefix("bytes "))
            .and_then(|value| value.split_once('/'))
            .ok_or_else(|| io::Error::other("Video server did not return a range"))?;
        let total = total.parse::<u64>().map_err(io::Error::other)?;
        let expected = BLOCK.min(total.saturating_sub(start));
        if response.status() != StatusCode::PARTIAL_CONTENT
            || expected == 0
            || total > MAX_VIDEO_BYTES
            || (self.length != 0 && total != self.length)
            || span != format!("{start}-{}", start + expected - 1)
        {
            return Err(io::Error::other("Invalid video range"));
        }
        let mut bytes = Vec::with_capacity(expected as usize);
        response.take(expected + 1).read_to_end(&mut bytes)?;
        if bytes.len() != expected as usize {
            return Err(io::Error::other("Incomplete video range"));
        }
        self.length = total;
        Ok(bytes)
    }
}

impl Read for RemoteFile {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.length || output.is_empty() {
            return Ok(0);
        }
        let start = self.position / BLOCK * BLOCK;
        let block = match self.blocks.iter().position(|(offset, _)| *offset == start) {
            Some(index) => self.blocks.remove(index).unwrap(),
            None => (start, self.fetch(start)?),
        };
        let source = &block.1[(self.position - start) as usize..];
        let size = source.len().min(output.len());
        output[..size].copy_from_slice(&source[..size]);
        self.position += size as u64;
        self.blocks.push_front(block);
        self.blocks.truncate(4);
        Ok(size)
    }
}

impl Seek for RemoteFile {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.position = match position {
            SeekFrom::Start(value) => Some(value),
            SeekFrom::End(value) => self.length.checked_add_signed(value),
            SeekFrom::Current(value) => self.position.checked_add_signed(value),
        }
        .ok_or_else(|| io::Error::other("Invalid video offset"))?;
        Ok(self.position)
    }
}
