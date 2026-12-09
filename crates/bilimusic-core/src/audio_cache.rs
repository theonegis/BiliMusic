use crate::{CoreError, Track, model::is_bvid};
use reqwest::{StatusCode, blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tempfile::NamedTempFile;
use url::Url;

const MAX_AUDIO: u64 = 128 * 1024 * 1024;
const MAX_METADATA: u64 = 64 * 1024;

pub(crate) struct AudioCache {
    root: PathBuf,
    writes: Mutex<()>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedAudio {
    track: Track,
    size: u64,
}

impl AudioCache {
    pub(crate) fn new(data: &Path) -> Self {
        Self {
            root: data.join("audio-cache"),
            writes: Mutex::default(),
        }
    }

    pub(crate) fn contains(&self, bvid: &str) -> bool {
        self.entry(bvid).is_some()
    }

    pub(crate) fn detail(&self, bvid: &str) -> Option<Value> {
        let entry = self.entry(bvid)?;
        Some(json!({"tracks": [entry.track], "selected_index": 0}))
    }

    pub(crate) fn stream(&self, track: &Track) -> Option<Value> {
        let entry = self.entry(&track.bvid)?;
        if entry.track.cid != track.cid || track.local_path.is_some() {
            return None;
        }
        let path = self
            .audio_path(&track.bvid, track.cid)
            .canonicalize()
            .ok()?;
        let url = Url::from_file_path(&path).ok()?;
        Some(json!({
            "url": url.as_str(), "cached_path": path, "mime": "audio/mp4",
            "quality": "已缓存", "headers": {},
        }))
    }

    pub(crate) fn search(&self, query: &str, page: u32) -> Option<Value> {
        let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return None;
        }
        let tracks: Vec<_> = self
            .entries()
            .ok()?
            .into_iter()
            .map(|entry| entry.track)
            .filter(|track| {
                let searchable =
                    format!("{} {} {}", track.title, track.artist, track.bvid).to_lowercase();
                words.iter().all(|word| searchable.contains(word))
            })
            .collect();
        if tracks.is_empty() {
            return None;
        }
        const PAGE_SIZE: usize = 20;
        let start = (page.saturating_sub(1) as usize).saturating_mul(PAGE_SIZE);
        let has_more = start.saturating_add(PAGE_SIZE) < tracks.len();
        Some(json!({
            "videos": tracks.into_iter().skip(start).take(PAGE_SIZE).collect::<Vec<_>>(),
            "has_more": has_more,
        }))
    }

    pub(crate) fn list(&self) -> Result<Value, CoreError> {
        Ok(json!({"entries": self.entries()?}))
    }

    pub(crate) fn clear(&self, bvids: Option<&[String]>) -> Result<(), CoreError> {
        if bvids.is_some_and(|ids| ids.iter().any(|id| !is_bvid(id))) {
            return Err(CoreError::Invalid("要清理的曲目信息无效"));
        }
        let _write = self
            .writes
            .lock()
            .map_err(|_| CoreError::Source("音频缓存暂时不可用"))?;
        let mut files = Vec::new();
        for path in self.cache_paths()? {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let (bvid, metadata) = if let Some(bvid) = name.strip_suffix(".json") {
                (bvid, true)
            } else if let Some((bvid, cid)) = name
                .strip_suffix(".m4a")
                .and_then(|name| name.rsplit_once('-'))
                && cid.parse::<i64>().is_ok_and(|cid| cid > 0)
            {
                (bvid, false)
            } else {
                continue;
            };
            if is_bvid(bvid) && bvids.is_none_or(|ids| ids.iter().any(|id| id == bvid)) {
                files.push((!metadata, path));
            }
        }
        files.sort_unstable();
        for (_, path) in files {
            if let Err(error) = fs::remove_file(path)
                && error.kind() != ErrorKind::NotFound
            {
                return Err(CoreError::Source("清理缓存失败，请稍后重试"));
            }
        }
        Ok(())
    }

    fn entries(&self) -> Result<Vec<CachedAudio>, CoreError> {
        let mut entries: Vec<_> = self
            .cache_paths()?
            .iter()
            .filter_map(|path| self.entry(path.file_name()?.to_str()?.strip_suffix(".json")?))
            .collect();
        entries.sort_by(|a, b| {
            a.track
                .title
                .cmp(&b.track.title)
                .then_with(|| a.track.bvid.cmp(&b.track.bvid))
        });
        Ok(entries)
    }

    fn cache_paths(&self) -> Result<Vec<PathBuf>, CoreError> {
        match fs::read_dir(&self.root) {
            Ok(entries) => Ok(entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<Result<_, _>>()?),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn ensure(
        &self,
        bvid: &str,
        resolve: impl FnOnce() -> Result<(Track, Value), CoreError>,
    ) -> Result<(), CoreError> {
        let _write = self
            .writes
            .lock()
            .map_err(|_| CoreError::Source("音频缓存暂时不可用"))?;
        if self.contains(bvid) {
            return Ok(());
        }
        let (track, stream) = resolve()?;
        self.store(track, &stream)
    }

    fn store(&self, track: Track, stream: &Value) -> Result<(), CoreError> {
        track.validate()?;
        if self.stream(&track).is_some() {
            return Ok(());
        }
        let url = stream["url"]
            .as_str()
            .ok_or(CoreError::Source("没有可缓存的音频"))?;
        if stream["mime"].as_str() != Some("audio/mp4") {
            return Err(CoreError::Source("这首歌没有可缓存的音频格式"));
        }
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(180))
            .redirect(Policy::none())
            .build()
            .map_err(|_| CoreError::Network)?;
        let mut request = client.get(url);
        if let Some(headers) = stream["headers"].as_object() {
            for (key, value) in headers {
                if let Some(value) = value.as_str() {
                    request = request.header(key, value);
                }
            }
        }
        let response = request.send().map_err(|_| CoreError::Network)?;
        if response.status() != StatusCode::OK {
            return Err(CoreError::Source("音频暂时无法缓存，请稍后重试"));
        }
        let length = response.content_length();
        self.save(track, response, length)
    }

    fn save(
        &self,
        track: Track,
        mut audio: impl Read,
        length: Option<u64>,
    ) -> Result<(), CoreError> {
        if length.is_some_and(|length| length > MAX_AUDIO) {
            return Err(CoreError::Source("歌曲超过单首缓存容量"));
        }
        let mut header = [0; 12];
        audio
            .read_exact(&mut header)
            .map_err(|_| CoreError::Source("音频下载中断，请重试"))?;
        if &header[4..8] != b"ftyp" {
            return Err(CoreError::Source("收到的内容不是可播放的音频"));
        }

        fs::create_dir_all(&self.root)?;
        let mut file = NamedTempFile::new_in(&self.root)?;
        file.write_all(&header)?;
        let mut remaining = audio.take(MAX_AUDIO + 1 - header.len() as u64);
        let size = header.len() as u64 + std::io::copy(&mut remaining, &mut file)?;
        if size > MAX_AUDIO {
            return Err(CoreError::Source("歌曲超过单首缓存容量"));
        }
        if size == header.len() as u64 || length.is_some_and(|length| length != size) {
            return Err(CoreError::Source("音频下载中断，请重试"));
        }
        file.as_file().sync_all()?;

        let audio_path = self.audio_path(&track.bvid, track.cid);
        let meta_path = self.metadata_path(&track.bvid);
        let mut metadata = NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer(&mut metadata, &CachedAudio { track, size })?;
        metadata.as_file().sync_all()?;
        file.persist(audio_path).map_err(|error| error.error)?;
        metadata.persist(meta_path).map_err(|error| error.error)?;
        Ok(())
    }

    fn entry(&self, bvid: &str) -> Option<CachedAudio> {
        if !is_bvid(bvid) {
            return None;
        }
        let metadata = File::open(self.metadata_path(bvid)).ok()?;
        let entry: CachedAudio = serde_json::from_reader(metadata.take(MAX_METADATA)).ok()?;
        if entry.track.bvid != bvid
            || entry.track.local_path.is_some()
            || entry.track.validate().is_err()
            || entry.size <= 12
            || entry.size > MAX_AUDIO
        {
            return None;
        }
        let audio = self
            .audio_path(bvid, entry.track.cid)
            .symlink_metadata()
            .ok()?;
        (audio.is_file() && audio.len() == entry.size).then_some(entry)
    }

    fn metadata_path(&self, bvid: &str) -> PathBuf {
        self.root.join(format!("{bvid}.json"))
    }

    fn audio_path(&self, bvid: &str, cid: i64) -> PathBuf {
        self.root.join(format!("{bvid}-{cid}.m4a"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;

    fn song() -> Track {
        Track {
            bvid: "BV1GJ411x7h7".into(),
            cid: 137649199,
            title: "Cache fixture".into(),
            artist: "Example".into(),
            cover_url: String::new(),
            duration_ms: 30_000,
            local_path: None,
        }
    }

    #[test]
    fn complete_audio_is_available_after_reopening_without_a_network_request() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AudioCache::new(dir.path());
        let track = song();
        let block: &[u8] = b"\0\0\0\x18ftypiso5\0\0\0\0iso5isom";
        cache
            .save(track.clone(), block, Some(block.len() as u64))
            .unwrap();
        assert!(cache.contains(&track.bvid));
        assert!(cache.search("fixture example", 1).unwrap()["videos"][0]["bvid"] == track.bvid);
        let engine = Engine::open(dir.path()).unwrap();
        let stream: Value =
            serde_json::from_str(&engine.call(&json!({"op":"stream","track":track}).to_string()))
                .unwrap();
        assert_eq!(stream["data"]["quality"], "已缓存");
        let path = PathBuf::from(stream["data"]["cached_path"].as_str().unwrap());
        assert_eq!(fs::read(path).unwrap(), block);
        let detail: Value = serde_json::from_str(
            &engine
                .call(&json!({"op":"detail","input":track.bvid,"prefer_cached":true}).to_string()),
        )
        .unwrap();
        assert_eq!(detail["data"]["tracks"][0]["cid"], track.cid);
        assert_eq!(
            serde_json::from_str::<Value>(
                &engine.call(&json!({"op":"cache_audio","bvid":track.bvid}).to_string())
            )
            .unwrap()["data"]["cached"],
            true
        );
    }

    #[test]
    fn a_failed_download_leaves_no_visible_cache_entry() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AudioCache::new(dir.path());
        let track = song();
        let fragment: &[u8] = b"\0\0\0\x18ftypiso5partial";
        assert!(cache.save(track.clone(), fragment, Some(4096)).is_err());
        assert!(
            cache
                .save(track.clone(), &b"<html>failed</html>"[..], None)
                .is_err()
        );
        assert_eq!(fs::read_dir(&cache.root).unwrap().count(), 0);
        assert!(!cache.contains(&track.bvid));
    }

    #[test]
    fn cleanup_removes_only_the_selected_audio_then_can_clear_every_cached_song() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AudioCache::new(dir.path());
        let first = song();
        let second = Track {
            bvid: "BV1xx411c7mD".into(),
            ..first.clone()
        };
        let audio = &b"\0\0\0\x18ftypiso5\0\0\0\0iso5isom"[..];
        for track in [&first, &second] {
            cache
                .save(track.clone(), audio, Some(audio.len() as u64))
                .unwrap();
        }
        fs::write(cache.root.join("unrelated.txt"), "keep").unwrap();
        assert_eq!(
            cache.list().unwrap()["entries"].as_array().unwrap().len(),
            2
        );
        assert!(
            cache
                .clear(Some(&[first.bvid.clone(), "../other".into()]))
                .is_err()
        );
        assert!(cache.contains(&first.bvid));
        cache
            .clear(Some(std::slice::from_ref(&first.bvid)))
            .unwrap();
        assert!(!cache.audio_path(&first.bvid, first.cid).exists());
        assert!(cache.contains(&second.bvid));
        cache.clear(None).unwrap();
        assert_eq!(cache.list().unwrap()["entries"], json!([]));
        assert!(!cache.audio_path(&second.bvid, second.cid).exists());
        assert!(cache.root.join("unrelated.txt").is_file());
    }
}
