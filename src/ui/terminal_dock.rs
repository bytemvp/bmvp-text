use crate::config::settings::TerminalDockPosition;
use crate::terminal::session::SystemTerminal;
use crate::ui::editor_view::EditorView;
use crate::ui::icons::{self, IconName};
use crate::ui::terminal_canvas::TerminalCanvas;
use crate::ui::theme::Theme;
use crate::ui::{UiAction, UiAction1, UiMouseAction};
use gpui::*;
use std::rc::Rc;

pub struct TerminalDockCallbacks {
    pub on_focus: UiAction,
    pub on_select_tab: UiAction1<usize>,
    pub on_close_tab: UiAction1<usize>,
    pub on_new_tab: UiAction,
    pub on_interrupt: UiAction,
    pub on_scroll_to_bottom: UiAction,
    pub on_restart: UiAction,
    pub on_open_external: UiAction,
    pub on_clear: UiAction,
    pub on_toggle_dock_position: UiAction,
    pub on_toggle_maximize: UiAction,
    pub on_close_dock: UiAction,
    pub on_scroll_wheel: UiAction1<i32>,
    pub on_mouse_down_body: UiMouseAction,
    pub on_right_click_body: UiMouseAction,
}

pub struct TerminalDock;

impl TerminalDock {
    fn header_icon_btn(
        icon: IconName,
        active: bool,
        icon_color: Hsla,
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
            .child(icons::render_icon(icon, px(12.5), icon_color))
            .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                cx.stop_propagation();
                on_click(win, cx);
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        editor: Entity<EditorView>,
        terminals: &[SystemTerminal],
        active_terminal: usize,
        terminal_height: f32,
        terminal_width: f32,
        dock_position: TerminalDockPosition,
        terminal_maximized: bool,
        theme: &Theme,
        callbacks: TerminalDockCallbacks,
    ) -> AnyElement {
        let active_idx = active_terminal.min(terminals.len().saturating_sub(1));
        let term = &terminals[active_idx];

        let mut tab_divs: Vec<AnyElement> = Vec::new();
        for (idx, t) in terminals.iter().enumerate() {
            let is_cur = idx == active_idx;
            let status_color = if t.exited {
                theme.error
            } else if is_cur {
                theme.accent
            } else {
                theme.text_muted
            };

            let on_select = Rc::clone(&callbacks.on_select_tab);
            let on_close = Rc::clone(&callbacks.on_close_tab);
            let group_name = SharedString::from(format!("term-tab-{}", idx));

            let mut term_tab = div()
                .group(group_name.clone())
                .relative()
                .h_full()
                .px_2p5()
                .flex()
                .items_center()
                .gap_1p5()
                .cursor_pointer()
                .bg(if is_cur {
                    theme.bg_terminal
                } else {
                    theme.bg_tab_bar
                })
                .hover(|s| {
                    s.bg(if is_cur {
                        theme.bg_terminal
                    } else {
                        theme.bg_hover
                    })
                    .text_color(theme.text_primary)
                })
                .text_xs()
                .font_weight(if is_cur {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if is_cur {
                    theme.text_primary
                } else {
                    theme.text_secondary
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(icons::render_icon(
                            IconName::Terminal,
                            px(12.0),
                            status_color,
                        ))
                        .child(t.title.clone()),
                )
                .child({
                    let mut close_btn = div()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_xs()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(theme.bg_hover))
                        .child(icons::render_icon(
                            IconName::Close,
                            px(10.0),
                            theme.text_muted,
                        ))
                        .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                            cx.stop_propagation();
                            on_close(idx, win, cx);
                        });
                    if !is_cur {
                        close_btn = close_btn
                            .opacity(0.0)
                            .group_hover(group_name, |s| s.opacity(1.0));
                    }
                    close_btn
                })
                .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                    cx.stop_propagation();
                    on_select(idx, win, cx);
                });

            if is_cur {
                term_tab = term_tab.border_r_1().border_color(theme.border_subtle);
                if idx > 0 {
                    term_tab = term_tab.border_l_1();
                }
            } else {
                term_tab = term_tab
                    .border_b_1()
                    .border_r_1()
                    .border_color(theme.border_subtle);
            }

            tab_divs.push(term_tab.into_any_element());
        }

        let dir_name = term
            .current_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| term.current_dir.display().to_string());

        let scrollback = term.scrollback_offset();
        let on_new_tab = callbacks.on_new_tab;
        let on_interrupt = callbacks.on_interrupt;
        let on_latest = callbacks.on_scroll_to_bottom;
        let on_restart = callbacks.on_restart;
        let on_open_external = callbacks.on_open_external;
        let on_clear = callbacks.on_clear;
        let on_toggle_dock_pos = callbacks.on_toggle_dock_position;
        let on_toggle_max = callbacks.on_toggle_maximize;
        let on_close_dock = callbacks.on_close_dock;
        let on_focus = callbacks.on_focus;
        let on_scroll_wheel = callbacks.on_scroll_wheel;
        let on_mouse_down_body = callbacks.on_mouse_down_body;
        let on_right_click_body = callbacks.on_right_click_body;

        let header = div()
            .h(px(30.0))
            .w_full()
            .bg(theme.bg_tab_bar)
            .flex()
            .items_center()
            .child(div().h_full().flex().items_center().children(tab_divs))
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
                    .child(icons::render_icon(
                        IconName::Plus,
                        px(12.0),
                        theme.text_muted,
                    ))
                    .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                        cx.stop_propagation();
                        on_new_tab(win, cx);
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .mr_1()
                            .child(if term.exited {
                                format!("{} · exited", dir_name)
                            } else {
                                dir_name
                            }),
                    )
                    .children((scrollback > 0).then(|| {
                        div()
                            .h(px(20.0))
                            .px_1p5()
                            .rounded_xs()
                            .cursor_pointer()
                            .bg(theme.bg_elevated)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .hover(|s| s.bg(theme.bg_hover))
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_size(px(10.5))
                            .text_color(theme.accent)
                            .child(icons::render_icon(
                                IconName::ArrowDown,
                                px(10.0),
                                theme.accent,
                            ))
                            .child("Latest")
                            .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                                cx.stop_propagation();
                                on_latest(win, cx);
                            })
                    }))
                    .child(Self::header_icon_btn(
                        IconName::Stop,
                        false,
                        theme.text_secondary,
                        theme,
                        on_interrupt,
                    ))
                    .child(Self::header_icon_btn(
                        IconName::Trash,
                        false,
                        theme.text_secondary,
                        theme,
                        on_clear,
                    ))
                    .child(Self::header_icon_btn(
                        IconName::Refresh,
                        false,
                        theme.text_secondary,
                        theme,
                        on_restart,
                    ))
                    .child(Self::header_icon_btn(
                        IconName::ExternalLink,
                        false,
                        theme.text_secondary,
                        theme,
                        on_open_external,
                    ))
                    .child(Self::header_icon_btn(
                        match dock_position {
                            TerminalDockPosition::Bottom => IconName::DockRight,
                            TerminalDockPosition::Right => IconName::DockBottom,
                        },
                        false,
                        theme.text_secondary,
                        theme,
                        on_toggle_dock_pos,
                    ))
                    .child(Self::header_icon_btn(
                        if terminal_maximized {
                            IconName::RestorePanel
                        } else {
                            IconName::MaximizePanel
                        },
                        terminal_maximized,
                        if terminal_maximized {
                            theme.accent
                        } else {
                            theme.text_secondary
                        },
                        theme,
                        on_toggle_max,
                    ))
                    .child(Self::header_icon_btn(
                        IconName::Close,
                        false,
                        theme.text_secondary,
                        theme,
                        on_close_dock,
                    )),
            )
            .into_any_element();

        let mut dock = div()
            .bg(theme.bg_terminal)
            .flex()
            .flex_col()
            .overflow_hidden();

        dock = if terminal_maximized {
            dock.flex_1().min_h_0().min_w_0()
        } else {
            match dock_position {
                TerminalDockPosition::Bottom => {
                    dock.w_full().h(px(terminal_height)).flex_shrink_0()
                }
                TerminalDockPosition::Right => dock.w(px(terminal_width)).h_full().flex_shrink_0(),
            }
        };

        dock.on_mouse_down(MouseButton::Left, move |_, win, cx| {
            cx.stop_propagation();
            on_focus(win, cx);
        })
        .child(header)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .relative()
                .overflow_hidden()
                .cursor_text()
                .on_mouse_down(MouseButton::Left, move |ev, win, cx| {
                    cx.stop_propagation();
                    on_mouse_down_body(ev, win, cx);
                })
                .on_mouse_down(MouseButton::Right, move |ev, win, cx| {
                    cx.stop_propagation();
                    on_right_click_body(ev, win, cx);
                })
                .on_scroll_wheel(move |event: &ScrollWheelEvent, win, cx| {
                    let delta_y = match event.delta {
                        ScrollDelta::Pixels(p) => (p.y / px(18.0)) as i32,
                        ScrollDelta::Lines(l) => l.y as i32,
                    };
                    if delta_y != 0 {
                        on_scroll_wheel(delta_y, win, cx);
                    }
                    cx.stop_propagation();
                })
                .child(TerminalCanvas { editor }),
        )
        .into_any_element()
    }
}
