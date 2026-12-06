use crate::ui::editor_view::EditorView;
use crate::ui::theme::Theme;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Side;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use gpui::*;

#[derive(Default)]
pub struct TerminalLayoutState {
    pub bounds: Option<Bounds<Pixels>>,
    pub cell_width: Pixels,
    pub line_height: Pixels,
    pub cols: u16,
    pub rows: u16,
}

impl TerminalLayoutState {
    /// 将窗口坐标映射为当前终端视口中的 `(row, col, side)` 单元格坐标
    pub fn hit_test(&self, pos: Point<Pixels>) -> Option<(usize, usize, Side)> {
        let bounds = self.bounds?;
        let cw = f32::from(self.cell_width).max(1.0);
        let lh = f32::from(self.line_height).max(1.0);
        let rel_x = (f32::from(pos.x) - f32::from(bounds.left())).max(0.0);
        let rel_y = (f32::from(pos.y) - f32::from(bounds.top())).max(0.0);
        let col_f = rel_x / cw;
        let col = (col_f.floor() as usize).min(self.cols.saturating_sub(1) as usize);
        let row = ((rel_y / lh).floor() as usize).min(self.rows.saturating_sub(1) as usize);
        let side = if col_f - (col as f32) < 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        Some((row, col, side))
    }
}

fn xterm_256_to_rgb(idx: u8) -> u32 {
    if idx < 232 {
        let n = idx - 16;
        let r_idx = n / 36;
        let g_idx = (n % 36) / 6;
        let b_idx = n % 6;
        let map = |v: u8| -> u32 { if v == 0 { 0 } else { 55 + (v as u32) * 40 } };
        (map(r_idx) << 16) | (map(g_idx) << 8) | map(b_idx)
    } else {
        let gray = 8 + ((idx - 232) as u32) * 10;
        (gray << 16) | (gray << 8) | gray
    }
}

fn resolve_named_color(named: NamedColor, theme: &Theme) -> Hsla {
    match named {
        NamedColor::Black => theme.terminal.black,
        NamedColor::Red => theme.terminal.red,
        NamedColor::Green => theme.terminal.green,
        NamedColor::Yellow => theme.terminal.yellow,
        NamedColor::Blue => theme.terminal.blue,
        NamedColor::Magenta => theme.terminal.magenta,
        NamedColor::Cyan => theme.terminal.cyan,
        NamedColor::White => theme.terminal.white,
        NamedColor::BrightBlack => theme.terminal.bright_black,
        NamedColor::BrightRed => theme.terminal.bright_red,
        NamedColor::BrightGreen => theme.terminal.bright_green,
        NamedColor::BrightYellow => theme.terminal.bright_yellow,
        NamedColor::BrightBlue => theme.terminal.bright_blue,
        NamedColor::BrightMagenta => theme.terminal.bright_magenta,
        NamedColor::BrightCyan => theme.terminal.bright_cyan,
        NamedColor::BrightWhite => theme.terminal.bright_white,
        NamedColor::Foreground | NamedColor::BrightForeground => theme.text_primary,
        NamedColor::DimForeground => {
            let mut c = theme.text_primary;
            c.a *= 0.72;
            c
        }
        NamedColor::Background => theme.bg_terminal,
        NamedColor::Cursor => theme.cursor_color,
        NamedColor::DimBlack => dimmed(theme.terminal.black),
        NamedColor::DimRed => dimmed(theme.terminal.red),
        NamedColor::DimGreen => dimmed(theme.terminal.green),
        NamedColor::DimYellow => dimmed(theme.terminal.yellow),
        NamedColor::DimBlue => dimmed(theme.terminal.blue),
        NamedColor::DimMagenta => dimmed(theme.terminal.magenta),
        NamedColor::DimCyan => dimmed(theme.terminal.cyan),
        NamedColor::DimWhite => dimmed(theme.terminal.white),
    }
}

fn dimmed(mut c: Hsla) -> Hsla {
    c.a *= 0.68;
    c
}

