//! Format model replies without giving them a markup interpreter, a browser
//! or access to the filesystem. CommonMark events produce plain UTF-8 and
//! typed Pango ranges. The only action we add is an explicit Copy code button.

use crate::ui;
use gtk::prelude::*;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::{borrow::Cow, mem};

// A model can produce thousands of empty table cells or emphasis runs in
// very little input. Keep the normal path small and fall back to one plain,
// selectable label for unusually large or fragmented replies.
const MAX_FORMATTED_BYTES: usize = 64 * 1024;
const MAX_BLOCKS: usize = 256;
const MAX_EVENTS: usize = 4096;

#[derive(Debug, PartialEq)]
enum Style {
    Strong,
    Emphasis,
    Strike,
    Code,
    Address,
}

#[derive(Debug, Default)]
struct Text {
    plain: String,
    // Pango indexes UTF-8 bytes, so ranges come directly from String::len().
    spans: Vec<(usize, usize, Style)>,
}

impl Text {
    fn mark(&mut self, start: usize, style: Style) {
        if start < self.plain.len() {
            self.spans.push((start, self.plain.len(), style));
        }
    }

    fn label(&self) -> gtk::Label {
        let label = wrapped(&self.plain);
        let attributes = pango::AttrList::new();
        for (start, end, style) in &self.spans {
            let add = |mut attr: pango::Attribute| {
                attr.set_start_index(*start as u32);
                attr.set_end_index(*end as u32);
                attributes.insert(attr);
            };
            match style {
                Style::Strong => add(pango::AttrInt::new_weight(pango::Weight::Bold).into()),
                Style::Emphasis => add(pango::AttrInt::new_style(pango::Style::Italic).into()),
                Style::Strike => add(pango::AttrInt::new_strikethrough(true).into()),
                Style::Code => {
                    add(pango::AttrString::new_family("Monospace").into());
                    add(pango::AttrColor::new_foreground(0xffff, 0xc5c5, 0xa5a5).into());
                    add(pango::AttrColor::new_background(0x3030, 0x2929, 0x2c2c).into());
                }
                Style::Address => {
                    add(pango::AttrColor::new_foreground(0xb3b3, 0xcfcf, 0xffff).into())
                }
            }
        }
        label.set_attributes(Some(&attributes));
        label
    }
}

#[derive(Debug)]
enum Content {
    Prose(Text, Option<HeadingLevel>),
    Code {
        language: String,
        source: String,
    },
    Table {
        columns: Vec<Alignment>,
        cells: Vec<Text>,
    },
    Rule,
}

#[derive(Debug)]
struct Block {
    content: Content,
    marker: Option<String>,
    indent: usize,
    quoted: bool,
}

#[derive(Default)]
struct Document {
    blocks: Vec<Block>,
    text: Text,
    heading: Option<HeadingLevel>,
    // None means bullets. Each ordered list counts independently, including
    // when an item contains another list starting at a different number.
    lists: Vec<Option<u64>>,
    marker: Option<String>,
    quotes: usize,
}

impl Document {
    fn push(&mut self, content: Content) {
        let marker = self.marker.take();
        let depth = self
            .lists
            .len()
            .saturating_sub(usize::from(marker.is_some()));
        self.blocks.push(Block {
            content,
            marker,
            indent: (depth + self.quotes.saturating_sub(1)).min(5),
            quoted: self.quotes != 0,
        });
    }

    fn flush(&mut self) {
        let heading = self.heading.take();
        if !self.text.plain.is_empty() {
            let runs = mem::take(&mut self.text);
            self.push(Content::Prose(runs, heading));
        }
    }
}

