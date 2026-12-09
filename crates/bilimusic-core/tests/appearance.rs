use bilimusic_core::{Engine, ThemeAccent, UiLanguage, localize_message};
use serde_json::{Value, json};

fn request(engine: &Engine, request: Value) -> Value {
    serde_json::from_str(&engine.call(&request.to_string())).unwrap()
}

#[test]
fn interface_language_and_font_are_independent_and_persist() {
    let directory = tempfile::tempdir().unwrap();
    let engine = Engine::open(directory.path()).unwrap();
    let initial = request(&engine, json!({"op": "snapshot"}));
    assert_eq!(initial["data"]["ui_language"], "zh_cn");
    assert_eq!(initial["data"]["ui_font"], Value::Null);

    let language = request(&engine, json!({"op": "set_ui_language", "language": "en"}));
    assert_eq!(language["data"]["ui_language"], "en");
    let font = request(&engine, json!({"op": "set_ui_font", "family": "OPPO Sans"}));
    assert_eq!(font["data"]["ui_font"], "OPPO Sans");
    assert_eq!(font["data"]["ui_language"], "en");
    let invalid = request(&engine, json!({"op": "set_ui_font", "family": ""}));
    assert_eq!(invalid["error"]["code"], "invalid_input");
    assert_eq!(invalid["error"]["message"], "Invalid interface font name.");
    drop(engine);

    let reopened = Engine::open(directory.path()).unwrap();
    let restored = request(&reopened, json!({"op": "snapshot"}));
    assert_eq!(restored["data"]["ui_language"], "en");
    assert_eq!(restored["data"]["ui_font"], "OPPO Sans");
    let reset = request(&reopened, json!({"op": "set_ui_font", "family": null}));
    assert_eq!(reset["data"]["ui_language"], "en");
    assert_eq!(reset["data"]["ui_font"], Value::Null);
    let chinese = request(
        &reopened,
        json!({"op": "set_ui_language", "language": "zh_cn"}),
    );
    assert_eq!(chinese["data"]["ui_language"], "zh_cn");
    assert_eq!(
        request(&reopened, json!({"op": "set_ui_font", "family": ""}))["error"]["message"],
        "界面字体名称无效"
    );
}

#[test]
fn theme_choices_keep_stable_saved_ids_and_use_aurora_swatches() {
    assert_eq!(
        ThemeAccent::ALL.map(ThemeAccent::rgb),
        [
            0xdf5d68, 0xeb8c43, 0xd9a91c, 0x49a86e, 0x087977, 0x4e86d8, 0x706bdd, 0x9a67cd,
            0x112831
        ]
    );
    assert_eq!(
        ThemeAccent::ALL.map(ThemeAccent::label),
        [
            "红色",
            "橙色",
            "黄色",
            "绿色",
            "青色",
            "蓝色",
            "紫色",
            "紫罗兰",
            "黑色"
        ]
    );
    assert_eq!(
        serde_json::to_value(ThemeAccent::Black).unwrap(),
        json!("black")
    );
    assert_eq!(
        localize_message("曲目信息无效", UiLanguage::En),
        "Invalid track information."
    );
    assert_eq!(
        localize_message("Invalid track information.", UiLanguage::ZhCn),
        "曲目信息无效"
    );
}
