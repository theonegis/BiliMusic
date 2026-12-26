use gpui::{AssetSource, RenderImage, SharedString};
use image::Frame;
use std::{
    borrow::Cow,
    io::Read,
    sync::{Arc, OnceLock},
    time::Duration,
};

// Window control glyphs copied from the GTK (Colloid) icon theme so the Linux
// headerbar buttons match the native look. gpui paints SVGs as a single-color
// mask tinted by `text_color`, so only the shape matters; the tint follows the
// app theme just as GTK tints its symbolic icons.
const WINDOW_CONTROL_ICONS: &[(&str, &[u8])] = &[
    (
        "icons/window-controls/window-minimize.svg",
        include_bytes!("../assets/icons/window-controls/window-minimize.svg") as &[u8],
    ),
    (
        "icons/window-controls/window-maximize.svg",
        include_bytes!("../assets/icons/window-controls/window-maximize.svg") as &[u8],
    ),
    (
        "icons/window-controls/window-restore.svg",
        include_bytes!("../assets/icons/window-controls/window-restore.svg") as &[u8],
    ),
    (
        "icons/window-controls/window-close.svg",
        include_bytes!("../assets/icons/window-controls/window-close.svg") as &[u8],
    ),
];

pub(crate) struct Assets;

pub(crate) fn brand_mark(dark: bool) -> Arc<RenderImage> {
    static LIGHT: OnceLock<Arc<RenderImage>> = OnceLock::new();
    static DARK: OnceLock<Arc<RenderImage>> = OnceLock::new();
    let cache = if dark { &DARK } else { &LIGHT };
    Arc::clone(cache.get_or_init(|| {
        let mut mark = image::load_from_memory(include_bytes!(
            "../../mobile/assets/branding/bilimusic-mark.png"
        ))
        .expect("bundled BiliMusic brand mark is a valid PNG")
        .thumbnail(120, 120)
        .into_rgba8();
        for pixel in mark.pixels_mut() {
            // GPUI takes BGRA. On light surfaces, use the brand's dark teal.
            if dark {
                pixel.0.swap(0, 2);
            } else {
                pixel.0[..3].copy_from_slice(&[0x6e, 0x66, 0x0c]);
            }
        }
        Arc::new(RenderImage::new(vec![Frame::new(mark)]))
    }))
}

pub(crate) fn cover_path(url: &str) -> Option<String> {
    let url = reqwest::Url::parse(url).ok()?;
    let host = url.host_str()?;
    let permitted = ["hdslb.com", "biliimg.com"].iter().any(|domain| {
        host == *domain
            || host
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.'))
    });
    if !permitted || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let path = url.as_str().strip_prefix("https://")?;
    Some(format!("bili-cover/{path}"))
}

