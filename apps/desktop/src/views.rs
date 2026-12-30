use super::*;
use crate::model::{QueueEntry, Video, format_time};
use crate::remote_library::{FolderNotice, Source};
use crate::ui_text::{message, tr_format};
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, BoxShadow, ClickEvent, Corner, Div, ElementId,
    EntityInputHandler, FontWeight, Hsla, ImageSource, MouseButton, ObjectFit, Pixels, Resource,
    SharedString, StyledImage, canvas, div, fill, img, linear_color_stop, linear_gradient, point,
    relative, rgb, uniform_list,
};
use gpui_component::{
    ActiveTheme, Disableable, Icon, Selectable, Sizable, Size,
    button::{Button, ButtonCustomVariant, ButtonGroup, ButtonVariants},
    checkbox::Checkbox,
    input::Input,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    select::Select,
    slider::Slider,
};
use std::{cell::Cell, rc::Rc};

const CARD_GUTTER: Pixels = px(17.);
const SECTION_GAP: Pixels = px(16.);
const ROW_COVER: f32 = 40.;
const COMBO_HEIGHT: Pixels = px(30.);
const COMBO_RADIUS: Pixels = px(6.);

#[derive(Clone, Copy)]
struct Palette {
    base: Hsla,
    paper: Hsla,
    ink: Hsla,
    muted: Hsla,
    teal: Hsla,
    tint: Hsla,
    edge: Hsla,
    water: Hsla,
    mint: Hsla,
    dock: Hsla,
    shadow: Hsla,
}

impl Palette {
    fn new(dark: bool, accent: ThemeAccent) -> Self {
        let origin = Hsla::from(rgb(ThemeAccent::Cyan.rgb()));
        let seed = Hsla::from(rgb(accent.rgb()));
        let colors = if dark {
            [
                0x112830, 0x19333d, 0xe7f6f4, 0xabc5cb, 0x85e6d7, 0x214c50, 0x36565d, 0x213f57,
                0x1a3e3b, 0x162f36, 0x020e18,
            ]
        } else {
            [
                0xeaf5f5, 0xf8fcfd, 0x15383e, 0x496870, 0x0c666e, 0xd4efea, 0xcbdfdf, 0xd9eaf3,
                0xd9eee6, 0xf4faf9, 0x335b62,
            ]
        }
        .map(|value| {
            let mut color = Hsla::from(rgb(value));
            if accent != ThemeAccent::Cyan {
                color.h = (color.h + seed.h - origin.h).rem_euclid(1.);
                color.s *= (seed.s * 1.7 + 0.12).clamp(0.2, 1.);
            }
            color
        });
        Self {
            base: colors[0],
            paper: colors[1],
            ink: colors[2],
            muted: colors[3],
            teal: colors[4],
            tint: colors[5],
            edge: colors[6],
            water: colors[7],
            mint: colors[8],
            dock: colors[9],
            shadow: colors[10].opacity(if dark { 0.28 } else { 0.075 }),
        }
    }

    fn panel(self) -> Div {
        column()
            .rounded(px(18.))
            .border_1()
            .border_color(self.edge.opacity(0.9))
            .shadow(vec![BoxShadow {
                color: self.shadow,
                offset: point(px(0.), px(5.)),
                blur_radius: px(14.),
                spread_radius: px(0.),
            }])
            .bg(self.paper)
    }

    fn divider(self) -> Hsla {
        self.edge.opacity(0.58)
    }

    fn chrome(self) -> gpui::Background {
        linear_gradient(
            116.,
            linear_color_stop(self.dock.opacity(0.83), 0.),
            linear_color_stop(self.dock.opacity(0.68), 1.),
        )
    }

    fn caption(self) -> gpui::Background {
        linear_gradient(
            98.,
            linear_color_stop(self.tint, 0.),
            linear_color_stop(self.dock, 1.),
        )
    }
}

pub(crate) fn apply_component_theme(dark: bool, accent: ThemeAccent, cx: &mut App) {
    let color = Palette::new(dark, accent);
    let theme = Theme::global_mut(cx);
    // GPUI's square root and border sit behind both rounded Linux windows.
    if cfg!(target_os = "linux") {
        theme.background = gpui::transparent_black();
        theme.window_border = gpui::transparent_black();
    } else {
        theme.background = color.paper;
    }
    theme.foreground = color.ink;
    theme.muted_foreground = color.muted;
    theme.border = color.edge;
    theme.input = color.edge;
    theme.ring = color.teal;
    theme.selection = color.tint;
    theme.caret = color.teal;
    theme.title_bar = color.dock;
    theme.title_bar_border = color.edge;
    theme.primary = color.teal;
    theme.primary_foreground = if dark {
        color.base
    } else {
        rgb(0xffffff).into()
    };
    theme.primary_hover = match (accent, dark) {
        (ThemeAccent::Cyan, true) => rgb(0xaefbee).into(),
        (ThemeAccent::Cyan, false) => rgb(0x087977).into(),
        (_, true) => Hsla {
            l: (color.teal.l + 0.10).min(1.),
            ..color.teal
        },
        (_, false) => Hsla {
            l: (color.teal.l - 0.07).max(0.),
            ..color.teal
        },
    };
    theme.primary_active = theme.primary_hover;
    theme.accent = color.tint;
    theme.accent_foreground = color.teal;
    theme.list = color.paper;
    theme.list_hover = color.tint.opacity(0.46);
    theme.list_active = color.tint;
    theme.list_active_border = color.divider();
    theme.secondary = color.tint;
    theme.secondary_hover = color.tint;
    theme.secondary_active = color.tint;
    theme.secondary_foreground = color.teal;
    theme.popover = color.paper;
    theme.popover_foreground = color.ink;
    theme.slider_bar = color.teal.opacity(if dark { 0.65 } else { 0.72 });
    theme.slider_thumb = color.teal;
    theme.radius = px(11.);
}

fn row() -> Div {
    div().flex().items_center()
}
fn column() -> Div {
    div().flex().flex_col()
}
fn ico(path: &'static str) -> Icon {
    Icon::default().path(path).with_size(Size::Medium)
}
fn label(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label).small().ghost().rounded(px(8.))
}
fn choice_group(id: &'static str, color: Palette, cx: &App) -> ButtonGroup {
    ButtonGroup::new(id).flex_shrink_0().custom(
        ButtonCustomVariant::new(cx)
            .color(color.dock)
            .foreground(color.ink)
            .border(color.edge)
            .hover(color.dock.blend(color.tint.opacity(0.55)))
            .active(color.tint),
    )
}
fn choice(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    selected: bool,
    color: Palette,
) -> Button {
    Button::new(id)
        .small()
        .rounded(px(8.))
        .h(px(30.))
        .selected(selected)
        .child(
            div()
                .text_color(if selected { color.teal } else { color.ink })
                .child(text.into()),
        )
}
fn control(
    id: impl Into<ElementId>,
    path: &'static str,
    tooltip: impl Into<SharedString>,
) -> Button {
    Button::new(id)
        .icon(ico(path))
        .tooltip(tooltip)
        .ghost()
        .compact()
        .with_size(px(32.))
        .rounded(px(9.))
}
fn muted(text: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(text.into())
}
fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .line_clamp(1)
        .text_ellipsis()
        .text_size(px(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn login_qr_view(code: Arc<crate::login_qr::LoginQr>) -> impl IntoElement {
    const QUIET_MODULES: usize = 4;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_quad(fill(bounds, rgb(0xffffff)));
            let scale = window.scale_factor();
            let tile = f32::from(bounds.size.width) * scale;
            let total_modules = (code.width + 2 * QUIET_MODULES) as f32;
            let exact_pitch = tile / total_modules;
            let pitch = if exact_pitch >= 1. {
                exact_pitch.floor()
            } else {
                exact_pitch
            };
            let offset =
                ((tile - pitch * total_modules) / 2.).floor() + QUIET_MODULES as f32 * pitch;
            let origin = point(
                px(((f32::from(bounds.origin.x) * scale).round() + offset) / scale),
                px(((f32::from(bounds.origin.y) * scale).round() + offset) / scale),
            );
            let module = px(pitch / scale);
            for &(x, y, length) in &code.runs {
                let rect = Bounds::new(
                    origin + point(module * x as f32, module * y as f32),
                    size(module * length as f32, module),
                );
                window.paint_quad(fill(rect, rgb(0x000000)));
            }
        },
    )
    .size(px(208.))
    .flex_shrink_0()
}

