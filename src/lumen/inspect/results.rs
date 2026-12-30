//! Keep the complete, read-only snapshot off the widget tree. A page owns
//! at most 24 result rows and all its handlers go away on the next page.
use super::{files, walk, Browser, Report, Stamp};
use crate::{
    locale::tr,
    lumen::{basename, display, Place},
    ui,
};
use gtk::prelude::*;
use std::{
    cell::Cell,
    path::Path,
    rc::{Rc, Weak},
};

const PAGE: usize = 24;
#[derive(Clone, Copy, Default)]
struct Position {
    folder: usize,
    page: usize,
}
struct View {
    owner: Weak<Browser>,
    dialog: glib::WeakRef<gtk::Dialog>,
    body: glib::WeakRef<gtk::Box>,
    data: Report,
    revealing: Cell<bool>,
}

pub(super) fn present(dialog: &gtk::Dialog, body: &gtk::Box, browser: &Rc<Browser>, data: Report) {
    let view = Rc::new(View {
        owner: Rc::downgrade(browser),
        dialog: dialog.downgrade(),
        body: body.downgrade(),
        data,
        revealing: Cell::default(),
    });
    view.show(Position::default());
}

fn trimmed(value: &str, class: &str) -> gtk::Label {
    let label = ui::short(value, class, -1);
    label.set_width_chars(1);
    label.set_single_line_mode(true);
    label.set_ellipsize(pango::EllipsizeMode::Middle);
    label
}

fn summary(counts: &walk::Counts, body: &gtk::Box) {
    let mut parts = vec![
        tr(if counts.files == 1 {
            "1 file"
        } else {
            "{count} files"
        })
        .replace("{count}", &counts.files.to_string()),
        tr(if counts.hidden {
            "Hidden items included"
        } else {
            "Hidden items excluded"
        })
        .to_string(),
    ];
    if counts.aliases > 0 {
        parts.push(tr("Hard links counted once").into())
    }
    if counts.skipped > 0 {
        parts.push(tr("{count} skipped").replace("{count}", &counts.skipped.to_string()))
    }
    body.add(&ui::paragraph(&parts.join("  ·  "), "muted"));
    if counts.limited {
        body.add(&ui::paragraph(
            tr("Partial results. A scan limit was reached. Choose a smaller folder."),
            "warning",
        ));
    }
}

impl View {
    fn show(self: &Rc<Self>, at: Position) {
        let Some(body) = self.body.upgrade() else {
            return;
        };
        for child in body.children() {
            body.remove(&child)
        }
        let page = ui::vbox(12);
        page.set_widget_name("lumen-inspection-results");
        // Share the System Monitor's accessible palette for usage bars.
        page.style_context().add_class("system-page");
        page.set_margin_end(4);
        let scroller = ui::scroll(&page);
        scroller.set_min_content_height(96);
        let pages = match &self.data {
            Report::Usage(tree) => self.usage(&page, tree, at),
            Report::Duplicates(data) => self.duplicates(&page, data, at.page),
            Report::Checksums(files) => {
                self.checksum(&page, &files[at.page]);
                files.len()
            }
        };
        if pages > 1 {
            self.pager(&body, at, pages);
        }
        body.pack_start(&scroller, true, true, 0);
        body.show_all();
        page.child_focus(gtk::DirectionType::TabForward);
    }

    fn pager(self: &Rc<Self>, body: &gtk::Box, at: Position, pages: usize) {
        let nav = ui::hbox(8);
        let previous = ui::icon_button("go-previous-symbolic", tr("Previous Page"));
        previous.set_widget_name("lumen-inspect-previous");
        previous.set_sensitive(at.page > 0);
        let next = ui::icon_button("go-next-symbolic", tr("Next Page"));
        next.set_widget_name("lumen-inspect-next");
        next.set_sensitive(at.page + 1 < pages);
        let title = match self.data {
            Report::Checksums(_) => tr("File {number} of {total}"),
            _ => tr("Page {number} of {total}"),
        }
        .replace("{number}", &(at.page + 1).to_string())
        .replace("{total}", &pages.to_string());
        let label = trimmed(&title, "muted");
        label.set_xalign(0.5);
        nav.add(&previous);
        nav.pack_start(&label, true, true, 0);
        nav.add(&next);
        self.link(
            &previous,
            Position {
                page: at.page.saturating_sub(1),
                ..at
            },
        );
        self.link(
            &next,
            Position {
                page: (at.page + 1).min(pages - 1),
                ..at
            },
        );
        body.add(&nav);
    }

