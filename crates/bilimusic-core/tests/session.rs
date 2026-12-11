use bilimusic_core::Engine;
use serde_json::{Value, json};
use tempfile::tempdir;

fn call(engine: &Engine, request: Value) -> Value {
    let response: Value = serde_json::from_str(&engine.call(&request.to_string())).unwrap();
    assert_eq!(response["ok"], true, "{response}");
    response["data"].clone()
}

fn track(cid: i64) -> Value {
    json!({
        "bvid": "BV1GJ411x7h7", "cid": cid, "title": format!("分段 {cid}"),
        "artist": "示例", "cover_url": "", "duration_ms": 30_000
    })
}

#[test]
fn playing_a_search_result_preserves_the_saved_queue_and_resumes_its_order() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    for cid in [1, 2, 3] {
        call(&engine, json!({"op":"append","track":track(cid)}));
    }
    let original = call(&engine, json!({"op":"snapshot"}))["queue"].clone();
    call(&engine, json!({"op":"select","id":original[0]["id"]}));
    let playing = call(&engine, json!({"op":"play_now","track":track(4)}));
    assert_eq!(playing["queue"], original);
    assert_eq!(playing["current"]["track"]["cid"], 4);
    assert_eq!(playing["next_list_id"], original[1]["id"]);
    let id = &playing["current_id"];
    call(
        &engine,
        json!({"op":"progress","id":id,"position_ms":4_321}),
    );
    assert_eq!(
        call(&engine, json!({"op":"play_now","track":track(4)}))["position_ms"],
        4_321
    );
    drop(engine);

    let engine = Engine::open(dir.path()).unwrap();
    let restored = call(&engine, json!({"op":"snapshot"}));
    assert_eq!(restored["queue"], original);
    assert_eq!(restored["current_id"], *id);
    assert_eq!(restored["position_ms"], 4_321);
    let added = call(&engine, json!({"op":"append","track":track(4)}));
    assert_eq!(added["current_id"], *id);
    assert_eq!(added["queue"][3]["track"]["cid"], 4);
    let duplicate = call(&engine, json!({"op":"append","track":track(4)}));
    assert_eq!(duplicate, added);
    let next = call(&engine, json!({"op":"next","natural":true}));
    assert_eq!(next["current_id"], original[1]["id"]);
    assert_eq!(next["queue"], added["queue"]);
    let selected = call(&engine, json!({"op":"play_now","track":track(3)}));
    assert_eq!(selected["current_id"], original[2]["id"]);
    assert_eq!(selected["queue"], added["queue"]);
}

#[test]
fn playing_with_an_empty_list_waits_for_manual_additions() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    let state = call(&engine, json!({"op":"play_now","track":track(4)}));
    assert_eq!(state["queue"], json!([]));
    assert_eq!(state["current"]["track"]["cid"], 4);
    call(&engine, json!({"op":"append","track":track(1)}));
    let listed = call(&engine, json!({"op":"append","track":track(2)}));
    assert_eq!(listed["queue"].as_array().unwrap().len(), 2);
    assert_eq!(listed["current_id"], state["current_id"]);
    let next = call(&engine, json!({"op":"next","natural":true}));
    assert_eq!(next["current"]["track"]["cid"], 1);
}

#[test]
fn theme_accent_defaults_for_old_libraries_and_persists_independently() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    call(&engine, json!({"op":"set_theme","theme":"dark"}));
    drop(engine);
    let db = rusqlite::Connection::open(dir.path().join("library.sqlite3")).unwrap();
    db.execute(
        "UPDATE library_state SET content=json_remove(content, '$.theme_accent')",
        [],
    )
    .unwrap();
    drop(db);

    let engine = Engine::open(dir.path()).unwrap();
    let legacy = call(&engine, json!({"op":"snapshot"}));
    assert_eq!(legacy["theme"], "dark");
    assert_eq!(legacy["theme_accent"], "cyan");
    let chosen = call(&engine, json!({"op":"set_theme_accent","accent":"violet"}));
    assert_eq!(chosen["theme"], "dark");
    assert_eq!(chosen["theme_accent"], "violet");
    call(&engine, json!({"op":"set_theme","theme":"light"}));
    drop(engine);

    let engine = Engine::open(dir.path()).unwrap();
    let restored = call(&engine, json!({"op":"snapshot"}));
    assert_eq!(restored["theme"], "light");
    assert_eq!(restored["theme_accent"], "violet");
}

