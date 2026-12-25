use crate::{
    CoreError, Engine, Request, Track, account_changed,
    model::is_bvid,
    provider::{Bilibili, cover},
    remote_library::{LibrarySession, RemoteItem},
};
use serde_json::{Value, json};
use std::collections::HashSet;

const INCOMPLETE: &str = "关注或投稿列表不完整，请稍后重试";

impl Bilibili {
    pub(crate) fn following(
        &self,
        session: &LibrarySession,
        page: u32,
    ) -> Result<Value, CoreError> {
        if page == 0 {
            return Err(CoreError::Invalid("UP 主信息无效"));
        }
        let data = self.library_json(
            session,
            "/x/relation/followings",
            &[
                ("vmid", session.uid.to_string()),
                ("pn", page.to_string()),
                ("ps", "50".into()),
                ("order", "desc".into()),
            ],
        )?;
        following_page(&data, page)
    }
}

fn following_page(data: &Value, page: u32) -> Result<Value, CoreError> {
    let total = data["total"]
        .as_u64()
        .ok_or(CoreError::Source(INCOMPLETE))?;
    let rows = data["list"].as_array();
    if total > 0 && rows.is_none() {
        return Err(CoreError::Source(INCOMPLETE));
    }
    let folders: Vec<_> = rows
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["mid"].as_u64().filter(|&id| id > 0)?;
            let name = row["uname"].as_str()?.trim();
            (!name.is_empty())
                .then(|| json!({"id":id,"title":name,"cover_url":cover(&row["face"]),"count":0}))
        })
        .collect();
    Ok(json!({"folders":folders,"has_more":!folders.is_empty() && u64::from(page)*50<total}))
}

// Fetch newest first. The saved boundary also survives a user removing the first track.
fn uploads(
    boundary: Option<&str>,
    known: &HashSet<String>,
    mut page: impl FnMut(u32) -> Result<Value, CoreError>,
    mut resolve: impl FnMut(&RemoteItem) -> Result<Track, CoreError>,
) -> Result<Vec<Track>, CoreError> {
    let mut seen = HashSet::new();
    let mut tracks = vec![];
    for pn in 1..=u32::MAX {
        let data = page(pn)?;
        let count = data["page"]["count"]
            .as_u64()
            .ok_or(CoreError::Source(INCOMPLETE))?;
        if count == 0 && pn == 1 {
            break;
        }
        let rows = data["list"]["vlist"]
            .as_array()
            .ok_or(CoreError::Source(INCOMPLETE))?;
        let before = seen.len();
        for row in rows {
            let Some(bvid) = row["bvid"].as_str().filter(|s| is_bvid(s)) else {
                continue;
            };
            if Some(bvid) == boundary {
                return Ok(tracks);
            }
            if !seen.insert(bvid.to_owned()) || known.contains(bvid) {
                continue;
            }
            match resolve(&RemoteItem {
                bvid: bvid.into(),
                ..Default::default()
            }) {
                Ok(track) => tracks.push(track),
                Err(CoreError::NotFound(_) | CoreError::Permission(_)) => continue,
                Err(error) => return Err(error),
            }
        }
        if rows.is_empty() || before == seen.len() {
            return Err(CoreError::Source(INCOMPLETE));
        }
        if u64::from(pn) * 30 >= count {
            break;
        }
    }
    Ok(tracks)
}

impl Engine {
    fn read_creator_state(&self) -> Result<crate::session::Session, CoreError> {
        self.inner
            .storage
            .lock()
            .map_err(|_| CoreError::Source("音乐库暂时不可用"))?
            .snapshot()
    }