fn track_labels(title: &str, artist: &str, color: Palette) -> Div {
    column()
        .flex_1()
        .min_w_0()
        .gap(px(1.))
        .child(
            div()
                .line_clamp(1)
                .text_ellipsis()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .child(
            muted(artist.to_owned(), color)
                .line_clamp(1)
                .text_ellipsis(),
        )
}

fn track_artist(track: &Track, language: UiLanguage) -> &str {
    if track.local_path.is_some() && track.artist == "本地文件" {
        tr(language, "本地文件", "Local File")
    } else {
        &track.artist
    }
}

fn timestamp(milliseconds: i64, color: Palette) -> Div {
    muted(format_time(milliseconds), color)
        .w(px(47.))
        .flex_shrink_0()
        .truncate()
        .text_right()
}

fn artwork(path: impl Into<SharedString>) -> gpui::Img {
    // GPUI also recognises a bare filename as an HTTP URI. Select the asset
    // provider explicitly for both bundled art and validated Bilibili covers.
    img(ImageSource::Resource(Resource::Embedded(path.into())))
}

fn cover(url: &str, identity: &str, size_px: f32, color: Palette) -> AnyElement {
    let variant = identity.bytes().fold(0_u8, u8::wrapping_add) % 3;
    let wash = match variant {
        0 => color.mint,
        1 => color.water,
        _ => color.tint,
    };
    let fallback = move || {
        row()
            .size_full()
            .rounded(px(9.))
            .justify_center()
            .bg(linear_gradient(
                139.,
                linear_color_stop(wash, 0.),
                linear_color_stop(color.tint, 1.),
            ))
            .text_color(color.teal)
            .child(ico("bili/music.svg"))
            .into_any_element()
    };
    let element = div()
        .size(px(size_px))
        .flex_shrink_0()
        .rounded(px(9.))
        .overflow_hidden();
    if let Some(path) = assets::cover_path(url) {
        element
            .child(
                artwork(path)
                    .size_full()
                    .rounded(px(9.))
                    .object_fit(ObjectFit::Cover)
                    .with_fallback(fallback)
                    .with_loading(fallback),
            )
            .into_any_element()
    } else {
        element.child(fallback()).into_any_element()
    }
}

#[derive(Clone, Copy)]
enum TrackContext {
    Normal,
    History,
    Playlist { id: i64, index: usize, len: usize },
}

impl Player {
    pub(super) fn view(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let language = self.snapshot.ui_language;
        let dark = cx.theme().mode == ThemeMode::Dark;
        let color = Palette::new(dark, self.snapshot.theme_accent);
        let viewport = window.viewport_size();
        let wide = viewport.width >= px(1000.);
        let short = viewport.height < px(670.);
        let gutter = px(if wide { 28. } else { 20. });
        let radius = chrome::window_radius(window);
        let uses_system_caption = cfg!(target_os = "linux")
            && matches!(window.window_decorations(), gpui::Decorations::Server);
        let queue_visible = !self.lyrics_open
            && if wide {
                self.queue_open
            } else {
                self.narrow_queue_open
            };
        let compact_queue = queue_visible && !wide;
        let page_title = match self.page {
            Page::Home => tr(language, "首页", "Home"),
            Page::Search => tr(language, "搜索", "Search"),
            Page::Library => tr(language, "音乐库", "Library"),
            Page::Settings => tr(language, "设置", "Settings"),
        };
        let page_content = (!self.lyrics_open && !compact_queue).then(|| {
            let (content, scroll) = match self.page {
                Page::Home => (self.home(color, short, cx), &self.home_scroll),
                Page::Search => {
                    let scroll = if matches!(self.lookup, Some(Lookup::Detail { .. })) {
                        &self.detail_scroll
                    } else {
                        &self.result_scroll
                    };
                    (self.search_page(color, cx), scroll)
                }
                Page::Library => (self.library(color, cx), &self.library_scroll),
                Page::Settings => (self.settings(color, cx), &self.settings_scroll),
            };
            column()
                .id(match self.page {
                    Page::Home => "home-content",
                    Page::Search => "search-content",
                    Page::Library => "library-content",
                    Page::Settings => "settings-content",
                })
                .track_scroll(scroll)
                .flex_1()
                .h_full()
                .min_w_0()
                .overflow_y_scroll()
                .child(content)
        });
        if window.focused(cx).is_none() {
            self.main_focus.focus(window);
        }
        column()
            .id("main-window")
            .rounded(radius)
            .key_context("MainWindow")
            .track_focus(&self.main_focus)
            .size_full()
            .text_color(color.ink)
            .text_size(px(14.))
            // Chrome gets its colour from this opaque in-app surface.
            .bg(linear_gradient(
                120.,
                linear_color_stop(color.water, 0.),
                linear_color_stop(color.base, 0.84),
            ))
            .on_action(cx.listener(|this, _: &OpenFile, _, cx| this.pick_files(cx)))
            .on_action(cx.listener(|this, _: &ToggleMini, window, cx| this.switch_mini(window, cx)))
            .on_action(cx.listener(|this, _: &ImportLyrics, _, cx| this.import_lyrics(cx)))
            .on_action(cx.listener(|this, _: &TogglePlayback, window, cx| {
                this.toggle_playback(window, cx)
            }))
            .on_action(cx.listener(|this, _: &BlurInput, window, _| {
                this.main_focus.focus(window);
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                if this.lyrics_open {
                    this.toggle_lyrics_view(cx);
                }
                if this.page == Page::Settings {
                    this.page = Page::Search;
                    this.narrow_queue_open = false;
                    this.error = None;
                    cx.notify();
                }
                this.search_input
                    .update(cx, |input, cx| input.focus(window, cx));
            }))
            .when(!uses_system_caption, |view| {
                let brand = row()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.))
                    .font_weight(FontWeight::BOLD)
                    .child(
                        img(assets::brand_mark(dark))
                            .size(px(16.))
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(div().flex_1().min_w_0().truncate().child("BiliMusic"));
                view.child(chrome::title_bar(
                    brand,
                    color.caption(),
                    language,
                    window,
                    cx,
                ))
            })
            .when(self.lyrics_open, |view| {
                view.child(self.full_lyrics(color, gutter, short, cx))
            })
            .when(!self.lyrics_open, |view| {
                view.child(
                    column()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .px(gutter)
                        .pt(px(21.))
                        .pb(px(20.))
                        .gap(px(14.))
                        .child(div().absolute().inset_0().bg(linear_gradient(
                            195.,
                            linear_color_stop(color.tint.opacity(0.7), 0.),
                            linear_color_stop(color.tint.opacity(0.), 0.79),
                        )))
                        .child(
                            row()
                                .justify_between()
                                .min_h(px(40.))
                                .gap(px(10.))
                                .child(
                                    div()
                                        .text_size(px(28.))
                                        .line_height(px(36.))
                                        .font_weight(FontWeight::BOLD)
                                        .child(page_title),
                                )
                                .child(
                                    row()
                                        .p(px(4.))
                                        .gap(px(3.))
                                        .rounded(px(12.))
                                        .bg(color.paper.opacity(0.83))
                                        .border_1()
                                        .border_color(color.edge.opacity(0.82))
                                        .children(
                                            [
                                                (
                                                    "home",
                                                    tr(language, "首页", "Home"),
                                                    "bili/home.svg",
                                                    Page::Home,
                                                ),
                                                (
                                                    "library",
                                                    tr(language, "音乐库", "Library"),
                                                    "bili/library.svg",
                                                    Page::Library,
                                                ),
                                                (
                                                    "settings",
                                                    tr(language, "设置", "Settings"),
                                                    "icons/settings-2.svg",
                                                    Page::Settings,
                                                ),
                                            ]
                                            .map(
                                                |(id, text, path, page)| {
                                                    Button::new(id)
                                                        .small()
                                                        .ghost()
                                                        .rounded(px(8.))
                                                        .h(px(28.))
                                                        .icon(ico(path))
                                                        .child(
                                                            div()
                                                                .text_size(px(16.))
                                                                .line_height(relative(1.))
                                                                .child(text),
                                                        )
                                                        .selected(self.page == page)
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                if this.page != page {
                                                                    this.remote.reset(None);
                                                                    if page == Page::Library {
                                                                        this.audio_cache.open =
                                                                            false;
                                                                        this.selected_list =
                                                                            Some(LIKED_PLAYLIST_ID);
                                                                        this.library_scroll =
                                                                            ScrollHandle::new();
                                                                    }
                                                                }
                                                                this.page = page;
                                                                this.narrow_queue_open = false;
                                                                this.error = None;
                                                                if page == Page::Settings {
                                                                    this.login.refresh(
                                                                        &this.engine,
                                                                        &this.tx,
                                                                    );
                                                                }
                                                                this.main_focus.focus(window);
                                                                cx.notify();
                                                            },
                                                        ))
                                                },
                                            ),
                                        ),
                                ),
                        )
                        .when(self.page != Page::Settings, |view| {
                            view.child(self.search_bar(color, cx))
                        })
                        .when_some(self.error.as_ref(), |this, message| {
                            this.child(self.error_bar(message, color, cx))
                        })
                        .child(
                            row()
                                .flex_1()
                                .min_h_0()
                                .items_start()
                                .gap(SECTION_GAP)
                                .relative()
                                .when_some(page_content, |this, content| this.child(content))
                                .when(queue_visible, |this| {
                                    this.child(self.queue(color, wide, cx))
                                }),
                        ),
                )
            })
            .child(
                self.dock(color, wide, gutter, queue_visible, cx)
                    .rounded_b(radius),
            )
    }

    fn full_lyrics(
        &self,
        color: Palette,
        gutter: Pixels,
        short: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let language = self.snapshot.ui_language;
        let dark = cx.theme().mode == ThemeMode::Dark;
        let color = Palette {
            muted: color.muted.blend(color.ink.opacity(0.36)),
            ..color
        };
        let track = self.snapshot.current().map(|entry| &entry.track);
        let metadata = track.map_or(
            tr(
                language,
                "选择歌曲后查看歌词",
                "Select a track to see its lyrics",
            ),
            |track| track.title.as_str(),
        );
        let import_label = if self.lyric_importing {
            tr(language, "正在导入…", "Importing…")
        } else {
            tr(language, "导入歌词", "Import Lyrics")
        };
        let lyrics_page = column()
            .relative()
            .flex_1()
            .min_h_0()
            .px(gutter)
            .py(px(16.))
            .gap(px(14.))
            .overflow_hidden()
            .when(!self.video.enabled, |view| {
                view.child(crate::lyric_atmosphere::background(color.tint, dark))
            })
            .child(
                row()
                    .flex_shrink_0()
                    .gap(px(10.))
                    .child(
                        control("lyrics-back", "icons/arrow-left.svg", tr(language, "返回", "Back"))
                            .flex_shrink_0()
                            .on_click(
                                cx.listener(|player, _, window, cx| {
                                    player.toggle_lyrics_view(cx);
                                    if player.lyrics_open {
                                        player.main_focus.focus(window);
                                    }
                                }),
                            ),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(heading(tr(language, "正在播放", "Now Playing")))
                            .child(muted(metadata.to_owned(), color).truncate()),
                    )
                    .when(track.is_some_and(|track| track.local_path.is_none()), |row| {
                        row.child(
                            choice_group("playback-display", color, cx)
                                .child(
                                    choice("playback-display-lyrics", tr(language, "歌词", "Lyrics"), !self.video.enabled, color)
                                        .on_click(cx.listener(|player, _, _, cx| player.set_video(false, cx))),
                                )
                                .child(
                                    choice("playback-display-video", tr(language, "视频", "Video"), self.video.enabled, color)
                                        .on_click(cx.listener(|player, _, _, cx| {
                                            if !player.video.enabled {
                                                player.set_video(true, cx);
                                            }
                                        })),
                                ),
                        )
                    })
                    .when(!self.video.enabled, |row| {
                        row.child(label("lyrics-import", import_label)
                            .disabled(track.is_none() || self.lyric_importing)
                            .on_click(cx.listener(|player, _, _, cx| player.import_lyrics(cx))))
                    })
                    ,
            )
            .when_some(self.error.as_ref(), |view, message| {
                view.child(self.error_bar(message, color, cx))
            });

        if self.video.enabled {
            if let Some(image) = &self.video.image {
                return lyrics_page.child(crate::video::picture_view(image.clone()));
            }
            let error = self.video.error.as_ref();
            return lyrics_page.child(
                column()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .when_some(error, |panel, error| {
                        panel
                            .child(div().child(message(language, error).to_owned()))
                            .child(
                                label("video-retry", tr(language, "重试", "Retry")).on_click(
                                    cx.listener(|player, _, _, cx| player.set_video(true, cx)),
                                ),
                            )
                    })
                    .when(error.is_none(), |panel| {
                        panel.child(muted(
                            tr(language, "正在加载视频…", "Loading video…"),
                            color,
                        ))
                    }),
            );
        }
        let panel = column().flex_1().min_h_0().overflow_hidden();
        let content = match &self.lyrics {
            LyricStatus::Ready(lyrics) => {
                let player = cx.entity();
                let active = lyrics.active(self.position);
                let (row_height, active_size, active_line_height) = if short {
                    (px(64.), px(25.), px(30.))
                } else {
                    (px(76.), px(29.), px(34.))
                };
                panel.child(
                    uniform_list("full-lyrics-lines", lyrics.len(), move |range, _, cx| {
                        let LyricStatus::Ready(lyrics) = &player.read(cx).lyrics else {
                            return Vec::new();
                        };
                        range
                            .filter_map(|index| {
                                lyrics.line(index).map(|line| {
                                    let current = Some(index) == active;
                                    row()
                                        .w_full()
                                        .h(row_height)
                                        .justify_center()
                                        .px(gutter)
                                        .child(
                                            column()
                                                .w_full()
                                                .min_w_0()
                                                .max_w(px(820.))
                                                .text_center()
                                                .text_size(if current {
                                                    active_size
                                                } else {
                                                    px(18.)
                                                })
                                                .line_height(if current {
                                                    active_line_height
                                                } else {
                                                    px(24.)
                                                })
                                                .line_clamp(2)
                                                .font_weight(if current {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(if current {
                                                    color.ink
                                                } else {
                                                    color.muted
                                                })
                                                .child(line.display_text(language).to_owned()),
                                        )
                                })
                            })
                            .collect()
                    })
                    .track_scroll(self.lyric_scroll.clone())
                    .flex_1()
                    .min_h_0()
                    .w_full(),
                )
            }
            state => {
                let message = match state {
                    LyricStatus::Loading => tr(language, "正在查找歌词…", "Finding lyrics…"),
                    LyricStatus::Failed(error) => message(language, error),
                    _ if track.is_none() => tr(
                        language,
                        "播放歌曲后，可以在这里查看歌词。",
                        "Play a track to see its lyrics here.",
                    ),
                    _ if track.is_some_and(|track| track.local_path.is_none()) => tr(
                        language,
                        "没有找到和这个视频匹配的歌词。你可以导入歌词文件（.lrc）。",
                        "No matching lyrics for this video. You can import an .lrc file.",
                    ),
                    _ => tr(
                        language,
                        "这首歌还没有歌词。你可以导入歌词文件（.lrc）。",
                        "This track has no lyrics yet. You can import an .lrc file.",
                    ),
                };
                panel
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .p(px(14.))
                    .child(muted(message.to_owned(), color).text_center())
                    .when(
                        matches!(state, LyricStatus::Failed(_)) && track.is_some(),
                        |panel| {
                            panel.child(
                                label("lyrics-retry", tr(language, "重试", "Retry")).on_click(
                                    cx.listener(|player, _, _, cx| player.retry_lyrics(cx)),
                                ),
                            )
                        },
                    )
            }
        };
        lyrics_page.child(content)
    }

    fn search_bar(&self, color: Palette, cx: &mut Context<Self>) -> Div {
        let language = self.snapshot.ui_language;
        row()
            .w_full()
            .h(px(46.))
            .flex_shrink_0()
            .gap(px(11.))
            .px(px(10.))
            .pl(px(14.))
            .rounded(px(12.))
            .border_1()
            .border_color(color.edge)
            .bg(color.paper)
            .child(ico("icons/search.svg").text_color(color.teal))
            .child(div().flex_1().min_w_0().child(
                Input::new(&self.search_input).appearance(false).when(
                    !self.search_input.read(cx).value().is_empty(),
                    |input| {
                        input.suffix(
                            Button::new("search-clear")
                                .icon(ico("bili/broom.svg"))
                                .tooltip(tr(language, "清除搜索内容", "Clear Search"))
                                .ghost()
                                .xsmall()
                                .tab_stop(false)
                                .text_color(color.muted)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.search_input.update(cx, |state, cx| {
                                        let end = state.value().encode_utf16().count();
                                        state.replace_text_in_range(Some(0..end), "", window, cx);
                                        state.focus(window, cx);
                                    });
                                })),
                        )
                    },
                ),
            ))
            .child(
                Button::new("search-submit")
                    .primary()
                    .small()
                    .w(px(65.))
                    .label(tr(language, "搜索", "Search"))
                    .on_click(cx.listener(|this, _, window, cx| this.submit_search(window, cx))),
            )
    }

    fn error_bar(&self, error: &str, color: Palette, cx: &mut Context<Self>) -> Div {
        let language = self.snapshot.ui_language;
        row()
            .justify_between()
            .px(px(12.))
            .py(px(4.))
            .gap(px(6.))
            .border_1()
            .border_color(color.edge)
            .rounded(px(10.))
            .bg(color.paper)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(color.ink)
                    .child(message(language, error).to_owned()),
            )
            .when(self.error_is_playback, |this| {
                this.child(
                    label("retry-play", tr(language, "重试", "Retry"))
                        .on_click(cx.listener(|this, _, _, cx| this.start_playback(cx))),
                )
            })
            .child(
                control(
                    "dismiss-error",
                    "icons/close.svg",
                    tr(language, "关闭提示", "Dismiss"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.error = None;
                    cx.notify();
                })),
            )
    }

    fn home(&self, color: Palette, short: bool, cx: &mut Context<Self>) -> AnyElement {
        let language = self.snapshot.ui_language;
        let last = self
            .snapshot
            .current()
            .map(|entry| &entry.track)
            .or_else(|| self.snapshot.queue.first().map(|entry| &entry.track))
            .or_else(|| self.snapshot.history.first());
        let title = last
            .map_or(
                tr(language, "搜索并开始收听", "Find something to play"),
                |track| track.title.as_str(),
            )
            .to_owned();
        let details = last.map_or(
            tr(
                language,
                "输入歌曲名称、视频编号（BV 号）或 B 站视频链接。",
                "Enter a track name, BV number, or Bilibili video link.",
            )
            .to_owned(),
            |track| {
                if self.position > 0 {
                    format!(
                        "{} · {}",
                        track_artist(track, language),
                        format_time(self.position)
                    )
                } else {
                    track_artist(track, language).to_owned()
                }
            },
        );
        let play_button = if self.wants_play && self.play_state != Playback::Failed {
            tr(language, "暂停", "Pause")
        } else {
            tr(language, "继续播放", "Resume")
        };
        let media_path = last
            .and_then(|track| assets::cover_path(&track.cover_url))
            .unwrap_or_else(|| "coast.jpg".into());
        let fallback = || {
            artwork("coast.jpg")
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element()
        };
        let wash: Hsla = rgb(0x143740).into();
        let light: Hsla = rgb(0xcaf7e9).into();
        let heading_color: Hsla = rgb(0xf0fbf9).into();
        let hero_button = ButtonCustomVariant::new(cx)
            .color(light)
            .foreground(wash)
            .hover(rgb(0xe8fff6).into())
            .active(rgb(0xb4e8d8).into());
        column()
            .gap(SECTION_GAP)
            .child(
                color
                    .panel()
                    .h(px(if short { 145. } else { 210. }))
                    .overflow_hidden()
                    .child(
                        row()
                            .h_full()
                            .relative()
                            .rounded(px(17.))
                            .bg(wash)
                            .child(
                                div()
                                    .absolute()
                                    .top(px(7.))
                                    .bottom(px(7.))
                                    .right(px(7.))
                                    .w(relative(0.79))
                                    .overflow_hidden()
                                    .child(
                                        artwork(media_path)
                                            .size_full()
                                            .object_fit(ObjectFit::Cover)
                                            .with_loading(fallback)
                                            .with_fallback(fallback),
                                    )
                                    .child(div().absolute().inset_0().bg(linear_gradient(
                                        90.,
                                        linear_color_stop(wash, 0.02),
                                        linear_color_stop(wash.opacity(0.08), 0.77),
                                    ))),
                            )
                            .child(
                                column()
                                    .w(relative(0.61))
                                    .min_w_0()
                                    .justify_center()
                                    .items_start()
                                    .px(px(25.))
                                    .gap(px(if short { 5. } else { 8. }))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(light)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(if last.is_some() {
                                                tr(language, "继续收听", "Keep Listening")
                                            } else {
                                                tr(language, "B 站音乐", "Bilibili Music")
                                            }),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .text_size(px(if short { 27. } else { 35. }))
                                            .text_color(heading_color)
                                            .font_weight(FontWeight::BOLD)
                                            .line_clamp(1)
                                            .text_ellipsis()
                                            .child(title),
                                    )
                                    .child(
                                        muted(details, color)
                                            .text_color(heading_color.opacity(0.79))
                                            .w_full()
                                            .line_clamp(1)
                                            .text_ellipsis(),
                                    )
                                    .child(if let Some(track) = last.cloned() {
                                        Button::new("resume")
                                            .custom(hero_button)
                                            .small()
                                            .rounded(px(8.))
                                            .label(play_button)
                                            .icon(ico(if self.wants_play {
                                                "bili/pause.svg"
                                            } else {
                                                "bili/play.svg"
                                            }))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if this.snapshot.current().is_some()
                                                    || !this.snapshot.queue.is_empty()
                                                {
                                                    this.toggle_playback(window, cx);
                                                } else {
                                                    this.play_track(&track, window, cx);
                                                }
                                            }))
                                    } else {
                                        Button::new("focus-search")
                                            .custom(hero_button)
                                            .small()
                                            .rounded(px(8.))
                                            .label(tr(language, "搜索音乐", "Search Music"))
                                            .icon(ico("icons/search.svg"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.search_input.update(cx, |state, cx| {
                                                    state.focus(window, cx)
                                                });
                                            }))
                                    }),
                            ),
                    ),
            )
            .child(
                color
                    .panel()
                    .p(CARD_GUTTER)
                    .gap(px(3.))
                    .child(
                        row()
                            .justify_between()
                            .px(px(6.))
                            .min_h(px(31.))
                            .child(heading(tr(language, "最近播放", "Recently Played")))
                            .when(!self.snapshot.history.is_empty(), |bar| {
                                bar.child(
                                    label("show-history", tr(language, "查看全部", "View All"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_library_history(cx)
                                        })),
                                )
                            }),
                    )
                    .when(self.snapshot.history.is_empty(), |card| {
                        card.child(
                            muted(
                                tr(
                                    language,
                                    "播放过的曲目会显示在这里。",
                                    "Tracks you play will appear here.",
                                ),
                                color,
                            )
                            .px(px(4.))
                            .py(px(15.)),
                        )
                    })
                    .children(self.snapshot.history.iter().take(5).enumerate().map(
                        |(index, track)| {
                            self.track_row(
                                "home",
                                index,
                                track,
                                TrackContext::History,
                                false,
                                color,
                                cx,
                            )
                        },
                    )),
            )
            .into_any_element()
    }

    fn search_page(&self, color: Palette, cx: &mut Context<Self>) -> AnyElement {
        let language = self.snapshot.ui_language;
        let can_return =
            matches!(self.lookup, Some(Lookup::Detail { .. })) && self.results.is_some();
        let section = color
            .panel()
            .p(CARD_GUTTER)
            .gap(px(7.))
            .when(can_return, |card| {
                card.child(
                    row().child(
                        label("return-results", tr(language, "搜索结果", "Search Results"))
                            .on_click(cx.listener(|this, _, _, cx| this.show_results(cx))),
                    ),
                )
            });
        let playing_result = matches!(self.lookup, Some(Lookup::PlayResult { .. }));
        if self.search_loading && !playing_result {
            return section
                .child(muted(tr(language, "正在获取内容…", "Loading…"), color).p(px(12.)))
                .into_any_element();
        }
        if let Some(error) = &self.search_error {
            let lookup = self.lookup.clone();
            return section
                .child(div().p(px(10.)).child(message(language, error).to_owned()))
                .when_some(lookup, |card, lookup| {
                    card.child(row().child(
                        label("retry-lookup", tr(language, "重试", "Retry")).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.start_lookup(lookup.clone(), cx)
                            }),
                        ),
                    ))
                })
                .into_any_element();
        }
        if let Some(detail) = &self.detail {
            let index = detail.selected_index;
            let selected = detail.tracks.get(index).or_else(|| detail.tracks.first());
            let play = selected.cloned();
            return section
                .child(
                    row()
                        .gap(px(13.))
                        .p(px(12.))
                        .rounded(px(11.))
                        .bg(linear_gradient(
                            114.,
                            linear_color_stop(color.tint, 0.),
                            linear_color_stop(color.paper, 0.87),
                        ))
                        .when_some(selected, |header, track| {
                            let info = tr_format!(
                                language,
                                "{} · 共 {} 段",
                                "{} · {} parts",
                                track.artist,
                                detail.tracks.len()
                            );
                            header
                                .child(cover(&track.cover_url, &track.title, 58., color))
                                .child(track_labels(&track.title, &info, color))
                        })
                        .child(
                            Button::new("play-selected-part")
                                .small()
                                .primary()
                                .label(tr(language, "播放所选分段", "Play Selected Part"))
                                .disabled(play.is_none())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Some(track) = &play {
                                        this.play_track(track, window, cx);
                                    }
                                })),
                        ),
                )
                .child(
                    heading(tr(language, "视频分段", "Video Parts"))
                        .px(px(6.))
                        .pt(px(6.)),
                )
                .children(detail.tracks.iter().enumerate().map(|(i, track)| {
                    self.track_row(
                        "parts",
                        i,
                        track,
                        TrackContext::Normal,
                        i == detail.selected_index,
                        color,
                        cx,
                    )
                }))
                .into_any_element();
        }
        let Some(results) = &self.results else {
            return section
                .child(
                    muted(
                        tr(
                            language,
                            "输入关键词、视频编号（BV 号）或视频链接。",
                            "Enter a keyword, BV number, or video link.",
                        ),
                        color,
                    )
                    .p(px(10.)),
                )
                .into_any_element();
        };
        let term = self.query.clone();
        let previous = term.clone();
        let current = self.search_page;
        section
            .when(self.search_loading && playing_result, |card| {
                card.child(muted(
                    tr(language, "正在准备播放…", "Preparing playback…"),
                    color,
                ))
            })
            .child(
                row().justify_between().child(
                    heading(tr_format!(
                        language,
                        "搜索结果 · {term}",
                        "Search Results · {term}"
                    ))
                    .min_w_0()
                    .flex_1(),
                ),
            )
            .when(results.videos.is_empty(), |card| {
                card.child(
                    muted(
                        tr(language, "没有找到匹配的内容。", "No matches found."),
                        color,
                    )
                    .p(px(10.)),
                )
            })
            .children(
                results
                    .videos
                    .iter()
                    .enumerate()
                    .map(|(i, video)| self.video_row(i, video, color, cx)),
            )
            .child(
                row()
                    .justify_end()
                    .gap(px(5.))
                    .child(
                        label("prev-results", tr(language, "上一页", "Previous Page"))
                            .disabled(current <= 1)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.start_lookup(
                                    Lookup::Search {
                                        term: previous.clone(),
                                        page: current.saturating_sub(1).max(1),
                                    },
                                    cx,
                                );
                            })),
                    )
                    .child(muted(
                        tr_format!(language, "第 {current} 页", "Page {current}"),
                        color,
                    ))
                    .child(
                        label("next-results", tr(language, "下一页", "Next Page"))
                            .disabled(!results.has_more)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.start_lookup(
                                    Lookup::Search {
                                        term: term.clone(),
                                        page: current + 1,
                                    },
                                    cx,
                                );
                            })),
                    ),
            )
            .into_any_element()
    }

    fn video_row(
        &self,
        index: usize,
        video: &Video,
        color: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let language = self.snapshot.ui_language;
        let input = video.bvid.clone();
        let play_input = input.clone();
        let row_input = input.clone();
        let add_input = input.clone();
        let cache_target = AudioCacheTarget {
            bvid: input.clone(),
            cid: None,
        };
        let (cache_icon, cache_label, cache_disabled) = self.cache_audio_control(
            &cache_target,
            self.audio_cache.entries.is_none() && video.cached,
        );
        row()
            .h(px(56.))
            .gap(px(11.))
            .px(px(6.))
            .border_b_1()
            .border_color(color.divider())
            .child(
                row()
                    .id(("search-result", index))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap(px(11.))
                    .cursor_pointer()
                    .child(cover(&video.cover_url, &video.title, ROW_COVER, color))
                    .child(track_labels(&video.title, &video.artist, color))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.start_lookup(
                            Lookup::PlayResult {
                                input: row_input.clone(),
                            },
                            cx,
                        );
                    })),
            )
            .child(timestamp(video.duration_ms, color))
            .child(
                label(
                    ("detail-video", index),
                    tr(language, "查看分段", "View Parts"),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_lookup(
                        Lookup::Detail {
                            input: input.clone(),
                            play: false,
                        },
                        cx,
                    );
                })),
            )
            .child(
                control(
                    ("play-video", index),
                    "bili/play.svg",
                    tr(language, "播放", "Play"),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_lookup(
                        Lookup::PlayResult {
                            input: play_input.clone(),
                        },
                        cx,
                    );
                })),
            )
            .child(
                control(
                    ("append-video", index),
                    "icons/plus.svg",
                    tr(language, "加入播放列表", "Add to Queue"),
                )
                .on_click(
                    cx.listener(move |this, _, _, _| this.append_search_result(add_input.clone())),
                ),
            )
            .child(
                control(("cache-video", index), cache_icon, cache_label)
                    .flex_shrink_0()
                    .disabled(cache_disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cache_audio(cache_target.clone(), cx)
                    })),
            )
            .into_any_element()
    }

    fn library(&self, color: Palette, cx: &mut Context<Self>) -> AnyElement {
        let language = self.snapshot.ui_language;
        column()
            .gap(SECTION_GAP)
            .child(
                color.panel().p(CARD_GUTTER).child(
                    row()
                        .id("library-sources-scroll")
                        .overflow_x_scroll()
                        .child(
                            choice_group("library-sources", color, cx)
                                .child(
                                    choice(
                                        "library-local",
                                        tr(language, "本机", "On This Device"),
                                        self.remote.source.is_none() && !self.audio_cache.open,
                                        color,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.selected_list = Some(LIKED_PLAYLIST_ID);
                                            this.choose_remote_source(None, cx);
                                        },
                                    )),
                                )
                                .child(
                                    choice(
                                        "library-cached",
                                        tr(language, "已缓存", "Cached"),
                                        self.audio_cache.open,
                                        color,
                                    )
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.open_audio_cache(cx)),
                                    ),
                                )
                                .children(Source::ALL.into_iter().enumerate().map(
                                    |(index, source)| {
                                        choice(
                                            ("library-source", index),
                                            source.title(language),
                                            self.remote.source == Some(source),
                                            color,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.choose_remote_source(Some(source), cx);
                                            }),
                                        )
                                    },
                                )),
                        ),
                ),
            )
            .child(match self.remote.source {
                Some(source) => self.remote_library(source, color, cx).into_any_element(),
                None if self.audio_cache.open => self.cached_library(color, cx).into_any_element(),
                None => self.local_library(color, cx),
            })
            .into_any_element()
    }

    fn cached_library(&self, color: Palette, cx: &mut Context<Self>) -> Div {
        let language = self.snapshot.ui_language;
        let cache = &self.audio_cache;
        let entries = cache.entries.as_deref().unwrap_or_default();
        let count = entries.len();
        let selected = cache.selected.len();
        let clear_label = if cache.clearing {
            tr(language, "正在清理…", "Clearing…").to_owned()
        } else {
            tr_format!(
                language,
                "清理所选（{selected}）",
                "Clear Selected ({selected})"
            )
        };
        color
            .panel()
            .p(CARD_GUTTER)
            .gap(px(5.))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        column()
                            .gap(px(2.))
                            .child(heading(tr(language, "已缓存歌曲", "Cached Tracks")))
                            .when(count > 0, |header| {
                                header.child(muted(
                                    tr_format!(language, "共 {count} 首", "{count} cached"),
                                    color,
                                ))
                            }),
                    )
                    .when(count > 0, |header| {
                        header.child(
                            label("clear-selected-cache", clear_label)
                                .danger()
                                .disabled(selected == 0 || cache.clearing)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.clear_selected_audio(cx)),
                                ),
                        )
                    }),
            )
            .when_some(cache.load_error.as_ref(), |panel, error| {
                panel.child(
                    row()
                        .flex_wrap()
                        .gap(px(6.))
                        .py(px(8.))
                        .child(muted(message(language, error).to_owned(), color))
                        .child(
                            label("retry-cache-list", tr(language, "重试", "Retry"))
                                .on_click(cx.listener(|this, _, _, cx| this.load_audio_cache(cx))),
                        ),
                )
            })
            .when(count == 0 && cache.load_error.is_none(), |panel| {
                let status = if cache.loading && cache.entries.is_none() {
                    tr(language, "正在读取缓存…", "Loading cached tracks…")
                } else {
                    tr(language, "暂无缓存的歌曲。", "No cached tracks.")
                };
                panel.child(muted(status, color).py(px(16.)))
            })
            .children(entries.iter().map(|entry| {
                let track = &entry.track;
                let target = AudioCacheTarget::for_track(track);
                let checked = cache.selected.contains(&target);
                let bytes = entry.size as f64;
                let size = if bytes < 1024. * 1024. {
                    format!("{:.0} KiB", (bytes / 1024.).ceil())
                } else {
                    format!("{:.1} MiB", bytes / (1024. * 1024.))
                };
                let artist = track_artist(track, language);
                let subtitle = if artist.is_empty() {
                    size
                } else {
                    format!("{artist} · {size}")
                };
                let play_track = track.clone();
                row()
                    .id(SharedString::from(format!(
                        "cached-{}-{}",
                        track.bvid, track.cid
                    )))
                    .min_h(px(52.))
                    .gap(px(9.))
                    .px(px(6.))
                    .border_b_1()
                    .border_color(color.divider())
                    .child(
                        Checkbox::new("select-cached-track")
                            .flex_shrink_0()
                            .checked(checked)
                            .disabled(cache.clearing)
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                if *checked {
                                    this.audio_cache.selected.insert(target.clone());
                                } else {
                                    this.audio_cache.selected.remove(&target);
                                }
                                cx.notify();
                            })),
                    )
                    .child(track_labels(&track.title, &subtitle, color))
                    .child(timestamp(track.duration_ms, color))
                    .child(
                        label("play-cached-track", tr(language, "播放", "Play"))
                            .icon(ico("bili/play.svg"))
                            .flex_shrink_0()
                            .disabled(cache.clearing && checked)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.play_track(&play_track, window, cx);
                            })),
                    )
            }))
    }

    fn remote_library(&self, source: Source, color: Palette, cx: &mut Context<Self>) -> Div {
        let language = self.snapshot.ui_language;
        let state = &self.remote;
        color
            .panel()
            .p(CARD_GUTTER)
            .gap(px(8.))
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        heading(
                            state
                                .folder
                                .as_ref()
                                .map_or(source.title(language), |folder| &folder.title)
                                .to_owned(),
                        )
                        .min_w_0()
                        .flex_1()
                        .truncate(),
                    )
                    .when(state.folder.is_some(), |bar| {
                        bar.child(
                            label(
                                "remote-back",
                                tr(language, "返回收藏夹", "Back to Favorites"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_remote_source(Some(Source::Favorites), cx);
                            })),
                        )
                        .child(
                            label(
                                "remote-append",
                                tr(language, "全部加入播放列表", "Add All to Queue"),
                            )
                            .primary()
                            .disabled(
                                state.busy
                                    || !state.loaded
                                    || state.listing.items.is_empty() && !state.has_more(),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.append_remote_folder(cx))),
                        )
                    }),
            )
            .when(source == Source::Following, |view| {
                view.child(muted(
                    tr(
                        language,
                        "播放歌单时自动检查新投稿，不自动缓存音频。",
                        "Checks for new uploads on playback. Audio is not downloaded.",
                    ),
                    color,
                ))
            })
            .when_some(state.error.as_ref(), |view, error| {
                view.child(
                    row()
                        .gap(px(8.))
                        .child(
                            muted(message(language, &error.message).to_owned(), color)
                                .flex_1()
                                .min_w_0(),
                        )
                        .when(error.code == "account_required", |bar| {
                            bar.child(
                                label("remote-retry-account", tr(language, "重试", "Retry"))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.load_remote(false, cx)),
                                    ),
                            )
                            .child(
                                label("remote-login", tr(language, "账号设置", "Account Settings"))
                                    .primary()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.remote.reset(None);
                                        this.page = Page::Settings;
                                        this.login.refresh(&this.engine, &this.tx);
                                        cx.notify();
                                    })),
                            )
                        })
                        .when(error.code != "account_required" && !state.loaded, |bar| {
                            bar.child(
                                label("remote-retry", tr(language, "重试", "Retry")).on_click(
                                    cx.listener(|this, _, _, cx| this.load_remote(false, cx)),
                                ),
                            )
                        }),
                )
            })
            .when_some(state.message.as_ref(), |view, notice| {
                let text = match *notice {
                    FolderNotice::Empty => tr(
                        language,
                        "收藏夹里没有可加入播放列表的视频。",
                        "This folder contains no videos to add to the queue.",
                    )
                    .to_owned(),
                    FolderNotice::Added { count, skipped: 0 } => {
                        tr_format!(language, "已加入 {count} 首", "Added {count}")
                    }
                    FolderNotice::Added { count, skipped } => {
                        tr_format!(
                            language,
                            "已加入 {count} 首，跳过 {skipped} 项",
                            "Added {count}, skipped {skipped}"
                        )
                    }
                };
                view.child(muted(text, color))
            })
            .when(
                state.loaded && state.listing.folders.is_empty() && state.listing.items.is_empty(),
                |view| {
                    view.child(
                        muted(
                            tr(
                                language,
                                "此列表暂无可播放的视频。",
                                "There are no playable videos in this list.",
                            ),
                            color,
                        )
                        .py(px(12.)),
                    )
                },
            )
            .when(state.listing.truncated, |view| {
                view.child(muted(
                    tr(
                        language,
                        "哔哩哔哩只返回了部分稍后再看条目。",
                        "Bilibili returned only some Watch Later items.",
                    ),
                    color,
                ))
            })
            .children(
                state
                    .listing
                    .folders
                    .iter()
                    .enumerate()
                    .map(|(index, folder)| {
                        let open = folder.clone();
                        let following = source == Source::Following;
                        let action = if following {
                            if self
                                .snapshot
                                .playlists
                                .iter()
                                .any(|l| l.creator_id == Some(folder.id as u64))
                            {
                                tr(language, "更新歌单", "Update playlist")
                            } else {
                                tr(language, "保存为歌单", "Save as playlist")
                            }
                        } else {
                            tr(language, "打开", "Open")
                        };
                        row()
                            .min_w_0()
                            .gap(px(9.))
                            .child(cover(
                                &folder.cover_url,
                                &format!("remote-folder-{}", folder.id),
                                40.,
                                color,
                            ))
                            .child(
                                column()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().child(folder.title.clone()))
                                    .child(muted(
                                        if following {
                                            format!("UID {}", folder.id)
                                        } else {
                                            tr_format!(language, "{} 项", "{} items", folder.count)
                                        },
                                        color,
                                    )),
                            )
                            .child(
                                label(("remote-folder", index), action)
                                    .disabled(state.busy)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if following {
                                            this.save_creator(&open, cx)
                                        } else {
                                            this.open_remote_folder(open.clone(), cx)
                                        }
                                    })),
                            )
                    }),
            )
            .children(state.listing.items.iter().enumerate().map(|(index, item)| {
                let play = item.clone();
                row()
                    .min_w_0()
                    .gap(px(9.))
                    .child(cover(&item.cover_url, &item.bvid, 40., color))
                    .child(
                        column()
                            .min_w_0()
                            .flex_1()
                            .child(div().truncate().child(item.title.clone()))
                            .child(muted(item.artist.clone(), color).truncate()),
                    )
                    .when(item.duration_ms > 0, |row| {
                        row.child(timestamp(item.duration_ms, color).flex_shrink_0())
                    })
                    .child(
                        label(
                            ("remote-item", index),
                            if item.position_ms > 0 {
                                tr(language, "继续播放", "Resume")
                            } else {
                                tr(language, "播放", "Play")
                            },
                        )
                        .flex_shrink_0()
                        .disabled(state.busy)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.play_remote(play.clone(), cx)),
                        ),
                    )
            }))
            .when(state.busy, |view| {
                view.child(muted(
                    tr(language, "正在读取 B 站…", "Loading from Bilibili…"),
                    color,
                ))
            })
            .when(state.has_more(), |view| {
                view.child(
                    label("remote-load-more", tr(language, "加载更多", "Load More"))
                        .disabled(state.busy)
                        .on_click(cx.listener(|this, _, _, cx| this.load_remote(true, cx))),
                )
            })
    }

    fn local_library(&self, color: Palette, cx: &mut Context<Self>) -> AnyElement {
        let language = self.snapshot.ui_language;
        let show_history = self.selected_list.is_none();
        let playlist = self
            .selected_list
            .and_then(|id| self.snapshot.playlists.iter().find(|list| list.id == id));
        let (title, tracks) = if show_history {
            (
                tr(language, "播放历史", "Playback History"),
                self.snapshot.history.as_slice(),
            )
        } else {
            playlist.map_or((tr(language, "喜欢", "Liked"), &[][..]), |list| {
                let title = if list.id == LIKED_PLAYLIST_ID {
                    tr(language, "喜欢", "Liked")
                } else {
                    &list.name
                };
                (title, list.tracks.as_slice())
            })
        };
        let play_all = tracks.to_vec();
        let creator_list = playlist.filter(|l| l.creator_id.is_some()).map(|l| l.id);
        column()
            .gap(SECTION_GAP)
            .when(!show_history, |library| {
                library.child(
                    color
                        .panel()
                        .p(CARD_GUTTER)
                        .gap(px(10.))
                        .child(
                            row()
                                .justify_between()
                                .flex_wrap()
                                .gap(px(8.))
                                .child(heading(tr(language, "本机歌单", "Local Playlists")))
                                .child(
                                    row()
                                        .flex_wrap()
                                        .gap(px(5.))
                                        .child(
                                            label(
                                                "library-history",
                                                tr(language, "播放历史", "Playback History"),
                                            )
                                            .on_click(
                                                cx.listener(|this, _, _, cx| {
                                                    this.open_library_history(cx)
                                                }),
                                            ),
                                        )
                                        .child(
                                            label(
                                                "local-file",
                                                tr(language, "打开本地音频", "Open Local Audio"),
                                            )
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.pick_files(cx)),
                                            ),
                                        )
                                        .child(
                                            Button::new("new-list")
                                                .small()
                                                .primary()
                                                .label(tr(language, "新建歌单", "New Playlist"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.edit_playlist_name(
                                                        LibraryInput::Create,
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                        ),
                                ),
                        )
                        .when(self.name_editor.is_some(), |this| {
                            this.child(
                                row()
                                    .gap(px(6.))
                                    .child(Input::new(&self.name_input).w(px(250.)).small())
                                    .child(
                                        label("save-list-name", tr(language, "保存", "Save"))
                                            .primary()
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_playlist_name(window, cx)
                                            })),
                                    )
                                    .child(
                                        label("cancel-list-name", tr(language, "取消", "Cancel"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.name_editor = None;
                                                this.main_focus.focus(window);
                                                cx.notify();
                                            })),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .id("library-tabs")
                                .flex()
                                .items_center()
                                .overflow_x_scroll()
                                .child(choice_group("library-playlists", color, cx).children(
                                    self.snapshot.playlists.iter().map(|list| {
                                        let id = list.id;
                                        choice(
                                            ("playlist", id as usize),
                                            if id == LIKED_PLAYLIST_ID {
                                                tr(language, "喜欢", "Liked").into()
                                            } else {
                                                list.name.clone()
                                            },
                                            self.selected_list == Some(id),
                                            color,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.selected_list = Some(id);
                                                this.library_scroll = ScrollHandle::new();
                                                cx.notify();
                                            }),
                                        )
                                    }),
                                )),
                        ),
                )
            })
            .child(
                color
                    .panel()
                    .p(CARD_GUTTER)
                    .gap(px(5.))
                    .child(
                        row()
                            .justify_between()
                            .gap(px(6.))
                            .when(show_history, |header| {
                                header.child(
                                    control(
                                        "history-back",
                                        "icons/arrow-left.svg",
                                        tr(language, "返回歌单", "Back to Playlists"),
                                    )
                                    .flex_shrink_0()
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.selected_list = Some(LIKED_PLAYLIST_ID);
                                            this.library_scroll = ScrollHandle::new();
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .child(heading(title.to_owned()).min_w_0().flex_1())
                            .child(
                                row()
                                    .flex_shrink_0()
                                    .gap(px(3.))
                                    .when_some(
                                        self.selected_list.filter(|id| *id != LIKED_PLAYLIST_ID),
                                        |buttons, id| {
                                            buttons
                                                .child(
                                                    label(
                                                        "rename-list",
                                                        tr(language, "重命名", "Rename"),
                                                    )
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.edit_playlist_name(
                                                                LibraryInput::Rename(id),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                                )
                                                .child(
                                                    label(
                                                        "delete-list",
                                                        tr(language, "删除", "Delete"),
                                                    )
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.confirm_delete_list(
                                                                id, window, cx,
                                                            );
                                                        },
                                                    )),
                                                )
                                        },
                                    )
                                    .when(show_history && !tracks.is_empty(), |buttons| {
                                        buttons.child(
                                            label("clear-history", tr(language, "清空", "Clear"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.command(json!({"op":"clear_history"}), cx);
                                                })),
                                        )
                                    })
                                    .child(
                                        label("play-library", tr(language, "播放全部", "Play All"))
                                            .primary()
                                            .disabled(tracks.is_empty())
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.play_tracks(play_all.clone(), window, cx);
                                                if let Some(id) = creator_list {
                                                    this.refresh_creator(id);
                                                }
                                            })),
                                    ),
                            ),
                    )
                    .when(tracks.is_empty(), |panel| {
                        let message = if show_history {
                            tr(
                                language,
                                "暂无播放记录。",
                                "Your playback history is empty.",
                            )
                        } else {
                            tr(
                                language,
                                "添加曲目后，它们会显示在这里。",
                                "Tracks you add will appear here.",
                            )
                        };
                        panel.child(muted(message, color).py(px(16.)))
                    })
                    .children(tracks.iter().enumerate().map(|(index, track)| {
                        self.track_row(
                            "library",
                            index,
                            track,
                            playlist.map_or(TrackContext::History, |list| TrackContext::Playlist {
                                id: list.id,
                                index,
                                len: tracks.len(),
                            }),
                            false,
                            color,
                            cx,
                        )
                    })),
            )
            .into_any_element()
    }

    fn account_settings(&self, color: Palette, cx: &mut Context<Self>) -> Div {
        let language = self.snapshot.ui_language;
        use crate::login::{Flow, Session};

        let signed_in = matches!(self.login.session, Session::SignedIn { .. });
        let status = if self.login.checking {
            tr(language, "正在检查登录状态…", "Checking sign-in status…").into()
        } else {
            match &self.login.session {
                Session::Guest => tr(language, "未登录", "Signed out").into(),
                Session::Expired => tr(
                    language,
                    "登录已过期，请重新扫码。",
                    "Your session expired. Scan a new code to sign in.",
                )
                .into(),
                Session::SignedIn {
                    name,
                    persistent: true,
                } => tr_format!(language, "已登录 · {name}", "Signed in · {name}"),
                Session::SignedIn {
                    name,
                    persistent: false,
                } => {
                    tr_format!(
                        language,
                        "已登录 · {name}（仅本次使用有效）",
                        "Signed in · {name} (this session only)"
                    )
                }
            }
        };
        let action = match &self.login.flow {
            Flow::Starting | Flow::Code(_) => {
                label("cancel-account-login", tr(language, "取消", "Cancel")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.login.cancel(&this.engine, &this.tx);
                        cx.notify();
                    },
                ))
            }
            Flow::SigningOut => label(
                "account-sign-out-pending",
                tr(language, "正在退出…", "Signing out…"),
            )
            .disabled(true),
            Flow::Idle if signed_in => {
                label("account-sign-out", tr(language, "退出登录", "Sign Out"))
                    .disabled(self.login.checking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.login.sign_out(&this.engine, &this.tx);
                        cx.notify();
                    }))
            }
            Flow::Idle => label(
                "account-start-login",
                tr(language, "登录哔哩哔哩", "Sign In to Bilibili"),
            )
            .primary()
            .disabled(self.login.checking || self.login.awaiting_code)
            .on_click(cx.listener(|this, _, _, cx| {
                this.login.start(&this.engine, &this.tx);
                cx.notify();
            })),
        };
        color
            .panel()
            .p(CARD_GUTTER)
            .gap(px(12.))
            .child(
                row()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(heading(tr(language, "哔哩哔哩账号", "Bilibili Account")))
                            .child(muted(status, color).truncate()),
                    )
                    .child(div().flex_shrink_0().child(action)),
            )
            .when(matches!(self.login.flow, Flow::Starting), |panel| {
                panel.child(muted(
                    tr(language, "正在检查登录状态…", "Checking sign-in status…"),
                    color,
                ))
            })
            .when(
                matches!(self.login.flow, Flow::Idle) && self.login.awaiting_code,
                |panel| {
                    panel.child(muted(
                        tr(language, "正在结束扫码…", "Canceling QR sign-in…"),
                        color,
                    ))
                },
            )
            .when_some(
                match &self.login.flow {
                    Flow::Code(attempt) => Some(attempt),
                    _ => None,
                },
                |panel, attempt| {
                    let instruction = if attempt.scanned {
                        tr(
                            language,
                            "已扫码，请在手机上确认登录。",
                            "Code scanned. Confirm sign-in on your phone.",
                        )
                    } else {
                        tr(
                            language,
                            "打开哔哩哔哩 App，扫描二维码登录。",
                            "Scan the QR code with the Bilibili app to sign in.",
                        )
                    };
                    panel.child(
                        column()
                            .items_center()
                            .gap(px(10.))
                            .child(login_qr_view(attempt.code.clone()))
                            .child(muted(instruction, color).text_center()),
                    )
                },
            )
            .when_some(self.login.message.as_ref(), |panel, status| {
                panel.child(muted(message(language, status).to_owned(), color))
            })
    }

    fn lan_settings(&self, color: Palette, cx: &mut Context<Self>) -> Div {
        let language = self.snapshot.ui_language;
        let host = &self.lan.status.host;
        color.panel().p(CARD_GUTTER).gap(px(12.))
            .child(heading(tr(language, "局域网同步", "Local Network Sync")))
            .child(muted(tr(language, "电脑和手机连接同一个局域网后，可同步哔哩哔哩曲目的喜欢、歌单和播放列表。", "Connect your computer and phone to the same local network to sync liked Bilibili tracks, playlists, and the queue."), color))
            .when(host.running, |panel| {
                panel.child(muted(tr_format!(language, "已开启 · {}", "On · {}", host.address.as_deref().unwrap_or_default()), color))
                    .child(row().flex_wrap().gap(px(8.))
                        .child(label("lan-invite", tr(language, "生成配对码", "Generate Pairing Code")).disabled(self.lan.busy)
                            .on_click(cx.listener(|this, _, _, cx| this.request_lan(json!({"op":"lan_invite"}), cx))))
                        .when(host.pairing_code.is_some(), |actions| {
                            actions.child(label("lan-copy", tr(language, "复制配对码", "Copy Pairing Code"))
                                .on_click(cx.listener(|this, _, _, cx| this.copy_lan_code(cx))))
                        })
                        .child(label("lan-stop", tr(language, "关闭同步", "Turn Off Sync")).disabled(self.lan.busy)
                            .on_click(cx.listener(|this, _, _, cx| this.request_lan(json!({"op":"lan_stop"}), cx)))))
                    .when(host.pairing_code.is_some(), |panel| {
                        panel.child(muted(tr(language, "配对码五分钟内有效，可配对一台手机。", "This code pairs one phone and expires in five minutes."), color))
                    })
            })
            .when(!host.running, |panel| {
                panel.when(host.addresses.len() > 1, |panel| {
                    panel.child(muted(tr(language, "选择手机所在网络的地址", "Choose the address on your phone’s network"), color))
                        .child(
                            row().id("lan-addresses-scroll").overflow_x_scroll().child(
                                choice_group("lan-addresses", color, cx).children(
                                    host.addresses.iter().enumerate().map(|(index, address)| {
                                        let address = address.clone();
                                        choice(
                                            ("lan-address", index),
                                            address.clone(),
                                            self.lan.selected_address.as_ref() == Some(&address),
                                            color,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.lan.selected_address = Some(address.clone());
                                            cx.notify();
                                        }))
                                    }),
                                ),
                            ),
                        )
                }).child(row().child(label("lan-start", tr(language, "开启同步", "Turn On Sync"))
                    .disabled(self.lan.busy || self.lan.selected_address.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_lan(json!({"op":"lan_start", "address": this.lan.selected_address}), cx);
                    }))))
                    .when(host.addresses.is_empty(), |panel| {
                        panel.child(muted(tr(language, "连接 Wi-Fi 或有线网络后可以开启同步。", "Connect to Wi-Fi or Ethernet to turn on sync."), color))
                    })
            })
            .when(!host.devices.is_empty(), |panel| {
                panel.child(heading(tr(language, "已配对设备", "Paired Devices")).text_size(px(14.)))
                    .children(host.devices.iter().enumerate().map(|(index, device)| {
                        let id = device.id.clone();
                        row().gap(px(8.)).justify_between()
                            .child(muted(device.name.clone(), color).min_w_0().truncate())
                            .child(div().flex_shrink_0().child(label(("lan-forget", index), tr(language, "解除配对", "Unpair"))
                                .disabled(self.lan.busy).on_click(cx.listener(move |this, _, _, cx| {
                                    this.request_lan(json!({"op":"lan_forget", "device_id": id}), cx);
                                }))))
                    }))
            })
            .when_some(host.last_sync, |panel, last| {
                let elapsed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default().as_secs().saturating_sub(last);
                let status = match elapsed {
                    0..60 => tr(language, "上次同步于刚刚", "Last synced just now").into(),
                    60..3600 => tr_format!(language, "上次同步于 {} 分钟前", "Last synced {} min ago", elapsed / 60),
                    3600..86400 => tr_format!(language, "上次同步于 {} 小时前", "Last synced {} hr ago", elapsed / 3600),
                    _ => tr_format!(language, "上次同步于 {} 天前", "Last synced {} d ago", elapsed / 86400),
                };
                panel.child(muted(status, color))
            })
            .when_some(self.lan.message.as_ref(), |panel, status| panel.child(muted(message(language, status).to_owned(), color)))
    }

    fn settings(&self, color: Palette, cx: &mut Context<Self>) -> AnyElement {
        let language = self.snapshot.ui_language;
        column()
            .gap(SECTION_GAP)
            .child(
                color
                    .panel()
                    .p(CARD_GUTTER)
                    .gap(px(10.))
                    .child(heading(tr(language, "外观", "Appearance")))
                    .child(row().child(choice_group("appearance-options", color, cx).children(
                        [("system", tr(language, "跟随系统", "System")), ("light", tr(language, "浅色", "Light")), ("dark", tr(language, "深色", "Dark"))].map(
                            |(theme, name)| {
                                choice(theme, name, self.snapshot.theme == theme, color)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.change_theme(theme, window, cx)
                                    }))
                            },
                        ),
                    )))
                    .child(self.theme_swatches(color, cx))
                    .child(heading(tr(language, "界面语言", "Interface Language")).text_size(px(14.)))
                    .child(row().child(choice_group("language-options", color, cx).children(
                        [("lang-zh", "简体中文", UiLanguage::ZhCn), ("lang-en", "English", UiLanguage::En)]
                            .map(|(id, name, value)| {
                                choice(id, name, language == value, color)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.change_ui_language(value, window, cx)
                                    }))
                            }),
                    )))
                    .when_some(self.font_picker.as_ref(), |panel, picker| {
                        panel
                            .child(heading(tr(language, "界面字体", "Interface Font")).text_size(px(14.)))
                            .child(
                                div().w(px(285.)).max_w_full().h(COMBO_HEIGHT).child(
                                    Select::new(&picker.state)
                                        .small()
                                        .h(COMBO_HEIGHT)
                                        .rounded(COMBO_RADIUS)
                                        .placeholder(font_picker::system_default(language))
                                        .search_placeholder(tr(language, "搜索字体", "Search fonts"))
                                        .empty(muted(tr(language, "未找到字体", "No matching fonts"), color).p(px(8.))),
                                ),
                            )
                    }),
            )
            .child(
                color
                    .panel()
                    .p(CARD_GUTTER)
                    .gap(px(10.))
                    .child(heading(tr(language, "点击关闭按钮时", "When closing the window")))
                    .child(row().child(choice_group("close-options", color, cx).children(
                        [
                            ("close-to-tray", tr(language, "最小化到系统托盘", "Minimize to system tray"), true),
                            ("close-to-quit", tr(language, "退出应用", "Quit app"), false),
                        ].map(|(id, name, to_tray)| {
                            choice(id, name, self.window_settings.close_to_tray == to_tray, color)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change_close_behavior(to_tray, cx)
                                }))
                        }),
                    )))
                    .when(self.window_settings.close_to_tray, |panel| {
                        panel.child(muted(tr(language, "可从托盘菜单退出。系统托盘不可用时，窗口会最小化。", "Quit from the tray menu. If there is no system tray, the window minimizes instead."), color))
                    }),
            )
            .child(
                color
                    .panel()
                    .p(CARD_GUTTER)
                    .gap(px(10.))
                    .child(heading(tr(language, "播放", "Playback")))
                    .child(
                        row().child(choice_group("playback-mode-options", color, cx)
                            .children(PlayMode::ALL.into_iter().enumerate().map(|(index, mode)| {
                                choice(("play-mode", index), mode.label(language), self.snapshot.mode == mode, color)
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.change_mode(mode, cx)
                                        }),
                                    )
                            }))),
                    )
                    .child(muted(tr(language, "自动音质优先选择当前可用、设备能播放的音频。", "Auto quality picks the best available audio your device can play."), color)),
            )
            .child(self.account_settings(color, cx))
            .child(self.lan_settings(color, cx))
            .child(
                color
                    .panel()
                    .p(CARD_GUTTER)
                    .gap(px(8.))
                    .child(heading(tr(language, "关于 BiliMusic", "About BiliMusic")))
                    .child(muted(
                        tr_format!(language, "版本 {} · GPUI + Rust", "Version {} · GPUI + Rust", env!("CARGO_PKG_VERSION")),
                        color,
                    ))
                    .child(muted(tr(language, "使用公开的 B 站内容或设备上的音频文件。", "Play public Bilibili videos or audio files on your device."), color))
                    .child(muted(tr(language, "非 B 站官方产品，仅供个人学习和交流。", "An independent app for personal learning and sharing."), color))
                    .child(div().h(px(1.)).bg(color.divider()))
                    .child(heading(tr(language, "支持创作", "Support Development")))
                    .child(muted(
                        tr(language, "如果 BiliMusic 对你有帮助，欢迎使用微信或支付宝扫码赞赏，支持后续开发。", "If you find BiliMusic helpful, scan a WeChat Pay or Alipay code to support development."),
                        color,
                    ))
                    .child(
                        row().items_start().flex_wrap().gap(px(14.)).children(
                            [
                                (tr(language, "微信", "WeChat Pay"), "support/wechat.jpg"),
                                (tr(language, "支付宝", "Alipay"), "support/alipay.jpg"),
                            ]
                            .map(|(name, path)| {
                                column()
                                    .w(px(204.))
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(px(7.))
                                    .child(
                                        artwork(path)
                                            .w_full()
                                            .h(px(286.))
                                            .object_fit(ObjectFit::Contain),
                                    )
                                    .child(muted(name, color))
                            }),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn theme_swatches(&self, color: Palette, cx: &mut Context<Self>) -> Div {
        let language = self.snapshot.ui_language;
        let accent_name =
            |accent: ThemeAccent| tr(language, accent.label(), accent.english_label());
        let selected = self.snapshot.theme_accent;
        column()
            .gap(px(5.))
            .child(
                row()
                    .justify_between()
                    .child(heading(tr(language, "界面主题", "Interface Theme")).text_size(px(14.)))
                    .child(muted(accent_name(selected), color)),
            )
            .child(
                choice_group("theme-accents", color, cx).children(
                    ThemeAccent::ALL
                        .into_iter()
                        .enumerate()
                        .map(|(index, accent)| {
                            let name = accent_name(accent);
                            Button::new(("theme-accent", index))
                                .compact()
                                .rounded(px(8.))
                                .w(px(60.))
                                .h(px(62.))
                                .selected(accent == selected)
                                .tooltip(name)
                                .child(
                                    column()
                                        .items_center()
                                        .text_color(if accent == selected { color.teal } else { color.ink })
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .size(px(34.))
                                                .rounded(px(6.))
                                                .border_1()
                                                .border_color(if accent == ThemeAccent::Black {
                                                    color.ink.opacity(0.48)
                                                } else {
                                                    color.edge.opacity(0.6)
                                                })
                                                .bg(rgb(accent.rgb())),
                                        )
                                        .child(div().text_size(px(11.)).child(name)),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.change_theme_accent(accent, window, cx);
                                }))
                        }),
                ),
            )
    }

    fn track_row(
        &self,
        scope: &'static str,
        index: usize,
        track: &Track,
        context: TrackContext,
        selected: bool,
        color: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let language = self.snapshot.ui_language;
        let play_track = track.clone();
        let id = SharedString::from(format!("{scope}-{index}-play"));
        let actions = self.track_actions(scope, index, track, context, cx);
        row()
            .h(px(52.))
            .gap(px(11.))
            .px(px(6.))
            .when(index > 0 && !selected, |row| {
                row.border_t_1().border_color(color.divider())
            })
            .when(selected, |row| row.rounded(px(9.)).bg(color.tint))
            .child(cover(&track.cover_url, &track.title, ROW_COVER, color))
            .child(track_labels(
                &track.title,
                track_artist(track, language),
                color,
            ))
            .child(timestamp(track.duration_ms, color))
            .child(
                control(id, "bili/play.svg", tr(language, "播放曲目", "Play Track")).on_click(
                    cx.listener(move |this, _, window, cx| {
                        if let TrackContext::Playlist { id, .. } = context
                            && let Some(tracks) = this
                                .snapshot
                                .playlists
                                .iter()
                                .find(|list| list.id == id)
                                .and_then(|list| {
                                    let selected = list
                                        .tracks
                                        .iter()
                                        .position(|track| track.same_recording(&play_track))?;
                                    Some(list.tracks[selected..].to_vec())
                                })
                        {
                            this.play_tracks(tracks, window, cx);
                            this.refresh_creator(id);
                        } else {
                            this.play_track(&play_track, window, cx);
                        }
                    }),
                ),
            )
            .child(actions)
            .into_any_element()
    }

    fn track_actions(
        &self,
        scope: &'static str,
        index: usize,
        track: &Track,
        context: TrackContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let language = self.snapshot.ui_language;
        let track = track.clone();
        let lists = self
            .snapshot
            .playlists
            .iter()
            .filter(|list| list.id != 1)
            .map(|list| (list.id, list.name.clone()))
            .collect::<Vec<_>>();
        let favorite = self.snapshot.is_favorite(&track);
        let queued = self.snapshot.has_queued(&track);
        let menu_action = menu_dispatcher(cx);
        let player = cx.entity().downgrade();
        control(SharedString::from(format!("{scope}-{index}-more")), "bili/more.svg", tr(language, "曲目操作", "Track Actions"))
            .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, cx| {
                let command = |title, request| menu_item(title, request, menu_action.clone());
                let mut menu = menu
                    .item(command(tr(language, "下一首播放", "Play Next"), json!({"op":"play_next","track":track})))
                    .item(command(if queued { tr(language, "已在播放列表", "Already in Queue") } else { tr(language, "加入播放列表", "Add to Queue") },
                        json!({"op":"append","track":track})).disabled(queued))
                    .item(command(if favorite { tr(language, "移出喜欢", "Remove from Liked") } else { tr(language, "加入喜欢", "Add to Liked") }, json!({"op":"toggle_favorite","track":track})));
                for (id, name) in &lists {
                    menu = menu.item(menu_item(tr_format!(language, "加入「{name}」", "Add to “{name}”"), json!({
                        "op":"playlist_add","id":id,"track":track
                    }), menu_action.clone()));
                }
                match context {
                    TrackContext::Normal => {}
                    TrackContext::History => {
                        menu = menu.separator().item(command(tr(language, "从历史移除", "Remove from History"),
                            json!({"op":"history_remove","bvid":track.bvid,"cid":track.cid})));
                    }
                    TrackContext::Playlist { id, index, len } => {
                        menu = menu.separator().item(command(tr(language, "从歌单移除", "Remove from Playlist"),
                            json!({"op":"playlist_remove","id":id,"bvid":track.bvid,"cid":track.cid})));
                        if index > 0 {
                            menu = menu.item(command(tr(language, "上移", "Move Up"),
                                json!({"op":"playlist_move","id":id,"bvid":track.bvid,"cid":track.cid,"index":index-1})));
                        }
                        if index + 1 < len {
                            menu = menu.item(command(tr(language, "下移", "Move Down"),
                                json!({"op":"playlist_move","id":id,"bvid":track.bvid,"cid":track.cid,"index":index+1})));
                        }
                    }
                }
                if track.local_path.is_none() {
                    menu = menu.separator()
                        .when_some(cache_track_menu_item(&track, &player, cx), PopupMenu::item)
                        .link(tr(language, "在 B 站打开", "Open on Bilibili"), format!("https://www.bilibili.com/video/{}/", track.bvid));
                }
                menu
            }).into_any_element()
    }

    fn queue(&self, color: Palette, wide: bool, cx: &mut Context<Self>) -> Div {
        let language = self.snapshot.ui_language;
        let current = self.snapshot.current();
        let length = self.snapshot.queue.len();
        let current_index = self
            .snapshot
            .current_id
            .and_then(|id| self.snapshot.queue.iter().position(|entry| entry.id == id));
        color
            .panel()
            .when(wide, |panel| panel.w(px(330.)))
            .when(!wide, |panel| panel.w_full())
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .p(px(12.))
            .gap(px(7.))
            .child(
                row()
                    .justify_between()
                    .child(heading(tr(language, "播放列表", "Queue")))
                    .child(
                        row()
                            .gap(px(4.))
                            .when(length > 0, |row| {
                                row.child(
                                    label("clear-queue", tr(language, "清空", "Clear")).on_click(
                                        cx.listener(|this, _, window, cx| {
                                            this.change_selection(
                                                json!({"op":"clear_queue"}),
                                                false,
                                                true,
                                                window,
                                                cx,
                                            );
                                        }),
                                    ),
                                )
                            })
                            .child(
                                control(
                                    "queue-close",
                                    "icons/close.svg",
                                    tr(language, "关闭播放列表", "Close Queue"),
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if wide {
                                            this.queue_open = false;
                                        } else {
                                            this.narrow_queue_open = false;
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .when_some(current, |panel, entry| {
                panel.child(
                    column()
                        .id("queue-current")
                        .gap(px(7.))
                        .child(muted(
                            if self.wants_play && self.play_state == Playback::Playing {
                                tr(language, "正在播放", "Now Playing")
                            } else {
                                tr(language, "当前曲目", "Current Track")
                            },
                            color,
                        ))
                        .child(self.queue_row(entry, current_index, length, true, color, cx)),
                )
            })
            .child(
                column()
                    .id("queue-content")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(3.))
                    .when(length > 0, |list| {
                        list.child(
                            muted(tr(language, "列表中的歌曲", "Queued Tracks"), color).py(px(4.)),
                        )
                    })
                    .when(length == 0, |list| {
                        list.child(
                            muted(
                                tr(
                                    language,
                                    "从搜索结果或歌单添加曲目。",
                                    "Add tracks from search results or a playlist.",
                                ),
                                color,
                            )
                            .py(px(13.)),
                        )
                    })
                    .children(
                        self.snapshot
                            .queue
                            .iter()
                            .enumerate()
                            .map(|(index, entry)| {
                                self.queue_row(
                                    entry,
                                    Some(index),
                                    length,
                                    Some(entry.id) == self.snapshot.current_id,
                                    color,
                                    cx,
                                )
                            }),
                    ),
            )
    }

    fn queue_row(
        &self,
        entry: &QueueEntry,
        index: Option<usize>,
        len: usize,
        current: bool,
        color: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let language = self.snapshot.ui_language;
        let id = entry.id;
        let track = entry.track.clone();
        let queued = self.snapshot.has_queued(&track);
        let dispatch = menu_dispatcher(cx);
        let player = cx.entity().downgrade();
        let build_menu = move |menu: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
            let mut menu =
                menu.when_some(cache_track_menu_item(&track, &player, cx), PopupMenu::item);
            let Some(index) = index else {
                return menu.item(
                    menu_item(
                        if queued {
                            tr(language, "已在播放列表", "Already in Queue")
                        } else {
                            tr(language, "加入播放列表", "Add to Queue")
                        },
                        json!({"op":"append","track":track}),
                        dispatch.clone(),
                    )
                    .disabled(queued),
                );
            };
            if index > 0 {
                menu = menu.item(menu_item(
                    tr(language, "上移", "Move Up"),
                    json!({"op":"move","id":id,"index":index-1}),
                    dispatch.clone(),
                ));
            }
            if index + 1 < len {
                menu = menu.item(menu_item(
                    tr(language, "下移", "Move Down"),
                    json!({"op":"move","id":id,"index":index+1}),
                    dispatch.clone(),
                ));
            }
            menu.item(menu_item(
                tr(language, "从播放列表移除", "Remove from Queue"),
                json!({"op":"remove","id":id}),
                dispatch.clone(),
            ))
        };
        let right_hit = Rc::new(Cell::new(false));
        let row_hit = right_hit.clone();
        let track_row = row()
            .h(px(55.))
            .gap(px(8.))
            .px(px(7.))
            .rounded(px(10.))
            .on_mouse_down(MouseButton::Right, move |_, _, _| row_hit.set(true))
            .when(current, |row| {
                row.bg(color.tint).border_1().border_color(color.divider())
            })
            .child(cover(
                &entry.track.cover_url,
                &entry.track.title,
                ROW_COVER,
                color,
            ))
            .child(track_labels(
                &entry.track.title,
                track_artist(&entry.track, language),
                color,
            ))
            .child(timestamp(entry.track.duration_ms, color))
            .child(if current {
                row()
                    .size(px(32.))
                    .flex_shrink_0()
                    .justify_center()
                    .text_color(color.teal)
                    .child(ico("bili/equalizer.svg"))
                    .into_any_element()
            } else {
                control(
                    ("play-queue", id as usize),
                    "bili/play.svg",
                    tr(language, "播放曲目", "Play Track"),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.change_selection(json!({"op":"select","id":id}), true, true, window, cx);
                }))
                .into_any_element()
            })
            .child(
                control(
                    ("queue-menu", id as usize),
                    "bili/more.svg",
                    tr(language, "歌曲操作", "Track Actions"),
                )
                .dropdown_menu_with_anchor(Corner::TopRight, build_menu.clone()),
            );
        div()
            .id(("queue-track", id as usize))
            .child(track_row.context_menu(move |menu, window, cx| {
                // The deferred context-menu builder uses the row's clipped hit test.
                if right_hit.take() {
                    build_menu(menu, window, cx)
                } else {
                    menu
                }
            }))
            .into_any_element()
    }

    fn cache_audio_control(
        &self,
        target: &AudioCacheTarget,
        already_cached: bool,
    ) -> (&'static str, &'static str, bool) {
        let language = self.snapshot.ui_language;
        if already_cached || self.audio_cache.cached.contains(target) {
            ("icons/check.svg", tr(language, "已缓存", "Cached"), true)
        } else if self.audio_cache.downloading.contains(target) {
            (
                "icons/loader-circle.svg",
                tr(language, "正在缓存", "Caching"),
                true,
            )
        } else {
            (
                "bili/download.svg",
                tr(language, "缓存歌曲", "Cache Track"),
                self.audio_cache.clearing,
            )
        }
    }

    fn dock(
        &self,
        color: Palette,
        wide: bool,
        gutter: Pixels,
        queue_open: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let language = self.snapshot.ui_language;
        let current = self.snapshot.current().map(|entry| &entry.track);
        let current_title = current
            .map_or(
                tr(language, "没有正在播放的曲目", "No track playing"),
                |track| track.title.as_str(),
            )
            .to_owned();
        let subtitle = match self.play_state {
            Playback::Loading => tr(language, "正在加载音频…", "Loading audio…").into(),
            Playback::Failed => tr(language, "点击播放以重试", "Press Play to retry").into(),
            _ => current.map_or(String::new(), |track| {
                track_artist(track, language).to_owned()
            }),
        };
        let mode = self.snapshot.mode;
        let mode_slot = px(if wide || language == UiLanguage::En {
            98.
        } else {
            88.
        });
        let mode_picker = Button::new("playback-mode")
            .ghost()
            .small()
            .compact()
            .rounded(px(9.))
            .w(mode_slot)
            .text_size(px(12.))
            .icon(ico(mode.icon()))
            .label(mode.label(language))
            .tooltip(tr(language, "切换播放模式", "Change Playback Mode"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.change_mode(this.snapshot.mode.next_in_dock(), cx);
            }));
        let wants_play = self.wants_play;
        let quality = if self.quality.is_empty() {
            tr(language, "自动音质", "Auto Quality")
        } else if current.is_some_and(|track| track.local_path.is_some()) {
            tr(language, "本地文件", "Local File")
        } else if self.quality == "已缓存" {
            tr(language, "已缓存", "Cached")
        } else {
            &self.quality
        };
        let favorite_button = current.cloned().map(|track| {
            let liked = self.snapshot.is_favorite(&track);
            control(
                "favorite",
                if liked {
                    "bili/hearted.svg"
                } else {
                    "bili/heart.svg"
                },
                if liked {
                    tr(language, "移出喜欢", "Remove from Liked")
                } else {
                    tr(language, "加入喜欢", "Add to Liked")
                },
            )
            .selected(liked)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.command(json!({"op":"toggle_favorite","track":track}), cx);
            }))
        });
        let flank = px(if wide { 240. } else { 156. });
        row()
            .h(px(92.))
            .flex_shrink_0()
            .gap(SECTION_GAP)
            .px(gutter)
            .border_t_1()
            .border_color(color.edge)
            .bg(color.chrome())
            .child(
                row()
                    .w(flank)
                    .min_w_0()
                    .flex_shrink_0()
                    .gap(px(10.))
                    .child(
                        Button::new("lyrics-cover")
                            .ghost()
                            .p_0()
                            .flex_shrink_0()
                            .with_size(px(if wide { 46. } else { 40. }))
                            .rounded(px(9.))
                            .selected(self.lyrics_open)
                            .tooltip(if self.lyrics_open {
                                tr(language, "关闭歌词", "Close Lyrics")
                            } else {
                                tr(language, "查看歌词", "Show Lyrics")
                            })
                            .child(cover(
                                current.map_or("", |track| track.cover_url.as_str()),
                                &current_title,
                                if wide { 46. } else { 40. },
                                color,
                            ))
                            .on_click(
                                cx.listener(|player, _, window, cx| {
                                    player.toggle_lyrics_view(cx);
                                    if player.lyrics_open {
                                        player.main_focus.focus(window);
                                    }
                                }),
                            ),
                    )
                    .child(track_labels(&current_title, &subtitle, color))
                    .when_some(favorite_button, |this, button| this.child(button)),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        row()
                            .justify_center()
                            .gap(px(if wide { 10. } else { 5. }))
                            .child(div().w(mode_slot).flex_shrink_0())
                            .child(
                                control(
                                    "previous",
                                    "bili/previous.svg",
                                    tr(language, "上一首", "Previous Track"),
                                )
                                .disabled(current.is_none())
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.change_selection(
                                            json!({"op":"previous"}),
                                            true,
                                            true,
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                            )
                            .child(
                                Button::new("play-pause")
                                    .primary()
                                    .with_size(px(40.))
                                    .rounded(px(22.))
                                    .icon(ico(if wants_play {
                                        "bili/pause.svg"
                                    } else {
                                        "bili/play.svg"
                                    }))
                                    .tooltip(if wants_play {
                                        tr(language, "暂停", "Pause")
                                    } else {
                                        tr(language, "播放", "Play")
                                    })
                                    .disabled(current.is_none() && self.snapshot.queue.is_empty())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_playback(window, cx)
                                    })),
                            )
                            .child(
                                control(
                                    "next",
                                    "bili/next.svg",
                                    tr(language, "下一首", "Next Track"),
                                )
                                .disabled(current.is_none())
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.change_selection(
                                            json!({"op":"next"}),
                                            true,
                                            true,
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                            )
                            .child(mode_picker),
                    )
                    .child(
                        row()
                            .w_full()
                            .max_w(px(620.))
                            .gap(px(8.))
                            .child(timestamp(self.position, color))
                            .child(
                                Slider::new(&self.seek_slider)
                                    .disabled(self.duration <= 0)
                                    .flex_1(),
                            )
                            .child(timestamp(self.duration, color).text_left()),
                    ),
            )
            .child(
                row()
                    .w(flank)
                    .min_w_0()
                    .flex_shrink_0()
                    .justify_end()
                    .gap(px(6.))
                    .child(
                        row()
                            .relative()
                            .w(px(if wide { 128. } else { 84. }))
                            .flex_shrink_0()
                            .gap(px(6.))
                            .child(
                                ico("bili/volume.svg")
                                    .flex_shrink_0()
                                    .text_color(color.teal),
                            )
                            .child(Slider::new(&self.volume_slider).flex_1().min_w_0())
                            .child(
                                muted(quality.to_owned(), color)
                                    .absolute()
                                    .top(px(28.))
                                    .left_0()
                                    .right_0()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_center(),
                            )
                            .when(self.volume_hint_until.is_some(), |control| {
                                let volume = self.volume_slider.read(cx).value().start();
                                control.child(
                                    div()
                                        .absolute()
                                        .bottom(px(29.))
                                        .right_0()
                                        .min_w(px(42.))
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(7.))
                                        .border_1()
                                        .border_color(color.edge)
                                        .bg(color.paper)
                                        .shadow_sm()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color.teal)
                                        .text_center()
                                        .child(format!("{volume:.0}%")),
                                )
                            }),
                    )
                    .child(
                        control(
                            "queue-toggle",
                            "bili/queue.svg",
                            tr(language, "播放列表", "Queue"),
                        )
                        .selected(queue_open)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let was_showing_lyrics = this.lyrics_open;
                            if was_showing_lyrics {
                                this.toggle_lyrics_view(cx);
                            }
                            if wide {
                                this.queue_open = was_showing_lyrics || !this.queue_open;
                            } else {
                                this.narrow_queue_open =
                                    was_showing_lyrics || !this.narrow_queue_open;
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        control(
                            "mini-toggle",
                            "bili/mini.svg",
                            tr(language, "迷你播放器", "Mini Player"),
                        )
                        .with_size(px(28.))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.switch_mini(window, cx);
                        })),
                    ),
            )
    }
}