#[test]
fn account_queue_updates_resume_and_append_atomically() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    for op in [
        "remote_favorite_folders",
        "remote_watch_later",
        "remote_history",
    ] {
        let guest: Value =
            serde_json::from_str(&engine.call(&json!({"op":op}).to_string())).unwrap();
        assert_eq!(guest["error"]["code"], "account_required");
    }
    let fixture = json!({
        "account": {"uid": 1, "name": "测试账号"},
        "cookies": {"SESSDATA": "fixture", "DedeUserID": "1"},
    });
    engine.restore_account(&fixture.to_string()).unwrap();
    let state = call(
        &engine,
        json!({
            "op":"replace_queue", "tracks":[track(2)], "position_ms":12_000, "revision":1,
        }),
    );
    let current = state["current_id"].clone();
    let state = call(
        &engine,
        json!({"op":"append_tracks","tracks":[track(4),track(3)],"revision":1}),
    );
    assert_eq!(state["current_id"], current);
    assert_eq!(state["position_ms"], 12_000);
    assert_eq!(state["queue"][1]["track"]["cid"], 4);
    assert_eq!(state["queue"][2]["track"]["cid"], 3);

    let invalid_batch = json!({"op":"append_tracks","tracks":[track(5),track(0)],"revision":1});
    let rejected: Value = serde_json::from_str(&engine.call(&invalid_batch.to_string())).unwrap();
    assert_eq!(rejected["error"]["code"], "invalid_input");
    engine.restore_account(&fixture.to_string()).unwrap();
    let stale = json!({"op":"append_tracks","tracks":[track(5)],"revision":1});
    let rejected: Value = serde_json::from_str(&engine.call(&stale.to_string())).unwrap();
    assert_eq!(rejected["error"]["code"], "account_required");
    assert_eq!(call(&engine, json!({"op":"snapshot"})), state);
}

#[test]
fn opening_an_old_queue_deduplicates_tracks_and_restores_current_position() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    call(
        &engine,
        json!({"op":"replace_queue","tracks":[track(1),track(2)]}),
    );
    drop(engine);

    let path = dir.path().join("library.sqlite3");
    let db = rusqlite::Connection::open(&path).unwrap();
    let stored: String = db
        .query_row("SELECT content FROM library_state", [], |row| row.get(0))
        .unwrap();
    let mut stored: Value = serde_json::from_str(&stored).unwrap();
    let current = 91;
    let queue = stored["queue"].as_array_mut().unwrap();
    let mut duplicate = queue[0].clone();
    duplicate["id"] = json!(current);
    queue.insert(1, duplicate);
    stored["current_id"] = json!(current);
    stored["next_id"] = json!(92);
    db.execute(
        "UPDATE library_state SET content = ?1, position_ms = 12345",
        [stored.to_string()],
    )
    .unwrap();

    let reopened = Engine::open(dir.path()).unwrap();
    let state = call(&reopened, json!({"op":"snapshot"}));
    assert_eq!(state["queue"].as_array().unwrap().len(), 2);
    assert_eq!(state["queue"][0]["id"], current);
    assert_eq!(state["queue"][1]["track"]["cid"], 2);
    assert_eq!(state["current_id"], current);
    assert_eq!(state["position_ms"], 12_345);
    let rows: i64 = db
        .query_row(
            "SELECT json_array_length(content, '$.queue') FROM library_state",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rows, 2);
}

#[test]
fn replacing_a_queue_keeps_distinct_segments_and_selects_the_requested_song() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    let mut same_title = track(2);
    same_title["title"] = track(1)["title"].clone();
    let state = call(
        &engine,
        json!({"op":"replace_queue","tracks":[track(1),same_title,track(1)],"index":2}),
    );
    assert_eq!(state["queue"].as_array().unwrap().len(), 2);
    assert_eq!(state["queue"][0]["id"], state["current_id"]);
    assert_eq!(state["queue"][1]["track"]["cid"], 2);
}

#[test]
fn playlist_deduplicates_parts_and_shuffle_follows_played_order() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    let state = call(&engine, json!({"op":"create_playlist","name":" 夜航 "}));
    let id = state["playlists"][1]["id"].as_i64().unwrap();
    call(
        &engine,
        json!({"op":"playlist_add","id":id,"track":track(1)}),
    );
    call(
        &engine,
        json!({"op":"playlist_add","id":id,"track":track(1)}),
    );
    let state = call(
        &engine,
        json!({"op":"playlist_add","id":id,"track":track(2)}),
    );
    assert_eq!(state["playlists"][1]["tracks"].as_array().unwrap().len(), 2);

    let state = call(
        &engine,
        json!({"op":"replace_queue","tracks":[track(1),track(2),track(3)]}),
    );
    let first = state["current_id"].as_i64().unwrap();
    call(&engine, json!({"op":"set_mode","mode":"shuffle"}));
    let second = call(&engine, json!({"op":"next"}))["current_id"]
        .as_i64()
        .unwrap();
    let third = call(&engine, json!({"op":"next"}))["current_id"]
        .as_i64()
        .unwrap();
    assert_ne!(first, second);
    assert_ne!(first, third);
    assert_ne!(second, third);
    assert_eq!(
        call(&engine, json!({"op":"previous"}))["current_id"],
        second
    );
    assert_eq!(call(&engine, json!({"op":"next"}))["current_id"], third);
}