    pub(crate) fn save_creator(
        &self,
        mid: u64,
        name: String,
        id: Option<i64>,
        revision: Option<u64>,
    ) -> Result<Value, CoreError> {
        if mid == 0 || (id.is_none() && revision.is_none()) {
            return Err(CoreError::Invalid("UP 主信息无效"));
        }
        let provider = &self.inner.provider;
        let session = provider.library_session()?;
        if revision.is_some_and(|r| r != session.revision) {
            return Err(account_changed());
        }
        let state = self.read_creator_state()?;
        let old = state.creator(mid);
        let previous = old.map(|l| l.id);
        if id.is_some() && previous != id {
            return Err(CoreError::Invalid("歌单已变更，请重新打开"));
        }
        let boundary = old.and_then(|l| l.newest_upload.clone());
        let known = old
            .into_iter()
            .flat_map(|l| l.tracks.iter().map(|t| t.bvid.clone()))
            .collect();
        drop(state);
        let tracks = uploads(
            boundary.as_deref(),
            &known,
            |pn| provider.creator_page(&session, mid, pn),
            |item| provider.resolve_library_item_for(&session, item),
        )?;
        if previous.is_none() && tracks.is_empty() {
            return Err(CoreError::NotFound("该 UP 主暂无可播放的投稿"));
        }
        provider.auth.with_library_revision(session.revision, || {
            let mut db = self
                .inner
                .storage
                .lock()
                .map_err(|_| CoreError::Source("音乐库暂时不可用"))?;
            let current = db.snapshot()?;
            let list = current.creator(mid);
            if previous != list.map(|l| l.id)
                || list.and_then(|l| l.newest_upload.as_ref()) != boundary.as_ref()
            {
                return Err(CoreError::Invalid("歌单已变更，请重新打开"));
            }
            if tracks.is_empty() {
                return Ok(json!({"id":previous}));
            }
            let updated = db.apply(Request::MergeCreator {
                mid,
                name,
                id: previous,
                tracks,
            })?;
            Ok(json!({"id":updated.creator(mid).map(|l|l.id)}))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Session;

    fn track(n: usize) -> Track {
        Track {
            bvid: format!("BV{n:010}"),
            cid: n as i64,
            title: format!("test {n}"),
            artist: "creator".into(),
            cover_url: String::new(),
            duration_ms: 12000,
            local_path: None,
        }
    }

    #[test]
    fn following_maps_names_ids_and_pagination() {
        let data =
            json!({"total":51,"list":[{"mid":123,"uname":"示例","face":"//i0.hdslb.com/a.jpg"}]});
        let page = following_page(&data, 1).unwrap();
        assert_eq!(page["folders"][0]["id"], 123);
        assert_eq!(page["folders"][0]["title"], "示例");
        assert_eq!(page["has_more"], true);
        assert_eq!(following_page(&data, 2).unwrap()["has_more"], false);
        assert!(following_page(&json!({"total":0,"list":null}), 1).is_ok());
    }

    #[test]
    fn refresh_stops_at_previous_head_and_skips_duplicates() {
        let mut requested = vec![];
        let result=uploads(Some(&track(2).bvid),&HashSet::from([track(4).bvid]),|pn|{
            requested.push(pn);
            let ids=if pn==1{vec![6,6,5,4]}else{vec![3,2,1]};
            Ok(json!({"page":{"count":70},"list":{"vlist":ids.into_iter().map(|n|json!({"bvid":track(n).bvid})).collect::<Vec<_>>()}}))
        },|item|{
            let n=item.bvid[2..].parse().unwrap();
            if n==5 {return Err(CoreError::NotFound("removed"));}
            Ok(track(n))
        }).unwrap();
        assert_eq!(requested, [1, 2]);
        assert_eq!(result, [track(6), track(3)]);
        assert!(
            uploads(
                None,
                &HashSet::new(),
                |_| Err(CoreError::Network),
                |_| unreachable!()
            )
            .is_err()
        );
    }

    #[test]
    fn persisted_creator_merge_preserves_edits_and_queue() {
        let mut state = Session::default();
        let merge = |id, tracks| Request::MergeCreator {
            mid: 123,
            id,
            name: "original".into(),
            tracks,
        };
        state.apply(merge(None, vec![track(2), track(1)])).unwrap();
        let id = state.creator(123).unwrap().id;
        state
            .apply(Request::RenamePlaylist {
                id,
                name: "renamed".into(),
            })
            .unwrap();
        state
            .apply(Request::PlayGroup {
                tracks: vec![track(2), track(1)],
            })
            .unwrap();
        let before = state.public_snapshot();
        let mut state: Session =
            serde_json::from_value(serde_json::to_value(state).unwrap()).unwrap();
        state
            .apply(merge(Some(id), vec![track(3), track(3), track(2)]))
            .unwrap();
        let list = state.creator(123).unwrap();
        assert_eq!(list.name, "renamed");
        assert_eq!(list.tracks, [track(3), track(2), track(1)]);
        for key in ["queue", "current"] {
            assert_eq!(state.public_snapshot()[key], before[key]);
        }
        state.apply(Request::DeletePlaylist { id }).unwrap();
        assert!(state.apply(merge(Some(id), vec![track(4)])).is_err());
        assert!(state.creator(123).is_none());
    }
}
