// objc 0.2's macros still test the legacy cargo-clippy feature.
#![cfg_attr(target_os = "macos", allow(unexpected_cfgs))]

use super::*;
use gpui::{DisplayId, FocusHandle};

const SIZE: gpui::Size<gpui::Pixels> = size(px(340.), px(156.));

#[derive(Clone, Copy)]
struct Placement {
    bounds: WindowBounds,
    display: Option<DisplayId>,
}

impl Placement {
    fn capture(window: &Window, cx: &App) -> Self {
        Self {
            bounds: window.window_bounds(),
            display: window.display(cx).map(|display| display.id()),
        }
    }

    fn on_present_display(self, cx: &App) -> bool {
        self.display
            .is_none_or(|id| cx.displays().iter().any(|display| display.id() == id))
    }
}

#[derive(Default)]
pub(super) struct Mini {
    normal: Option<Placement>,
    compact: Option<Placement>,
    pub focus: Option<FocusHandle>,
    pub hover: bool,
    pub pinned: bool,
    switching: bool,
}

impl Mini {
    pub fn active(&self) -> bool {
        self.normal.is_some()
    }
}

impl Player {
    pub(super) fn switch_mini(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mini.switching {
            return;
        }
        if self.video.enabled {
            self.set_video(false, cx);
        }
        self.mini.switching = true;
        let player = cx.entity();
        // GPUI draws during open_window. The Player must be back in the App
        // before the replacement Root draws it for the first time.
        window.defer(cx, move |window, cx| {
            let current = Placement::capture(window, cx);
            let (previous_normal, options) = player.update(cx, |player, cx| {
                let previous_normal = player.mini.normal;
                player.mini.hover = false;
                let mut options = if let Some(normal) = previous_normal {
                    player.mini.compact = Some(current);
                    player.mini.normal = None;
                    normal_options(
                        normal
                            .on_present_display(cx)
                            .then_some(normal.bounds)
                            .unwrap_or_else(|| {
                                WindowBounds::centered(size(px(1280.), px(806.)), cx)
                            }),
                    )
                } else {
                    player.mini.normal = Some(current);
                    player.refresh_lyrics();
                    compact_options(
                        player
                            .mini
                            .compact
                            .filter(|saved| saved.on_present_display(cx)),
                        cx,
                    )
                };
                // GPUI Wayland controls placement through the compositor.
                // Backends with a display hint can restore the original monitor.
                if let Some(normal) = previous_normal.filter(|normal| normal.on_present_display(cx))
                {
                    options.display_id = normal.display;
                }
                (previous_normal, options)
            });
            let compact = previous_normal.is_none();
            let view = player.clone();
            let result = cx.open_window(options, move |replacement, cx| {
                attach_window(&view, replacement, cx);
                if compact {
                    configure_hover(replacement);
                    view.update(cx, |player, cx| {
                        if player.mini.pinned && !set_topmost(replacement, true) {
                            player.mini.pinned = false;
                            player.fail("系统未能恢复迷你播放器置顶。", false, cx);
                        }
                    });
                }
                cx.new(|cx| Root::new(view, replacement, cx))
            });

            player.update(cx, |player, cx| {
                player.mini.switching = false;
                if result.is_err() {
                    player.mini.normal = previous_normal;
                    player.fail("无法切换播放器窗口。", false, cx);
                }
            });
            if let Ok(replacement) = result {
                window.remove_window();
                let _ = replacement.update(cx, |_, replacement, cx| {
                    if cfg!(target_os = "macos") {
                        cx.activate(true);
                    }
                    replacement.activate_window();
                });
            }
        });
    }

    pub(super) fn toggle_mini_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mini.active() || !supports_pin() {
            return;
        }
        let next = !self.mini.pinned;
        if set_topmost(window, next) {
            self.mini.pinned = next;
            cx.notify();
        } else {
            self.fail("系统未能更改迷你播放器置顶状态。", false, cx);
        }
    }
}

