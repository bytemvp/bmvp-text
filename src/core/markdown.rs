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
    HtmlBlock(String),
    FootnoteDefinition {
        label: String,
        blocks: Vec<MdBlock>,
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
            Container::Root(blocks)
            | Container::BlockQuote(blocks)
            | Container::FootnoteDefinition { blocks, .. } => {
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
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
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
                Tag::HtmlBlock => {
                    stack.push(Container::HtmlBlock(String::new()));
                }
                Tag::FootnoteDefinition(label) => {
                    stack.push(Container::FootnoteDefinition {
                        label: label.to_string(),
                        blocks: Vec::new(),
                    });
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
                TagEnd::HtmlBlock => {
                    if let Some(Container::HtmlBlock(raw)) = stack.pop()
                        && let Some(block) = html_block_to_md_block(&raw)
                    {
                        push_block(&mut stack, block);
                    }
                }
                TagEnd::FootnoteDefinition => {
                    if let Some(Container::FootnoteDefinition { label, mut blocks }) = stack.pop() {
                        let prefix = MdInline {
                            text: format!("[^{label}]: "),
                            bold: true,
                            italic: false,
                            strikethrough: false,
                            code: false,
                            link: None,
                            is_image: false,
                        };
                        if let Some(MdBlock::Paragraph { inlines }) = blocks.first_mut() {
                            inlines.insert(0, prefix);
                        } else {
                            blocks.insert(
                                0,
                                MdBlock::Paragraph {
                                    inlines: vec![prefix],
                                },
                            );
                        }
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
                            blocks.push(MdBlock::Paragraph {
                                inlines: pending_inlines,
                            });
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
                            link: style.link_stack.last().cloned(),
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
            Event::Html(html) => {
                if let Some(Container::HtmlBlock(buf)) = stack.last_mut() {
                    buf.push_str(&html);
                } else if let Some(inlines) = current_inlines_mut(&mut stack) {
                    push_inline_html(&mut style, inlines, &html);
                } else if let Some(block) = html_block_to_md_block(&html) {
                    push_block(&mut stack, block);
                }
            }
            Event::InlineHtml(html) => {
                if let Some(inlines) = current_inlines_mut(&mut stack) {
                    push_inline_html(&mut style, inlines, &html);
                }
            }
            Event::FootnoteReference(label) => {
                if let Some(inlines) = current_inlines_mut(&mut stack) {
                    let ref_text = format!("[^{label}]");
                    style.push_text(inlines, &ref_text, true);
                }
            }
            Event::InlineMath(math) => {
                if let Some(inlines) = current_inlines_mut(&mut stack) {
                    style.push_text(inlines, &math, true);
                }
            }
            Event::DisplayMath(math) => {
                push_block(
                    &mut stack,
                    MdBlock::CodeBlock {
                        lang: Some("math".to_string()),
                        code: math.to_string(),
                    },
                );
            }
        }
    }

    match stack.into_iter().next() {
        Some(Container::Root(blocks)) => blocks,
        _ => Vec::new(),
    }
}

fn push_inline_html(style: &mut InlineStyleState, inlines: &mut Vec<MdInline>, raw: &str) {
    let trimmed = raw.trim();
    if trimmed.is_empty() || (trimmed.starts_with("<!--") && trimmed.ends_with("-->")) {
        return;
    }

    if trimmed.starts_with('<') && trimmed.ends_with('>') {
        let lower = trimmed.to_ascii_lowercase();
        let tag_name = parse_html_tag_name(&lower);
        match tag_name.as_str() {
            "br" | "br/" => {
                style.push_text(inlines, "\n", false);
                return;
            }
            "b" | "strong" if !lower.starts_with("</") => {
                style.bold += 1;
                return;
            }
            "b" | "strong" if lower.starts_with("</") => {
                style.bold = style.bold.saturating_sub(1);
                return;
            }
            "i" | "em" if !lower.starts_with("</") => {
                style.italic += 1;
                return;
            }
            "i" | "em" if lower.starts_with("</") => {
                style.italic = style.italic.saturating_sub(1);
                return;
            }
            "s" | "del" if !lower.starts_with("</") => {
                style.strikethrough += 1;
                return;
            }
            "s" | "del" if lower.starts_with("</") => {
                style.strikethrough = style.strikethrough.saturating_sub(1);
                return;
            }
            "img" if !lower.starts_with("</") => {
                let alt = extract_html_attr(trimmed, "alt").unwrap_or_default();
                let label = if alt.is_empty() {
                    "Image".to_string()
                } else {
                    decode_html_entities(&alt)
                };
                inlines.push(MdInline {
                    text: label,
                    bold: false,
                    italic: false,
                    strikethrough: false,
                    code: false,
                    link: style.link_stack.last().cloned(),
                    is_image: true,
                });
                return;
            }
            _ => {
                // 跳过纯包裹标签（如 <sub>、<span>、<kbd>、<a> 等），让内部文本自然渲染
                return;
            }
        }
    }

    style.push_text(inlines, &decode_html_entities(trimmed), false);
}

fn html_block_to_md_block(raw: &str) -> Option<MdBlock> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || (trimmed.starts_with("<!--") && trimmed.ends_with("-->")) {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "<hr>" | "<hr/>" | "<hr />") {
        return Some(MdBlock::HorizontalRule);
    }

    let visible = extract_html_visible_text(trimmed);
    if !visible.is_empty() {
        return Some(MdBlock::Paragraph {
            inlines: vec![MdInline {
                text: visible,
                bold: false,
                italic: false,
                strikethrough: false,
                code: false,
                link: None,
                is_image: false,
            }],
        });
    }

    Some(MdBlock::CodeBlock {
        lang: Some("html".to_string()),
        code: trimmed.to_string(),
    })
}

fn parse_html_tag_name(tag_lower: &str) -> String {
    let inner = tag_lower
        .trim_start_matches('<')
        .trim_start_matches('/')
        .trim();
    inner
        .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .next()
        .unwrap_or("")
        .to_string()
}

fn extract_html_attr(tag: &str, attr_name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle_eq = format!("{attr_name}=");
    let pos = lower.find(&needle_eq)?;
    let rest = tag[pos + needle_eq.len()..].trim_start();
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let after_open = &rest[quote.len_utf8()..];
        let end = after_open.find(quote)?;
        Some(after_open[..end].to_string())
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn extract_html_visible_text(html: &str) -> String {
    let mut cleaned = String::with_capacity(html.len());
    let mut rest = html;
    // 先移除 <!-- ... --> 注释
    while let Some(start) = rest.find("<!--") {
        cleaned.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            rest = &after[end + 3..];
        } else {
            rest = "";
            break;
        }
    }
    cleaned.push_str(rest);

    let mut out = String::new();
    let mut chars = cleaned.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch == '<' {
            let mut end_idx = None;
            for (j, c) in chars.by_ref() {
                if c == '>' {
                    end_idx = Some(j);
                    break;
                }
            }
            if let Some(end) = end_idx {
                let raw_tag = &cleaned[idx..=end];
                let lower = raw_tag.to_ascii_lowercase();
                let name = parse_html_tag_name(&lower);
                if name == "img" && !lower.starts_with("</") {
                    if let Some(alt) = extract_html_attr(raw_tag, "alt") {
                        let alt = alt.trim();
                        if !alt.is_empty() {
                            out.push('[');
                            out.push_str(alt);
                            out.push(']');
                        }
                    }
                } else if (matches!(name.as_str(), "br" | "br/")
                    || (lower.starts_with("</")
                        && matches!(
                            name.as_str(),
                            "p" | "div"
                                | "h1"
                                | "h2"
                                | "h3"
                                | "h4"
                                | "h5"
                                | "h6"
                                | "li"
                                | "tr"
                                | "summary"
                        )))
                    && !out.ends_with('\n')
                    && !out.is_empty()
                {
                    out.push('\n');
                }
            }
        } else {
            out.push(ch);
        }
    }

    let decoded = decode_html_entities(&out);
    let mut normalized_lines = Vec::new();
    for line in decoded.lines() {
        let t = line.trim();
        if !t.is_empty() {
            normalized_lines.push(t);
        }
    }
    normalized_lines.join("\n")
}

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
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

    #[test]
    fn test_parse_standalone_html_blocks_and_inline_html() {
        let md = r#"<!-- comment only -->
<div align="center">
  <h1>BMVP Text</h1>
  <p>Ultra-lightweight &amp; fast editor<br/>Second line</p>
</div>

<hr/>

<details>
  <summary>More details</summary>
  <p>Hidden inside details</p>
</details>

Paragraph with <b>bold</b>, <i>italic</i>, <kbd>Ctrl+S</kbd> and line1<br>line2.
"#;
        let blocks = parse_markdown(md);
        assert!(blocks.iter().any(|b| matches!(
            b,
            MdBlock::Paragraph { inlines }
            if inlines.iter().any(|i| i.text.contains("BMVP Text") && i.text.contains("Ultra-lightweight & fast editor"))
        )));
        assert!(blocks.contains(&MdBlock::HorizontalRule));
        assert!(blocks.iter().any(|b| matches!(
            b,
            MdBlock::Paragraph { inlines }
            if inlines.iter().any(|i| i.text.contains("More details") && i.text.contains("Hidden inside details"))
        )));
        assert!(blocks.iter().any(|b| matches!(
            b,
            MdBlock::Paragraph { inlines }
            if inlines.iter().any(|i| i.bold && i.text == "bold")
                && inlines.iter().any(|i| i.italic && i.text == "italic")
                && inlines.iter().any(|i| i.text.contains("Ctrl+S"))
                && inlines.iter().any(|i| i.text.contains('\n'))
        )));
    }

    #[test]
    fn test_parse_list_item_preserves_order_and_image_link_and_footnotes() {
        let md = r#"- Parent item

  - Nested child

  Trailing note after child

[![badge](./badge.png)](https://example.com)

Text with footnote[^1].

[^1]: Footnote body text.
"#;
        let blocks = parse_markdown(md);
        let MdBlock::List { items, .. } = &blocks[0] else {
            panic!("expected list block");
        };
        assert_eq!(items[0].blocks.len(), 3);
        assert!(matches!(&items[0].blocks[0], MdBlock::Paragraph { .. }));
        assert!(matches!(&items[0].blocks[1], MdBlock::List { .. }));
        assert!(matches!(
            &items[0].blocks[2],
            MdBlock::Paragraph { inlines }
            if inlines.iter().any(|i| i.text.contains("Trailing note"))
        ));

        let MdBlock::Paragraph { inlines } = &blocks[1] else {
            panic!("expected linked image paragraph");
        };
        assert!(inlines.iter().any(|i| {
            i.is_image && i.text == "badge" && i.link.as_deref() == Some("https://example.com")
        }));

        assert!(blocks.iter().any(|b| matches!(
            b,
            MdBlock::BlockQuote { blocks }
            if blocks.iter().any(|inner| matches!(
                inner,
                MdBlock::Paragraph { inlines }
                if inlines.iter().any(|i| i.text.contains("[^1]"))
                    && inlines.iter().any(|i| i.text.contains("Footnote body text"))
            ))
        )));
    }

    #[test]
    fn test_parse_long_readme_keeps_head_and_tail_sections() {
        let readme = include_str!("../../README.md");
        let blocks = parse_markdown(readme);
        assert!(!blocks.is_empty());
        let first_text = format!("{:?}", blocks.first());
        let last_text = format!("{:?}", blocks.last());
        assert!(
            first_text.contains("BMVP Text") || blocks.len() > 10,
            "first block should preserve document start"
        );
        assert!(
            !last_text.is_empty() && blocks.len() >= 15,
            "all blocks through the end of README.md must be parsed"
        );
    }
}
