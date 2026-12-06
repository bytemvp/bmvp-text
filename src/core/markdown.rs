use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MdAlign {
    None,
    Left,
    Center,
    Right,
}

impl From<Alignment> for MdAlign {
    fn from(value: Alignment) -> Self {
        match value {
            Alignment::None => Self::None,
            Alignment::Left => Self::Left,
            Alignment::Center => Self::Center,
            Alignment::Right => Self::Right,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdInline {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub link: Option<String>,
    pub is_image: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdListItem {
    pub checked: Option<bool>,
    pub blocks: Vec<MdBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    Heading {
        level: u8,
        inlines: Vec<MdInline>,
    },
    Paragraph {
        inlines: Vec<MdInline>,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
    },
    BlockQuote {
        blocks: Vec<MdBlock>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<MdListItem>,
    },
    Table {
        alignments: Vec<MdAlign>,
        headers: Vec<Vec<MdInline>>,
        rows: Vec<Vec<Vec<MdInline>>>,
    },
    HorizontalRule,
}

/// 按 `(buffer_id, revision)` 缓存 Markdown AST，确保 `Render::render` 零重复解析
#[derive(Default)]
pub struct MarkdownCache {
    cached_key: Option<(usize, u64)>,
    blocks: Vec<MdBlock>,
}

impl MarkdownCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_or_parse(&mut self, tab_id: usize, revision: u64, source: &str) -> &[MdBlock] {
        if self.cached_key != Some((tab_id, revision)) {
            self.blocks = parse_markdown(source);
            self.cached_key = Some((tab_id, revision));
        }
        &self.blocks
    }

    pub fn clear(&mut self) {
        self.cached_key = None;
        self.blocks.clear();
    }
}

#[derive(Default)]
struct InlineStyleState {
    bold: usize,
    italic: usize,
    strikethrough: usize,
    link_stack: Vec<String>,
    image_alt: Option<String>,
}

impl InlineStyleState {
    fn push_text(&self, out: &mut Vec<MdInline>, text: &str, code: bool) {
        if text.is_empty() {
            return;
        }
        let bold = self.bold > 0;
        let italic = self.italic > 0;
        let strikethrough = self.strikethrough > 0;
        let link = self.link_stack.last().cloned();
        if let Some(last) = out.last_mut()
            && !last.is_image
            && last.bold == bold
            && last.italic == italic
            && last.strikethrough == strikethrough
            && last.code == code
            && last.link == link
        {
            last.text.push_str(text);
            return;
        }
        out.push(MdInline {
            text: text.to_string(),
            bold,
            italic,
            strikethrough,
            code,
            link,
            is_image: false,
        });
    }
}

enum Container {
    Root(Vec<MdBlock>),
    BlockQuote(Vec<MdBlock>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<MdListItem>,
    },
    ListItem {
        checked: Option<bool>,
        blocks: Vec<MdBlock>,
        pending_inlines: Vec<MdInline>,
    },
    Heading {
        level: u8,
        inlines: Vec<MdInline>,
    },
    Paragraph {
        inlines: Vec<MdInline>,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
    },
    Table {
        alignments: Vec<MdAlign>,
        headers: Vec<Vec<MdInline>>,
        rows: Vec<Vec<Vec<MdInline>>>,
        in_head: bool,
        current_row: Vec<Vec<MdInline>>,
        current_cell: Option<Vec<MdInline>>,
    },
}

fn push_block(stack: &mut [Container], block: MdBlock) {
    for frame in stack.iter_mut().rev() {
        match frame {
            Container::Root(blocks) | Container::BlockQuote(blocks) => {
                blocks.push(block);
                return;
            }
            Container::ListItem {
                blocks,
                pending_inlines,
                ..
            } => {
                if !pending_inlines.is_empty() {
                    let inlines = std::mem::take(pending_inlines);
                    blocks.push(MdBlock::Paragraph { inlines });
                }
                blocks.push(block);
                return;
            }
            _ => {}
        }
    }
}

fn current_inlines_mut(stack: &mut [Container]) -> Option<&mut Vec<MdInline>> {
    for frame in stack.iter_mut().rev() {
        match frame {
            Container::Heading { inlines, .. } | Container::Paragraph { inlines } => {
                return Some(inlines);
            }
            Container::ListItem {
                pending_inlines, ..
            } => return Some(pending_inlines),
            Container::Table {
                current_cell: Some(cell),
                ..
            } => return Some(cell),
            _ => {}
        }
    }
    None
}

fn heading_level_num(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// 将 GFM Markdown 文本解析为面向 GPUI 原生渲染的块级与行内 AST
pub fn parse_markdown(source: &str) -> Vec<MdBlock> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(source, options);
    let mut stack = vec![Container::Root(Vec::new())];
    let mut style = InlineStyleState::default();

    for event in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    stack.push(Container::Heading {
                        level: heading_level_num(level),
                        inlines: Vec::new(),
                    });
                }
                Tag::Paragraph => {
                    stack.push(Container::Paragraph {
                        inlines: Vec::new(),
                    });
                }
                Tag::BlockQuote(_) => {
                    stack.push(Container::BlockQuote(Vec::new()));
                }
                Tag::CodeBlock(kind) => {
                    let lang = match kind {
                        CodeBlockKind::Fenced(info) => {
                            let first = info.split_whitespace().next().unwrap_or("").trim();
                            (!first.is_empty()).then(|| first.to_string())
                        }
                        CodeBlockKind::Indented => None,
                    };
                    stack.push(Container::CodeBlock {
                        lang,
                        code: String::new(),
                    });
                }
                Tag::List(start_opt) => {
                    stack.push(Container::List {
                        ordered: start_opt.is_some(),
                        start: start_opt.unwrap_or(1),
                        items: Vec::new(),
                    });
                }
                Tag::Item => {
                    stack.push(Container::ListItem {
                        checked: None,
                        blocks: Vec::new(),
                        pending_inlines: Vec::new(),
                    });
                }
                Tag::Table(alignments) => {
                    stack.push(Container::Table {
                        alignments: alignments.into_iter().map(MdAlign::from).collect(),
                        headers: Vec::new(),
                        rows: Vec::new(),
                        in_head: false,
                        current_row: Vec::new(),
                        current_cell: None,
                    });
                }
                Tag::TableHead => {
                    if let Some(Container::Table {
                        in_head,
                        current_row,
                        ..
                    }) = stack.last_mut()
                    {
                        *in_head = true;
                        current_row.clear();
                    }
                }
                Tag::TableRow => {
                    if let Some(Container::Table { current_row, .. }) = stack.last_mut() {
                        current_row.clear();
                    }
                }
                Tag::TableCell => {
                    if let Some(Container::Table { current_cell, .. }) = stack.last_mut() {
                        *current_cell = Some(Vec::new());
                    }
                }
                Tag::Emphasis => style.italic += 1,
                Tag::Strong => style.bold += 1,
                Tag::Strikethrough => style.strikethrough += 1,
                Tag::Link { dest_url, .. } => style.link_stack.push(dest_url.to_string()),
                Tag::Image { .. } => style.image_alt = Some(String::new()),
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Heading(_) => {
                    if let Some(Container::Heading { level, inlines }) = stack.pop() {
                        push_block(&mut stack, MdBlock::Heading { level, inlines });
                    }
                }
                TagEnd::Paragraph => {
                    if let Some(Container::Paragraph { inlines }) = stack.pop() {
                        push_block(&mut stack, MdBlock::Paragraph { inlines });
                    }
                }
                TagEnd::BlockQuote(_) => {
                    if let Some(Container::BlockQuote(blocks)) = stack.pop() {
                        push_block(&mut stack, MdBlock::BlockQuote { blocks });
                    }
                }
                TagEnd::CodeBlock => {
                    if let Some(Container::CodeBlock { lang, mut code }) = stack.pop() {
                        if code.ends_with('\n') {
                            code.pop();
                            if code.ends_with('\r') {
                                code.pop();
                            }
                        }
                        push_block(&mut stack, MdBlock::CodeBlock { lang, code });
                    }
                }
                TagEnd::List(_) => {
                    if let Some(Container::List {
                        ordered,
                        start,
                        items,
                    }) = stack.pop()
                    {
                        push_block(
                            &mut stack,
                            MdBlock::List {
                                ordered,
                                start,
                                items,
                            },
                        );
                    }
                }
                TagEnd::Item => {
                    if let Some(Container::ListItem {
                        checked,
                        mut blocks,
                        pending_inlines,
                    }) = stack.pop()
                    {
                        if !pending_inlines.is_empty() {
                            blocks.insert(
                                0,
                                MdBlock::Paragraph {
                                    inlines: pending_inlines,
                                },
                            );
                        }
                        if let Some(Container::List { items, .. }) = stack.last_mut() {
                            items.push(MdListItem { checked, blocks });
                        }
                    }
                }
                TagEnd::Table => {
                    if let Some(Container::Table {
                        alignments,
                        headers,
                        rows,
                        ..
                    }) = stack.pop()
                    {
                        push_block(
                            &mut stack,
                            MdBlock::Table {
                                alignments,
                                headers,
                                rows,
                            },
                        );
                    }
                }
                TagEnd::TableHead => {
                    if let Some(Container::Table {
                        headers,
                        in_head,
                        current_row,
                        ..
                    }) = stack.last_mut()
                    {
                        *headers = std::mem::take(current_row);
                        *in_head = false;
                    }
                }
                TagEnd::TableRow => {
                    if let Some(Container::Table {
                        headers,
                        rows,
                        in_head,
                        current_row,
                        ..
                    }) = stack.last_mut()
                    {
                        let row = std::mem::take(current_row);
                        if *in_head {
                            *headers = row;
                        } else {
                            rows.push(row);
                        }
                    }
                }
                TagEnd::TableCell => {
                    if let Some(Container::Table {
                        current_row,
                        current_cell,
                        ..
                    }) = stack.last_mut()
                    {
                        current_row.push(current_cell.take().unwrap_or_default());
                    }
                }
                TagEnd::Emphasis => style.italic = style.italic.saturating_sub(1),
                TagEnd::Strong => style.bold = style.bold.saturating_sub(1),
                TagEnd::Strikethrough => {
                    style.strikethrough = style.strikethrough.saturating_sub(1);
                }
                TagEnd::Link => {
                    let _ = style.link_stack.pop();
                }
                TagEnd::Image => {
                    let alt = style.image_alt.take().unwrap_or_default();
                    let label = if alt.is_empty() {
                        "Image".to_string()
                    } else {
                        alt
                    };
                    if let Some(inlines) = current_inlines_mut(&mut stack) {
                        inlines.push(MdInline {
                            text: label,
                            bold: false,
                            italic: false,
                            strikethrough: false,
                            code: false,
                            link: None,
                            is_image: true,
                        });
                    }
                }
                _ => {}
            },
            Event::Text(t) => {
                if let Some(ref mut alt) = style.image_alt {
                    alt.push_str(&t);
                } else if let Some(Container::CodeBlock { code, .. }) = stack.last_mut() {
                    code.push_str(&t);
                } else if let Some(inlines) = current_inlines_mut(&mut stack) {
                    style.push_text(inlines, &t, false);
                }
            }
            Event::Code(c) => {
                if let Some(ref mut alt) = style.image_alt {
                    alt.push_str(&c);
                } else if let Some(inlines) = current_inlines_mut(&mut stack) {
                    style.push_text(inlines, &c, true);
                }
            }
            Event::SoftBreak => {
                if let Some(Container::CodeBlock { code, .. }) = stack.last_mut() {
                    code.push('\n');
                } else if let Some(inlines) = current_inlines_mut(&mut stack) {
                    style.push_text(inlines, " ", false);
                }
            }
            Event::HardBreak => {
                if let Some(inlines) = current_inlines_mut(&mut stack) {
                    style.push_text(inlines, "\n", false);
                }
            }
            Event::Rule => {
                push_block(&mut stack, MdBlock::HorizontalRule);
            }
            Event::TaskListMarker(checked) => {
                for frame in stack.iter_mut().rev() {
                    if let Container::ListItem { checked: slot, .. } = frame {
                        *slot = Some(checked);
                        break;
                    }
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if let Some(inlines) = current_inlines_mut(&mut stack) {
                    style.push_text(inlines, html.trim(), false);
                }
            }
            _ => {}
        }
    }