    fn link(self: &Rc<Self>, button: &gtk::Button, at: Position) {
        let view = Rc::clone(self);
        button.connect_clicked(move |_| view.show(at));
    }

    /// A result can navigate or reveal a selection. No result row ever
    /// launches a file, resolves a command or deletes an apparent duplicate.
    fn reveal(self: &Rc<Self>, button: &gtk::Button, path: &Path, stamp: Stamp, directory: bool) {
        let view = Rc::clone(self);
        let path = path.to_owned();
        button.connect_clicked(move |_| {
            if view.revealing.replace(true) {
                return;
            }
            let check = path.clone();
            let path = path.clone();
            let view = view.clone();
            glib::spawn_future_local(async move {
                let current = gio::spawn_blocking(move || walk::current(&check, stamp, directory))
                    .await
                    .unwrap_or(false);
                view.revealing.set(false);
                let Some(browser) = view.owner.upgrade().filter(|b| !b.closed.get()) else {
                    return;
                };
                let Some(dialog) = view.dialog.upgrade().filter(|d| d.is_mapped()) else {
                    return;
                };
                dialog.close();
                if !current {
                    browser.notice(tr(walk::UNAVAILABLE));
                } else if directory {
                    browser.change(path)
                } else if let Some(parent) = path.parent() {
                    let mut place = Place::at(parent.to_owned());
                    place.selected.push(path);
                    browser.go(place);
                }
            });
        });
    }

    fn usage(self: &Rc<Self>, page: &gtk::Box, tree: &walk::Tree, at: Position) -> usize {
        let current = &tree.nodes[at.folder];
        let bar = ui::hbox(8);
        if at.folder != 0 {
            let up = ui::icon_button("go-up-symbolic", tr("Up One Level"));
            up.set_widget_name("lumen-usage-up");
            let parent = &tree.nodes[current.parent];
            let last = parent
                .children
                .iter()
                .position(|&i| i == at.folder)
                .unwrap_or_default()
                / PAGE;
            self.link(
                &up,
                Position {
                    folder: current.parent,
                    page: last,
                },
            );
            bar.add(&up);
        }
        let path = display(&current.path);
        bar.pack_start(&trimmed(&path, "accent"), true, true, 0);
        let open = ui::icon_button("folder-open-symbolic", tr("Open Folder in Lumen"));
        open.set_widget_name("lumen-usage-open");
        self.reveal(&open, &current.path, current.stamp, true);
        bar.add(&open);
        page.add(&bar);
        page.add(&ui::paragraph(
            &tr("{used} on disk · {total} in file contents")
                .replace("{used}", &glib::format_size(current.allocated))
                .replace("{total}", &glib::format_size(current.logical)),
            "title",
        ));
        if at.folder == 0 {
            summary(&tree.counts, page)
        }
        if current.children.is_empty() {
            page.add(&ui::paragraph(
                tr("No eligible entries in this folder."),
                "muted",
            ));
        } else {
            page.add(&ui::paragraph(
                tr("Open a folder to explore its usage. Choose a file to show it in Lumen."),
                "muted",
            ));
        }
        for (row, &id) in current
            .children
            .iter()
            .skip(at.page * PAGE)
            .take(PAGE)
            .enumerate()
        {
            let child = &tree.nodes[id];
            let bytes = glib::format_size(child.allocated);
            let percent = if current.allocated > 0 {
                child.allocated as f64 / current.allocated as f64
            } else {
                0.
            };
            let amount = format!("{bytes} · {:.1}%", percent * 100.);
            let name = basename(&child.path);
            let action = tr(if child.directory {
                "Explore Folder"
            } else {
                "Show in Folder"
            });
            let button = gtk::Button::new();
            button.set_widget_name(&format!("lumen-usage-row-{row}"));
            button.style_context().add_class("secondary");
            ui::accessible_name(&button, &format!("{action} · {name} · {amount}"));
            button.set_tooltip_text(Some(&format!("{}\n{action}", display(&child.path))));
            let row = ui::vbox(6);
            let caption = ui::hbox(8);
            caption.add(&ui::icon(
                if child.directory {
                    "folder-symbolic"
                } else {
                    "text-x-generic-symbolic"
                },
                16,
            ));
            let title = trimmed(&name, "system-title");
            title.set_tooltip_text(None);
            caption.pack_start(&title, true, true, 0);
            caption.add(&ui::label(&amount, "caption"));
            caption.add(&ui::icon(
                if child.directory {
                    "go-next-symbolic"
                } else {
                    "folder-open-symbolic"
                },
                16,
            ));
            row.add(&caption);
            let meter = gtk::ProgressBar::new();
            if child.directory {
                meter.style_context().add_class("system-storage");
            }
            meter.set_fraction(percent.clamp(0., 1.));
            ui::accessible_name(&meter, &amount);
            row.add(&meter);
            button.add(&row);
            if child.directory {
                self.link(
                    &button,
                    Position {
                        folder: id,
                        page: 0,
                    },
                );
            } else {
                self.reveal(&button, &child.path, child.stamp, false);
            }
            page.add(&button);
        }
        current.children.len().div_ceil(PAGE)
    }

