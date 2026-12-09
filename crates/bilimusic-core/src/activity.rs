use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::CoreError;
use crate::model::is_bvid;
use crate::provider::{Bilibili, cover};
use crate::remote_library::{LibrarySession, RemoteItem};

#[derive(Deserialize, PartialEq, Serialize)]
struct HistoryCursor {
    max: u64,
    view_at: u64,
    business: String,
}

impl HistoryCursor {
    fn valid(&self) -> bool {
        self.max > 0
            && self.view_at > 0
            && matches!(
                self.business.as_str(),
                "archive" | "pgc" | "live" | "article" | "article-list"
            )
    }
}

impl Bilibili {
    pub(crate) fn remote_watch_later(
        &self,
        session: &LibrarySession,
        cursor: Option<Value>,
    ) -> Result<Value, CoreError> {
        if cursor.is_some() {
            return Err(CoreError::Invalid("稍后再看列表无需翻页"));
        }
        // The full-list endpoint returns all entries without page parameters.
        let data = self.library_json(session, "/x/v2/history/toview", &[])?;
        watch_later_page(&data, session.uid)
    }

    pub(crate) fn remote_history(
        &self,
        session: &LibrarySession,
        cursor: Option<Value>,
    ) -> Result<Value, CoreError> {
        let previous = cursor
            .map(|cursor| {
                serde_json::from_value::<HistoryCursor>(cursor)
                    .ok()
                    .filter(HistoryCursor::valid)
                    .ok_or(CoreError::Invalid("历史记录分页位置无效"))
            })
            .transpose()?;
        let mut query = vec![("type", "archive".into()), ("ps", "30".into())];
        if let Some(cursor) = &previous {
            query.extend([
                ("max", cursor.max.to_string()),
                ("view_at", cursor.view_at.to_string()),
                ("business", cursor.business.clone()),
            ]);
        }
        let data = self.library_json(session, "/x/web-interface/history/cursor", &query)?;
        history_page(&data, previous.as_ref(), session.uid)
    }
}

fn watch_later_page(data: &Value, uid: u64) -> Result<Value, CoreError> {
    let list = activity_list(data)?;
    let items: Vec<_> = list.iter().filter_map(watch_later_item).collect();
    let truncated = data["count"]
        .as_u64()
        .is_some_and(|count| count > list.len() as u64);
    Ok(json!({"uid": uid, "items": items, "next_cursor": null, "truncated": truncated}))
}

fn history_page(
    data: &Value,
    previous: Option<&HistoryCursor>,
    uid: u64,
) -> Result<Value, CoreError> {
    let list = activity_list(data)?;
    let items: Vec<_> = list.iter().filter_map(history_item).collect();
    let next_cursor = if list.is_empty() || data["has_more"].as_bool() == Some(false) {
        None
    } else {
        serde_json::from_value::<HistoryCursor>(data["cursor"].clone())
            .ok()
            .filter(HistoryCursor::valid)
            .filter(|next| {
                previous.is_none_or(|previous| next != previous && next.view_at <= previous.view_at)
            })
    };
    Ok(json!({"uid": uid, "items": items, "next_cursor": next_cursor}))
}

fn activity_list(data: &Value) -> Result<&[Value], CoreError> {
    match data.get("list") {
        Some(Value::Array(list)) => Ok(list),
        Some(Value::Null) => Ok(&[]),
        None if data["count"].as_u64() == Some(0) => Ok(&[]),
        _ => Err(CoreError::Source("哔哩哔哩返回的列表格式异常")),
    }
}

fn watch_later_item(item: &Value) -> Option<RemoteItem> {
    let bvid = item["bvid"].as_str().filter(|value| is_bvid(value))?;
    if item["is_pgc"].as_bool() == Some(true)
        || item["state"].as_i64().is_some_and(|state| state < 0)
    {
        return None;
    }
    let part = &item["page"];
    let part_cid = content_id(&part["cid"]);
    let cid = content_id(&item["cid"]).or(part_cid);
    let matching_part = (cid == part_cid).then_some(part);
    Some(RemoteItem {
        bvid: bvid.to_owned(),
        title: activity_text(&item["title"]).to_owned(),
        artist: activity_text(&item["owner"]["name"]).to_owned(),
        cover_url: cover(&item["pic"]),
        duration_ms: milliseconds(
            matching_part
                .map(|part| &part["duration"])
                .filter(|duration| duration.as_i64().is_some_and(|value| value > 0))
                .unwrap_or(&item["duration"]),
        ),
        cid,
        page: matching_part.and_then(|part| part_number(&part["page"])),
        position_ms: milliseconds(&item["progress"]),
    })
}

fn history_item(item: &Value) -> Option<RemoteItem> {
    let history = &item["history"];
    if history["business"].as_str() != Some("archive") {
        return None;
    }
    let bvid = history["bvid"].as_str().filter(|value| is_bvid(value))?;
    Some(RemoteItem {
        bvid: bvid.to_owned(),
        title: activity_text(&item["title"]).to_owned(),
        artist: activity_text(&item["author_name"]).to_owned(),
        cover_url: cover(&item["cover"]),
        duration_ms: milliseconds(&item["duration"]),
        cid: content_id(&history["cid"]),
        page: part_number(&history["page"]),
        position_ms: milliseconds(&item["progress"]),
    })
}

