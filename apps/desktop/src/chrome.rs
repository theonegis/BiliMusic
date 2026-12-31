use super::*;
use gpui::{Background, IntoElement, MouseButton, WindowControlArea, div, rgb};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, tooltip::Tooltip};

const TITLE_BAR_HEIGHT: f32 = 36.;
const WINDOWS_CONTROL_WIDTH: f32 = TITLE_BAR_HEIGHT;
const WINDOWS_CONTROL_ICON_SIZE: f32 = (12. * TITLE_BAR_HEIGHT / 40.).round();

pub(super) const WINDOW_BACKGROUND: gpui::WindowBackgroundAppearance = if cfg!(target_os = "linux")
{
    gpui::WindowBackgroundAppearance::Transparent
} else {
    gpui::WindowBackgroundAppearance::Opaque
};

pub(super) fn window_radius(window: &Window) -> gpui::Pixels {
    if cfg!(target_os = "linux")
        && !window.is_maximized()
        && !window.is_fullscreen()
        && matches!(window.window_decorations(), gpui::Decorations::Client { tiling } if !tiling.is_tiled())
    {
        px(12.)
    } else {
        px(0.)
    }
}

struct CaptionPress(bool);

impl Render for CaptionPress {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[derive(Clone, Copy)]
enum Control {
    Close,
    Minimize,
    Zoom,
}

impl Control {
    fn id(self) -> &'static str {
        match self {
            Self::Close => "caption-close",
            Self::Minimize => "caption-minimize",
            Self::Zoom => "caption-zoom",
        }
    }

    fn area(self) -> WindowControlArea {
        match self {
            Self::Close => WindowControlArea::Close,
            Self::Minimize => WindowControlArea::Min,
            Self::Zoom => WindowControlArea::Max,
        }
    }

    fn icon(self, expanded: bool) -> IconName {
        match self {
            Self::Close => IconName::WindowClose,
            Self::Minimize => IconName::WindowMinimize,
            Self::Zoom if expanded => IconName::WindowRestore,
            Self::Zoom => IconName::WindowMaximize,
        }
    }

    /// GTK (Colloid) symbolic glyphs used by the Linux headerbar buttons.
    fn gtk_icon(self, expanded: bool) -> &'static str {
        match self {
            Self::Close => "icons/window-controls/window-close.svg",
            Self::Minimize => "icons/window-controls/window-minimize.svg",
            Self::Zoom if expanded => "icons/window-controls/window-restore.svg",
            Self::Zoom => "icons/window-controls/window-maximize.svg",
        }
    }

    fn label(self, language: UiLanguage, expanded: bool) -> &'static str {
        match self {
            Self::Close => tr(language, "关闭窗口", "Close Window"),
            Self::Minimize => tr(language, "最小化", "Minimize"),
            Self::Zoom if expanded => tr(language, "还原窗口", "Restore Window"),
            Self::Zoom => tr(language, "最大化", "Maximize"),
        }
    }
}