pub(super) fn attach_window(player: &Entity<Player>, window: &mut Window, cx: &mut App) {
    player.update(cx, |player, cx| player.bind_window(window, cx));
    let handle = player.downgrade();
    window.on_window_should_close(cx, move |window, cx| {
        handle
            .update(cx, |player, cx| {
                if player.mini.active() {
                    player.switch_mini(window, cx);
                    false
                } else {
                    player.flush(true);
                    true
                }
            })
            .unwrap_or(true)
    });
}

fn compact_options(saved: Option<Placement>, cx: &App) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        window_background: gpui::WindowBackgroundAppearance::Opaque,
        window_bounds: Some(saved.map_or_else(
            || WindowBounds::centered(SIZE, cx),
            |placement| placement.bounds,
        )),
        display_id: saved.and_then(|placement| placement.display),
        is_resizable: false,
        window_min_size: Some(SIZE),
        #[cfg(target_os = "linux")]
        app_id: Some("BiliMusic".into()),
        #[cfg(target_os = "linux")]
        window_decorations: Some(gpui::WindowDecorations::Client),
        ..Default::default()
    }
}

pub(super) fn supports_pin() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

#[cfg(target_os = "macos")]
pub(super) fn appkit_window(window: &Window) -> Option<*mut objc::runtime::Object> {
    use objc::{msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    let view = handle.ns_view.as_ptr().cast::<objc::runtime::Object>();
    // GPUI owns the NSView throughout this synchronous main-thread call.
    let window: *mut objc::runtime::Object = unsafe { msg_send![view, window] };
    (!window.is_null()).then_some(window)
}

#[cfg(target_os = "macos")]
fn configure_hover(window: &Window) {
    use objc::runtime::Object;
    use objc::{class, msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    let view = handle.ns_view.as_ptr().cast::<Object>();

    // The AppKit rectangle is four CGFloats on the GPUI-supported 64-bit Macs.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }
    let rect = Rect {
        x: 0.,
        y: 0.,
        width: 0.,
        height: 0.,
    };
    let options = 0x01_usize | 0x02 | 0x80 | 0x200; // Enter/exit, movement, always active, visible bounds.
    unsafe {
        let area: *mut Object = msg_send![class!(NSTrackingArea), alloc];
        let area: *mut Object = msg_send![area,
            initWithRect: rect options: options owner: view userInfo: std::ptr::null::<Object>()
        ];
        if !area.is_null() {
            let _: () = msg_send![view, addTrackingArea: area];
            let _: () = msg_send![area, release];
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn configure_hover(_: &Window) {}

#[cfg(target_os = "macos")]
fn set_topmost(window: &Window, pinned: bool) -> bool {
    use objc::{msg_send, sel, sel_impl};

    let Some(window) = appkit_window(window) else {
        return false;
    };
    // AppKit NSFloatingWindowLevel and NSNormalWindowLevel.
    let level = if pinned { 3_isize } else { 0_isize };
    let _: () = unsafe { msg_send![window, setLevel: level] };
    true
}

#[cfg(target_os = "windows")]
fn set_topmost(window: &Window, pinned: bool) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return false;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return false;
    };
    let order = if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        SetWindowPos(
            handle.hwnd.get() as _,
            order,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        ) != 0
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn set_topmost(_: &Window, _: bool) -> bool {
    false
}

pub(super) fn begins_drag(window: &Window) {
    #[cfg(target_os = "macos")]
    if let Some(window) = appkit_window(window) {
        use objc::runtime::Object;
        use objc::{class, msg_send, sel, sel_impl};
        unsafe {
            let app: *mut Object = msg_send![class!(NSApplication), sharedApplication];
            let event: *mut Object = msg_send![app, currentEvent];
            if !event.is_null() {
                let _: () = msg_send![window, performWindowDragWithEvent: event];
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    window.start_window_move();
}