fn remote_cover(path: &str) -> Option<Vec<u8>> {
    static CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
    const MAX_SIZE: u64 = 4 * 1024 * 1024;
    let client = CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(8))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .ok()
        })
        .as_ref()?;
    let url = format!("https://{path}");
    cover_path(&url)?;
    let response = client.get(url).send().ok()?.error_for_status().ok()?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_SIZE)
    {
        return None;
    }
    let mut bytes = Vec::new();
    response.take(MAX_SIZE + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_SIZE).then_some(bytes)
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if path == "coast.jpg" {
            return Ok(Some(Cow::Borrowed(include_bytes!("../assets/coast.jpg"))));
        }
        if let Some(cover) = path.strip_prefix("bili-cover/") {
            return Ok(remote_cover(cover).map(Cow::Owned));
        }
        if let Some((_, bytes)) = WINDOW_CONTROL_ICONS.iter().find(|(name, _)| *name == path) {
            return Ok(Some(Cow::Borrowed(*bytes)));
        }
        let markup = match path {
            "support/wechat.jpg" => {
                return Ok(Some(Cow::Borrowed(include_bytes!(
                    "../../mobile/assets/support/wechat.jpg"
                ))));
            }
            "support/alipay.jpg" => {
                return Ok(Some(Cow::Borrowed(include_bytes!(
                    "../../mobile/assets/support/alipay.jpg"
                ))));
            }
            "bili/download.svg" => {
                r#"<path d="M12 3v12m-4-4 4 4 4-4M4 17v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3"/>"#
            }
            "bili/broom.svg" => {
                r#"<path d="m10 10 7.5-7.5a1.4 1.4 0 0 1 2 2L12 12M9 9l6 6-3.5 6.5A13 13 0 0 1 2.5 12.5L9 9Zm-2 1.2 6.8 6.8M5.1 17.9l4.7-4.7m-2 7.2 4.6-4.6"/>"#
            }
            "bili/home.svg" => {
                r#"<path d="m3 10 9-7 9 7v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M9 21v-8h6v8"/>"#
            }
            "bili/library.svg" => {
                r#"<rect x="3" y="4" width="4" height="16" rx="1"/><rect x="9" y="4" width="4" height="16" rx="1"/><path d="m15 5 3.7-1 3 15-3.7 1z"/>"#
            }
            "bili/music.svg" => {
                r#"<path d="M9 18V5l12-2v13M9 9l12-2"/><ellipse cx="6" cy="18" rx="3" ry="2"/><ellipse cx="18" cy="16" rx="3" ry="2"/>"#
            }
            "bili/mini.svg" => {
                r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M12 15H8m4 0V9m0 6 5-5"/>"#
            }
            "bili/restore.svg" => {
                r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M11 15v-6h6m0 0-6 6"/>"#
            }
            "bili/pin.svg" => {
                r#"<path d="M16 3 21 8l-2 1-4 4v3l-2 2-7-7 2-2h3l4-4 1-2zm-6 12-6 6"/>"#
            }
            "bili/lyrics.svg" => {
                r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M7 9h10M7 13h10M7 16h6"/>"#
            }
            "bili/play.svg" => r#"<path fill="black" stroke="none" d="m8 5 12 7-12 7z"/>"#,
            "bili/pause.svg" => r#"<path d="M9 6v12M15 6v12" stroke-width="3"/>"#,
            "bili/previous.svg" => {
                r#"<path fill="black" stroke="none" d="m19 5-10 7 10 7z"/><path d="M6 6v12" stroke-width="2.4"/>"#
            }
            "bili/next.svg" => {
                r#"<path fill="black" stroke="none" d="m5 5 10 7-10 7z"/><path d="M18 6v12" stroke-width="2.4"/>"#
            }
            "bili/shuffle.svg" => {
                r#"<path d="M3 6h3c5 0 7 12 12 12h2m-3-3 3 3-3 3M3 18h3c2 0 3-1 4-3m4-6c1-2 2-3 4-3h2m-3-3 3 3-3 3"/>"#
            }
            "bili/play-order.svg" => {
                r#"<path d="M9 5h11M9 12h11M9 19h11M4 4v3M3 11h2l-2 3h2m-2 4h2l-1 1.5L5 21H3"/>"#
            }
            "bili/repeat.svg" => {
                r#"<path d="m17 2 3 3-3 3M4 12V9a4 4 0 0 1 4-4h12M7 22l-3-3 3-3m13-4v3a4 4 0 0 1-4 4H4"/>"#
            }
            "bili/repeat-one.svg" => {
                r#"<path d="m17 2 3 3-3 3M4 12V9a4 4 0 0 1 4-4h12M7 22l-3-3 3-3m13-4v3a4 4 0 0 1-4 4H4m6-8 2-2v6"/>"#
            }
            "bili/volume.svg" => {
                r#"<path d="M3 9h4l5-4v14l-5-4H3zm13 0a4 4 0 0 1 0 6m2-9a8 8 0 0 1 0 12"/>"#
            }
            "bili/queue.svg" => {
                r#"<path d="M3 6h16M3 12h12M3 18h8"/><path fill="black" stroke="none" d="m16 14 5 4-5 4z"/>"#
            }
            "bili/equalizer.svg" => r#"<path d="M6 10v5m4-8v11m4-15v18m4-12v6" stroke-width="2"/>"#,
            "bili/more.svg" => {
                r#"<circle cx="5" cy="12" r="1.4"/><circle cx="12" cy="12" r="1.4"/><circle cx="19" cy="12" r="1.4"/>"#
            }
            "bili/heart.svg" => {
                r#"<path d="M20.8 8.6c0 4.1-8.8 9.7-8.8 9.7s-8.8-5.6-8.8-9.7C3.2 3.9 9 2.7 12 7c3-4.3 8.8-3.1 8.8 1.6Z"/>"#
            }
            "bili/hearted.svg" => {
                r#"<path fill="black" d="M20.8 8.6c0 4.1-8.8 9.7-8.8 9.7s-8.8-5.6-8.8-9.7C3.2 3.9 9 2.7 12 7c3-4.3 8.8-3.1 8.8 1.6Z"/>"#
            }
            _ => return gpui_component_assets::Assets.load(path),
        };
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{markup}</svg>"#
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut items = gpui_component_assets::Assets.list(path)?;
        if matches!(
            path.trim_end_matches('/'),
            "" | "." | "icons" | "icons/window-controls"
        ) {
            items.extend(WINDOW_CONTROL_ICONS.iter().map(|(path, _)| (*path).into()));
        }
        Ok(items)
    }
}
