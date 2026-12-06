use crate::core::markdown::{MdAlign, MdBlock, MdInline};
use crate::core::syntax::{highlight_line, token_color};
use crate::ui::icons::{self, IconName};
use crate::ui::scrollbar;
use crate::ui::theme::Theme;
use crate::ui::{UiAction1, UiMouseAction};
use gpui::*;
use std::ops::Range;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MarkdownViewMode {
    #[default]
    Source,
    Split,
    Preview,
}

impl MarkdownViewMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Source => "Source",
            Self::Split => "Split",
            Self::Preview => "Preview",
        }
    }
}

pub struct MarkdownPreviewCallbacks {
    pub on_open_link: UiAction1<String>,
    pub on_scrollbar_mouse_down: Option<UiMouseAction>,
}

pub struct MarkdownRenderOptions<'a> {
    pub tab_id: usize,
    pub fallback_viewport_height: f32,
    pub mono_font: &'a str,
    pub base_font_size: f32,
}

pub struct MarkdownPreview;

impl MarkdownPreview {
    pub fn estimate_content_height(blocks: &[MdBlock], base_font_size: f32) -> f32 {
        let mut h = 48.0f32;
        for block in blocks {
            h += Self::estimate_block_height(block, base_font_size) + 12.0;
        }
        h.max(120.0)
    }

    fn estimate_block_height(block: &MdBlock, base_font_size: f32) -> f32 {
        match block {
            MdBlock::Heading { level, .. } => match level {
                1 => 46.0,
                2 => 38.0,
                3 => 30.0,
                _ => 26.0,
            },
            MdBlock::Paragraph { inlines } => {
                let chars: usize = inlines.iter().map(|i| i.text.chars().count()).sum();
                let lines = ((chars as f32) / 68.0).ceil().max(1.0);
                lines * (base_font_size * 1.65)
            }
            MdBlock::CodeBlock { code, .. } => {
                let line_count = code.lines().count().max(1) as f32;
                32.0 + line_count * (base_font_size * 1.45) + 16.0
            }
            MdBlock::BlockQuote { blocks } => {
                16.0 + blocks
                    .iter()
                    .map(|b| Self::estimate_block_height(b, base_font_size) + 8.0)
                    .sum::<f32>()
            }
            MdBlock::List { items, .. } => items
                .iter()
                .map(|item| {
                    let inner: f32 = item
                        .blocks
                        .iter()
                        .map(|b| Self::estimate_block_height(b, base_font_size))
                        .sum();
                    inner.max(24.0) + 6.0
                })
                .sum(),
            MdBlock::Table { rows, .. } => 34.0 + (rows.len() as f32) * 30.0,
            MdBlock::HorizontalRule => 18.0,
        }
    }