fn resolve_ansi_color(
    color: Color,
    colors: &alacritty_terminal::term::color::Colors,
    theme: &Theme,
) -> Hsla {
    match color {
        Color::Spec(rgb_val) => {
            rgb(((rgb_val.r as u32) << 16) | ((rgb_val.g as u32) << 8) | (rgb_val.b as u32)).into()
        }
        Color::Indexed(idx) => {
            if let Some(rgb_val) = colors[idx as usize] {
                rgb(((rgb_val.r as u32) << 16) | ((rgb_val.g as u32) << 8) | (rgb_val.b as u32))
                    .into()
            } else if idx < 16 {
                theme.terminal.ansi_color(idx)
            } else {
                rgb(xterm_256_to_rgb(idx)).into()
            }
        }
        Color::Named(named) => {
            if let Some(rgb_val) = colors[named] {
                rgb(((rgb_val.r as u32) << 16) | ((rgb_val.g as u32) << 8) | (rgb_val.b as u32))
                    .into()
            } else {
                resolve_named_color(named, theme)
            }
        }
    }
}

struct ShapedTerminalRow {
    origin: Point<Pixels>,
    text: String,
    shaped: ShapedLine,
}

pub struct TerminalCanvas {
    pub editor: Entity<EditorView>,
}

pub struct TerminalPrepaintState {
    layout: TerminalLayoutState,
    quads: Vec<PaintQuad>,
    rows: Vec<ShapedTerminalRow>,
    cursor_quads: Vec<PaintQuad>,
    focus_handle: FocusHandle,
    register_input: bool,
}

impl IntoElement for TerminalCanvas {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for TerminalCanvas {
    type RequestLayoutState = ();
    type PrepaintState = TerminalPrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let editor = self.editor.read(cx);
        let theme = &editor.theme;
        let settings = &editor.settings;
        let focus_handle = editor.focus_handle.clone();
        let register_input = editor.show_terminal
            && editor.terminal_focused
            && !editor.file_finder.is_open
            && !editor.show_settings
            && !editor.has_pending_close();

        let font_size = px(settings.terminal_font_size);
        let line_height_f32 = (settings.terminal_font_size * 1.4).ceil().max(16.0);
        let line_height = px(line_height_f32);
        let base_font = font(settings.terminal_font_family.clone());

        let sample_run = TextRun {
            len: 1,
            font: base_font.clone(),
            color: theme.text_primary,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let cell_width_f32 = f32::from(
            window
                .text_system()
                .shape_line("M".into(), font_size, &[sample_run], None)
                .width,
        )
        .max(5.0);
        let cell_width = px(cell_width_f32);

        let pad_x = 12.0f32;
        let pad_y = 6.0f32;
        let inner_left = bounds.left() + px(pad_x);
        let inner_top = bounds.top() + px(pad_y);
        let usable_w = (f32::from(bounds.size.width) - pad_x * 2.0).max(cell_width_f32 * 10.0);
        let usable_h = (f32::from(bounds.size.height) - pad_y * 2.0).max(line_height_f32 * 2.0);
        let cols = (usable_w / cell_width_f32).floor().clamp(10.0, 500.0) as u16;
        let rows = (usable_h / line_height_f32).floor().clamp(2.0, 200.0) as u16;
        let inner_bounds = Bounds::new(
            point(inner_left, inner_top),
            size(px(usable_w), px(usable_h)),
        );

        let Some(term_session) = editor.current_terminal() else {
            return TerminalPrepaintState {
                layout: TerminalLayoutState {
                    bounds: Some(inner_bounds),
                    cell_width,
                    line_height,
                    cols,
                    rows,
                },
                quads: Vec::new(),
                rows: Vec::new(),
                cursor_quads: Vec::new(),
                focus_handle,
                register_input,
            };
        };

        let term_guard = term_session.term().lock();
        let content = term_guard.renderable_content();
        let display_offset = content.display_offset as i32;
        let selection = content.selection;
        let cursor = content.cursor;
        let colors = content.colors;

        let render_rows = (rows as usize).min(term_guard.screen_lines());
        let render_cols = (cols as usize).min(term_guard.columns());

        let mut row_texts: Vec<String> = (0..render_rows)
            .map(|_| String::with_capacity(render_cols))
            .collect();
        let mut row_runs: Vec<Vec<TextRun>> = (0..render_rows).map(|_| Vec::new()).collect();
        let mut quads = Vec::new();

        for indexed in content.display_iter {
            let v_row_i32 = indexed.point.line.0 + display_offset;
            if v_row_i32 < 0 || v_row_i32 >= render_rows as i32 {
                continue;
            }
            let v_row = v_row_i32 as usize;
            let col = indexed.point.column.0;
            if col >= render_cols {
                continue;
            }

            let cell = indexed.cell;
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER)
                || cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }

