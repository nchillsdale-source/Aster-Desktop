//! Classification is a display hint, never permission to open or execute.
//! A link named "report.pdf" still depicts a link. Use the directory walk's
//! existing lstat data, and never follow a target or read file contents.
use super::Icon::{self, *};
use std::{
    fs::Metadata,
    os::unix::fs::{FileTypeExt, MetadataExt},
};

impl Icon {
    /// The caller already folds the displayed basename for sorting. In the
    /// Recycle bin this is the original name, before a possible collision.
    pub(in crate::lumen) fn entry(name: &str, meta: &Metadata, mime: &str) -> Self {
        let kind = meta.file_type();
        if kind.is_dir() {
            return folder(name);
        }
        if kind.is_file() {
            return file(name, mime, meta.mode() & 0o111 != 0, meta.len() == 0);
        }
        if kind.is_symlink() {
            Link
        } else if kind.is_fifo() {
            Pipe
        } else if kind.is_socket() {
            Socket
        } else if kind.is_block_device() {
            Block
        } else if kind.is_char_device() {
            Character
        } else {
            Special
        }
    }
}

pub(super) fn folder(name: &str) -> Icon {
    match name {
        "home" => Home,
        "docs" | "documents" | "manuals" | "notes" => Documents,
        "downloads" | "download" => Downloads,
        "pictures" | "images" | "photos" | "screenshots" | "wallpapers" => Pictures,
        "music" | "audio" | "sounds" | "recordings" => Tracks,
        "movies" | "videos" | "video" => Videos,
        "src" | "source" | "sources" | "projects" | "workspace" | "workspaces" | "code"
        | "repositories" | "repos" | "development" | "scripts" => Project,
        "test" | "tests" | "__tests__" | "spec" | "specs" | "fixtures" => Tests,
        "build" | "builds" | "dist" | "bin" | "target" | "out" | "output" | ".build" => BuildDir,
        "node_modules" | "vendor" | "packages" | "deps" | "lib" | "libraries" | "plugins"
        | "extensions" | ".venv" => Libraries,
        "assets" | "resources" | "static" | "media" | "icons" | "fonts" | "templates" => Assets,
        ".git" | ".github" | ".gitlab" | ".hg" | ".svn" => GitDir,
        "config" | ".config" | ".vscode" | ".idea" | ".settings" | "settings" => ConfigDir,
        "favorites" | "bookmarks" => Bookmarks,
        _ => Folder,
    }
}