    fn map_code_lang(lang: Option<&str>) -> &'static str {
        let Some(raw) = lang else {
            return "Plain Text";
        };
        match raw.trim().to_ascii_lowercase().as_str() {
            "rs" | "rust" => "Rust",
            "toml" => "TOML",
            "py" | "python" => "Python",
            "js" | "javascript" | "jsx" => "JavaScript",
            "ts" | "typescript" | "tsx" => "TypeScript",
            "json" | "jsonc" => "JSON",
            "sh" | "bash" | "zsh" | "shell" | "ps1" | "powershell" => "Shell",
            "c" => "C",
            "cpp" | "c++" | "cxx" => "C++",
            "html" | "htm" => "HTML",
            "css" | "scss" => "CSS",
            _ => "Plain Text",
        }
    }

    fn render_inlines(
        inlines: &[MdInline],
        text_size: Pixels,
        default_color: Hsla,
        theme: &Theme,
        on_open_link: &UiAction1<String>,
        id_counter: &mut usize,
    ) -> AnyElement {
        if inlines.is_empty() {
            return div().h(px(8.0)).into_any_element();
        }

        if inlines.iter().all(|i| i.is_image) {
            let badges: Vec<AnyElement> = inlines
                .iter()
                .map(|inline| {
                    let mut badge = div()
                        .max_w_full()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .text_color(if inline.link.is_some() {
                            theme.accent
                        } else {
                            theme.text_secondary
                        })
                        .child(icons::render_icon(
                            IconName::FileImage,
                            px(12.0),
                            theme.syntax.string,
                        ))
                        .child(inline.text.clone());
                    if let Some(ref url) = inline.link {
                        let url_clone = url.clone();
                        let cb = Rc::clone(on_open_link);
                        badge = badge
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.85))
                            .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                                cx.stop_propagation();
                                cb(url_clone.clone(), win, cx);
                            });
                    }
                    badge.into_any_element()
                })
                .collect();
            return div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .children(badges)
                .into_any_element();
        }

        let mut full_text = String::new();
        let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        let mut link_ranges: Vec<Range<usize>> = Vec::new();
        let mut link_urls: Vec<String> = Vec::new();

        for inline in inlines {
            let start = full_text.len();
            if inline.is_image {
                full_text.push('[');
                full_text.push_str(&inline.text);
                full_text.push(']');
            } else {
                full_text.push_str(&inline.text);
            }
            let end = full_text.len();
            if end <= start {
                continue;
            }

            let style = HighlightStyle {
                color: if inline.link.is_some() {
                    Some(theme.accent)
                } else if inline.is_image {
                    Some(theme.syntax.string)
                } else {
                    None
                },
                font_weight: inline.bold.then_some(FontWeight::BOLD),
                font_style: inline.italic.then_some(FontStyle::Italic),
                background_color: if inline.code {
                    Some(theme.bg_inline_code)
                } else if inline.is_image {
                    Some(theme.bg_elevated)
                } else {
                    None
                },
                underline: inline.link.as_ref().map(|_| UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(theme.accent),
                    wavy: false,
                }),
                strikethrough: inline.strikethrough.then_some(StrikethroughStyle {
                    thickness: px(1.0),
                    color: None,
                }),
                fade_out: None,
            };
            if style != HighlightStyle::default() {
                highlights.push((start..end, style));
            }
            if let Some(ref url) = inline.link {
                link_ranges.push(start..end);
                link_urls.push(url.clone());
            }
        }

        if full_text.is_empty() {
            return div().h(px(8.0)).into_any_element();
        }

        let styled = if highlights.is_empty() {
            StyledText::new(full_text)
        } else {
            StyledText::new(full_text).with_highlights(highlights)
        };

        let container = div()
            .w_full()
            .min_w_0()
            .text_size(text_size)
            .line_height(relative(1.65))
            .text_color(default_color);

        if link_ranges.is_empty() {
            container.child(styled).into_any_element()
        } else {
            let elem_id = *id_counter;
            *id_counter += 1;
            let cb = Rc::clone(on_open_link);
            let interactive = InteractiveText::new(("md-text", elem_id), styled).on_click(
                link_ranges,
                move |idx, win, cx| {
                    if let Some(url) = link_urls.get(idx) {
                        cb(url.clone(), win, cx);
                    }
                },
            );
            container.child(interactive).into_any_element()
        }
    }

    fn render_block(
        block: &MdBlock,
        base_font_size: f32,
        mono_font: &str,
        theme: &Theme,
        on_open_link: &UiAction1<String>,
        id_counter: &mut usize,
    ) -> AnyElement {
        match block {
            MdBlock::Heading { level, inlines } => {
                let (size_px, mt, pb, show_divider) = match level {
                    1 => (base_font_size * 1.75, 10.0, 6.0, true),
                    2 => (base_font_size * 1.42, 8.0, 5.0, true),
                    3 => (base_font_size * 1.2, 6.0, 2.0, false),
                    4 => (base_font_size * 1.05, 4.0, 1.0, false),
                    _ => (base_font_size * 0.95, 4.0, 1.0, false),
                };
                let mut h_div = div()
                    .w_full()
                    .min_w_0()
                    .mt(px(mt))
                    .pb(px(pb))
                    .font_weight(FontWeight::BOLD)
                    .child(Self::render_inlines(
                        inlines,
                        px(size_px),
                        theme.text_primary,
                        theme,
                        on_open_link,
                        id_counter,
                    ));
                if show_divider {
                    h_div = h_div.border_b_1().border_color(theme.border_subtle);
                }
                h_div.into_any_element()
            }
            MdBlock::Paragraph { inlines } => Self::render_inlines(
                inlines,
                px(base_font_size),
                theme.text_primary,
                theme,
                on_open_link,
                id_counter,
            ),
            MdBlock::CodeBlock { lang, code } => {
                let syntax_lang = Self::map_code_lang(lang.as_deref());
                let mut full_code = String::new();
                let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
                let raw_lines: Vec<&str> = code.split('\n').collect();
                for (line_idx, raw_line) in raw_lines.iter().enumerate() {
                    if line_idx > 0 {
                        full_code.push('\n');
                    }
                    let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
                    let tokens = highlight_line(line, syntax_lang);
                    if tokens.is_empty() {
                        full_code.push_str(line);
                    } else {
                        for tok in tokens {
                            let start = full_code.len();
                            full_code.push_str(&tok.text);
                            let end = full_code.len();
                            if end > start {
                                highlights.push((
                                    start..end,
                                    HighlightStyle {
                                        color: Some(token_color(tok.token_type, theme)),
                                        ..Default::default()
                                    },
                                ));
                            }
                        }
                    }
                }
                if full_code.is_empty() {
                    full_code.push(' ');
                }

                let header = lang.as_ref().map(|l| {
                    div()
                        .h(px(24.0))
                        .px_3()
                        .bg(theme.bg_surface)
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(10.5))
                        .font_family(mono_font.to_string())
                        .text_color(theme.text_muted)
                        .child(l.clone())
                });

                let styled_code = if highlights.is_empty() {
                    StyledText::new(full_code)
                } else {
                    StyledText::new(full_code).with_highlights(highlights)
                };

                div()
                    .w_full()
                    .min_w_0()
                    .rounded_md()
                    .bg(theme.bg_code_block)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .overflow_hidden()
                    .children(header)
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .p_3()
                            .font_family(mono_font.to_string())
                            .text_size(px((base_font_size - 1.0).max(11.5)))
                            .line_height(relative(1.45))
                            .text_color(theme.text_primary)
                            .child(styled_code),
                    )
                    .into_any_element()
            }
            MdBlock::BlockQuote { blocks } => {
                let inner: Vec<AnyElement> = blocks
                    .iter()
                    .map(|b| {
                        Self::render_block(
                            b,
                            base_font_size,
                            mono_font,
                            theme,
                            on_open_link,
                            id_counter,
                        )
                    })
                    .collect();
                div()
                    .w_full()
                    .min_w_0()
                    .pl_3p5()
                    .pr_3()
                    .py_2()
                    .rounded_r_sm()
                    .bg(theme.bg_surface)
                    .border_l_2()
                    .border_color(theme.accent)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(inner)
                    .into_any_element()
            }
            MdBlock::List {
                ordered,
                start,
                items,
            } => {
                let mut rows = Vec::with_capacity(items.len());
                for (idx, item) in items.iter().enumerate() {
                    let marker: AnyElement = if let Some(checked) = item.checked {
                        icons::render_icon(
                            if checked {
                                IconName::CheckSquare
                            } else {
                                IconName::Square
                            },
                            px(14.0),
                            if checked {
                                theme.accent
                            } else {
                                theme.text_muted
                            },
                        )
                        .into_any_element()
                    } else if *ordered {
                        div()
                            .min_w(px(18.0))
                            .text_size(px(base_font_size * 0.92))
                            .text_color(theme.text_muted)
                            .child(format!("{}.", start + idx as u64))
                            .into_any_element()
                    } else {
                        div()
                            .w(px(14.0))
                            .flex()
                            .justify_center()
                            .text_size(px(base_font_size))
                            .text_color(theme.accent)
                            .child("•")
                            .into_any_element()
                    };

                    let content: Vec<AnyElement> = item
                        .blocks
                        .iter()
                        .map(|b| {
                            Self::render_block(
                                b,
                                base_font_size,
                                mono_font,
                                theme,
                                on_open_link,
                                id_counter,
                            )
                        })
                        .collect();

                    rows.push(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_start()
                            .gap_2()
                            .child(div().pt(px(2.0)).flex_shrink_0().child(marker))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .children(content),
                            )
                            .into_any_element(),
                    );
                }

                div()
                    .w_full()
                    .min_w_0()
                    .pl_2()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .children(rows)
                    .into_any_element()
            }
            MdBlock::Table {
                alignments,
                headers,
                rows,
            } => {
                let col_count = headers
                    .len()
                    .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
                    .max(1);

                let mut render_row = |cells: &[Vec<MdInline>], is_header: bool, row_idx: usize| {
                    let mut cell_divs = Vec::with_capacity(col_count);
                    for col_idx in 0..col_count {
                        let align = alignments.get(col_idx).copied().unwrap_or(MdAlign::None);
                        let cell_inlines = cells.get(col_idx).map(Vec::as_slice).unwrap_or(&[]);
                        let mut cell_div = div()
                            .flex_1()
                            .min_w_0()
                            .px_3()
                            .py_1p5()
                            .flex()
                            .items_center();
                        cell_div = match align {
                            MdAlign::Center => cell_div.justify_center().text_center(),
                            MdAlign::Right => cell_div.justify_end().text_right(),
                            _ => cell_div.justify_start().text_left(),
                        };
                        if col_idx + 1 < col_count {
                            cell_div = cell_div.border_r_1().border_color(theme.border_subtle);
                        }
                        if is_header {
                            cell_div = cell_div.font_weight(FontWeight::SEMIBOLD);
                        }
                        cell_divs.push(
                            cell_div
                                .child(Self::render_inlines(
                                    cell_inlines,
                                    px((base_font_size * 0.92).max(12.0)),
                                    theme.text_primary,
                                    theme,
                                    on_open_link,
                                    id_counter,
                                ))
                                .into_any_element(),
                        );
                    }
                    let mut row_div = div().w_full().flex().items_start().children(cell_divs);
                    if is_header {
                        row_div = row_div
                            .bg(theme.bg_surface)
                            .border_b_1()
                            .border_color(theme.border);
                    } else {
                        if row_idx % 2 == 1 {
                            row_div = row_div.bg(theme.bg_active_line);
                        }
                        row_div = row_div.border_b_1().border_color(theme.border_subtle);
                    }
                    row_div.into_any_element()
                };

                let mut table_rows = Vec::with_capacity(1 + rows.len());
                if !headers.is_empty() {
                    table_rows.push(render_row(headers, true, 0));
                }
                for (r_idx, row) in rows.iter().enumerate() {
                    table_rows.push(render_row(row, false, r_idx));
                }

                div()
                    .w_full()
                    .min_w_0()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border_subtle)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .children(table_rows)
                    .into_any_element()
            }
            MdBlock::HorizontalRule => div()
                .w_full()
                .h(px(1.0))
                .my_2()
                .bg(theme.border_subtle)
                .into_any_element(),
        }
    }

    pub fn render(
        blocks: &[MdBlock],
        scroll_handle: &ScrollHandle,
        options: MarkdownRenderOptions<'_>,
        theme: &Theme,
        callbacks: MarkdownPreviewCallbacks,
    ) -> AnyElement {
        let on_open_link = callbacks.on_open_link;
        let mut id_counter = 0usize;

        let rendered_blocks: Vec<AnyElement> = blocks
            .iter()
            .map(|b| {
                Self::render_block(
                    b,
                    options.base_font_size,
                    options.mono_font,
                    theme,
                    &on_open_link,
                    &mut id_counter,
                )
            })
            .collect();

        let body = if rendered_blocks.is_empty() {
            vec![
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Empty Markdown document")
                    .into_any_element(),
            ]
        } else {
            rendered_blocks
        };

        let real_vp_h = f32::from(scroll_handle.bounds().size.height);
        let real_max_y = f32::from(scroll_handle.max_offset().height).max(0.0);
        let (vp_h, total_h, scroll_y) = if real_vp_h > 1.0 {
            let y = (-f32::from(scroll_handle.offset().y)).clamp(0.0, real_max_y);
            (real_vp_h, real_vp_h + real_max_y, y)
        } else {
            (
                options.fallback_viewport_height.max(40.0),
                Self::estimate_content_height(blocks, options.base_font_size),
                0.0,
            )
        };

        let sb = scrollbar::render_vertical_scrollbar(
            total_h.ceil() as usize,
            vp_h.max(40.0).ceil() as usize,
            scroll_y.round() as usize,
            vp_h,
            theme,
            callbacks.on_scrollbar_mouse_down,
        );

        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .h_full()
            .bg(theme.bg_editor)
            .flex()
            .flex_row()
            .overflow_hidden()
            .child(
                div()
                    .id(("md-preview-scroll", options.tab_id))
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(scroll_handle)
                    .child(
                        div().w_full().px_6().py_5().flex().justify_center().child(
                            div()
                                .w_full()
                                .max_w(px(860.0))
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .children(body),
                        ),
                    ),
            )
            .children(sb)
            .into_any_element()
    }
}