/// The parser balances opening and closing tags. Save inline byte offsets
/// until each style closes, and flush the current paragraph before changing
/// its surrounding list or quote. All nesting is iterative.
fn parse(source: &str) -> Option<Vec<Block>> {
    if source.len() > MAX_FORMATTED_BYTES {
        return None;
    }
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut doc = Document::default();
    let mut styles = Vec::new();
    let mut links = Vec::new();
    let mut url_bytes = 0;
    let mut language = String::new();
    let mut columns = Vec::new();
    let mut cells = Vec::new();
    let mut total_cells = 0;
    for (index, event) in Parser::new_ext(source, options).enumerate() {
        if index >= MAX_EVENTS || doc.blocks.len() + total_cells >= MAX_BLOCKS {
            return None;
        }
        match event {
            Event::Start(Tag::Heading { level, .. }) => doc.heading = Some(level),
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::HtmlBlock) => doc.flush(),
            Event::Start(Tag::List(first)) => {
                doc.flush();
                doc.lists.push(first);
            }
            Event::End(TagEnd::List(_)) => {
                doc.flush();
                doc.lists.pop();
            }
            Event::Start(Tag::Item) => {
                doc.marker = Some(if let Some(Some(n)) = doc.lists.last_mut() {
                    let value = format!("{n}.");
                    *n += 1;
                    value
                } else {
                    "•".into()
                });
            }
            Event::TaskListMarker(done) => doc.marker = Some(if done { "☑" } else { "☐" }.into()),
            Event::End(TagEnd::Item) => {
                doc.flush();
                doc.marker = None;
            }
            Event::Start(Tag::BlockQuote(_)) => {
                doc.flush();
                doc.quotes += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                doc.flush();
                doc.quotes -= 1;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                doc.flush();
                if let CodeBlockKind::Fenced(info) = kind {
                    language = info
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_owned();
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                let mut source = mem::take(&mut doc.text).plain;
                // Discard only the line break before the closing fence. Keep
                // indentation, spaces and intentional blank lines intact.
                if source.ends_with('\n') {
                    source.pop();
                }
                doc.push(Content::Code {
                    language: mem::take(&mut language),
                    source,
                });
            }
            Event::Start(Tag::Table(alignments)) => {
                doc.flush();
                columns = alignments;
            }
            Event::End(TagEnd::TableCell) => {
                total_cells += 1;
                cells.push(mem::take(&mut doc.text));
            }
            Event::End(TagEnd::Table) => doc.push(Content::Table {
                columns: mem::take(&mut columns),
                cells: mem::take(&mut cells),
            }),
            Event::Rule => {
                doc.flush();
                doc.push(Content::Rule);
            }
            Event::Start(Tag::Strong | Tag::Emphasis | Tag::Strikethrough) => {
                styles.push(doc.text.plain.len());
            }
            Event::End(tag @ (TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough)) => {
                let style = match tag {
                    TagEnd::Strong => Style::Strong,
                    TagEnd::Emphasis => Style::Emphasis,
                    _ => Style::Strike,
                };
                doc.text.mark(styles.pop()?, style);
            }
            Event::Code(code) => {
                let start = doc.text.plain.len();
                doc.text.plain.push_str(&code);
                doc.text.mark(start, Style::Code);
            }
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                // A reference-style URL can be reused many times in a tiny
                // message. Bound expansion before copying the address.
                url_bytes += dest_url.len();
                if url_bytes > MAX_FORMATTED_BYTES {
                    return None;
                }
                links.push((doc.text.plain.len(), dest_url));
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                let (start, url) = links.pop()?;
                let label = doc.text.plain.get(start..)?;
                if !url.is_empty() && label != url.as_ref() {
                    if label.is_empty() {
                        doc.text.plain.push_str(&url);
                    } else {
                        doc.text.plain.push_str(" (");
                        doc.text.plain.push_str(&url);
                        doc.text.plain.push(')');
                    }
                }
                doc.text.mark(start, Style::Address);
            }
            // Raw HTML is just more text, even when nested inside emphasis.
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                doc.text.plain.push_str(&text)
            }
            Event::SoftBreak => doc.text.plain.push(' '),
            Event::HardBreak => doc.text.plain.push('\n'),
            _ => {}
        }
    }
    doc.flush();
    Some(doc.blocks)
}

/// A small natural width prevents an unbroken URL from widening the sidebar.
/// GTK still gives every label the full allocated width and reflows on resize.
fn wrapped(text: &str) -> gtk::Label {
    let label = ui::label(text, "md-text");
    label.set_selectable(true);
    label.set_line_wrap(true);
    label.set_line_wrap_mode(pango::WrapMode::WordChar);
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    label.set_yalign(0.);
    label
}

fn code_block(language: &str, source: &str) -> gtk::Widget {
    let block = ui::vbox(7);
    block.style_context().add_class("md-code");
    let header = ui::hbox(8);
    let title = ui::label(
        if language.is_empty() {
            "Code"
        } else {
            language
        },
        "caption",
    );
    title.set_ellipsize(pango::EllipsizeMode::End);
    let copy = ui::button("Copy code", "md-copy");
    let code = wrapped(source);
    code.style_context().add_class("md-source");
    copy.connect_clicked(glib::clone!(@weak code => move |button| {
        button.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(&code.text());
        button.set_label("Copied");
        glib::timeout_add_local_once(std::time::Duration::from_millis(1400), glib::clone!(@weak button => move || button.set_label("Copy code")));
    }));
    header.pack_start(&title, true, true, 0);
    header.add(&copy);
    block.add(&header);
    block.add(&code);
    block.upcast()
}