impl Player {
    pub(super) fn mini_view(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let language = self.snapshot.ui_language;
        let color = Palette::new(
            cx.theme().mode == ThemeMode::Dark,
            self.snapshot.theme_accent,
        );
        let current = self.snapshot.current().map(|entry| &entry.track);
        let name = current.map_or(tr(language, "迷你播放器", "Mini Player"), |track| {
            track.title.as_str()
        });
        let artist = current.map_or(tr(language, "请选择曲目", "Select a track"), |track| {
            track_artist(track, language)
        });
        let focused =
            self.mini.focus.as_ref().is_some_and(|focus| {
                focus.contains_focused(window, cx) && !focus.is_focused(window)
            });
        let reveal_controls = self.mini.hover || focused;
        let dragging_area = row()
            .id("mini-drag-handle")
            .flex_1()
            .min_w_0()
            .gap(px(8.))
            .window_control_area(gpui::WindowControlArea::Drag)
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                mini::begins_drag(window)
            })
            .child(cover(
                current.map_or("", |track| track.cover_url.as_str()),
                name,
                33.,
                color,
            ))
            .child(track_labels(name, artist, color));
        let header = row()
            .gap(px(5.))
            .h(px(38.))
            .flex_shrink_0()
            .child(dragging_area)
            .child(
                row()
                    .w(px(if mini::supports_pin() { 105. } else { 80. }))
                    .justify_end()
                    .gap(px(2.))
                    .when(reveal_controls, |actions| {
                        actions
                            .when(current.is_some(), |actions| {
                                actions.child(
                                    control(
                                        "mini-import",
                                        "bili/lyrics.svg",
                                        tr(language, "导入歌词文件", "Import Lyrics File"),
                                    )
                                    .with_size(px(25.))
                                    .disabled(self.lyric_importing)
                                    .on_click(
                                        cx.listener(|player, _, _, cx| player.import_lyrics(cx)),
                                    ),
                                )
                            })
                            .when(mini::supports_pin(), |actions| {
                                actions.child(
                                    control(
                                        "mini-pin",
                                        "bili/pin.svg",
                                        if self.mini.pinned {
                                            tr(language, "取消置顶", "Unpin Window")
                                        } else {
                                            tr(language, "窗口置顶", "Keep Window on Top")
                                        },
                                    )
                                    .with_size(px(25.))
                                    .selected(self.mini.pinned)
                                    .on_click(cx.listener(
                                        |player, _, window, cx| player.toggle_mini_pin(window, cx),
                                    )),
                                )
                            })
                            .child(
                                control(
                                    "mini-restore",
                                    "bili/restore.svg",
                                    tr(language, "还原主窗口 · Esc", "Restore Main Window · Esc"),
                                )
                                .with_size(px(25.))
                                .on_click(cx.listener(
                                    |player, _, window, cx| player.switch_mini(window, cx),
                                )),
                            )
                    })
                    .child(
                        Button::new("mini-play")
                            .primary()
                            .compact()
                            .rounded(px(14.))
                            .with_size(px(25.))
                            .icon(ico(if self.wants_play {
                                "bili/pause.svg"
                            } else {
                                "bili/play.svg"
                            }))
                            .tooltip(if self.wants_play {
                                tr(language, "暂停", "Pause")
                            } else {
                                tr(language, "播放", "Play")
                            })
                            .disabled(
                                self.snapshot.current().is_none() && self.snapshot.queue.is_empty(),
                            )
                            .on_click(cx.listener(|player, _, window, cx| {
                                player.toggle_playback(window, cx)
                            })),
                    ),
            );
        let radius = chrome::window_radius(window);
        column()
            .id("mini-player")
            .rounded(radius)
            .key_context("MiniPlayer")
            .when_some(self.mini.focus.as_ref(), |view, focus| {
                view.track_focus(focus)
            })
            .size_full()
            .text_color(color.ink)
            .text_size(px(13.))
            .bg(linear_gradient(
                124.,
                linear_color_stop(color.water, 0.),
                linear_color_stop(color.base, 0.9),
            ))
            .on_action(
                cx.listener(|player, _: &ToggleMini, window, cx| player.switch_mini(window, cx)),
            )
            .on_action(
                cx.listener(|player, _: &RestoreMain, window, cx| player.switch_mini(window, cx)),
            )
            .on_action(
                cx.listener(|player, _: &PinMini, window, cx| player.toggle_mini_pin(window, cx)),
            )
            .on_action(cx.listener(|player, _: &ImportLyrics, _, cx| player.import_lyrics(cx)))
            .on_action(cx.listener(|player, _: &ToggleMiniPlayback, window, cx| {
                player.toggle_playback(window, cx)
            }))
            .on_hover(cx.listener(|player, hovered: &bool, _, cx| {
                if player.mini.hover != *hovered {
                    player.mini.hover = *hovered;
                    cx.notify();
                }
            }))
            .child(
                column()
                    .size_full()
                    .p(px(8.))
                    .gap(px(4.))
                    .rounded(radius)
                    .bg(color.chrome())
                    .child(header)
                    .child(self.mini_lyrics(color, cx))
                    .child(
                        row()
                            .gap(px(5.))
                            .min_h(px(16.))
                            .child(muted(format_time(self.position), color))
                            .child(
                                Slider::new(&self.seek_slider)
                                    .flex_1()
                                    .disabled(self.duration <= 0),
                            )
                            .child(muted(format_time(self.duration), color)),
                    ),
            )
    }

    fn mini_lyrics(&self, color: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let language = self.snapshot.ui_language;
        let panel = column()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .p(px(4.))
            .rounded(px(9.))
            .bg(color.paper.opacity(0.68))
            .border_1()
            .border_color(color.edge)
            .overflow_hidden();

        if let Some(error) = &self.error {
            return panel
                .justify_center()
                .child(
                    muted(message(language, error).to_owned(), color)
                        .text_center()
                        .line_clamp(2),
                )
                .into_any_element();
        }
        match &self.lyrics {
            LyricStatus::Ready(lyrics) => {
                let index = lyrics.active(self.position);
                let before = index
                    .and_then(|index| index.checked_sub(1))
                    .and_then(|index| lyrics.line(index));
                let active = index.and_then(|index| lyrics.line(index));
                let upcoming = lyrics.line(index.map_or(0, |index| index + 1));
                let rows = column()
                    .flex_1()
                    .justify_center()
                    .gap(px(1.))
                    .child(
                        muted(
                            before
                                .map_or("", |line| line.display_text(language))
                                .to_owned(),
                            color,
                        )
                        .text_center()
                        .h(px(15.))
                        .line_clamp(1)
                        .text_ellipsis(),
                    )
                    .child(
                        div()
                            .h(px(22.))
                            .text_center()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color.teal)
                            .line_clamp(1)
                            .text_ellipsis()
                            .child(
                                active
                                    .map_or(
                                        tr(language, "等待歌词", "Waiting for lyrics"),
                                        |line| line.display_text(language),
                                    )
                                    .to_owned(),
                            ),
                    )
                    .child(
                        muted(
                            upcoming
                                .map_or("", |line| line.display_text(language))
                                .to_owned(),
                            color,
                        )
                        .text_center()
                        .h(px(15.))
                        .line_clamp(1)
                        .text_ellipsis(),
                    );
                let mut content = rows.into_any_element();
                if self.wants_play
                    && let Some(index) = index
                {
                    content = content
                        .with_animation(
                            ("mini-lyric-line", index),
                            Animation::new(Duration::from_millis(168))
                                .with_easing(|progress| 1. - (1. - progress).powi(2)),
                            |child, progress| {
                                div()
                                    .size_full()
                                    .relative()
                                    .top(px((1. - progress) * 8.))
                                    .child(child)
                                    .into_any_element()
                            },
                        )
                        .into_any_element();
                }
                panel.child(content).into_any_element()
            }
            state => {
                let message = match state {
                    LyricStatus::Loading => tr(language, "正在查找歌词…", "Finding lyrics…"),
                    LyricStatus::Failed(error) => message(language, error),
                    _ if self.snapshot.current_id.is_none() => tr(
                        language,
                        "选择曲目后显示同步歌词",
                        "Select a track to see synced lyrics",
                    ),
                    _ => tr(
                        language,
                        "当前曲目暂无同步歌词",
                        "No synced lyrics for this track",
                    ),
                };
                panel
                    .justify_center()
                    .items_center()
                    .child(muted(message.to_owned(), color).line_clamp(2).text_center())
                    .when(
                        self.snapshot.current_id.is_some()
                            && !matches!(state, LyricStatus::Loading),
                        |this| {
                            this.child(
                                label(
                                    "mini-attach-lyrics",
                                    tr(language, "导入歌词", "Import Lyrics"),
                                )
                                .disabled(self.lyric_importing)
                                .on_click(cx.listener(|player, _, _, cx| player.import_lyrics(cx))),
                            )
                        },
                    )
                    .into_any_element()
            }
        }
    }
}