    fn duplicates(self: &Rc<Self>, page: &gtk::Box, data: &files::Matches, index: usize) -> usize {
        page.add(&trimmed(&display(&data.root), "accent"));
        if data.groups.is_empty() {
            page.add(&ui::paragraph(
                tr("No duplicates among the files checked."),
                "title",
            ));
            summary(&data.counts, page);
            return 0;
        }
        let repeated = data
            .groups
            .iter()
            .fold(0u64, |n, group| n.saturating_add(group.repeated()));
        page.add(&ui::paragraph(
            &tr(if data.groups.len() == 1 {
                "1 group · {size} of repeated content"
            } else {
                "{groups} groups · {size} of repeated content"
            })
            .replace("{groups}", &data.groups.len().to_string())
            .replace("{size}", &glib::format_size(repeated)),
            "title",
        ));
        summary(&data.counts, page);
        page.add(&ui::paragraph(
            tr("Each group was compared byte for byte. Choose a file to show it in Lumen."),
            "muted",
        ));
        let start = index * PAGE;
        let mut total = 0;
        for (order, group) in data.groups.iter().enumerate() {
            let first = total;
            total += group.members.len();
            if total <= start || first >= start + PAGE {
                continue;
            }
            let heading = tr("Group {number} · {count} copies · {size} each")
                .replace("{number}", &(order + 1).to_string())
                .replace("{count}", &group.members.len().to_string())
                .replace("{size}", &glib::format_size(group.size));
            let block = ui::vbox(4);
            block.style_context().add_class("system-block");
            block.add(&ui::paragraph(&heading, "accent"));
            for i in start.max(first)..(start + PAGE).min(total) {
                let member = &group.members[i - first];
                let path = &member.path;
                let relative = display(path.strip_prefix(&data.root).unwrap_or(path));
                let button = gtk::Button::new();
                button.set_widget_name(&format!("lumen-duplicate-{}", i - start));
                let label = trimmed(&relative, "system-title");
                label.set_tooltip_text(None);
                let row = ui::hbox(6);
                row.pack_start(&label, true, true, 0);
                row.add(&ui::icon("folder-open-symbolic", 16));
                button.add(&row);
                let text = format!("{} · {}", tr("Show in Folder"), display(path));
                ui::accessible_name(&button, &text);
                button.set_tooltip_text(Some(&text));
                self.reveal(&button, path, member.stamp, false);
                block.add(&button);
            }
            page.add(&block);
        }
        total.div_ceil(PAGE)
    }