    match stack.into_iter().next() {
        Some(Container::Root(blocks)) => blocks,
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{MarkdownCache, MdAlign, MdBlock, parse_markdown};

    #[test]
    fn test_parse_gfm_blocks_and_inlines() {
        let md = r#"# Title **Bold**

Paragraph with `code`, ~~old~~, *italic*, and [Zed](https://zed.dev).

> Quoted text

- [x] Done task
- [ ] Open task

```rust
fn main() {}
```

| Name | Align |
| :--- | ---: |
| a | 42 |

---
![logo](./logo.png)
"#;
        let blocks = parse_markdown(md);
        assert!(matches!(blocks[0], MdBlock::Heading { level: 1, .. }));
        assert!(matches!(blocks[1], MdBlock::Paragraph { .. }));
        assert!(matches!(blocks[2], MdBlock::BlockQuote { .. }));
        assert!(matches!(blocks[3], MdBlock::List { ordered: false, .. }));
        assert!(matches!(
            blocks[4],
            MdBlock::CodeBlock { lang: Some(_), .. }
        ));
        if let MdBlock::Table {
            alignments,
            headers,
            rows,
        } = &blocks[5]
        {
            assert_eq!(alignments, &[MdAlign::Left, MdAlign::Right]);
            assert_eq!(headers.len(), 2);
            assert_eq!(rows.len(), 1);
        } else {
            panic!("expected table block");
        }
        assert_eq!(blocks[6], MdBlock::HorizontalRule);
        if let MdBlock::Paragraph { inlines } = &blocks[7] {
            assert!(inlines.iter().any(|i| i.is_image && i.text == "logo"));
        } else {
            panic!("expected image paragraph");
        }
    }

    #[test]
    fn test_markdown_cache_invalidation_by_revision() {
        let mut cache = MarkdownCache::new();
        let b1 = cache.get_or_parse(1, 0, "# One").to_vec();
        assert_eq!(b1.len(), 1);
        let b2 = cache.get_or_parse(1, 0, "# Ignored Same Rev").to_vec();
        assert_eq!(b1, b2);
        let b3 = cache.get_or_parse(1, 1, "# Updated\n\nBody").to_vec();
        assert_eq!(b3.len(), 2);
    }
}
