use super::*;
use crate::model::AudioCacheEntry;
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct CacheLibrary {
    pub open: bool,
    pub entries: Option<Vec<AudioCacheEntry>>,
    pub selected: HashSet<AudioCacheTarget>,
    pub cached: HashSet<AudioCacheTarget>,
    pub downloading: HashSet<AudioCacheTarget>,
    pub loading: bool,
    pub clearing: bool,
    pub load_error: Option<String>,
    generation: u64,
}

impl CacheLibrary {
    fn replace_entries(&mut self, list: AudioCacheList) {
        self.cached.clear();
        for entry in &list.entries {
            self.remember(
                AudioCacheTarget::for_track(&entry.track),
                entry.first_segment,
            );
        }
        self.selected.retain(|target| self.cached.contains(target));
        self.entries = Some(list.entries);
    }

    fn remember(&mut self, target: AudioCacheTarget, first_segment: bool) {
        if first_segment {
            self.cached.insert(AudioCacheTarget {
                bvid: target.bvid.clone(),
                cid: None,
            });
        }
        self.cached.insert(target);
    }
}

impl Player {
    pub(crate) fn open_audio_cache(&mut self, cx: &mut Context<Self>) {
        self.choose_remote_source(None, cx);
        self.audio_cache.open = true;
        self.error = None;
        self.load_audio_cache(cx);
    }

    pub(crate) fn load_audio_cache(&mut self, cx: &mut Context<Self>) {
        let cache = &mut self.audio_cache;
        if cache.clearing {
            return;
        }
        cache.generation = cache.generation.wrapping_add(1);
        let generation = cache.generation;
        cache.loading = true;
        cache.load_error = None;
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = call(&engine, json!({"op":"audio_cache_list"}));
            let _ = tx.send(Reply::AudioCacheLoaded(generation, result));
        });
        cx.notify();
    }

    pub(crate) fn receive_audio_cache(
        &mut self,
        generation: u64,
        result: Result<AudioCacheList, ServiceError>,
        cx: &mut Context<Self>,
    ) {
        let cache = &mut self.audio_cache;
        if generation != cache.generation || cache.clearing {
            return;
        }
        cache.loading = false;
        match result {
            Ok(list) => cache.replace_entries(list),
            Err(error) => cache.load_error = Some(error.message),
        }
        cx.notify();
    }

    pub(crate) fn cache_audio(&mut self, target: AudioCacheTarget, cx: &mut Context<Self>) {
        self.cache_audio_batch([target], cx);
    }

    pub(crate) fn cache_queue_tracks(&mut self, tracks: &[Track], cx: &mut Context<Self>) {
        self.cache_audio_batch(
            tracks
                .iter()
                .filter(|track| track.local_path.is_none())
                .map(AudioCacheTarget::for_track),
            cx,
        );
    }

    fn cache_audio_batch(
        &mut self,
        targets: impl IntoIterator<Item = AudioCacheTarget>,
        cx: &mut Context<Self>,
    ) {
        let cache = &mut self.audio_cache;
        if cache.clearing {
            return;
        }
        let targets: Vec<_> = targets
            .into_iter()
            .filter(|target| {
                !cache.cached.contains(target) && cache.downloading.insert(target.clone())
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        self.error = None;
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            for target in targets {
                let mut request = json!({"op":"cache_audio","bvid":target.bvid});
                if let Some(cid) = target.cid {
                    request["cid"] = json!(cid);
                }
                let result = call(&engine, request);
                if tx.send(Reply::AudioCached(target, result)).is_err() {
                    break;
                }
            }
        });
        cx.notify();
    }

    pub(crate) fn finish_cache_audio(
        &mut self,
        target: AudioCacheTarget,
        result: Result<AudioCacheResult, ServiceError>,
        cx: &mut Context<Self>,
    ) {
        let cache = &mut self.audio_cache;
        cache.downloading.remove(&target);
        match result {
            Ok(audio) if !cache.clearing => {
                cache.remember(
                    AudioCacheTarget {
                        bvid: audio.bvid,
                        cid: Some(audio.cid),
                    },
                    audio.first_segment,
                );
                self.load_audio_cache(cx);
            }
            Ok(_) => cx.notify(),
            Err(error) => self.fail(error.message, false, cx),
        }
    }

    pub(crate) fn clear_selected_audio(&mut self, cx: &mut Context<Self>) {
        let cache = &mut self.audio_cache;
        if cache.clearing || cache.selected.is_empty() {
            return;
        }
        let tracks: Vec<_> = cache
            .selected
            .iter()
            .map(|target| json!({"bvid":target.bvid,"cid":target.cid}))
            .collect();
        cache.clearing = true;
        cache.loading = false;
        cache.load_error = None;
        self.error = None;
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = call(&engine, json!({"op":"clear_audio_cache","tracks":tracks}));
            let _ = tx.send(Reply::AudioCacheCleared(result));
        });
        cx.notify();
    }

    pub(crate) fn finish_clear_audio_cache(
        &mut self,
        result: Result<AudioCacheList, ServiceError>,
        cx: &mut Context<Self>,
    ) {
        self.audio_cache.clearing = false;
        match result {
            Ok(list) => self.audio_cache.replace_entries(list),
            Err(error) => self.fail(error.message, false, cx),
        }
        // A download can finish during a clear, and a failed clear can remove some files.
        self.load_audio_cache(cx);
    }
}