/// Specific names and compound suffixes override generic extensions. Only
/// the last suffix determines an ordinary file type, so picture.jpg.exe
/// cannot inherit the image symbol from its inner extension.
pub(super) fn file(name: &str, mime: &str, executable: bool, empty: bool) -> Icon {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    match name {
        "cargo.toml" | "rust-toolchain" | "rust-toolchain.toml" => return Cargo,
        "package.json" | "deno.json" | "deno.jsonc" | "bunfig.toml" => return Npm,
        "package-lock.json"
        | "npm-shrinkwrap.json"
        | "pnpm-lock.yaml"
        | "go.sum"
        | "gemfile.lock"
        | "composer.lock"
        | "bun.lockb" => return Lock,
        "pyproject.toml" | "setup.py" | "setup.cfg" | "requirements.txt" | "pipfile"
        | "tox.ini" | "environment.yml" | ".python-version" => return PythonProject,
        "makefile" | "gnumakefile" | "cmakelists.txt" | "justfile" | "rakefile" | "build"
        | "build.rs" | "build.gradle.kts" | "meson.build" | "jenkinsfile" | "procfile"
        | "gradlew" | "configure" | "taskfile.yml" | "ninjafile" => return Build,
        "dockerfile"
        | "containerfile"
        | "compose.yml"
        | "compose.yaml"
        | ".dockerignore"
        | "docker-compose.yml"
        | "docker-compose.yaml"
        | "vagrantfile" => return Container,
        "kustomization.yaml" | "kustomization.yml" | "chart.yaml" | "kubeconfig" => {
            return Kubernetes
        }
        "openapi.json" | "openapi.yaml" | "openapi.yml" | "swagger.json" | "swagger.yaml" => {
            return Api
        }
        "manifest.json" | "androidmanifest.xml" | "manifest.webmanifest" | "info.plist" => {
            return Manifest
        }
        "go.mod" | "go.work" | "composer.json" | "gemfile" | "pom.xml" | "pubspec.yaml"
        | "package.swift" | "elm.json" | "mix.exs" | "build.zig" => return ProjectFile,
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".gitconfig" | ".gitkeep"
        | ".mailmap" | "commit_editmsg" | "merge_msg" => return Git,
        ".env" | ".envrc" | ".netrc" | ".npmrc" | ".pypirc" | ".secrets" => return Environment,
        "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519" | "authorized_keys" | "known_hosts" => {
            return Secret
        }
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" | ".bash_aliases" | ".zprofile"
        | ".zshenv" | ".bash_logout" | ".xinitrc" => return Shell,
        ".editorconfig" | ".prettierrc" | ".eslintrc" | ".babelrc" | ".clang-format"
        | ".clang-tidy" | ".npmignore" | ".ignore" | ".vimrc" | ".nvmrc" | ".tool-versions"
        | "tsconfig.json" | "jsconfig.json" | "settings.json" => return Config,
        _ => {}
    }
    if name.ends_with('~') {
        return Backup;
    }
    if name.ends_with(".d.ts") || name.ends_with(".d.mts") || name.ends_with(".d.cts") {
        return Types;
    }
    if (stem.ends_with(".test") || stem.ends_with(".spec"))
        && matches!(
            ext,
            "js" | "jsx" | "ts" | "tsx" | "mjs" | "py" | "go" | "rs"
        )
    {
        return TestCode;
    }
    if (name.starts_with("dockerfile.") || name.starts_with("containerfile."))
        && !matches!(ext, "exe" | "bin" | "run")
    {
        return Container;
    }
    if name.starts_with(".env.") || ext == "env" {
        return Environment;
    }
    if matches!(
        ext,
        "" | "txt" | "md" | "rst" | "adoc" | "markdown" | "mdx" | "org"
    ) {
        match stem {
            "readme" | "contributing" | "authors" | "maintainers" | "code_of_conduct" => {
                return Readme
            }
            "license" | "licence" | "license-mit" | "license-apache" | "copyright" | "copying"
            | "notice" => return License,
            "changelog" | "changes" | "release_notes" | "history" | "news" => return Changelog,
            "todo" | "tasks" => return Outline,
            _ => {}
        }
    }
    if name.rsplit_once(".so.").is_some_and(|(_, version)| {
        version
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    }) {
        return Library;
    }

    match ext {
        // Documents, office suites, publishing and personal information.
        "txt" | "text" | "nfo" | "asc" | "diz" | "strings" | "lst" => Text,
        "doc" | "docx" | "dotx" | "docm" | "dotm" | "pages" | "wps" | "wpd" | "abw" => Document,
        "odt" | "ott" | "fodt" | "sxw" => OpenDoc,
        "xls" | "xlsx" | "xlsb" | "xlsm" | "xlt" | "xltx" | "numbers" | "gnumeric" => Spreadsheet,
        "ods" | "ots" | "fods" | "sxc" => OpenSheet,
        "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "potx" | "keynote" => Presentation,
        "odp" | "otp" | "fodp" | "sxi" => OpenSlides,
        "rtf" | "rtfd" => Rich,
        "pdf" => Pdf,
        "ps" | "xps" | "oxps" => Document,
        "epub" | "mobi" | "azw" | "azw3" | "fb2" | "djvu" | "cbz" | "cbr" | "chm" => Book,
        "md" | "mdx" | "markdown" | "mdown" | "mkd" | "qmd" | "rmd" => Markdown,
        "rst" | "asciidoc" | "adoc" | "texi" | "man" => Blog,
        "tex" | "latex" | "bib" | "sty" | "typ" | "dvi" | "cls" => Tex,
        "org" | "opml" | "todo" | "task" => Outline,
        "ics" | "ical" | "ifb" | "vcs" => Calendar,
        "vcf" | "vcard" | "contact" => Contact,
        "eml" | "emlx" | "mbox" | "msg" | "pst" | "oft" => Email,

        // Media, design, typography, engineering and spatial data.
        "svg" | "svgz" | "eps" | "ai" | "cdr" | "odg" | "wmf" | "emf" | "afdesign" => Vector,
        "jpg" | "jpeg" | "jpe" | "jfif" | "png" | "webp" | "jp2" | "bmp" | "dib" | "tif"
        | "tiff" | "heic" | "heif" | "avif" | "jxl" | "ico" | "icns" | "cur" | "exr" | "hdr"
        | "tga" | "qoi" | "ppm" | "pgm" | "pbm" | "pnm" | "xpm" | "xbm" | "dds" | "ktx"
        | "ktx2" | "jxr" => Image,
        "cr2" | "cr3" | "dng" | "nef" | "nrw" | "raf" | "orf" | "arw" | "rw2" | "pef" | "srw" => {
            Raw
        }
        "gif" | "apng" | "ani" | "mng" | "lottie" | "swf" => Animation,
        "psd" | "psb" | "xcf" | "kra" | "ora" | "afphoto" | "fig" | "sketch" | "indd" | "xd" => {
            Design
        }
        "ttf" | "ttc" | "otf" | "woff" | "woff2" | "eot" | "pfb" | "pfa" | "pcf" | "bdf" => Font,
        "dwg" | "dxf" | "dwf" | "iges" | "igs" => Drawing,
        "step" | "stp" | "scad" | "fcstd" | "sldprt" | "gcode" | "3mf" => Cad,
        "obj" | "gltf" | "glb" | "ply" | "stl" | "fbx" | "dae" | "3ds" | "off" | "vrm" => Mesh,
        "blend" | "usd" | "usda" | "usdc" | "usdz" | "abc" | "max" | "c4d" => Layers,
        "gps" | "gpx" | "shp" | "kml" | "kmz" | "gpkg" | "geojson" | "topojson" => Map,
        "mmd" | "mermaid" | "drawio" | "vsd" | "vsdx" | "dot" | "puml" | "graphml" => Chart,
        "mp3" | "m4a" | "m4b" | "ogg" | "oga" | "opus" | "flac" | "aac" | "wma" | "alac"
        | "ape" | "mp2" | "ac3" | "aif" | "aiff" | "aifc" | "au" | "mka" | "weba" | "wv" | "ra"
        | "amr" | "mod" => Music,
        "wav" | "wave" | "pcm" | "caf" | "aup" | "aup3" | "als" | "flp" => Audio,
        "mid" | "midi" | "kar" | "mxl" | "musicxml" | "mscz" | "ly" => Score,
        "pls" | "m3u" | "m3u8" | "xspf" | "cue" | "asx" => Playlist,
        "mp4" | "webm" | "mov" | "mkv" | "avi" | "m4v" | "mpg" | "mpeg" | "ogv" | "wmv" | "flv"
        | "m2ts" | "vob" | "3gp" | "3g2" | "mxf" | "rm" | "h264" | "hevc" | "m2v" | "av1" => Video,
        "srt" | "sub" | "vtt" | "smi" | "ass" | "ssa" | "ttml" => Captions,

        // Archives, installation media, system files and security metadata.
        "zip" | "zipx" | "7z" | "rar" | "tar" | "gz" | "tgz" | "gzip" | "xz" | "txz" | "lz"
        | "lz4" | "lzma" | "bz" | "bz2" | "tbz" | "tbz2" | "zst" | "tzst" | "z" | "cab"
        | "cpio" | "ar" | "br" | "lzh" | "lha" | "ace" | "lzop" | "lzo" | "sit" | "zpaq"
        | "zstd" => Archive,
        "bak" | "bkp" | "backup" | "old" | "orig" | "save" | "swp" | "swo" => Backup,
        "tmp" | "cache" | "temp" | "pid" => Cache,
        "part" | "partial" | "crdownload" | "download" => Fragment,
        "deb" | "rpm" | "pkg" | "pkgbuild" | "apk" | "aab" | "ipa" | "msi" | "msix" | "appx"
        | "flatpak" | "flatpakref" | "snap" | "whl" | "gem" | "crate" | "nupkg" | "vsix"
        | "xpi" | "crx" => Installer,
        "iso" | "img" | "nrg" | "udf" | "toast" => Disk,
        "dmg" | "squashfs" | "wim" | "sparsebundle" => Compressed,
        "ova" | "ovf" | "vdi" | "vhd" | "vhdx" | "vmdk" | "qcow" | "qcow2" | "vmx" => Virtual,
        "exe" | "appimage" | "appimages" | "run" | "com" | "elf" | "out" | "app" | "x86_64" => {
            Application
        }
        "bin" | "dat" | "rom" | "hex" | "dump" | "core" | "fw" => Binary,
        "dll" | "so" | "dylib" | "a" | "lib" | "rlib" | "pyd" | "ko" | "bundle" => Library,
        "o" | "lo" | "la" | "res" | "pdb" => Object,
        "class" | "jar" | "war" | "ear" | "dex" | "pyc" | "pyo" | "beam" | "luac" => Bytecode,
        "wasm" | "wat" | "wast" => WebAssembly,
        "desktop" | "directory" => Desktop,
        "lnk" | "url" | "shortcut" => Shortcut,
        "webloc" | "website" => Web,
        "torrent" | "magnet" => Torrent,
        "pcap" | "pcapng" | "cap" | "har" => Network,
        "key" | "pub" | "ppk" | "ssh" | "kdbx" | "p12" | "pfx" | "jks" | "keyring" => Secret,
        "crt" | "csr" | "cer" | "p7b" | "pem" | "der" | "ca" => Certificate,
        "pgp" | "gpg" | "enc" | "age" | "aes" | "vault" => Encrypted,
        "sig" | "minisig" | "sign" | "p7s" => Signature,
        "sha" | "sha1" | "sha256" | "sha512" | "md5" | "sfv" | "blake3" => Checksum,

        // AI projects, databases, configuration and developer tools.
        "gguf" | "ggml" | "onnx" | "safetensors" | "pt" | "pth" | "ckpt" | "tflite" | "keras"
        | "mlmodel" | "mlpackage" | "mlmodelc" | "joblib" | "pkl" | "pickle" | "ncnn" => Ai,
        "prompt" | "prompty" | "promptflow" => Prompt,
        "ipynb" => Notebook,
        "csv" | "tsv" | "psv" => Csv,
        "jsonl" | "ndjson" | "tfrecord" | "tfrecords" => Training,
        "h5" | "hdf" | "hdf5" | "mat" | "sav" | "npy" | "npz" | "nc" => Dataset,
        "parquet" | "arrow" | "feather" | "avro" | "orc" | "bson" | "msgpack" | "cbor" => Data,
        "db" | "sqlite" | "sqlite3" | "db3" | "duckdb" | "mdb" | "accdb" | "rdb" => Database,
        "dbf" | "dbase" | "odb" => NotebookData,
        "sql" | "psql" | "plsql" | "ddl" | "dml" | "prisma" => Sql,
        "graphql" | "gql" | "graphqls" => Graphql,
        "json" | "jsonc" | "json5" | "jsonld" => Json,
        "yaml" | "yml" => Yaml,
        "toml" => Toml,
        "ini" | "cfg" | "conf" | "config" | "cnf" | "properties" | "prefs" | "rc" | "plist"
        | "reg" | "service" | "timer" | "socket" | "mount" | "target" | "rules" => Config,
        "lock" | "lockfile" | "lck" => Lock,
        "log" | "trace" | "journal" => Log,
        "patch" | "rej" => Patch,
        "diff" => Diff,
        "git" | "gitignore" | "gitconfig" | "gitattributes" => Git,
        "mk" | "make" | "gradle" | "cmake" | "ninja" | "bazel" | "bzl" | "sbt" | "gyp" => Build,
        "sln" | "slnx" | "csproj" | "fsproj" | "vbproj" | "xcodeproj" | "code-workspace"
        | "pro" | "vcxproj" | "xcworkspace" => ProjectFile,
        "tf" | "tfvars" | "hcl" | "nix" | "bicep" => Cloud,
        "dockerfile" | "containerfile" => Container,
        "webmanifest" | "manifest" => Manifest,
        "html" | "htm" | "xhtml" | "shtml" => Html,
        "xml" | "xsd" | "xsl" | "xslt" | "dtd" | "wsdl" | "rss" | "atom" | "xaml" => Xml,
        "css" | "pcss" | "postcss" => Css,
        "scss" | "sass" | "less" | "styl" => Sass,
        "js" | "mjs" | "cjs" | "es" | "es6" => JavaScript,
        "ts" | "cts" | "mts" => Typescript,
        "jsx" | "tsx" => React,
        "vue" => Vue,
        "svelte" => Svelte,
        "ejs" | "hbs" | "pug" | "twig" | "jinja" | "jinja2" | "j2" | "mustache" | "liquid"
        | "erb" | "tpl" | "astro" => Template,
        "rs" => Rust,
        "py" | "pyi" | "pyx" | "pyw" | "pydoc" | "pxd" => Python,
        "go" => Go,
        "c" | "m" => C,
        "cpp" | "cc" | "cxx" | "c++" | "mm" | "cu" | "ino" => Cxx,
        "h" | "hh" | "hpp" | "hxx" | "h++" | "cuh" | "inl" => Header,
        "cs" | "csx" | "razor" | "cshtml" => CSharp,
        "java" | "jsp" | "groovy" | "jsh" => Java,
        "kt" | "kts" => Kotlin,
        "swift" => Swift,
        "dart" => Dart,
        "scala" | "sc" => Scala,
        "ruby" | "rb" | "rake" | "gemspec" => Ruby,
        "php" | "php3" | "php4" | "php5" | "php7" | "php8" | "phtml" | "phar" => Php,
        "pl" | "pm" | "perl" | "pod" | "raku" => Perl,
        "lua" | "luau" => Lua,
        "r" | "rproj" | "rdata" | "rds" => R,
        "jl" => Julia,
        "zig" | "zon" => Zig,
        "hs" | "lhs" | "cabal" => Haskell,
        "ex" | "exs" | "erl" | "hrl" | "fs" | "fsi" | "fsx" | "ml" | "mli" | "clj" | "cljs"
        | "lisp" | "el" | "scm" | "elm" | "rkt" => Functional,
        "s" | "asm" | "nasm" | "vhdl" | "sv" => Assembly,
        "glsl" | "hlsl" | "wgsl" | "shader" | "frag" | "vert" | "metal" | "comp" | "spv" => Shader,
        "sh" | "bash" | "zsh" | "fish" | "tcsh" | "ksh" | "csh" | "nu" | "command" => Shell,
        "ps1" | "psm1" | "psd1" => PowerShell,
        "bat" | "cmd" => Batch,
        "tcl" | "awk" | "sed" | "vbs" | "applescript" => Script,
        "src" | "d" | "v" | "nim" | "odin" | "vala" | "vb" | "pas" | "f" | "f90" | "cob"
        | "sol" | "gd" | "proto" | "thrift" | "asmx" | "qml" | "hx" | "cr" | "coffee" | "ada" => {
            Source
        }
        _ => by_mime(mime, executable, empty && ext.is_empty()),
    }
}

