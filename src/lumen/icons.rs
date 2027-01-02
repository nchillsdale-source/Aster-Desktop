//! Original Lumen icons. Directory workers choose a small copyable identifier
//! using existing metadata. GTK only paints identifiers on the visible page.
//! A path, MIME string or document supplied by a user is never an SVG source.
mod classify;
mod fallback;
#[cfg(test)]
mod tests;

use gdk_pixbuf::Pixbuf;
use std::collections::HashMap;

/// The same declaration defines the cache key and its checked-in artwork.
/// A missing asset breaks the build, and no icon theme or runtime path lookup
/// can substitute a different file. Each SVG also opens in a vector editor.
macro_rules! artwork {
    ($($name:ident => $asset:literal,)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(super) enum Icon { $($name,)+ }

        impl Icon {
            fn svg(self) -> &'static str {
                match self {
                    $(Self::$name => include_str!(concat!("../../assets/lumen-icons/", $asset, ".svg")),)+
                }
            }

            #[cfg(test)]
            const ALL: &'static [(Self, &'static str)] = &[$((Self::$name, $asset),)+];
        }
    };
}

artwork! {
    Folder => "folder",
    Project => "folder-project",
    Downloads => "folder-downloads",
    Archive => "archive",
    Text => "text",
    Unknown => "unknown",
    Pdf => "pdf",
    Document => "document",
    Spreadsheet => "spreadsheet",
    Presentation => "presentation",
    Book => "book",
    Database => "database",
    Image => "image",
    Vector => "vector",
    Music => "audio",
    Video => "video",
    Font => "font",
    Mesh => "model-3d",
    Source => "source",
    Rust => "rust",
    JavaScript => "javascript",
    Json => "json",
    Shell => "terminal",
    Ai => "neural-model",
    Home => "folder-home",
    Documents => "folder-documents",
    Pictures => "folder-pictures",
    Videos => "folder-videos",
    Tracks => "folder-music",
    Tests => "folder-tests",
    BuildDir => "folder-build",
    Libraries => "folder-packages",
    Assets => "folder-assets",
    ConfigDir => "folder-config",
    GitDir => "folder-git",
    Bookmarks => "folder-bookmark",
    Recycle => "folder-trash",
    Drive => "drive",
    Removable => "removable-drive",
    Empty => "empty",
    Link => "symbol-link",
    Pipe => "fifo",
    Socket => "socket",
    Block => "block-device",
    Character => "character-device",
    Special => "special",
    Application => "executable",
    Binary => "binary",
    Desktop => "desktop-link",
    Installer => "package",
    Disk => "disk-image",
    Library => "library",
    Bytecode => "bytecode",
    Shortcut => "shortcut",
    Torrent => "torrent",
    Backup => "backup",
    Patch => "patch",
    Checksum => "checksum",
    Signature => "signature",
    Secret => "secret",
    Certificate => "certificate",
    Encrypted => "encrypted",
    Log => "log",
    License => "license",
    Readme => "readme",
    Changelog => "changelog",
    Markdown => "markdown",
    Notebook => "notebook",
    Outline => "outline",
    Tex => "tex",
    Rich => "rich-text",
    OpenDoc => "open-document",
    OpenSheet => "open-spreadsheet",
    OpenSlides => "open-presentation",
    Csv => "csv",
    Data => "data",
    Map => "geodata",
    Calendar => "calendar",
    Contact => "contact",
    Email => "email",
    Web => "web-link",
    Raw => "raw-photo",
    Design => "artwork",
    Animation => "animation",
    Drawing => "drawing",
    Audio => "wave",
    Playlist => "playlist",
    Captions => "subtitles",
    Score => "sheet-music",
    Config => "settings",
    Environment => "environment",
    Lock => "lockfile",
    Git => "git",
    Build => "build",
    Cargo => "cargo",
    Npm => "npm",
    PythonProject => "python-project",
    Container => "container",
    ProjectFile => "project",
    Html => "html",
    Xml => "xml",
    Css => "css",
    Sass => "sass",
    Yaml => "yaml",
    Toml => "toml",
    Sql => "sql",
    Graphql => "graphql",
    Typescript => "typescript",
    React => "react",
    Vue => "vue",
    Svelte => "svelte",
    Python => "python",
    Go => "go",
    C => "c",
    Cxx => "cpp",
    Header => "header",
    CSharp => "csharp",
    Java => "java",
    Kotlin => "kotlin",
    Swift => "swift",
    Dart => "dart",
    Scala => "scala",
    Ruby => "ruby",
    Php => "php",
    Perl => "perl",
    Lua => "lua",
    R => "r-lang",
    Julia => "julia",
    Zig => "zig",
    Haskell => "haskell",
    Functional => "functional",
    Assembly => "assembly",
    Shader => "shader",
    PowerShell => "powershell",
    Batch => "batch",
    Script => "script",
    Kubernetes => "kubernetes",
    WebAssembly => "webassembly",
    Prompt => "prompt",
    Training => "training-data",
    Layers => "layers",
    Blog => "notebook-text",
    Chart => "diagram",
    Cad => "cad",
    Template => "template",
    Api => "api-definition",
    TestCode => "test-code",
    Types => "type-definition",
    Cache => "cache",
    Fragment => "partial",
    Object => "object",
    Diff => "branch",
    Manifest => "manifest",
    Compressed => "image-archive",
    Virtual => "virtual-machine",
    Dataset => "dataset",
    Cloud => "infrastructure",
    Network => "network",
    NotebookData => "database-document",
}

/// Constrain the cache key space. Filenames, temporary paths and MIME aliases
/// cannot create new keys, even when browsing millions of distinct objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Size {
    Small = 16,
    Sidebar = 18,
    Details = 22,
    Medium = 32,
    Grid = 48,
    Large = 64,
    ExtraLarge = 80,
    Gallery = 96,
}

#[derive(Default)]
pub(crate) struct Cache(HashMap<(Icon, Size), Option<Pixbuf>>);

impl Cache {
    /// Keep only the current list size and the two sizes used elsewhere
    /// (Places and the preview). Zooming must not keep a full icon set at
    /// every step for the lifetime of the window.
    pub(in crate::lumen) fn retain_size(&mut self, current: Size) {
        self.0
            .retain(|(_, size), _| *size == current || matches!(size, Size::Sidebar | Size::Grid));
    }

    /// Reuse Lumen's bundled artwork for the visible palette rows without
    /// loading metadata, thumbnails or an icon from the matching file.
    pub(crate) fn result(&mut self, name: &str, folder: bool, drive: bool) -> gtk::Image {
        let folded = name.to_ascii_lowercase();
        let icon = if drive {
            Icon::Removable
        } else if folder {
            classify::folder(&folded)
        } else {
            classify::file(&folded, "", false, false)
        };
        if let Some(pixbuf) = self.get(icon, Size::Details) {
            gtk::Image::from_pixbuf(Some(&pixbuf))
        } else {
            crate::ui::icon(
                if folder {
                    "folder-symbolic"
                } else {
                    "text-x-generic-symbolic"
                },
                22,
            )
        }
    }

    pub(in crate::lumen) fn get(&mut self, icon: Icon, size: Size) -> Option<Pixbuf> {
        self.0
            .entry((icon, size))
            .or_insert_with(|| {
                let n = size as i32;
                let surface =
                    crate::svg::icon(icon.svg(), n).or_else(|| fallback::draw(icon, n).ok())?;
                gdk::pixbuf_get_from_surface(&surface, 0, 0, n, n)
            })
            .clone()
    }
}
