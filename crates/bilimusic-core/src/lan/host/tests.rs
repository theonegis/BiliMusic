use super::*;
use crate::Engine;

fn call(engine: &Engine, request: Value) -> Value {
    serde_json::from_str(&engine.call(&request.to_string())).unwrap()
}

fn perform(engine: &Engine, request: Value) -> Value {
    let result = call(engine, request);
    assert_eq!(result["ok"], true, "{}", result["error"]);
    result["data"].clone()
}

fn command(engine: &Engine, op: &str) -> Value {
    perform(engine, json!({ "op": op }))
}

fn track(cid: i64) -> Value {
    json!({ "bvid": "BV1xx411c7mD", "cid": cid, "title": format!("Song {cid}"),
            "artist": "Artist", "duration_ms": 10000, "cover_url": "https://i1.hdslb.com/music" })
}

fn local_track() -> Value {
    let path = if cfg!(windows) {
        r"C:\music\private\local.mp3"
    } else {
        "/private/local.mp3"
    };
    json!({ "bvid": "local:sample", "cid": 99, "title": "Offline song",
            "artist": "Artist", "duration_ms": 10000, "cover_url": "", "local_path": path })
}

fn queue_cids(snapshot: &Value) -> Vec<i64> {
    snapshot["queue"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["track"]["cid"].as_i64().unwrap())
        .collect()
}

fn queue_id(snapshot: &Value, cid: i64) -> Value {
    snapshot["queue"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["track"]["cid"] == cid)
        .unwrap()["id"]
        .clone()
}

fn playlist<'a>(snapshot: &'a Value, name: &str) -> &'a Value {
    snapshot["playlists"]
        .as_array()
        .unwrap()
        .iter()
        .find(|list| list["name"] == name)
        .unwrap()
}

fn start(host: &Engine) {
    let settings = perform(host, json!({ "op": "lan_start", "address": "127.0.0.1" }));
    assert_eq!(settings["host"]["running"], true);
}

fn invite(host: &Engine) -> String {
    command(host, "lan_invite")["host"]["pairing_code"]
        .as_str()
        .unwrap()
        .into()
}

fn pair(code: &str) -> Value {
    json!({ "op": "lan_pair", "code": code, "name": "Test phone" })
}