fn content_id(value: &Value) -> Option<i64> {
    value.as_i64().filter(|id| *id > 0)
}

fn part_number(value: &Value) -> Option<u32> {
    u32::try_from(value.as_u64()?).ok().filter(|page| *page > 0)
}

fn milliseconds(value: &Value) -> i64 {
    value
        .as_i64()
        .unwrap_or_default()
        .max(0)
        .saturating_mul(1_000)
}

fn activity_text(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_the_watched_part_and_progress() {
        let data = json!({
            "cursor": {"max": 42, "view_at": 1_700_000_000, "business": "archive", "ps": 30},
            "list": [
                {
                    "title": "合辑", "author_name": "演奏者", "cover": "//i0.hdslb.com/cover.jpg",
                    "history": {"bvid": "BV1xx411c7mD", "business": "archive", "cid": 902, "page": 2},
                    "duration": 180, "progress": 37
                },
                {
                    "title": "已听完", "history": {"bvid": "BV1NK41157EF", "business": "archive", "cid": 33},
                    "duration": 100, "progress": -1
                },
                {"title": "直播", "history": {"bvid": "BV1NK41157EF", "business": "live"}},
                {"title": "缺少稿件", "history": {"business": "archive"}}
            ]
        });
        let page = history_page(&data, None, 7).unwrap();
        assert_eq!(page["uid"], 7);
        assert_eq!(page["items"].as_array().unwrap().len(), 2);
        assert_eq!(page["items"][0]["title"], "合辑");
        assert_eq!(page["items"][0]["artist"], "演奏者");
        assert_eq!(
            page["items"][0]["cover_url"],
            "https://i0.hdslb.com/cover.jpg"
        );
        assert_eq!(page["items"][0]["cid"], 902);
        assert_eq!(page["items"][0]["page"], 2);
        assert_eq!(page["items"][0]["position_ms"], 37_000);
        assert_eq!(page["items"][0]["duration_ms"], 180_000);
        assert_eq!(page["items"][1]["position_ms"], 0);
    }

    #[test]
    fn history_cursor_follows_even_an_unplayable_page_and_stops_on_repeat() {
        let data = json!({
            "cursor": {"max": 42, "view_at": 1_700_000_000, "business": "pgc", "ps": 30},
            "list": [{"title": "剧集", "history": {"business": "pgc"}}]
        });
        let first = history_page(&data, None, 7).unwrap();
        assert_eq!(first["items"], json!([]));
        assert_eq!(
            first["next_cursor"],
            json!({"max": 42, "view_at": 1_700_000_000, "business": "pgc"})
        );
        let previous = serde_json::from_value(first["next_cursor"].clone()).unwrap();
        assert_eq!(
            history_page(&data, Some(&previous), 7).unwrap()["next_cursor"],
            Value::Null
        );
        assert_eq!(
            history_page(&json!({"list": []}), None, 7).unwrap()["next_cursor"],
            Value::Null
        );
    }

    #[test]
    fn watch_later_preserves_list_order_and_part_details() {
        let data = json!({"count": 4, "list": [
            {
                "bvid": "BV1Yz411B7n3", "title": "稍后第一首", "state": 0,
                "cid": 1234, "duration": 240, "progress": 16,
                "page": {"cid": 1234, "page": 3, "duration": 105},
                "pic": "http://i0.hdslb.com/bfs/archive/cover.jpg", "owner": {"name": "创作者"}
            },
            {"bvid": "BV1NK41157EF", "title": "稍后第二首", "state": 0, "duration": 50},
            {"bvid": "BV1xx411c7mD", "title": "失效视频", "state": -404},
            {"bvid": "BV1xx411c7mD", "title": "剧集", "is_pgc": true}
        ]});
        let page = watch_later_page(&data, 7).unwrap();
        assert_eq!(page["items"].as_array().unwrap().len(), 2);
        assert_eq!(page["items"][0]["title"], "稍后第一首");
        assert_eq!(page["items"][0]["cid"], 1234);
        assert_eq!(page["items"][0]["page"], 3);
        assert_eq!(page["items"][0]["duration_ms"], 105_000);
        assert_eq!(page["items"][0]["position_ms"], 16_000);
        assert_eq!(page["items"][0]["artist"], "创作者");
        assert_eq!(
            page["items"][0]["cover_url"],
            "https://i0.hdslb.com/bfs/archive/cover.jpg"
        );
        assert_eq!(page["items"][1]["title"], "稍后第二首");
        assert_eq!(page["next_cursor"], Value::Null);
    }

    #[test]
    fn activity_distinguishes_invalid_list_from_empty_list() {
        assert!(watch_later_page(&json!({"list": {}}), 7).is_err());
        assert_eq!(
            watch_later_page(&json!({"count": 0, "list": null}), 7).unwrap()["items"],
            json!([])
        );
        assert!(history_page(&json!({"list": "unexpected"}), None, 7).is_err());
    }
}