fn table(columns: &[Alignment], cells: &[Text]) -> gtk::Widget {
    let grid = gtk::Grid::new();
    grid.style_context().add_class("md-table");
    grid.set_column_homogeneous(true);
    grid.set_column_spacing(1);
    grid.set_row_spacing(1);
    for (y, row) in cells.chunks(columns.len().max(1)).enumerate() {
        let attach = |cell: gtk::Label, x, align| {
            cell.style_context()
                .add_class(if y == 0 { "md-heading-cell" } else { "md-cell" });
            cell.set_xalign(match align {
                Alignment::Right => 1.,
                Alignment::Center => 0.5,
                _ => 0.,
            });
            grid.attach(&cell, x, y as i32, 1, 1);
        };
        // With many columns a phone-sized sidebar can fit only a letter
        // per column. Keep each row together as a wrapping line instead.
        if columns.len() > 4 {
            let values: Vec<_> = row.iter().map(|cell| cell.plain.as_str()).collect();
            attach(wrapped(&values.join("  ·  ")), 0, Alignment::Left);
        } else {
            for (x, (cell, align)) in row.iter().zip(columns).enumerate() {
                attach(cell.label(), x as i32, *align);
            }
        }
    }
    grid.upcast()
}

pub(super) fn reply(text: &str) -> gtk::Widget {
    // GLib strings cross a NUL-terminated C boundary. A model can send an
    // escaped NUL in otherwise valid JSON, so make that byte visible.
    let clean = if text.contains('\0') {
        Cow::Owned(text.replace('\0', "�"))
    } else {
        Cow::Borrowed(text)
    };
    let root = ui::vbox(8);
    root.style_context().add_class("assistant-markdown");
    root.set_hexpand(true);
    let Some(blocks) = parse(&clean).filter(|b| !b.is_empty()) else {
        root.add(&wrapped(&clean));
        return root.upcast();
    };
    for block in blocks {
        let content = match block.content {
            Content::Prose(text, heading) => {
                let label = text.label();
                if let Some(level) = heading {
                    label.style_context().add_class(match level {
                        HeadingLevel::H1 => "md-h1",
                        HeadingLevel::H2 => "md-h2",
                        _ => "md-h3",
                    });
                }
                label.upcast()
            }
            Content::Code { language, source } => code_block(&language, &source),
            Content::Table { columns, cells } => table(&columns, &cells),
            Content::Rule => gtk::Separator::new(gtk::Orientation::Horizontal).upcast(),
        };
        // Most paragraphs don't need a horizontal container. A separate
        // marker column gives wrapped list items a hanging indent.
        if block.marker.is_none() && !block.quoted && block.indent == 0 {
            root.add(&content);
            continue;
        }
        let row = ui::hbox(7);
        row.set_margin_start((block.indent * 16) as i32);
        if block.quoted {
            row.style_context().add_class("md-quote");
        }
        if let Some(marker) = block.marker {
            let bullet = ui::label(&marker, "md-marker");
            bullet.set_valign(gtk::Align::Start);
            row.add(&bullet);
        }
        row.pack_start(&content, true, true, 0);
        root.add(&row);
    }
    root.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prose(block: &Block) -> &Text {
        let Content::Prose(text, _) = &block.content else {
            panic!("Expected text, got {block:?}");
        };
        text
    }

    #[test]
    fn inline_ranges_are_utf8_bytes_and_input_stays_literal() {
        let blocks = parse("λ **私 *é*** ~~no~~ `x < y` & <b>literal</b>").unwrap();
        let text = prose(&blocks[0]);
        assert_eq!(text.plain, "λ 私 é no x < y & <b>literal</b>");
        let spans = text
            .spans
            .iter()
            .map(|(a, b, style)| (&text.plain[*a..*b], style))
            .collect::<Vec<_>>();
        assert_eq!(
            spans,
            [
                ("é", &Style::Emphasis),
                ("私 é", &Style::Strong),
                ("no", &Style::Strike),
                ("x < y", &Style::Code)
            ]
        );
    }

    #[test]
    fn nested_lists_leave_outer_numbers_and_quotes_intact() {
        let blocks = parse(
            "## Work\n\n3. first\n   - [x] done\n   - open\n4. next\n\n> yes  \n> more\n\nplain",
        )
        .unwrap();
        assert!(matches!(
            blocks[0].content,
            Content::Prose(_, Some(HeadingLevel::H2))
        ));
        let rows: Vec<_> = blocks[1..5]
            .iter()
            .map(|block| (block.marker.as_deref().unwrap(), block.indent))
            .collect();
        assert_eq!(rows, [("3.", 0), ("☑", 1), ("•", 1), ("4.", 0)]);
        assert!(blocks[5].quoted);
        assert_eq!(prose(&blocks[5]).plain, "yes\nmore");
        assert!(!blocks[6].quoted);
    }

    #[test]
    fn tables_keep_empty_cells_and_code_preserves_whitespace() {
        let blocks = parse(
            "| Key | Value |\n|:---|---:|\n| a |  |\n\n```rust linenos\n    **a** <b>  \n\n```",
        )
        .unwrap();
        let Content::Table { columns, cells } = &blocks[0].content else {
            panic!()
        };
        assert_eq!(columns, &[Alignment::Left, Alignment::Right]);
        assert_eq!(cells.len(), 4);
        assert_eq!(cells[3].plain, "");
        let Content::Code { language, source } = &blocks[1].content else {
            panic!()
        };
        assert_eq!(language, "rust");
        assert_eq!(source, "    **a** <b>  \n");
    }

    #[test]
    fn links_and_images_are_only_plain_addresses() {
        let blocks =
            parse("[name](javascript:test) ![logo](file:///secret) <https://example.org>").unwrap();
        assert_eq!(
            prose(&blocks[0]).plain,
            "name (javascript:test) logo (file:///secret) https://example.org"
        );
    }

    #[test]
    fn overly_complex_messages_use_the_plain_text_path() {
        assert!(parse(&"_".repeat(MAX_FORMATTED_BYTES + 1)).is_none());
        assert!(parse(&"text\n\n".repeat(MAX_BLOCKS + 1)).is_none());
        assert!(parse(&format!(
            "{}\n\n[url]: https://example.org/{}",
            "[a][url] ".repeat(100),
            "a".repeat(1024)
        ))
        .is_none());
    }

    #[test]
    #[ignore = "Uses a disposable display and clipboard through scripts/test-wayland"]
    fn markdown_layout_and_copy() {
        use std::{
            env,
            time::{Duration, Instant},
        };
        assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        assert_eq!(env::var("ASTER_PRIVATE_TRAY_TEST").as_deref(), Ok("1"));
        gtk::init().unwrap();
        crate::install_styles();
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_default_size(780, 560);
        let frame = ui::hbox(0);
        let spacer = ui::hbox(0);
        spacer.set_width_request(440);
        frame.add(&spacer);
        let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let data = format!(
            "## Heading\n\n{} <b>plain</b>\0\n\n```rust\n  a < b && c\n```\n\nA|B\n-|-\n1|2",
            "x".repeat(190)
        );
        let view = reply(&data);
        scroll.add(&view);
        frame.pack_start(&scroll, true, true, 0);
        window.add(&frame);
        window.show_all();
        let settle = || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(320) {
                glib::MainContext::default().iteration(false);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        settle();
        let mut widgets = vec![view.clone()];
        let mut labels = Vec::new();
        let mut copy = None;
        while let Some(widget) = widgets.pop() {
            if let Some(group) = widget.downcast_ref::<gtk::Container>() {
                widgets.extend(group.children());
            }
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                assert!(!label.uses_markup());
                if label.style_context().has_class("md-text") {
                    assert!(label.is_selectable());
                    labels.push(label.clone());
                }
            }
            if widget.style_context().has_class("md-copy") {
                copy = widget.downcast::<gtk::Button>().ok();
            }
        }
        let long = labels
            .iter()
            .find(|label| label.text().contains("<b>plain</b>�"))
            .unwrap();
        let narrow = long.allocated_width();
        let lines = long.layout().unwrap().line_count();
        assert!(narrow >= 220 && narrow <= scroll.allocated_width());
        assert!(lines > 1);
        spacer.hide();
        settle();
        assert!(long.allocated_width() > narrow + 200);
        assert!(long.layout().unwrap().line_count() < lines);
        let copy = copy.unwrap();
        copy.emit_clicked();
        assert_eq!(copy.label().as_deref(), Some("Copied"));
        let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        assert_eq!(clipboard.wait_for_text().as_deref(), Some("  a < b && c"));
        window.hide();
    }
}
