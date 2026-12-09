use bilimusic_core::Engine;
use serde_json::{Value, json};
use tempfile::tempdir;

#[test]
#[ignore = "requires network access to public Bilibili APIs"]
fn searches_resolves_a_part_and_reads_a_playable_audio_header() {
    let dir = tempdir().unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    let request = |query: Value| {
        let response: Value = serde_json::from_str(&engine.call(&query.to_string())).unwrap();
        assert_eq!(response["ok"], true, "{query}: {}", response["error"]);
        response["data"].clone()
    };

    let matches = request(json!({"op":"search", "query":"纯音乐"}));
    assert!(!matches["videos"].as_array().unwrap().is_empty());

    let detail = request(json!({
        "op": "detail", "input": "https://www.bilibili.com/video/BV1GJ411x7h7/?p=1"
    }));
    let track = detail["tracks"][detail["selected_index"].as_u64().unwrap() as usize].clone();
    assert_eq!(track["bvid"], "BV1GJ411x7h7");
    assert!(track["cid"].as_i64().unwrap() > 0);

    let stream = request(json!({"op":"stream","track":track}));
    assert_eq!(stream["mime"], "audio/mp4");
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .unwrap();
    let mut ranged = client
        .get(stream["url"].as_str().unwrap())
        .header("range", "bytes=0-31");
    for (header, value) in stream["headers"].as_object().unwrap() {
        ranged = ranged.header(header, value.as_str().unwrap());
    }
    let mut response = ranged.send().expect("receive CDN response");
    assert_eq!(response.status(), reqwest::StatusCode::PARTIAL_CONTENT);
    let mut header = [0; 12];
    std::io::Read::read_exact(&mut response, &mut header).unwrap();
    assert_eq!(&header[4..8], b"ftyp");
}
#[test]
#[ignore = "requires network access to the public Bilibili Passport API"]
fn starts_polls_and_cancels_a_guest_qr_challenge() {
    let library = tempfile::tempdir().expect("test music library");
    let engine = bilimusic_core::Engine::open(library.path()).expect("new guest session");
    let call = |request: serde_json::Value| {
        let result: serde_json::Value =
            serde_json::from_str(&engine.call(&request.to_string())).unwrap();
        assert_eq!(
            result["ok"], true,
            "Bilibili command error: {}",
            result["error"]
        );
        result["data"].clone()
    };
    assert_eq!(
        call(serde_json::json!({"op":"auth_status"}))["status"],
        "guest"
    );
    let challenge = call(serde_json::json!({"op":"auth_start"}));
    let rows = challenge["modules"].as_array().expect("QR modules");
    assert!(rows.len() >= 21);
    assert!(rows.iter().all(|row| row.as_str().is_some_and(|bits| {
        bits.len() == rows.len() && bits.bytes().all(|bit| matches!(bit, b'0' | b'1'))
    })));
    let id = challenge["attempt_id"]
        .as_str()
        .expect("attempt identifier");
    assert_eq!(
        call(serde_json::json!({"op":"auth_poll","attempt_id":id}))["status"],
        "waiting"
    );
    call(serde_json::json!({"op":"auth_cancel","attempt_id":id}));
    assert_eq!(
        call(serde_json::json!({"op":"auth_poll","attempt_id":id}))["status"],
        "cancelled"
    );
    assert!(engine.export_account().unwrap().is_none());
}