            let y = inner_top + line_height * (v_row as f32);
            let cell_span_cols = if cell.flags.contains(Flags::WIDE_CHAR) {
                2.0
            } else {
                1.0
            };
            let cell_x = inner_left + px((col as f32) * cell_width_f32);
            let cell_w = px(cell_span_cols * cell_width_f32);

            let is_selected = selection
                .as_ref()
                .is_some_and(|sel| sel.contains_cell(&indexed, cursor.point, cursor.shape));

            let mut fg = resolve_ansi_color(cell.fg, colors, theme);
            let mut bg = resolve_ansi_color(cell.bg, colors, theme);
            let has_explicit_bg = !matches!(cell.bg, Color::Named(NamedColor::Background));

            if cell.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if cell.flags.contains(Flags::DIM) {
                fg.a *= 0.65;
            }
            if cell.flags.contains(Flags::HIDDEN) {
                fg.a = 0.0;
            }

            if is_selected {
                quads.push(fill(
                    Bounds::new(point(cell_x, y), size(cell_w, line_height)),
                    theme.selection,
                ));
            } else if has_explicit_bg || cell.flags.contains(Flags::INVERSE) {
                quads.push(fill(
                    Bounds::new(point(cell_x, y), size(cell_w, line_height)),
                    bg,
                ));
            }

            let ch = if cell.c == '\0' { ' ' } else { cell.c };
            let mut char_buf = [0u8; 4];
            let ch_str = ch.encode_utf8(&mut char_buf);
            row_texts[v_row].push_str(ch_str);

            push_styled_run(
                &mut row_runs[v_row],
                &base_font,
                fg,
                cell.flags.contains(Flags::BOLD),
                cell.flags.contains(Flags::ITALIC),
                cell.flags.intersects(Flags::ALL_UNDERLINES),
                cell.flags.contains(Flags::STRIKEOUT),
                ch_str.len(),
            );
        }

        let mut cursor_quads = Vec::new();
        if display_offset == 0 && cursor.shape != CursorShape::Hidden {
            let c_row_i32 = cursor.point.line.0 + display_offset;
            let c_col = cursor.point.column.0;
            if c_row_i32 >= 0 && (c_row_i32 as usize) < render_rows && c_col < render_cols {
                let cx_pos = inner_left + px((c_col as f32) * cell_width_f32);
                let cy_pos = inner_top + line_height * (c_row_i32 as f32) + px(1.0);
                let ch_h = (line_height - px(2.0)).max(px(12.0));

                if !editor.terminal_focused || cursor.shape == CursorShape::HollowBlock {
                    let bw = px(1.0);
                    let c = if editor.terminal_focused {
                        theme.cursor_color
                    } else {
                        theme.text_muted
                    };
                    cursor_quads.push(fill(
                        Bounds::new(point(cx_pos, cy_pos), size(cell_width, bw)),
                        c,
                    ));
                    cursor_quads.push(fill(
                        Bounds::new(point(cx_pos, cy_pos + ch_h - bw), size(cell_width, bw)),
                        c,
                    ));
                    cursor_quads.push(fill(Bounds::new(point(cx_pos, cy_pos), size(bw, ch_h)), c));
                    cursor_quads.push(fill(
                        Bounds::new(point(cx_pos + cell_width - bw, cy_pos), size(bw, ch_h)),
                        c,
                    ));
                } else {
                    let mut c = theme.cursor_color;
                    c.a = 0.72;
                    match cursor.shape {
                        CursorShape::Beam => {
                            cursor_quads.push(fill(
                                Bounds::new(point(cx_pos, cy_pos), size(px(2.0), ch_h)),
                                theme.cursor_color,
                            ));
                        }
                        CursorShape::Underline => {
                            cursor_quads.push(fill(
                                Bounds::new(
                                    point(cx_pos, cy_pos + ch_h - px(2.0)),
                                    size(cell_width, px(2.0)),
                                ),
                                theme.cursor_color,
                            ));
                        }
                        _ => {
                            cursor_quads.push(fill(
                                Bounds::new(point(cx_pos, cy_pos), size(cell_width, ch_h)),
                                c,
                            ));
                        }
                    }
                }
            }
        }
        drop(term_guard);