/// Resolve GIO's fast content type when a suffix is absent or unfamiliar.
/// Structured MIME suffixes and top-level types cover vendor formats which
/// are not in this version's list. No content is opened to refine the guess.
fn by_mime(mime: &str, executable: bool, empty: bool) -> Icon {
    let mime = mime.split(';').next().unwrap_or_default().trim();
    match mime {
        "application/pdf" | "application/x-pdf" => Pdf,
        "application/msword"
        | "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => Document,
        "application/vnd.ms-excel"
        | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => Spreadsheet,
        "application/vnd.ms-powerpoint"
        | "application/vnd.openxmlformats-officedocument.presentationml.presentation" => {
            Presentation
        }
        "application/vnd.oasis.opendocument.text" => OpenDoc,
        "application/vnd.oasis.opendocument.spreadsheet" => OpenSheet,
        "application/vnd.oasis.opendocument.presentation" => OpenSlides,
        "application/rtf" | "text/rtf" => Rich,
        "application/epub+zip" | "application/x-mobipocket-ebook" => Book,
        "text/csv" | "text/tab-separated-values" => Csv,
        "text/html" | "application/xhtml+xml" => Html,
        "text/css" => Css,
        "text/markdown" | "text/x-markdown" => Markdown,
        "text/calendar" => Calendar,
        "text/vcard" | "text/x-vcard" => Contact,
        "text/vtt" | "application/x-subrip" => Captions,
        "image/svg+xml" | "image/svg+xml-compressed" | "application/postscript" => Vector,
        "image/gif" | "image/apng" => Animation,
        "image/vnd.adobe.photoshop" | "image/x-xcf" | "application/x-krita" => Design,
        "audio/midi" => Score,
        "audio/x-wav" | "audio/wav" => Audio,
        "audio/x-mpegurl" | "application/vnd.apple.mpegurl" => Playlist,
        "application/ogg" => Music,
        "application/vnd.ms-fontobject" | "application/font-woff" | "application/font-sfnt" => Font,
        "application/x-iso9660-image" | "application/x-cd-image" => Disk,
        "application/x-executable"
        | "application/x-pie-executable"
        | "application/x-ms-dos-executable"
        | "application/x-msdownload"
        | "application/vnd.appimage" => Application,
        "application/x-sharedlib" => Library,
        "application/x-desktop" => Desktop,
        "application/java-archive" | "application/java-vm" | "application/x-python-bytecode" => {
            Bytecode
        }
        "application/wasm" => WebAssembly,
        "application/vnd.debian.binary-package"
        | "application/x-rpm"
        | "application/x-flatpak"
        | "application/vnd.android.package-archive" => Installer,
        "application/zip"
        | "application/x-zip-compressed"
        | "application/x-tar"
        | "application/gzip"
        | "application/x-gzip"
        | "application/x-7z-compressed"
        | "application/vnd.rar"
        | "application/x-rar"
        | "application/x-xz"
        | "application/x-bzip"
        | "application/x-bzip2"
        | "application/zstd"
        | "application/x-compressed-tar"
        | "application/x-archive"
        | "application/x-cpio" => Archive,
        "application/pgp-encrypted" => Encrypted,
        "application/pgp-signature" | "application/pkcs7-signature" => Signature,
        "application/x-x509-ca-cert" | "application/pkix-cert" => Certificate,
        "application/pgp-keys" | "application/pkcs12" => Secret,
        "application/x-bittorrent" => Torrent,
        "application/x-sqlite3" | "application/vnd.sqlite3" => Database,
        "application/sql" | "text/x-sql" => Sql,
        "application/geo+json" | "application/gpx+xml" => Map,
        "application/x-ipynb+json" => Notebook,
        "application/json" | "text/json" => Json,
        "application/xml" | "text/xml" => Xml,
        "application/yaml" | "application/x-yaml" | "text/yaml" | "text/x-yaml" => Yaml,
        "application/toml" => Toml,
        "text/x-log" => Log,
        "application/x-shellscript" | "text/x-shellscript" => Shell,
        "text/x-python" | "application/x-python" => Python,
        "text/x-rust" | "text/rust" => Rust,
        "text/x-c" | "text/x-csrc" => C,
        "text/x-c++" | "text/x-c++src" => Cxx,
        "text/x-java" => Java,
        "text/x-go" => Go,
        "text/javascript" | "application/javascript" | "application/x-javascript" => JavaScript,
        "text/typescript" | "application/typescript" => Typescript,
        "text/x-php" | "application/x-php" => Php,
        "text/x-diff" | "text/x-patch" => Patch,
        "text/x-makefile" => Build,
        "inode/directory" => Folder,
        "inode/symlink" => Link,
        "inode/chardevice" => Character,
        "inode/blockdevice" => Block,
        "inode/fifo" => Pipe,
        "inode/socket" => Socket,
        _ if mime.ends_with("+json") => Json,
        _ if mime.ends_with("+xml") => Xml,
        _ if mime.ends_with("+zip") || mime.ends_with("-compressed") || mime.ends_with("-tar") => {
            Archive
        }
        _ if mime.starts_with("application/x-font-") => Font,
        _ if mime.starts_with("text/x-") && (mime.ends_with("src") || mime.ends_with("script")) => {
            Source
        }
        _ => match mime.split_once('/').map(|(kind, _)| kind) {
            Some("image") => Image,
            Some("video") => Video,
            Some("audio") => Music,
            Some("font") => Font,
            Some("model" | "chemical") => Mesh,
            Some("message" | "multipart") => Email,
            Some("inode") => Special,
            Some("text") => Text,
            _ if executable => Application,
            _ if empty => Empty,
            Some("application")
                if !matches!(mime, "application/octet-stream" | "application/x-zerosize") =>
            {
                Binary
            }
            _ => Unknown,
        },
    }
}
