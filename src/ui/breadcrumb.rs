use crate::ui::icons::{self, IconName};
use crate::ui::theme::Theme;
use gpui::*;
use std::path::Path;

pub struct BreadcrumbBar;

impl BreadcrumbBar {
    pub fn format_path(file_path: Option<&str>, root_path: Option<&Path>) -> String {
        if let Some(p) = file_path {
            if let Some(root) = root_path {
                if let Ok(rel) = Path::new(p).strip_prefix(root) {
                    return rel.to_string_lossy().replace(['\\', '/'], " › ");
                }
                let root_str = root.to_string_lossy();
                if p.contains('\\') || root_str.contains('\\') {
                    let norm_p = p.replace('\\', "/");
                    let norm_root = root_str.replace('\\', "/");
                    if let Ok(rel) = Path::new(&norm_p).strip_prefix(Path::new(&norm_root)) {
                        return rel.to_string_lossy().replace(['\\', '/'], " › ");
                    }
                }
            }
            p.replace(['\\', '/'], " › ")
        } else {
            "untitled".to_string()
        }
    }

    pub fn render(path_display: String, theme: &Theme) -> AnyElement {
        let segments: Vec<&str> = path_display
            .split(" › ")
            .filter(|s| !s.is_empty())
            .collect();
        let seg_count = segments.len();
        let mut crumb_items: Vec<AnyElement> = Vec::new();
        for (idx, seg) in segments.into_iter().enumerate() {
            if idx > 0 {
                crumb_items.push(
                    icons::render_icon(IconName::ChevronRight, px(9.5), theme.text_muted)
                        .into_any_element(),
                );
            }
            let is_last = idx + 1 == seg_count;
            crumb_items.push(
                div()
                    .text_size(px(11.0))
                    .text_color(if is_last {
                        theme.text_secondary
                    } else {
                        theme.text_muted
                    })
                    .font_weight(if is_last {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .child(seg.to_string())
                    .into_any_element(),
            );
        }

        div()
            .h(px(22.0))
            .w_full()
            .bg(theme.bg_editor)
            .flex()
            .items_center()
            .px_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap_1()
                    .children(crumb_items),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::BreadcrumbBar;
    use std::path::Path;

    #[test]
    fn test_format_path_relative_and_untitled() {
        assert_eq!(BreadcrumbBar::format_path(None, None), "untitled");

        let root = Path::new("/workspace/bmvp-text");
        assert_eq!(
            BreadcrumbBar::format_path(Some("/workspace/bmvp-text/src/main.rs"), Some(root)),
            "src › main.rs"
        );
        assert_eq!(
            BreadcrumbBar::format_path(
                Some(r"D:\projects\bmvp-text\src\ui\editor.rs"),
                Some(Path::new(r"D:\projects\bmvp-text"))
            ),
            "src › ui › editor.rs"
        );
    }
}