fn menu_dispatcher(
    cx: &Context<Player>,
) -> impl Fn(Value, &ClickEvent, &mut Window, &mut App) + Clone + use<> {
    let player = cx.entity().downgrade();
    move |request, _, window, cx| {
        let _ = player.update(cx, |this, cx| match request["op"].as_str() {
            Some("remove") => this.change_selection(request, this.wants_play, false, window, cx),
            Some("append") => {
                if let Ok(track) = serde_json::from_value(request["track"].clone()) {
                    this.append_to_queue(&track, cx);
                }
            }
            _ => {
                this.command(request, cx);
            }
        });
    }
}

fn cache_track_menu_item(
    track: &Track,
    player: &WeakEntity<Player>,
    cx: &App,
) -> Option<PopupMenuItem> {
    if track.local_path.is_some() {
        return None;
    }
    let target = AudioCacheTarget::for_track(track);
    let (icon, label, disabled) = player
        .upgrade()?
        .read(cx)
        .cache_audio_control(&target, false);
    let player = player.clone();
    Some(
        PopupMenuItem::new(label)
            .icon(ico(icon))
            .disabled(disabled)
            .on_click(move |_, _, cx| {
                let _ = player.update(cx, |this, cx| this.cache_audio(target.clone(), cx));
            }),
    )
}

fn menu_item(
    title: impl Into<SharedString>,
    request: Value,
    dispatch: impl Fn(Value, &ClickEvent, &mut Window, &mut App) + 'static,
) -> PopupMenuItem {
    PopupMenuItem::new(title)
        .on_click(move |event, window, cx| dispatch(request.clone(), event, window, cx))
}