pub(super) fn title_bar(
    title: gpui::Div,
    background: Background,
    language: UiLanguage,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> impl IntoElement + use<> {
    let mac = cfg!(target_os = "macos");
    let windows = cfg!(target_os = "windows");
    let controls = window.window_controls();
    let mut drag_area = div()
        .id("caption-drag")
        .flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .items_center()
        .px(px(12.))
        .window_control_area(WindowControlArea::Drag)
        .child(title);

    if mac {
        drag_area = drag_area.on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count == 2 {
                window.titlebar_double_click();
            } else if event.click_count == 1 {
                mini::begins_drag(window);
            }
        });
    } else if !windows {
        let press = window.use_keyed_state("caption-press", cx, |_, _| CaptionPress(false));
        drag_area = drag_area
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(
                    &press,
                    move |pressed, event: &gpui::MouseDownEvent, window, _| {
                        pressed.0 = event.click_count == 1;
                        if event.click_count == 2 && controls.maximize {
                            window.zoom_window();
                        }
                    },
                ),
            )
            .on_mouse_down_out(window.listener_for(&press, |pressed, _, _, _| pressed.0 = false))
            .on_mouse_up(
                MouseButton::Left,
                window.listener_for(&press, |pressed, _, _, _| pressed.0 = false),
            )
            .on_mouse_move(window.listener_for(
                &press,
                |pressed, event: &gpui::MouseMoveEvent, window, _| {
                    if std::mem::take(&mut pressed.0)
                        && event.pressed_button == Some(MouseButton::Left)
                    {
                        window.start_window_move();
                    }
                },
            ));
        if controls.window_menu {
            drag_area = drag_area.on_mouse_down(MouseButton::Right, |event, window, _| {
                window.show_window_menu(event.position);
            });
        }
    }

    let bar = div()
        .flex()
        .w_full()
        .h(px(TITLE_BAR_HEIGHT))
        .rounded_t(window_radius(window))
        .flex_shrink_0()
        .items_center()
        .bg(background)
        .relative();
    // Paint last to keep full-height Windows hover fills above the bottom rule.
    let divider = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(1.))
        .bg(cx.theme().title_bar_border);
    if mac {
        return bar.pl(px(80.)).child(drag_area).child(divider);
    }

    let buttons = div()
        .flex()
        .items_center()
        .h_full()
        .flex_shrink_0()
        .when(!windows, |group| group.pr(px(6.)).gap(px(6.)))
        .children(
            [Control::Minimize, Control::Zoom, Control::Close]
                .into_iter()
                .filter_map(|action| {
                    let available = match action {
                        Control::Close => true,
                        Control::Minimize => controls.minimize,
                        Control::Zoom => controls.maximize || window.is_fullscreen(),
                    };
                    available.then(|| caption_button(action, language, window, cx))
                }),
        );

    // Keep the resize strip in the drag area only. Buttons stay full height.
    let drag_slot = div()
        .flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .when(windows && !window.is_maximized() && !window.is_fullscreen(), |slot| {
            slot.py(px(3.))
        })
        .child(drag_area);
    bar.child(drag_slot).child(buttons).child(divider)
}

fn caption_button(
    action: Control,
    language: UiLanguage,
    window: &Window,
    cx: &mut Context<Player>,
) -> impl IntoElement + use<> {
    let windows = cfg!(target_os = "windows");
    let native_buttons = windows && !window.is_fullscreen();
    let expanded = window.is_fullscreen() || window.is_maximized();
    let label = action.label(language, expanded);
    let button = div()
        .id(action.id())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .tooltip(move |window, cx| Tooltip::new(label).build(window, cx));
    let button = if windows {
        // Windows keeps native hit targets; GPUI's WndProc performs the action,
        // preserving Snap Layouts and native hover feedback.
        let close_hover = matches!(action, Control::Close);
        let hover = cx.theme().secondary;
        button
            .w(px(WINDOWS_CONTROL_WIDTH))
            .h_full()
            .when(native_buttons, |button| {
                button.window_control_area(action.area())
            })
            .hover(move |style| {
                if close_hover {
                    style.bg(rgb(0xc42b1c)).text_color(rgb(0xffffff))
                } else {
                    style.bg(hover)
                }
            })
            .child(Icon::new(action.icon(expanded)).with_size(px(WINDOWS_CONTROL_ICON_SIZE)))
    } else {
        // Linux/GTK Adwaita-style headerbar buttons: 28px circles with a subtle
        // persistent fill, Colloid symbolic glyphs, and a red close hover.
        // GPUI paints SVG as a monochrome mask tinted by `text_color`, so the
        // glyph inherits the app theme just like GTK's symbolic icons.
        let close_hover = matches!(action, Control::Close);
        let idle_bg = cx.theme().secondary.opacity(0.5);
        let hover_bg = cx.theme().secondary;
        let close_bg = rgb(0xe81123);
        let icon_color = cx.theme().foreground;
        button
            .size(px(28.))
            .rounded_full()
            .bg(idle_bg)
            .hover(move |style| {
                if close_hover {
                    style.bg(close_bg)
                } else {
                    style.bg(hover_bg)
                }
            })
            .child(
                gpui::svg()
                    .path(action.gtk_icon(expanded))
                    .flex_shrink_0()
                    .size(px(14.))
                    .text_color(icon_color),
            )
    };

    button
        .when(!windows, |button| {
            button.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        })
        .when(!native_buttons, |button| {
            button.on_click(cx.listener(move |player, _, window, cx| match action {
                Control::Close => player.close_window(window, cx),
                Control::Minimize => window.minimize_window(),
                Control::Zoom if window.is_fullscreen() => window.toggle_fullscreen(),
                Control::Zoom => window.zoom_window(),
            }))
        })
}

