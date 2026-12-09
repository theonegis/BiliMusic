use super::*;
use gpui::{Background, IntoElement, MouseButton, WindowControlArea, div, rgb};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, tooltip::Tooltip};

const TRAFFIC_LIGHTS: &str = "traffic-lights";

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

    fn icon(self, mac: bool, expanded: bool) -> IconName {
        match self {
            Self::Close => IconName::WindowClose,
            Self::Minimize => IconName::WindowMinimize,
            Self::Zoom if mac && expanded => IconName::Minimize,
            Self::Zoom if mac => IconName::Maximize,
            Self::Zoom if expanded => IconName::WindowRestore,
            Self::Zoom => IconName::WindowMaximize,
        }
    }

    fn label(self, language: UiLanguage, mac: bool, expanded: bool) -> &'static str {
        match self {
            Self::Close => tr(language, "关闭窗口", "Close Window"),
            Self::Minimize => tr(language, "最小化", "Minimize"),
            Self::Zoom if mac && expanded => tr(language, "退出全屏", "Exit Full Screen"),
            Self::Zoom if mac => tr(language, "进入全屏", "Enter Full Screen"),
            Self::Zoom if expanded => tr(language, "还原窗口", "Restore Window"),
            Self::Zoom => tr(language, "最大化", "Maximize"),
        }
    }

    fn tint(self) -> gpui::Rgba {
        rgb(match self {
            Self::Close => 0xff5f57,
            Self::Minimize => 0xfebc2e,
            Self::Zoom => 0x28c840,
        })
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

    let order = if mac {
        [Control::Close, Control::Minimize, Control::Zoom]
    } else {
        [Control::Minimize, Control::Zoom, Control::Close]
    };
    let buttons = div()
        .group(TRAFFIC_LIGHTS)
        .flex()
        .items_center()
        .h_full()
        .flex_shrink_0()
        .when(mac, |group| group.pl(px(9.)).gap(px(1.)))
        .when(!mac && !windows, |group| group.pr(px(6.)).gap(px(4.)))
        .children(order.into_iter().filter_map(|action| {
            let available = match action {
                Control::Close => true,
                Control::Minimize => controls.minimize,
                Control::Zoom => mac || controls.maximize || window.is_fullscreen(),
            };
            available.then(|| caption_button(action, language, window, cx))
        }));

    let bar = div()
        .flex()
        .w_full()
        .h(px(if windows { 34. } else { 36. }))
        .flex_shrink_0()
        .when(windows && !window.is_maximized(), |bar| bar.py(px(3.)))
        .items_center()
        .bg(background)
        .border_b_1()
        .border_color(cx.theme().title_bar_border);
    if mac {
        bar.child(buttons).child(drag_area)
    } else {
        bar.child(drag_area).child(buttons)
    }
}

fn caption_button(
    action: Control,
    language: UiLanguage,
    window: &Window,
    cx: &mut Context<Player>,
) -> impl IntoElement + use<> {
    let mac = cfg!(target_os = "macos");
    let windows = cfg!(target_os = "windows");
    let native_buttons = windows && !window.is_fullscreen();
    let expanded = window.is_fullscreen() || (!mac && window.is_maximized());
    let label = action.label(language, mac, expanded);
    let button = div()
        .id(action.id())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .tooltip(move |window, cx| Tooltip::new(label).build(window, cx));
    let icon = Icon::new(action.icon(mac, expanded)).with_size(px(if mac { 9. } else { 13. }));

    let button = if mac {
        let tint = if window.is_window_active() {
            action.tint()
        } else {
            rgb(if cx.theme().mode == ThemeMode::Dark {
                0x6d7578
            } else {
                0xb9c4c6
            })
        };
        button.w(px(19.)).h_full().child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(13.))
                .rounded_full()
                .bg(tint)
                .child(
                    div()
                        .flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .opacity(0.)
                        .group_hover(TRAFFIC_LIGHTS, |style| style.opacity(1.))
                        .child(icon.text_color(rgb(0x402c26))),
                ),
        )
    } else if windows {
        let close_hover = matches!(action, Control::Close);
        let hover = cx.theme().secondary;
        button
            .w(px(46.))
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
            .child(icon)
    } else {
        let hover = cx.theme().secondary;
        button
            .size(px(27.))
            .rounded_full()
            .bg(hover.opacity(0.5))
            .hover(move |style| style.bg(hover))
            .child(icon)
    };

    button.when(!native_buttons, |button| {
        button.on_click(cx.listener(
            move |player, event: &gpui::ClickEvent, window, _| match action {
                Control::Close => {
                    player.flush(true);
                    window.remove_window();
                }
                Control::Minimize => window.minimize_window(),
                Control::Zoom if mac && event.modifiers().alt => window.zoom_window(),
                Control::Zoom if mac || window.is_fullscreen() => window.toggle_fullscreen(),
                Control::Zoom => window.zoom_window(),
            },
        ))
    })
}

pub(super) fn configure(window: &Window) {
    #[cfg(target_os = "macos")]
    if let Some(native) = mini::appkit_window(window) {
        use objc::{
            Message,
            runtime::{Object, Sel, YES},
        };

        // Keep the titled NSWindow and its system actions while GPUI paints the controls.
        for kind in [0_usize, 1, 2] {
            unsafe {
                let button = (*native).send_message::<_, *mut Object>(
                    Sel::register("standardWindowButton:"),
                    (kind,),
                );
                if let Ok(button) = button
                    && let Some(button) = button.as_ref()
                {
                    let _: Result<(), _> = button.send_message(Sel::register("setHidden:"), (YES,));
                }
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}
