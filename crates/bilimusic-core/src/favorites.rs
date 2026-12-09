use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Value, json};

use crate::model::is_bvid;
use crate::provider::{Bilibili, cover};
use crate::remote_library::{LibrarySession, RemoteItem};
use crate::{CoreError, Track};

const PAGE_SIZE: u32 = 20;

#[derive(Serialize)]
struct FavoriteFolder {
    id: i64,
    title: String,
    count: u64,
    cover_url: String,
}

struct FavoritePage {
    rows: Vec<Value>,
    has_more: bool,
}

impl Bilibili {
    pub(crate) fn remote_favorite_folders(
        &self,
        session: &LibrarySession,
    ) -> Result<Value, CoreError> {
        let data = self.library_json(
            session,
            "/x/v3/fav/folder/created/list-all",
            &[
                ("up_mid", session.uid.to_string()),
                ("web_location", "333.1387".into()),
            ],
        )?;
        let folders = parse_folders(&data, session.uid)?;
        Ok(json!({"uid": session.uid, "folders": folders}))
    }

    pub(crate) fn remote_favorite_items(
        &self,
        session: &LibrarySession,
        id: i64,
        page: u32,
    ) -> Result<Value, CoreError> {
        let page = self.read_favorite_page(session, id, page)?;
        let items: Vec<_> = page.rows.iter().filter_map(favorite_item).collect();
        Ok(json!({"uid": session.uid, "items": items, "has_more": page.has_more}))
    }

    pub(crate) fn remote_favorite_tracks(
        &self,
        session: &LibrarySession,
        id: i64,
    ) -> Result<Value, CoreError> {
        let (tracks, skipped) = collect_favorite_tracks(
            |page| self.read_favorite_page(session, id, page),
            |item| {
                let result = self.resolve_library_item_for(session, item);
                self.check_library_session(session)?;
                match result {
                    Ok(track) => Ok(Some(track)),
                    Err(CoreError::NotFound(_) | CoreError::Permission(_)) => Ok(None),
                    Err(error) => Err(error),
                }
            },
        )?;
        Ok(json!({"uid": session.uid, "tracks": tracks, "skipped": skipped}))
    }

    fn read_favorite_page(
        &self,
        session: &LibrarySession,
        id: i64,
        page: u32,
    ) -> Result<FavoritePage, CoreError> {
        if id <= 0 || page == 0 {
            return Err(CoreError::Invalid("收藏夹或页码无效"));
        }
        let data = self.library_json(
            session,
            "/x/v3/fav/resource/list",
            &[
                ("media_id", id.to_string()),
                ("pn", page.to_string()),
                ("ps", PAGE_SIZE.to_string()),
                ("order", "mtime".into()),
                ("type", "0".into()),
                ("platform", "web".into()),
                ("web_location", "333.1387".into()),
            ],
        )?;
        parse_favorite_page(data, id, session.uid)
    }
}

fn parse_folders(data: &Value, uid: u64) -> Result<Vec<FavoriteFolder>, CoreError> {
    let malformed = || CoreError::Source("哔哩哔哩返回的收藏夹列表不完整");
    let rows = match data.get("list") {
        Some(Value::Array(rows)) => rows.as_slice(),
        Some(Value::Null) if data["count"].as_u64() == Some(0) => &[],
        _ => return Err(malformed()),
    };
    rows.iter()
        .map(|row| {
            let owner = row["mid"].as_u64().ok_or_else(malformed)?;
            if owner != uid {
                return Err(CoreError::Permission("此收藏夹不属于当前哔哩哔哩账号"));
            }
            let id = row["id"]
                .as_i64()
                .filter(|&id| id > 0)
                .ok_or_else(malformed)?;
            Ok(FavoriteFolder {
                id,
                title: nonempty(&row["title"]).unwrap_or("未命名收藏夹").to_owned(),
                count: row["media_count"].as_u64().unwrap_or_default(),
                cover_url: cover(&row["cover"]),
            })
        })
        .collect()
}

