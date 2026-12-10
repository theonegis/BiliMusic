use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use serde::{Deserialize, Serialize};

use crate::CoreError;
use crate::model::Track;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct LanLibrary {
    pub queue: Vec<Track>,
    pub favorites: Vec<Track>,
    pub playlists: Vec<LanPlaylist>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct LanPlaylist {
    pub name: String,
    pub tracks: Vec<Track>,
}

impl LanLibrary {
    pub(crate) fn validate(&mut self) -> Result<(), CoreError> {
        for playlist in &self.playlists {
            super::session::playlist_name(&playlist.name)?;
        }
        for track in self
            .queue
            .iter_mut()
            .chain(&mut self.favorites)
            .chain(self.playlists.iter_mut().flat_map(|list| &mut list.tracks))
        {
            if track.local_path.is_some() || track.validate().is_err() {
                return Err(CoreError::Invalid("同步数据包含无效曲目"));
            }
            sanitize_cover(track);
        }
        Ok(())
    }

    pub(crate) fn merge(&self, remote: &Self, base: &Self) -> Self {
        Self {
            queue: merge_tracks(
                &unique_queue(&self.queue),
                &unique_queue(&remote.queue),
                &unique_queue(&base.queue),
            ),
            favorites: merge_tracks(&self.favorites, &remote.favorites, &base.favorites),
            playlists: merge_ordered(
                &self.playlists,
                &remote.playlists,
                &base.playlists,
                |item| item.name.clone(),
                |current, previous| {
                    occurrence_keys(&current.tracks, track_key)
                        != occurrence_keys(&previous.tracks, track_key)
                },
                |local, peer, previous| match (local, peer) {
                    (Some(local), Some(peer)) => LanPlaylist {
                        name: local.name.clone(),
                        tracks: merge_tracks(
                            &local.tracks,
                            &peer.tracks,
                            previous.map_or(&[], |item| &item.tracks),
                        ),
                    },
                    (Some(item), None) | (None, Some(item)) => item.clone(),
                    (None, None) => unreachable!(),
                },
            ),
        }
    }
}

fn unique_queue(tracks: &[Track]) -> Vec<Track> {
    let mut seen = HashSet::new();
    tracks
        .iter()
        .filter(|track| seen.insert(track_key(track)))
        .cloned()
        .collect()
}

pub(crate) fn shared_track(track: &Track) -> Option<Track> {
    if track.local_path.is_some() {
        return None;
    }
    let mut track = track.clone();
    sanitize_cover(&mut track);
    Some(track)
}

fn sanitize_cover(track: &mut Track) {
    let permitted = url::Url::parse(&track.cover_url).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url.host_str().is_some_and(|domain| {
                domain.ends_with(".hdslb.com") || domain.ends_with(".biliimg.com")
            })
    });
    if !permitted {
        track.cover_url.clear();
    }
}

pub(crate) fn track_key(track: &Track) -> (String, i64) {
    (track.bvid.clone(), track.cid)
}

fn merge_tracks(local: &[Track], remote: &[Track], base: &[Track]) -> Vec<Track> {
    merge_ordered(
        local,
        remote,
        base,
        track_key,
        |_, _| false,
        |local, peer, _| local.or(peer).expect("a merged track has a source").clone(),
    )
}

pub(crate) fn occurrence_keys<T, K: Clone + Eq + Hash>(
    items: &[T],
    key: impl Fn(&T) -> K,
) -> Vec<(K, usize)> {
    let mut counts = HashMap::new();
    items
        .iter()
        .map(|item| {
            let key = key(item);
            let count = counts.entry(key.clone()).or_insert(0);
            *count += 1;
            (key, *count)
        })
        .collect()
}