    fn checksum(self: &Rc<Self>, page: &gtk::Box, file: &files::FileResult) {
        let row = ui::hbox(6);
        row.pack_start(&trimmed(&basename(&file.item.path), "title"), true, true, 0);
        if let Ok(sums) = &file.result {
            row.add(&ui::label(&glib::format_size(sums.bytes), "caption"));
        }
        let show = ui::icon_button("folder-open-symbolic", tr("Show in Folder"));
        show.set_widget_name("lumen-checksum-show");
        self.reveal(&show, &file.item.path, file.item.stamp, false);
        row.add(&show);
        page.add(&row);
        page.add(&trimmed(&display(&file.item.path), "muted"));
        match &file.result {
            Err(message) => page.add(&ui::paragraph(tr(message), "warning")),
            Ok(sums) => {
                let label = tr("Compare with an expected checksum");
                page.add(&ui::paragraph(label, "system-title"));
                let expected = gtk::Entry::new();
                expected.set_widget_name("lumen-checksum-expected");
                ui::accessible_name(&expected, label);
                expected.set_placeholder_text(Some(tr("Paste SHA-256 or SHA-512")));
                expected.set_max_length(513);
                expected.set_width_chars(12);
                page.add(&expected);
                let verdict = ui::paragraph(tr("Paste just the hexadecimal value."), "muted");
                verdict.set_widget_name("lumen-checksum-verdict");
                let sha256 = sums.sha256.clone();
                let sha512 = sums.sha512.clone();
                expected.connect_changed(glib::clone!(@weak verdict => move |input|{
                    let (text,style)=verify(&input.text(),&sha256,&sha512);
                    let context=verdict.style_context();
                    for class in ["accent","warning","muted"] {context.remove_class(class);}
                    context.add_class(style);
                    verdict.set_text(tr(text));
                }));
                page.add(&verdict);
                for (scheme, digest, id, action) in [
                    ("SHA-256", &sums.sha256, "lumen-sha256", "Copy SHA-256"),
                    ("SHA-512", &sums.sha512, "lumen-sha512", "Copy SHA-512"),
                ] {
                    let block = ui::vbox(6);
                    block.style_context().add_class("system-block");
                    let line = ui::hbox(8);
                    let notice = trimmed(scheme, "accent");
                    line.pack_start(&notice, true, true, 0);
                    let copy = ui::icon_button("edit-copy-symbolic", tr(action));
                    copy.set_widget_name(&format!("{id}-copy"));
                    let value = digest.clone();
                    copy.connect_clicked(glib::clone!(@weak notice => move |_| {
                        gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&value);
                        notice.set_text(&tr("{algorithm} copied").replace("{algorithm}",scheme));
                    }));
                    line.add(&copy);
                    block.add(&line);
                    let text = ui::paragraph(digest, "checksum");
                    let attrs = pango::AttrList::new();
                    attrs.insert(pango::AttrString::new_family("monospace"));
                    text.set_attributes(Some(&attrs));
                    text.set_widget_name(id);
                    text.set_selectable(true);
                    text.set_max_width_chars(72);
                    block.add(&text);
                    page.add(&block);
                }
            }
        }
    }
}

pub(super) fn verify(expected: &str, sha256: &str, sha512: &str) -> (&'static str, &'static str) {
    let value = expected.trim();
    if value.is_empty() {
        return ("Paste just the hexadecimal value.", "muted");
    }
    if expected.len() > 512
        || !matches!(value.len(), 64 | 128)
        || !value.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return (
            "Enter 64 hexadecimal digits for SHA-256 or 128 for SHA-512.",
            "warning",
        );
    }
    let actual = if value.len() == 64 { sha256 } else { sha512 };
    if !value.eq_ignore_ascii_case(actual) {
        ("Checksums do not match.", "warning")
    } else if value.len() == 64 {
        ("SHA-256 matches.", "accent")
    } else {
        ("SHA-512 matches.", "accent")
    }
}