fn parse_favorite_page(mut data: Value, id: i64, uid: u64) -> Result<FavoritePage, CoreError> {
    let malformed = || CoreError::Source("哔哩哔哩返回的收藏夹内容不完整");
    let info = &data["info"];
    let response_id = info["id"].as_i64().ok_or_else(malformed)?;
    let owner = info["mid"].as_u64().ok_or_else(malformed)?;
    if response_id != id || owner != uid {
        return Err(CoreError::Permission("此收藏夹不属于当前哔哩哔哩账号"));
    }
    let has_more = data["has_more"].as_bool().ok_or_else(malformed)?;
    let rows = match data.get_mut("medias").map(Value::take) {
        Some(Value::Array(rows)) if !rows.is_empty() || !has_more => rows,
        Some(Value::Null) if !has_more => Vec::new(),
        _ => return Err(malformed()),
    };
    Ok(FavoritePage { rows, has_more })
}

fn favorite_item(row: &Value) -> Option<RemoteItem> {
    if row["type"].as_i64() != Some(2) || row["attr"].as_i64() != Some(0) {
        return None;
    }
    let bvid = [&row["bvid"], &row["bv_id"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|bvid| is_bvid(bvid))?;
    Some(RemoteItem {
        bvid: bvid.to_owned(),
        title: nonempty(&row["title"]).unwrap_or("未命名视频").to_owned(),
        artist: nonempty(&row["upper"]["name"])
            .unwrap_or_default()
            .to_owned(),
        cover_url: cover(&row["cover"]),
        duration_ms: row["duration"]
            .as_i64()
            .unwrap_or_default()
            .max(0)
            .saturating_mul(1_000),
        // `page` from this endpoint counts parts; a favorite refers to the whole video.
        ..RemoteItem::default()
    })
}

fn nonempty(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn collect_favorite_tracks(
    mut fetch_page: impl FnMut(u32) -> Result<FavoritePage, CoreError>,
    mut resolve: impl FnMut(&RemoteItem) -> Result<Option<Track>, CoreError>,
) -> Result<(Vec<Track>, usize), CoreError> {
    let mut page_number = 1u32;
    let mut seen_resources = HashSet::new();
    let mut items = Vec::new();
    let mut skipped = 0;
    loop {
        let FavoritePage { rows, has_more } = fetch_page(page_number)?;
        let mut has_resource_id = false;
        let mut has_new_resource = false;
        for row in rows {
            if let (Some(kind), Some(id)) = (row["type"].as_i64(), row["id"].as_i64())
                && id > 0
            {
                has_resource_id = true;
                if !seen_resources.insert((kind, id)) {
                    continue;
                }
                has_new_resource = true;
            }
            match favorite_item(&row) {
                Some(item) => items.push(item),
                None => skipped += 1,
            }
        }
        if has_more && !has_resource_id {
            return Err(CoreError::Source("哔哩哔哩返回的收藏夹分页不完整"));
        }
        if has_resource_id && !has_new_resource {
            return Err(CoreError::Source("收藏夹分页重复，请刷新后重试"));
        }
        if !has_more {
            break;
        }
        page_number = page_number
            .checked_add(1)
            .ok_or(CoreError::Source("收藏夹页数超出预期"))?;
    }
    let mut tracks = Vec::with_capacity(items.len());
    for item in &items {
        match resolve(item)? {
            Some(track) => tracks.push(track),
            None => skipped += 1,
        }
    }
    Ok((tracks, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: u64 = 72;
    const FOLDER_ID: i64 = 12372;
    const FIRST: &str = "BV1XZ4y1K7FQ";
    const SECOND: &str = "BV1X54y1D7GZ";

    fn resource(id: i64, bvid: &str) -> Value {
        json!({"id": id, "type": 2, "attr": 0, "bvid": bvid, "title": "一首歌", "page": 5,
            "duration": 97, "cover": "//i0.hdslb.com/bfs/song.jpg", "upper": {"name": "UP 主"}})
    }

    fn page(rows: Value, has_more: bool) -> Result<FavoritePage, CoreError> {
        parse_favorite_page(
            json!({"info":{"id": FOLDER_ID, "mid": OWNER}, "medias":rows, "has_more":has_more}),
            FOLDER_ID,
            OWNER,
        )
    }

    fn track(item: &RemoteItem) -> Track {
        Track {
            bvid: item.bvid.clone(),
            cid: 42,
            title: item.title.clone(),
            artist: item.artist.clone(),
            cover_url: item.cover_url.clone(),
            duration_ms: item.duration_ms,
            local_path: None,
        }
    }

    #[test]
    fn folders_include_private_folders_and_allow_empty_list() {
        let folders = parse_folders(
            &json!({"count":1, "list":[{
                "id": FOLDER_ID, "mid": OWNER, "attr": 1, "title": "私密歌单", "media_count": 5
            }]}),
            OWNER,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(folders).unwrap(),
            json!([{
                "id": FOLDER_ID, "title": "私密歌单", "count": 5, "cover_url": ""
            }])
        );
        assert!(
            parse_folders(&json!({"count": 0, "list": null}), OWNER)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn contents_preserve_identity_and_use_default_part() {
        let mut row = resource(17, FIRST);
        row["bv_id"] = row["bvid"].take();
        let item = favorite_item(&row).unwrap();
        assert_eq!(item.bvid, FIRST);
        assert_eq!(item.artist, "UP 主");
        assert_eq!(item.duration_ms, 97_000);
        assert_eq!(item.cover_url, "https://i0.hdslb.com/bfs/song.jpg");
        assert_eq!(item.page, None);
        assert_eq!(item.cid, None);
    }

    #[test]
    fn contents_require_matching_folder_owner_and_usable_pagination() {
        let response = json!({"info":{"id":FOLDER_ID,"mid":11},"medias":[],"has_more":false});
        assert!(matches!(
            parse_favorite_page(response, FOLDER_ID, OWNER),
            Err(CoreError::Permission(_))
        ));
        assert!(page(Value::Null, true).is_err());
        assert!(page(json!([]), true).is_err());
        assert!(page(Value::Null, false).unwrap().rows.is_empty());
    }

    #[test]
    fn whole_folder_keeps_order_and_skips_unavailable_rows() {
        let mut deleted = resource(21, SECOND);
        deleted["attr"] = json!(9);
        let mut audio = resource(22, SECOND);
        audio["type"] = json!(12);
        let (tracks, skipped) = collect_favorite_tracks(
            |pn| match pn {
                1 => page(json!([resource(17, FIRST), deleted, audio]), true),
                2 => page(json!([resource(17, FIRST), resource(23, SECOND)]), false),
                _ => panic!("unexpected extra page"),
            },
            |item| Ok(Some(track(item))),
        )
        .unwrap();
        assert_eq!(
            tracks
                .iter()
                .map(|track| track.bvid.as_str())
                .collect::<Vec<_>>(),
            [FIRST, SECOND]
        );
        assert_eq!(skipped, 2);
    }

    #[test]
    fn whole_folder_rejects_repeated_pages_and_transient_failures() {
        assert!(matches!(
            collect_favorite_tracks(
                |_| page(json!([resource(17, FIRST)]), true),
                |item| Ok(Some(track(item))),
            ),
            Err(CoreError::Source(_))
        ));
        assert!(matches!(
            collect_favorite_tracks(
                |_| page(json!([resource(17, FIRST)]), false),
                |_| Err(CoreError::Network),
            ),
            Err(CoreError::Network)
        ));
    }

    #[test]
    fn whole_folder_rejects_continuation_without_trackable_resources() {
        let result = collect_favorite_tracks(
            |pn| {
                assert_eq!(pn, 1, "an unreadable page must fail before fetching again");
                page(json!([{"title": "已失效", "type": 2, "attr": 9}]), true)
            },
            |_| unreachable!(),
        );
        assert!(matches!(result, Err(CoreError::Source(_))));
    }
}
