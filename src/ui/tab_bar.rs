use crate::ui::icons::{self, IconName};
use crate::ui::markdown_preview::MarkdownViewMode;
use crate::ui::theme::Theme;
use crate::ui::{UiAction, UiAction1};
use gpui::*;
use std::rc::Rc;

pub struct TabInfo {
    pub title: String,
    pub is_dirty: bool,
    pub is_active: bool,
}

pub struct TabBarCallbacks {
    pub on_prev_tab: UiAction,
    pub on_next_tab: UiAction,
    pub on_select_tab: UiAction1<usize>,
    pub on_close_tab: UiAction1<usize>,
    pub on_new_tab: UiAction,
    pub on_set_markdown_mode: UiAction1<MarkdownViewMode>,
    pub on_open_find: UiAction,
    pub on_toggle_line_numbers: UiAction,
}

pub struct TabBar;

impl TabBar {
    fn toolbar_icon_btn(
        icon: IconName,
        active: bool,
        theme: &Theme,
        on_click: UiAction,
    ) -> AnyElement {
        div()
            .w(px(22.0))
            .h(px(22.0))
            .rounded_sm()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(if active {
                theme.bg_hover
            } else {
                theme.bg_tab_bar
            })
            .hover(|s| s.bg(theme.bg_hover))
            .child(icons::render_icon(
                icon,
                px(13.0),
                if active {
                    theme.accent
                } else {
                    theme.text_secondary
                },
            ))
            .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                cx.stop_propagation();
                on_click(win, cx);
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        tabs: &[TabInfo],
        active_tab: usize,
        is_markdown: bool,
        markdown_mode: MarkdownViewMode,
        find_is_open: bool,
        show_line_numbers: bool,
        theme: &Theme,
        callbacks: TabBarCallbacks,
    ) -> AnyElement {
        let tab_count = tabs.len();
        let can_prev = active_tab > 0;
        let can_next = active_tab + 1 < tab_count;

        let on_prev = callbacks.on_prev_tab;
        let on_next = callbacks.on_next_tab;
        let on_new = callbacks.on_new_tab;
        let on_md_mode = callbacks.on_set_markdown_mode;
        let on_find = callbacks.on_open_find;
        let on_line_nums = callbacks.on_toggle_line_numbers;

        let nav_arrows = if tab_count > 1 {
            Some(
                div()
                    .h_full()
                    .px_1()
                    .border_b_1()
                    .border_r_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .gap_0p5()
                    .child(
                        div()
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded_xs()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.bg_hover))
                            .child(icons::render_icon(
                                IconName::ChevronLeft,
                                px(11.0),
                                if can_prev {
                                    theme.text_secondary
                                } else {
                                    theme.text_muted
                                },
                            ))
                            .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                                cx.stop_propagation();
                                on_prev(win, cx);
                            }),
                    )
                    .child(
                        div()
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded_xs()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.bg_hover))
                            .child(icons::render_icon(
                                IconName::ChevronRight,
                                px(11.0),
                                if can_next {
                                    theme.text_secondary
                                } else {
                                    theme.text_muted
                                },
                            ))
                            .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                                cx.stop_propagation();
                                on_next(win, cx);
                            }),
                    )
                    .into_any_element(),
            )
        } else {
            None
        };

        let mut tab_items: Vec<AnyElement> = Vec::with_capacity(tab_count);
        for (idx, tab) in tabs.iter().enumerate() {
            let is_active = tab.is_active;
            let tab_bg = if is_active {
                theme.bg_tab_active
            } else {
                theme.bg_tab_inactive
            };
            let tab_fg = if is_active {
                theme.text_primary
            } else {
                theme.text_secondary
            };

            let (file_icon, icon_color) = icons::file_icon_style(&tab.title, theme);
            let on_select = Rc::clone(&callbacks.on_select_tab);
            let on_close_left = Rc::clone(&callbacks.on_close_tab);
            let on_close_mid = Rc::clone(&callbacks.on_close_tab);
            let group_name = SharedString::from(format!("editor-tab-{}", idx));

            let mut tab_btn = div()
                .group(group_name.clone())
                .relative()
                .h_full()
                .pl_2p5()
                .pr_2()
                .flex()
                .items_center()
                .gap_1p5()
                .flex_shrink_0()
                .bg(tab_bg)
                .text_color(tab_fg)
                .text_xs()
                .font_weight(if is_active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .cursor_pointer()
                .hover(|s| {
                    s.bg(if is_active {
                        theme.bg_tab_active
                    } else {
                        theme.bg_hover
                    })
                    .text_color(theme.text_primary)
                })
                .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                    cx.stop_propagation();
                    on_select(idx, win, cx);
                })
                .on_mouse_down(MouseButton::Middle, move |_, win, cx| {
                    cx.stop_propagation();
                    on_close_mid(idx, win, cx);
                });

            if is_active {
                tab_btn = tab_btn.border_r_1().border_color(theme.border_subtle);
                if idx > 0 {
                    tab_btn = tab_btn.border_l_1();
                }
            } else {
                tab_btn = tab_btn
                    .border_b_1()
                    .border_r_1()
                    .border_color(theme.border_subtle);
            }

            let close_slot: AnyElement = if tab.is_dirty {
                div()
                    .relative()
                    .w(px(16.0))
                    .h(px(16.0))
                    .rounded_xs()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(theme.bg_hover))
                    .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                        cx.stop_propagation();
                        on_close_left(idx, win, cx);
                    })
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(theme.dirty_indicator)
                            .group_hover(group_name.clone(), |s| s.opacity(0.0)),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .opacity(0.0)
                            .group_hover(group_name, |s| s.opacity(1.0))
                            .child(icons::render_icon(
                                IconName::Close,
                                px(11.0),
                                theme.text_secondary,
                            )),
                    )
                    .into_any_element()
            } else {
                let mut close_btn = div()
                    .w(px(16.0))
                    .h(px(16.0))
                    .rounded_xs()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(theme.bg_hover))
                    .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                        cx.stop_propagation();
                        on_close_left(idx, win, cx);
                    })
                    .child(icons::render_icon(
                        IconName::Close,
                        px(11.0),
                        theme.text_muted,
                    ));
                if !is_active {
                    close_btn = close_btn
                        .opacity(0.0)
                        .group_hover(group_name, |s| s.opacity(1.0));
                }
                close_btn.into_any_element()
            };

            tab_btn = tab_btn
                .child(icons::render_icon(file_icon, px(13.0), icon_color))
                .child(
                    div()
                        .max_w(px(160.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(tab.title.clone()),
                )
                .child(close_slot);

            tab_items.push(tab_btn.into_any_element());
        }

        let md_controls = if is_markdown {
            let on_src = Rc::clone(&on_md_mode);
            let on_split = Rc::clone(&on_md_mode);
            let on_prev_md = on_md_mode;
            Some(
                div()
                    .h(px(22.0))
                    .px(px(2.0))
                    .rounded_sm()
                    .bg(theme.bg_surface)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(Self::md_mode_btn(
                        IconName::Code,
                        markdown_mode == MarkdownViewMode::Source,
                        theme,
                        Rc::new(move |win, cx| on_src(MarkdownViewMode::Source, win, cx)),
                    ))
                    .child(Self::md_mode_btn(
                        IconName::SplitVertical,
                        markdown_mode == MarkdownViewMode::Split,
                        theme,
                        Rc::new(move |win, cx| on_split(MarkdownViewMode::Split, win, cx)),
                    ))
                    .child(Self::md_mode_btn(
                        IconName::Eye,
                        markdown_mode == MarkdownViewMode::Preview,
                        theme,
                        Rc::new(move |win, cx| on_prev_md(MarkdownViewMode::Preview, win, cx)),
                    ))
                    .into_any_element(),
            )
        } else {
            None
        };

        div()
            .h(px(32.0))
            .w_full()
            .bg(theme.bg_tab_bar)
            .flex()
            .items_center()
            .overflow_hidden()
            .children(nav_arrows)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h_full()
                    .overflow_hidden()
                    .children(tab_items),
            )
            .child(
                div()
                    .h_full()
                    .px_2()
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.bg_hover))
                    .child(
                        icons::render_icon(IconName::Plus, px(12.5), theme.text_muted)
                            .hover(|s| s.text_color(theme.text_primary)),
                    )
                    .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                        cx.stop_propagation();
                        on_new(win, cx);
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .border_b_1()
                    .border_color(theme.border_subtle),
            )
            .child(
                div()
                    .h_full()
                    .px_2()
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .children(md_controls)
                    .child(Self::toolbar_icon_btn(
                        IconName::Search,
                        find_is_open,
                        theme,
                        on_find,
                    ))
                    .child(Self::toolbar_icon_btn(
                        IconName::Hash,
                        show_line_numbers,
                        theme,
                        on_line_nums,
                    )),
            )
            .into_any_element()
    }

    fn md_mode_btn(icon: IconName, active: bool, theme: &Theme, on_click: UiAction) -> AnyElement {
        div()
            .w(px(20.0))
            .h(px(18.0))
            .rounded_xs()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(if active {
                theme.bg_hover
            } else {
                theme.bg_surface
            })
            .hover(|s| s.bg(theme.bg_hover))
            .child(icons::render_icon(
                icon,
                px(12.0),
                if active {
                    theme.accent
                } else {
                    theme.text_muted
                },
            ))
            .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                cx.stop_propagation();
                on_click(win, cx);
            })
            .into_any_element()
    }
}