#[cfg(target_os = "macos")]
pub(super) use macos::NativeControls;

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod macos {
    use super::*;
    use block::ConcreteBlock;
    use cocoa::{
        appkit::{NSWindowButton, NSWindowStyleMask},
        base::{id, nil},
        foundation::{NSAutoreleasePool, NSPoint, NSRect, NSString},
    };
    use objc::{class, msg_send, sel, sel_impl};

    pub(crate) struct NativeControls {
        tokens: Vec<id>,
    }

    impl NativeControls {
        pub(crate) fn new(window: &Window) -> Self {
            let mut tokens = Vec::new();
            let Some(native) = mini::appkit_window(window) else {
                return Self { tokens };
            };

            // The window and layout notifications belong to GPUI's AppKit thread.
            unsafe {
                let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
                for notification in [
                    "NSWindowDidBecomeKeyNotification",
                    "NSWindowDidResizeNotification",
                    "NSWindowDidDeminiaturizeNotification",
                    "NSWindowDidExitFullScreenNotification",
                ] {
                    let name = NSString::alloc(nil).init_str(notification);
                    let callback = ConcreteBlock::new(|notification: id| {
                        let native: id = msg_send![notification, object];
                        align(native);
                    })
                    .copy();
                    let token: id = msg_send![center, addObserverForName:name object:native queue:nil usingBlock:&*callback];
                    let _: () = msg_send![name, release];
                    if token != nil {
                        tokens.push(msg_send![token, retain]);
                    }
                }
                align(native);
            }

            Self { tokens }
        }

        pub(crate) fn after_layout(window: &Window) {
            window.on_next_frame(|window, _| {
                // AppKit can finish restoring its button positions after the window callback.
                window.on_next_frame(|window, _| {
                    if let Some(native) = mini::appkit_window(window) {
                        unsafe { align(native) };
                    }
                });
            });
        }
    }

    impl Drop for NativeControls {
        fn drop(&mut self) {
            unsafe {
                let pool = NSAutoreleasePool::new(nil);
                let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
                for token in self.tokens.drain(..) {
                    let _: () = msg_send![center, removeObserver:token];
                    let _: () = msg_send![token, release];
                }
                let _: () = msg_send![pool, drain];
            }
        }
    }

    unsafe fn align(native: id) {
        // AppKit owns fullscreen titlebar layout and keeps the live views valid here.
        unsafe {
            if native == nil {
                return;
            }
            let style: u64 = msg_send![native, styleMask];
            if style & NSWindowStyleMask::NSFullScreenWindowMask.bits() != 0 {
                return;
            }
            let content: id = msg_send![native, contentView];
            if content == nil {
                return;
            }
            let bounds: NSRect = msg_send![content, bounds];
            for (index, kind) in [
                NSWindowButton::NSWindowCloseButton,
                NSWindowButton::NSWindowMiniaturizeButton,
                NSWindowButton::NSWindowZoomButton,
            ]
            .into_iter()
            .enumerate()
            {
                let button: id = msg_send![native, standardWindowButton:kind];
                if button == nil {
                    continue;
                }
                let parent: id = msg_send![button, superview];
                if parent == nil {
                    continue;
                }
                let frame: NSRect = msg_send![button, frame];
                let target = NSPoint::new(
                    bounds.origin.x + 12. + 23. * index as f64,
                    bounds.origin.y + bounds.size.height
                        - (f64::from(TITLE_BAR_HEIGHT) + frame.size.height) * 0.5,
                );
                let origin: NSPoint = msg_send![parent, convertPoint:target fromView:content];
                let _: () = msg_send![button, setFrameOrigin:origin];
            }
        }
    }
}

#[test]
fn windows_controls_are_square() {
    assert_eq!(TITLE_BAR_HEIGHT, 36.);
    assert_eq!(WINDOWS_CONTROL_WIDTH, TITLE_BAR_HEIGHT);
    assert_eq!(WINDOWS_CONTROL_ICON_SIZE, 11.);
}