        let mut shaped_rows = Vec::with_capacity(render_rows);
        for (v_row, text) in row_texts.into_iter().enumerate() {
            if text.is_empty() {
                continue;
            }
            let y = inner_top + line_height * (v_row as f32);
            let runs = &row_runs[v_row];
            let shaped =
                window
                    .text_system()
                    .shape_line(text.clone().into(), font_size, runs, None);
            shaped_rows.push(ShapedTerminalRow {
                origin: point(inner_left, y),
                text,
                shaped,
            });
        }

        TerminalPrepaintState {
            layout: TerminalLayoutState {
                bounds: Some(inner_bounds),
                cell_width,
                line_height,
                cols,
                rows,
            },
            quads,
            rows: shaped_rows,
            cursor_quads,
            focus_handle,
            register_input,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if prepaint.register_input {
            window.handle_input(
                &prepaint.focus_handle,
                ElementInputHandler::new(bounds, self.editor.clone()),
                cx,
            );
        }

        let line_height = prepaint.layout.line_height;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for quad in prepaint.quads.drain(..) {
                window.paint_quad(quad);
            }
            for row in &prepaint.rows {
                if !row.text.trim().is_empty() {
                    let _ = row.shaped.paint(row.origin, line_height, window, cx);
                }
            }
            for quad in prepaint.cursor_quads.drain(..) {
                window.paint_quad(quad);
            }
        });

        let rows = prepaint.layout.rows;
        let cols = prepaint.layout.cols;
        let cell_w = f32::from(prepaint.layout.cell_width).round().max(4.0) as u16;
        let cell_h = f32::from(prepaint.layout.line_height).round().max(8.0) as u16;
        let layout = std::mem::take(&mut prepaint.layout);
        let mut resized = false;
        self.editor.update(cx, |editor, _cx| {
            editor.terminal_layout = layout;
            if let Some(term) = editor.current_terminal_mut() {
                resized = term.resize(rows, cols, cell_w, cell_h);
            }
        });
        if resized {
            self.editor.update(cx, |_editor, cx| {
                cx.notify();
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_styled_run(
    runs: &mut Vec<TextRun>,
    base_font: &Font,
    color: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
    strikeout: bool,
    byte_len: usize,
) {
    let mut font = base_font.clone();
    if bold {
        font.weight = FontWeight::BOLD;
    }
    if italic {
        font.style = FontStyle::Italic;
    }
    let underline_style = underline.then_some(UnderlineStyle {
        color: Some(color),
        thickness: px(1.0),
        wavy: false,
    });
    let strike_style = strikeout.then_some(StrikethroughStyle {
        color: Some(color),
        thickness: px(1.0),
    });

    if let Some(last) = runs.last_mut()
        && last.color == color
        && last.font.weight == font.weight
        && last.font.style == font.style
        && last.underline == underline_style
        && last.strikethrough == strike_style
    {
        last.len += byte_len;
        return;
    }

    runs.push(TextRun {
        len: byte_len,
        font,
        color,
        background_color: None,
        underline: underline_style,
        strikethrough: strike_style,
    });
}