#[test]
fn natural_completion_and_repeat_modes_have_distinct_transitions() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    let state = call(
        &engine,
        json!({"op":"replace_queue","tracks":[track(1),track(2)]}),
    );
    let first = state["queue"][0]["id"].as_i64().unwrap();
    let second = state["queue"][1]["id"].as_i64().unwrap();
    call(&engine, json!({"op":"set_mode","mode":"repeat_one"}));
    assert_eq!(
        call(&engine, json!({"op":"next","natural":true}))["current_id"],
        first
    );
    assert_eq!(
        call(&engine, json!({"op":"next","natural":false}))["current_id"],
        second
    );
    call(&engine, json!({"op":"set_mode","mode":"repeat_all"}));
    assert_eq!(
        call(&engine, json!({"op":"next","natural":true}))["current_id"],
        first
    );
    call(&engine, json!({"op":"select","id":second}));
    call(&engine, json!({"op":"set_mode","mode":"order"}));
    let finished = call(&engine, json!({"op":"next","natural":true}));
    assert!(finished["current_id"].is_null());
    assert_eq!(finished["queue"].as_array().unwrap().len(), 2);
}

#[test]
fn unavailable_tracks_stop_without_repeating_or_losing_the_last_position() {
    for mode in ["order", "repeat_one", "repeat_all", "shuffle"] {
        let dir = tempdir().unwrap();
        let engine = Engine::open(dir.path()).unwrap();
        let initial = call(
            &engine,
            json!({"op":"replace_queue","tracks":[track(1),track(2),track(3)]}),
        );
        call(&engine, json!({"op":"set_mode","mode":mode}));
        let mut id = initial["current_id"].as_i64().unwrap();
        let mut failed = vec![];
        for _ in 0..2 {
            failed.push(id);
            let next = call(
                &engine,
                json!({"op":"skip_unavailable","id":id,"failed_ids":failed}),
            );
            id = next["current_id"].as_i64().unwrap();
            assert!(!failed.contains(&id), "{mode}");
            assert_eq!(next["queue"], initial["queue"]);
        }
        call(
            &engine,
            json!({"op":"progress","id":id,"position_ms":4_321}),
        );
        failed.push(id);
        let stopped = call(
            &engine,
            json!({"op":"skip_unavailable","id":id,"failed_ids":failed}),
        );
        assert_eq!(stopped["current_id"], id);
        assert_eq!(stopped["position_ms"], 4_321);
        assert_eq!(stopped["queue"], initial["queue"]);
        let stale = call(
            &engine,
            json!({"op":"skip_unavailable","id":failed[0],"failed_ids":[failed[0]]}),
        );
        assert_eq!(stale, stopped);
    }
}

#[test]
fn an_unavailable_temporary_track_continues_through_its_group_then_the_saved_queue() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    let original = call(
        &engine,
        json!({"op":"replace_queue","tracks":[track(1),track(2)]}),
    );
    let group = call(
        &engine,
        json!({"op":"play_group","tracks":[track(3),track(4)]}),
    );
    let first = &group["current_id"];
    let next = call(
        &engine,
        json!({"op":"skip_unavailable","id":first,"failed_ids":[first]}),
    );
    assert_eq!(next["current"]["track"]["cid"], 4);
    let second = &next["current_id"];
    let resumed = call(
        &engine,
        json!({"op":"skip_unavailable","id":second,"failed_ids":[first,second]}),
    );
    assert_eq!(resumed["current_id"], original["queue"][1]["id"]);
    assert_eq!(resumed["queue"], original["queue"]);
}

#[test]
fn play_next_precedes_random_shuffle_selection() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    call(
        &engine,
        json!({"op":"replace_queue","tracks":[track(1),track(2),track(3)]}),
    );
    call(&engine, json!({"op":"set_mode","mode":"shuffle"}));
    call(&engine, json!({"op":"play_next","track":track(4)}));
    let state = call(&engine, json!({"op":"play_next","track":track(5)}));
    let fourth = state["queue"][2]["id"].clone();
    let fifth = state["queue"][1]["id"].clone();
    assert_eq!(call(&engine, json!({"op":"next"}))["current_id"], fifth);
    assert_eq!(call(&engine, json!({"op":"next"}))["current_id"], fourth);
}

#[test]
fn concurrently_open_connections_do_not_lose_queue_changes() {
    let dir = tempdir().unwrap();
    let first = Engine::open(dir.path()).unwrap();
    let other = Engine::open(dir.path()).unwrap();
    let worker = std::thread::spawn(move || {
        for part in 1..=20 {
            call(&other, json!({"op":"append","track":track(part)}));
        }
    });
    for part in 21..=40 {
        call(&first, json!({"op":"append","track":track(part)}));
    }
    worker.join().unwrap();
    let state = call(&first, json!({"op":"snapshot"}));
    let ids: std::collections::HashSet<_> = state["queue"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids.len(), 40);
}