#[test]
fn paired_libraries_merge_and_survive_restarts_without_starting_playback() {
    let home = tempfile::tempdir().unwrap();
    let phone_home = tempfile::tempdir().unwrap();
    let host = Engine::open(home.path()).unwrap();
    let phone = Engine::open(phone_home.path()).unwrap();
    let host_queue = perform(
        &host,
        json!({"op":"replace_queue", "tracks":[track(1), track(2), track(3), local_track()], "position_ms":670}),
    );
    let host_active = host_queue["current_id"].clone();
    perform(&host, json!({"op":"toggle_favorite", "track":track(1)}));
    let list = perform(&host, json!({"op":"create_playlist", "name":"旅行"}));
    let host_list = playlist(&list, "旅行")["id"].clone();
    perform(
        &host,
        json!({"op":"playlist_add", "id":host_list, "track":track(2)}),
    );
    perform(
        &host,
        json!({"op":"playlist_add", "id":host_list, "track":local_track()}),
    );
    perform(&phone, json!({"op":"append", "track":track(4)}));
    perform(&phone, json!({"op":"toggle_favorite", "track":track(4)}));
    perform(&phone, json!({"op":"create_playlist", "name":"空歌单"}));
    let list = perform(&phone, json!({"op":"create_playlist", "name":"旅行"}));
    let phone_list = playlist(&list, "旅行")["id"].clone();
    perform(
        &phone,
        json!({"op":"playlist_add", "id":phone_list, "track":track(3)}),
    );
    start(&host);
    perform(&phone, pair(&invite(&host)));

    let computer = command(&host, "snapshot");
    let mobile = command(&phone, "snapshot");
    assert_eq!(queue_cids(&computer), [1, 2, 3, 99, 4]);
    assert_eq!(queue_cids(&mobile), [1, 2, 3, 4]);
    assert_eq!(computer["current_id"], host_active);
    assert_eq!(computer["position_ms"], 670);
    assert_eq!(mobile["current_id"], Value::Null);
    assert_eq!(playlist(&mobile, "旅行")["id"], phone_list);
    assert_eq!(
        playlist(&mobile, "旅行")["tracks"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        playlist(&mobile, "喜欢")["tracks"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(playlist(&computer, "空歌单")["tracks"], json!([]));
    assert!(!mobile.to_string().contains("local:sample"));

    perform(
        &host,
        json!({"op":"move", "id":queue_id(&computer, 3), "index":0}),
    );
    perform(&host, json!({"op":"toggle_favorite", "track":track(1)}));
    perform(&phone, json!({"op":"remove", "id":queue_id(&mobile, 1)}));
    perform(&phone, json!({"op":"delete_playlist", "id":phone_list}));
    command(&phone, "lan_sync");
    let computer = command(&host, "snapshot");
    let mobile = command(&phone, "snapshot");
    assert_eq!(queue_cids(&mobile), [3, 2, 4]);
    assert_eq!(queue_cids(&computer), [3, 2, 99, 4]);
    assert_eq!(computer["current_id"], host_active);
    assert_eq!(computer["current"]["track"]["cid"], 1);
    assert_eq!(computer["position_ms"], 670);
    assert_eq!(
        playlist(&computer, "旅行")["tracks"],
        json!([local_track()])
    );
    assert!(
        mobile["playlists"]
            .as_array()
            .unwrap()
            .iter()
            .all(|list| list["name"] != "旅行")
    );
    assert_eq!(playlist(&mobile, "喜欢")["tracks"], json!([track(4)]));

    drop(host);
    drop(phone);
    let host = Engine::open(home.path()).unwrap();
    let phone = Engine::open(phone_home.path()).unwrap();
    assert_eq!(command(&host, "lan_status")["host"]["running"], true);
    command(&phone, "lan_sync");
    assert_eq!(queue_cids(&command(&phone, "snapshot")), [3, 2, 4]);
    let reordered = perform(
        &host,
        json!({"op":"move", "id":queue_id(&computer, 3), "index":1}),
    );
    assert_eq!(queue_cids(&reordered), [2, 3, 99, 4]);
    assert_eq!(reordered["current_id"], host_active);
    assert_eq!(reordered["position_ms"], 670);
    perform(&host, json!({"op":"select", "id":queue_id(&computer, 2)}));
    assert_eq!(queue_cids(&command(&host, "snapshot")), [2, 3, 99, 4]);
    command(&phone, "lan_forget");
    assert_eq!(command(&host, "lan_status")["host"]["devices"], json!([]));
    assert_eq!(command(&phone, "lan_status")["computer"], Value::Null);
}

#[test]
fn wrong_pin_expired_replayed_and_revoked_credentials_do_not_synchronize() {
    let home = tempfile::tempdir().unwrap();
    let phone_home = tempfile::tempdir().unwrap();
    let other_home = tempfile::tempdir().unwrap();
    let host = Engine::open(home.path()).unwrap();
    let phone = Engine::open(phone_home.path()).unwrap();
    let other = Engine::open(other_home.path()).unwrap();
    start(&host);
    let code = invite(&host);
    let mut incorrect = Invitation::decode(&code).unwrap();
    incorrect.endpoint.certificate = make_settings(Ipv4Addr::LOCALHOST)
        .unwrap()
        .endpoint
        .certificate;
    let wrong_pin = format!(
        "{PREFIX}{}",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&incorrect).unwrap())
    );
    assert_eq!(call(&phone, pair(&wrong_pin))["ok"], false);
    assert_eq!(command(&host, "lan_status")["host"]["devices"], json!([]));

    let mut invalid_ticket = Invitation::decode(&code).unwrap();
    invalid_ticket.ticket = random_secret(32);
    let wrong_ticket = format!(
        "{PREFIX}{}",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&invalid_ticket).unwrap())
    );
    assert_eq!(call(&phone, pair(&wrong_ticket))["ok"], false);
    {
        let running = host.inner.lan.host.0.lock().unwrap();
        running
            .as_ref()
            .unwrap()
            .0
            .data
            .lock()
            .unwrap()
            .invitation
            .as_mut()
            .unwrap()
            .0 = Instant::now();
    }
    assert_eq!(
        call(&phone, pair(&code))["error"]["message"],
        PAIRING_REJECTED
    );
    let new_code = invite(&host);
    perform(&phone, pair(&new_code));
    assert_eq!(
        call(&other, pair(&new_code))["error"]["message"],
        PAIRING_REJECTED
    );

    let devices = command(&host, "lan_status")["host"]["devices"].clone();
    let device = &devices[0]["id"];
    perform(&host, json!({"op":"lan_forget", "device_id":device}));
    assert_eq!(
        call(&phone, json!({"op":"lan_sync"}))["error"]["code"],
        "lan_unpaired"
    );
    assert_eq!(command(&host, "lan_status")["host"]["devices"], json!([]));
    command(&host, "lan_stop");
    assert_eq!(command(&host, "lan_status")["host"]["running"], false);
}

#[test]
fn oversized_merge_rejects_atomically_and_keeps_invite_usable() {
    let home = tempfile::tempdir().unwrap();
    let phone_home = tempfile::tempdir().unwrap();
    let host = Engine::open(home.path()).unwrap();
    let phone = Engine::open(phone_home.path()).unwrap();
    let big_title = "a".repeat(SHARED_LIBRARY_LIMIT / 2);
    for (engine, cid) in [(&host, 1), (&phone, 2)] {
        let mut track = track(cid);
        track["title"] = json!(big_title);
        perform(engine, json!({"op":"append", "track":track}));
    }
    start(&host);
    let code = invite(&host);
    assert_eq!(call(&phone, pair(&code))["error"]["code"], "lan_size");
    assert_eq!(command(&host, "lan_status")["host"]["devices"], json!([]));
    assert_eq!(queue_cids(&command(&host, "snapshot")), [1]);
    command(&phone, "clear_queue");
    perform(&phone, pair(&code));
    assert_eq!(queue_cids(&command(&phone, "snapshot")), [1]);
}
