//! File Tools works on the paths that were selected when the menu opened.
//! Reread preferences here because Settings runs in another process.
use super::*;
use crate::launcher::actions as menus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Split,
    Switch,
    CopyAcross,
    MoveAcross,
    OpenAcross,
    Shelf,
    Transfers,
    Add,
    Tags,
    Tagged,
    Batch,
    Archive,
    Checksums,
    Usage,
    Duplicates,
    Server,
}

impl Tool {
    pub(super) fn label(self, divided: bool) -> &'static str {
        use Tool::*;
        match self {
            Split if divided => "Close Other Pane",
            Split => "Split View",
            Switch => "Switch Pane",
            CopyAcross => "Copy to Other Pane",
            MoveAcross => "Move to Other Pane…",
            OpenAcross => "Open in Other Pane",
            Add => "Add to Shelf",
            Shelf => "File Shelf…",
            Transfers => "Transfer Manager",
            Tags => "Color Tag…",
            Tagged => "Tagged Items…",
            Batch => "Batch Rename…",
            Archive => "Browse Archive…",
            Checksums => "Checksums…",
            Usage => "Disk Usage…",
            Duplicates => "Find Duplicates…",
            Server => "Connect to Server…",
        }
    }
    pub(super) fn icon(self) -> &'static str {
        use Tool::*;
        match self {
            Split => ui::symbolic::SPLIT_VIEW,
            Switch => "go-jump-symbolic",
            OpenAcross => "folder-open-symbolic",
            CopyAcross => "edit-copy-symbolic",
            MoveAcross => "go-next-symbolic",
            Add => "list-add-symbolic",
            Shelf => "edit-paste-symbolic",
            Transfers => "folder-download-symbolic",
            Tags | Tagged => "user-bookmarks-symbolic",
            Batch => "document-edit-symbolic",
            Archive => "package-x-generic-symbolic",
            Checksums => "security-high-symbolic",
            Usage => "drive-harddisk-symbolic",
            Duplicates => "edit-find-symbolic",
            Server => "network-server-symbolic",
        }
    }
    pub(super) fn widget(self) -> &'static str {
        use Tool::*;
        match self {
            Split => "split",
            Switch => "switch",
            OpenAcross => "open-across",
            CopyAcross => "copy-across",
            MoveAcross => "move-across",
            Add => "add",
            Shelf => "shelf",
            Transfers => "transfers",
            Tags => "tags",
            Tagged => "tagged",
            Batch => "batch",
            Archive => "archive",
            Checksums => "checksums",
            Usage => "usage",
            Duplicates => "duplicates",
            Server => "server",
        }
    }
}

/// Pin the selection while a menu is open. File monitors can replace a
/// row at the same location without changing the tab's navigation epoch.
pub(super) struct Guard {
    epoch: u64,
    destination: Option<(u64, PathBuf, (u64, u64))>,
    stamps: Option<Vec<(PathBuf, operations::Stamp)>>,
}
impl Guard {
    fn target(browser: &Browser) -> Option<(u64, PathBuf, (u64, u64))> {
        let peer = browser.peer().filter(|_| browser.is_split())?;
        let stamp = peer.listing.borrow().folder_stamp?;
        Some((
            peer.navigation.get(),
            peer.physical(&peer.folder()),
            stamp.id,
        ))
    }
    pub fn new(browser: &Browser, paths: &[PathBuf]) -> Rc<Self> {
        Rc::new(Self {
            epoch: browser.navigation.get(),
            destination: Self::target(browser),
            stamps: browser.captured_items(paths),
        })
    }
    pub fn valid(&self, browser: &Browser, paths: &[PathBuf], across: bool) -> bool {
        if browser.closed.get() || self.epoch != browser.navigation.get() || !browser.is_current() {
            return false;
        }
        if across && (self.destination.is_none() || self.destination != Self::target(browser)) {
            browser.notice(tr("The destination changed. Choose the folder again."));
            return false;
        }
        if !paths.is_empty()
            && !browser.trash()
            && (self.stamps.is_none() || self.stamps != browser.captured_items(paths))
        {
            browser.notice(tr("The folder changed. Select the items again."));
            return false;
        }
        true
    }
}
impl Browser {
    pub(super) fn browsable_archive(&self, path: &Path) -> bool {
        archive::supported(path)
            && self
                .visible_entry(path)
                .is_some_and(|entry| !entry.folder && !entry.link)
    }

    pub(super) fn run_tool(self: &Rc<Self>, tool: Tool) {
        self.tool_selection(tool, self.selected());
    }

