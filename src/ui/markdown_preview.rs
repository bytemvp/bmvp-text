use crate::core::markdown::{MdAlign, MdBlock, MdInline};
use crate::core::syntax::{highlight_line, token_color};
use crate::ui::UiAction1;
use crate::ui::icons::{self, IconName};
use crate::ui::scrollbar;
use crate::ui::theme::Theme;
use gpui::*;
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
    pub on_scroll_wheel: UiAction1<f32>,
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
        mono_font: &str,
        theme: &Theme,
        on_open_link: &UiAction1<String>,
    ) -> AnyElement {
        if inlines.is_empty() {
            return div().h(px(8.0)).into_any_element();
        }

        // 简单纯文本段直接使用单容器自动软换行，避免拆分破坏 CJK 与长文本流畅度
        let is_plain_single = inlines.len() == 1
            && !inlines[0].code
            && inlines[0].link.is_none()
            && !inlines[0].is_image;
        if is_plain_single {
            let item = &inlines[0];
            let mut el = div()
                .w_full()
                .text_size(text_size)
                .line_height(relative(1.65))
                .text_color(default_color)
                .child(item.text.clone());
            if item.bold {
                el = el.font_weight(FontWeight::BOLD);
            }
            if item.italic {
                el = el.italic();
            }
            if item.strikethrough {
                el = el.line_through();
            }
            return el.into_any_element();
        }

        let mut parts: Vec<AnyElement> = Vec::new();
        for inline in inlines {
            if inline.is_image {
                parts.push(
                    div()
                        .px_2()
                        .py_0p5()
                        .mx_0p5()
                        .rounded_sm()
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(icons::render_icon(
                            IconName::FileImage,
                            px(12.0),
                            theme.syntax.string,
                        ))
                        .child(inline.text.clone())
                        .into_any_element(),
                );
                continue;
            }

            if inline.code {
                let mut code_pill = div()
                    .px_1p5()
                    .py(px(1.0))
                    .mx(px(1.5))
                    .rounded_xs()
                    .bg(theme.bg_inline_code)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .font_family(mono_font.to_string())
                    .text_size(text_size * 0.9)
                    .text_color(if inline.link.is_some() {
                        theme.accent
                    } else {
                        theme.text_primary
                    })
                    .child(inline.text.clone());
                if inline.strikethrough {
                    code_pill = code_pill.line_through();
                }
                if let Some(ref url) = inline.link {
                    let url_clone = url.clone();
                    let cb = Rc::clone(on_open_link);
                    code_pill = code_pill.cursor_pointer().underline().on_mouse_down(
                        MouseButton::Left,
                        move |_, win, cx| {
                            cx.stop_propagation();
                            cb(url_clone.clone(), win, cx);
                        },
                    );
                }
                parts.push(code_pill.into_any_element());
                continue;
            }

            // 将带空格文本拆成可换行片段，同时保留空格
            let chunks = split_wrappable_chunks(&inline.text);
            for chunk in chunks {
                if chunk == "\n" {
                    parts.push(div().w_full().h(px(2.0)).into_any_element());
                    continue;
                }
                let mut span = div()
                    .text_size(text_size)
                    .line_height(relative(1.65))
                    .text_color(if inline.link.is_some() {
                        theme.accent
                    } else {
                        default_color
                    })
                    .child(chunk);
                if inline.bold {
                    span = span.font_weight(FontWeight::BOLD);
                }
                if inline.italic {
                    span = span.italic();
                }
                if inline.strikethrough {
                    span = span.line_through();
                }
                if let Some(ref url) = inline.link {
                    let url_clone = url.clone();
                    let cb = Rc::clone(on_open_link);
                    span = span
                        .underline()
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.82))
                        .on_mouse_down(MouseButton::Left, move |_, win, cx| {
                            cx.stop_propagation();
                            cb(url_clone.clone(), win, cx);
                        });
                }
                parts.push(span.into_any_element());
            }
        }

        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_baseline()
            .children(parts)
            .into_any_element()
    }

    fn render_block(
        block: &MdBlock,
        base_font_size: f32,
        mono_font: &str,
        theme: &Theme,
        on_open_link: &UiAction1<String>,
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
                    .mt(px(mt))
                    .pb(px(pb))
                    .font_weight(FontWeight::BOLD)
                    .child(Self::render_inlines(
                        inlines,
                        px(size_px),
                        theme.text_primary,
                        mono_font,
                        theme,
                        on_open_link,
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
                mono_font,
                theme,
                on_open_link,
            ),
            MdBlock::CodeBlock { lang, code } => {
                let syntax_lang = Self::map_code_lang(lang.as_deref());
                let code_lines: Vec<AnyElement> = code
                    .lines()
                    .map(|line| {
                        let tokens = highlight_line(line, syntax_lang);
                        let tok_els: Vec<AnyElement> = tokens
                            .into_iter()
                            .map(|tok| {
                                div()
                                    .text_color(token_color(tok.token_type, theme))
                                    .child(tok.text)
                                    .into_any_element()
                            })
                            .collect();
                        let mut row = div()
                            .min_h(px((base_font_size * 1.45).max(18.0)))
                            .flex()
                            .items_center()
                            .whitespace_nowrap()
                            .font_family(mono_font.to_string())
                            .text_size(px((base_font_size - 1.0).max(11.5)));
                        if tok_els.is_empty() {
                            row = row.child(" ");
                        } else {
                            row = row.children(tok_els);
                        }
                        row.into_any_element()
                    })
                    .collect();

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

                div()
                    .w_full()
                    .rounded_md()
                    .bg(theme.bg_code_block)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .overflow_hidden()
                    .children(header)
                    .child(
                        div()
                            .w_full()
                            .p_3()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .children(if code_lines.is_empty() {
                                vec![div().h(px(18.0)).into_any_element()]
                            } else {
                                code_lines
                            }),
                    )
                    .into_any_element()
            }
            MdBlock::BlockQuote { blocks } => {
                let inner: Vec<AnyElement> = blocks
                    .iter()
                    .map(|b| Self::render_block(b, base_font_size, mono_font, theme, on_open_link))
                    .collect();
                div()
                    .w_full()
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
                            Self::render_block(b, base_font_size, mono_font, theme, on_open_link)
                        })
                        .collect();

                    rows.push(
                        div()
                            .w_full()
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

                let render_row = |cells: &[Vec<MdInline>], is_header: bool, row_idx: usize| {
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
                            MdAlign::Center => cell_div.justify_center(),
                            MdAlign::Right => cell_div.justify_end(),
                            _ => cell_div.justify_start(),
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
                                    mono_font,
                                    theme,
                                    on_open_link,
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
        scroll_offset: f32,
        viewport_height: f32,
        mono_font: &str,
        base_font_size: f32,
        theme: &Theme,
        callbacks: MarkdownPreviewCallbacks,
    ) -> AnyElement {
        let on_open_link = callbacks.on_open_link;
        let on_scroll_wheel = callbacks.on_scroll_wheel;
        let est_height = Self::estimate_content_height(blocks, base_font_size);
        let max_scroll = (est_height - viewport_height).max(0.0);
        let clamped_scroll = scroll_offset.clamp(0.0, max_scroll);

        let rendered_blocks: Vec<AnyElement> = blocks
            .iter()
            .map(|b| Self::render_block(b, base_font_size, mono_font, theme, &on_open_link))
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

        let sb = scrollbar::render_vertical_scrollbar(
            est_height.ceil() as usize,
            viewport_height.max(40.0).ceil() as usize,
            clamped_scroll.round() as usize,
            viewport_height,
            theme,
            None,
        );

        div()
            .flex_1()
            .h_full()
            .min_w_0()
            .bg(theme.bg_editor)
            .flex()
            .flex_row()
            .overflow_hidden()
            .on_scroll_wheel(move |event: &ScrollWheelEvent, win, cx| {
                let delta_px = match event.delta {
                    ScrollDelta::Pixels(p) => -f32::from(p.y),
                    ScrollDelta::Lines(l) => -l.y * 36.0,
                };
                if delta_px.abs() > 0.1 {
                    on_scroll_wheel(delta_px, win, cx);
                }
                cx.stop_propagation();
            })
            .child(
                div().flex_1().min_w_0().h_full().overflow_hidden().child(
                    div()
                        .w_full()
                        .mt(px(-clamped_scroll))
                        .px_6()
                        .py_5()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w_full()
                                .max_w(px(860.0))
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

fn split_wrappable_chunks(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch == '\n' {
            if !current.is_empty() {
                chunks.push(std::mem::take(&mut current));
            }
            chunks.push("\n".to_string());
        } else if ch == ' ' {
            current.push(ch);
            chunks.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}