fn merge_ordered<T, K: Clone + Eq + Hash>(
    local: &[T],
    remote: &[T],
    base: &[T],
    key: impl Fn(&T) -> K,
    changed_member: impl Fn(&T, &T) -> bool,
    merge_value: impl Fn(Option<&T>, Option<&T>, Option<&T>) -> T,
) -> Vec<T> {
    let from = |items: &[T]| occurrence_keys(items, &key);
    let local_keys = from(local);
    let remote_keys = from(remote);
    let base_keys = from(base);
    let local_values: HashMap<_, _> = local_keys.iter().zip(local).collect();
    let remote_values: HashMap<_, _> = remote_keys.iter().zip(remote).collect();
    let base_values: HashMap<_, _> = base_keys.iter().zip(base).collect();
    let common_base: HashSet<_> = base_keys
        .iter()
        .filter(|id| local_values.contains_key(id) && remote_values.contains_key(id))
        .collect();
    let reordered = |keys: &[(K, usize)]| {
        !keys
            .iter()
            .filter(|id| common_base.contains(id))
            .eq(base_keys.iter().filter(|id| common_base.contains(id)))
    };
    let (primary, secondary) = if !reordered(&local_keys) && reordered(&remote_keys) {
        (&remote_keys, &local_keys)
    } else {
        (&local_keys, &remote_keys)
    };
    let retained = |id: &(K, usize)| {
        common_base.contains(id)
            || match base_values.get(id) {
                None => true,
                Some(previous) => local_values
                    .get(id)
                    .or_else(|| remote_values.get(id))
                    .is_some_and(|current| changed_member(current, previous)),
            }
    };
    let primary_entries: HashSet<_> = primary.iter().filter(|id| retained(id)).collect();
    let mut additions = HashMap::<_, Vec<_>>::new();
    let mut anchor = None;
    for id in secondary.iter().filter(|id| retained(id)) {
        if primary_entries.contains(id) {
            anchor = Some(id);
        } else {
            additions.entry(anchor).or_default().push(id);
        }
    }
    // On first contact with no common entries, append the other device's entries in its order.
    let both_have_entries =
        !primary_entries.is_empty() && secondary.iter().any(|id| primary_entries.contains(id));
    let mut unanchored = additions.remove(&None).unwrap_or_default();
    let prefix = if both_have_entries {
        std::mem::take(&mut unanchored)
    } else {
        Vec::new()
    };
    prefix
        .into_iter()
        .chain(primary.iter().filter(|id| retained(id)).flat_map(|id| {
            std::iter::once(id).chain(additions.remove(&Some(id)).into_iter().flatten())
        }))
        .chain(unanchored)
        .map(|id| {
            merge_value(
                local_values.get(id).copied(),
                remote_values.get(id).copied(),
                base_values.get(id).copied(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(cid: i64) -> Track {
        Track {
            bvid: "BV1xx411c7mD".into(),
            cid,
            title: format!("Song {cid}"),
            artist: "Artist".into(),
            cover_url: "https://i1.hdslb.com/cover".into(),
            duration_ms: 10000,
            local_path: None,
        }
    }

    #[test]
    fn concurrent_rename_and_song_addition_preserve_both_edits() {
        let playlist = LanPlaylist {
            name: "旧名字".into(),
            tracks: vec![track(1)],
        };
        let previous = LanLibrary {
            playlists: vec![playlist],
            ..Default::default()
        };
        let mut local = previous.clone();
        let mut peer = previous.clone();
        local.playlists[0].name = "新名字".into();
        peer.playlists[0].tracks.push(track(2));
        let result = local.merge(&peer, &previous);
        assert_eq!(result.playlists[0], local.playlists[0]);
        assert_eq!(result.playlists[1], peer.playlists[0]);
    }

    #[test]
    fn older_devices_cannot_restore_a_removed_song_through_a_duplicate() {
        let base = LanLibrary {
            queue: vec![track(1)],
            ..Default::default()
        };
        let peer = LanLibrary {
            queue: vec![track(1), track(1), track(2), track(2)],
            ..Default::default()
        };
        let local = LanLibrary::default();
        assert_eq!(local.merge(&peer, &base).queue, vec![track(2)]);
    }

    #[test]
    fn sync_normalizes_cover_urls_and_rejects_local_track_paths() {
        let mut remote = LanLibrary {
            queue: vec![track(1)],
            ..Default::default()
        };
        remote.queue[0].cover_url = "https://127.0.0.1/resource".into();
        remote.validate().unwrap();
        assert!(remote.queue[0].cover_url.is_empty());
        remote.queue[0].local_path = Some("file.mp3".into());
        assert!(remote.validate().is_err());
    }
}