    pub(super) fn tool_selection(self: &Rc<Self>, tool: Tool, paths: Vec<PathBuf>) {
        use Tool::*;
        if self.closed.get() || !self.view.root.get_visible() {
            return;
        }
        if matches!(tool, Transfers) {
            let app = self
                .window
                .upgrade()
                .and_then(|window| window.application());
            transfers::present(app.as_ref(), false);
            return;
        }
        if matches!(tool, Split) {
            self.toggle_split();
            return;
        }
        if matches!(tool, Switch) {
            self.switch_pane();
            return;
        }
        if matches!(tool, Server) {
            network::show(self, "");
            return;
        }
        if matches!(tool, Tagged) {
            tags::browse(self);
            return;
        }
        if self.trash() {
            self.notice(tr(
                "Restore items before using them outside the Recycle Bin.",
            ));
            return;
        }
        let folder = self.target_folder(&paths);
        if !self.allowed(tool, &paths, folder.is_some()) {
            self.notice(tr("Check the selection in the active pane and try again."));
            return;
        }
        match tool {
            CopyAcross | MoveAcross => self.transfer_to_peer(&paths, tool == MoveAcross),
            OpenAcross => {
                if let Some(dir) = folder {
                    if !self.is_split() {
                        self.toggle_split();
                    }
                    if let Some(peer) = self.peer() {
                        peer.change(dir);
                    }
                }
            }
            Add => shelf::add(self, paths),
            Shelf => shelf::show(self),
            Tags => tags::choose(self, &paths),
            Batch => batch::show(self, paths),
            Archive => archive::show(self, paths[0].clone()),
            Checksums => inspect::checksum(self, paths),
            Usage => inspect::usage(self, folder.unwrap_or_else(|| self.folder())),
            Duplicates => inspect::duplicates(self, folder.unwrap_or_else(|| self.folder())),
            Split | Switch | Tagged | Server | Transfers => {}
        }
    }

    pub(super) fn target_folder(&self, paths: &[PathBuf]) -> Option<PathBuf> {
        match paths {
            [] => Some(self.folder()),
            [path]
                if self
                    .visible_entry(path)
                    .is_some_and(|entry| entry.folder && !entry.link) =>
            {
                Some(path.clone())
            }
            _ => None,
        }
    }

    pub(super) fn allowed(&self, tool: Tool, paths: &[PathBuf], folder: bool) -> bool {
        use Tool::*;
        let selected = !paths.is_empty() && !self.trash();
        match tool {
            Server | Tagged | Split | Transfers => true,
            Switch => self.is_split(),
            CopyAcross | MoveAcross => {
                selected
                    && self.is_split()
                    && self.operations.accepts_transfer()
                    && self.peer().is_some_and(|p| {
                        if p.trash()
                            || p.listing.borrow().folder_stamp.is_none()
                            || p.current.borrow().is_some()
                        {
                            return false;
                        }
                        let target = p.physical(&p.folder());
                        paths
                            .iter()
                            .all(|path| self.physical(path).parent() != Some(&target))
                    })
            }
            OpenAcross => selected && folder,
            Shelf => !self.trash(),
            Tags | Add => selected,
            Batch => selected && !self.operations.busy(),
            Archive => selected && paths.len() == 1 && !folder && self.browsable_archive(&paths[0]),
            Usage | Duplicates => self.loaded.get() && !self.trash(),
            Checksums => {
                selected && {
                    let listing = self.listing.borrow();
                    let regular: std::collections::HashSet<_> = listing
                        .entries
                        .iter()
                        .skip(self.page.get() * listing::PAGE)
                        .take(listing::PAGE)
                        .filter(|e| !e.folder && !e.link)
                        .map(|e| &e.path)
                        .collect();
                    paths.iter().all(|p| regular.contains(p))
                }
            }
        }
    }

    pub(super) fn file_tools(self: &Rc<Self>) {
        use Tool::*;
        let anchor = if self.frame.tools.is_mapped() {
            &self.frame.tools
        } else {
            &self.frame.more
        };
        let menu = menus::popup(anchor, anchor);
        ui::accessible_name(&menu, tr("File Tools"));
        let box_ = ui::vbox(1);
        box_.set_widget_name("lumen-file-tools");
        box_.style_context().add_class("lumen-menu");
        let paths = Rc::new(self.selected());
        let folder = self.target_folder(&paths);
        let guard = Guard::new(self, &paths);
        let divided = self.is_split();
        let add = |tool: Tool| {
            let text = tr(tool.label(divided));
            let text = if tool == Shelf {
                format!("{text}  ({})", shelf::count())
            } else {
                text.to_owned()
            };
            let button = menus::action(
                &menu,
                tool.icon(),
                &text,
                glib::clone!(@weak self as browser, @strong paths, @strong guard => move || {
                    if tool==Transfers || guard.valid(&browser, &paths, matches!(tool, CopyAcross | MoveAcross)) {
                        browser.tool_selection(tool, (*paths).clone());
                    }
                }),
            );
            button.set_widget_name(&format!("lumen-tool-{}", tool.widget()));
            button.set_sensitive(self.allowed(tool, &paths, folder.is_some()));
            menu::style(&button, actions::Action::Extra(tool));
            box_.add(&button);
        };
        let heading = |text: &str| {
            let label = ui::short(tr(text), "lumen-tools-heading", 30);
            label.set_margin_start(12);
            box_.add(&label);
        };
        heading("Workspace");
        add(Split);
        if divided {
            add(Switch);
            add(CopyAcross);
            add(MoveAcross);
        }
        add(Transfers);
        add(Shelf);
        add(Tagged);
        add(Server);
        if !self.trash() {
            heading(if paths.is_empty() {
                "Select items to enable"
            } else {
                "Selection"
            });
            for tool in [Add, Tags, Batch, Checksums, Archive] {
                add(tool);
            }
            heading(if paths.is_empty() || folder.is_none() {
                "Current folder"
            } else {
                "Selected folder"
            });
            add(Usage);
            add(Duplicates);
        }
        self.present_menu(&menu, &box_, menu::Kind::Commands);
    }
}
