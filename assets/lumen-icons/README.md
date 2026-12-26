# Lumen file icons

[Back to assets](../README.md)

Each SVG is a self-contained, editable 48 × 48 drawing. Lumen uses the same artwork in Places at 18 px, Details at 22 px, and the grid and preview at 48 px. The original Image Gen study informed the folded corners, copper folder tabs, and dark symbols. The shipped artwork uses vector paths even for letters.

The [classifier](../../src/lumen/icons/classify.rs) checks filesystem type first. A link keeps its link icon regardless of its target or suffix. Regular files use case-insensitive names, compound suffixes and extensions before GIO's filename-based MIME hints. Specific project names such as `Cargo.toml` take precedence over the generic format. Icons describe likely types and cannot verify contents.

## Add or change an icon

1. Edit the SVG directly. Keep the transparent square, internal gradient references and clear silhouette. Use paths for symbols and lettering so the drawing needs no fonts or external resources.
2. Register a new filename in the [embedded catalog](../../src/lumen/icons.rs) and add the corresponding [mapping](../../src/lumen/icons/classify.rs). Rebuild so the updated asset reaches the executable.
3. Run `./dev cargo test --locked lumen::icons` from the project root. For an actual-size contact sheet and two sample file grids, run `scripts/test-wayland icon_` with the private Wayland test dependencies installed.

The following examples show each symbol's purpose. A single symbol often covers multiple extensions.

## Folders, places and devices

| SVG | Used for |
| --- | --- |
| [`folder.svg`](folder.svg) | Default directory, including names that resemble files |
| [`folder-home.svg`](folder-home.svg) | Home shortcut and directories named `Home` |
| [`folder-project.svg`](folder-project.svg) | Project sidebar links and source directories such as `src`, `repos` and `scripts` |
| [`folder-documents.svg`](folder-documents.svg) | Documents shortcut and folders such as `docs` and `notes` |
| [`folder-downloads.svg`](folder-downloads.svg) | Downloads shortcut and folders named `download` or `downloads` |
| [`folder-pictures.svg`](folder-pictures.svg) | Pictures shortcut and folders such as `images`, `photos` and `wallpapers` |
| [`folder-music.svg`](folder-music.svg) | Music shortcut and sound or recording folders |
| [`folder-videos.svg`](folder-videos.svg) | Videos shortcut and movie folders |
| [`folder-assets.svg`](folder-assets.svg) | Artwork and resource directories such as `assets`, `static` and `fonts` |
| [`folder-packages.svg`](folder-packages.svg) | Dependencies such as `vendor`, `node_modules`, `lib` and `.venv` |
| [`folder-build.svg`](folder-build.svg) | Compiled output directories such as `target`, `dist` and `bin` |
| [`folder-tests.svg`](folder-tests.svg) | Test suites, specifications and fixture directories |
| [`folder-config.svg`](folder-config.svg) | Settings directories such as `.config`, `.vscode` and `.idea` |
| [`folder-git.svg`](folder-git.svg) | Repository metadata directories such as `.git` and `.github` |
| [`folder-bookmark.svg`](folder-bookmark.svg) | Saved sidebar locations and favorites folders |
| [`folder-trash.svg`](folder-trash.svg) | Recycle bin shortcut and the restore reminder for discarded items |
| [`drive.svg`](drive.svg) | File System shortcut for the root directory |
| [`removable-drive.svg`](removable-drive.svg) | Other mounted local volumes in the Devices section |

## Filesystem objects and fallback symbols

| SVG | Used for |
| --- | --- |
| [`symbol-link.svg`](symbol-link.svg) | Symbolic link, including dangling links and links named like regular files |
| [`socket.svg`](socket.svg) | Unix domain socket |
| [`fifo.svg`](fifo.svg) | Named pipe or FIFO |
| [`block-device.svg`](block-device.svg) | Block device such as a disk node |
| [`character-device.svg`](character-device.svg) | Character device such as a terminal node |
| [`special.svg`](special.svg) | Other nonregular objects |
| [`unknown.svg`](unknown.svg) | Unrecognized files without a usable type hint |
| [`empty.svg`](empty.svg) | Untyped zero-length files without a suffix |
| [`binary.svg`](binary.svg) | Binary data, firmware images and unrecognized application formats |
| [`cache.svg`](cache.svg) | Working files such as `.tmp`, `.cache` and `.pid` |
| [`partial.svg`](partial.svg) | Partially transferred downloads such as `.part` and `.crdownload` |

## Writing, office suites and communication

| SVG | Used for |
| --- | --- |
| [`text.svg`](text.svg) | Plain text, text lists and unknown text subtypes |
| [`document.svg`](document.svg) | Word-processing documents such as DOCX, DOC, Pages and WPS |
| [`open-document.svg`](open-document.svg) | OpenDocument text documents and templates |
| [`rich-text.svg`](rich-text.svg) | Rich text documents and RTF packages |
| [`pdf.svg`](pdf.svg) | PDF documents |
| [`spreadsheet.svg`](spreadsheet.svg) | Excel, Numbers and Gnumeric spreadsheets |
| [`open-spreadsheet.svg`](open-spreadsheet.svg) | OpenDocument spreadsheets and templates |
| [`presentation.svg`](presentation.svg) | PowerPoint presentations, slide shows and templates |
| [`open-presentation.svg`](open-presentation.svg) | OpenDocument presentations and templates |
| [`book.svg`](book.svg) | E-books and comic archives such as EPUB, MOBI and CBZ |
| [`markdown.svg`](markdown.svg) | Markdown, MDX and Quarto documents |
| [`notebook-text.svg`](notebook-text.svg) | reStructuredText, AsciiDoc and manual pages |
| [`tex.svg`](tex.svg) | Typesetting sources and bibliographies such as TeX, BibTeX and Typst |
| [`outline.svg`](outline.svg) | Outlines, Org documents and TODO lists |
| [`calendar.svg`](calendar.svg) | Calendar events such as iCalendar invitations |
| [`contact.svg`](contact.svg) | Contact records and vCards |
| [`email.svg`](email.svg) | Saved messages, mailboxes and multipart mail |
| [`web-link.svg`](web-link.svg) | Web location files such as `.webloc` |
| [`shortcut.svg`](shortcut.svg) | Desktop shortcuts to files or URLs |

## Graphics, video and sound

| SVG | Used for |
| --- | --- |
| [`image.svg`](image.svg) | Still images such as PNG, JPEG, WebP, AVIF and other image formats |
| [`vector.svg`](vector.svg) | Editable vector artwork such as SVG, SVGZ, EPS and Illustrator files |
| [`raw-photo.svg`](raw-photo.svg) | Camera negatives such as DNG, NEF, ARW and CR3 |
| [`animation.svg`](animation.svg) | Animated image containers such as GIF, APNG and Lottie |
| [`artwork.svg`](artwork.svg) | Layered artwork and editor projects such as PSD, XCF, KRA and Figma |
| [`font.svg`](font.svg) | Font faces and collections such as OTF, TTF, WOFF and WOFF2 |
| [`drawing.svg`](drawing.svg) | Technical drawings such as DXF, DWG and IGES |
| [`cad.svg`](cad.svg) | Solid models and fabrication files such as STEP, SCAD and G-code |
| [`model-3d.svg`](model-3d.svg) | 3D mesh formats such as OBJ, GLB, glTF, STL and FBX |
| [`layers.svg`](layers.svg) | 3D authoring scenes such as Blender, USD and Cinema 4D |
| [`geodata.svg`](geodata.svg) | Geospatial data such as GPX, KML, GeoJSON and shapefiles |
| [`diagram.svg`](diagram.svg) | Diagrams such as Mermaid, PlantUML, Graphviz and draw.io |
| [`audio.svg`](audio.svg) | Encoded sound and music such as MP3, FLAC, Ogg and Opus |
| [`wave.svg`](wave.svg) | Waveform audio and production projects such as WAV, PCM and AUP3 |
| [`sheet-music.svg`](sheet-music.svg) | MIDI, MusicXML, MuseScore and LilyPond notation |
| [`playlist.svg`](playlist.svg) | Ordered audio or video collections such as M3U and PLS |
| [`video.svg`](video.svg) | Moving images such as MP4, MKV, MOV and WebM |
| [`subtitles.svg`](subtitles.svg) | Timed subtitles such as SRT, WebVTT and ASS |

## Archives, applications and verification

| SVG | Used for |
| --- | --- |
| [`archive.svg`](archive.svg) | Compressed files and archives such as ZIP, 7z, RAR, tar.gz and tar.zst |
| [`backup.svg`](backup.svg) | Backup copies such as `.bak`, `.old` and names ending in `~` |
| [`package.svg`](package.svg) | Installable packages such as RPM, DEB, APK, wheels and Flatpak |
| [`executable.svg`](executable.svg) | Executables such as ELF, EXE and AppImage, plus untyped executable files |
| [`desktop-link.svg`](desktop-link.svg) | Application launchers and desktop entry files |
| [`disk-image.svg`](disk-image.svg) | Disc or drive images such as ISO, IMG and UDF |
| [`image-archive.svg`](image-archive.svg) | Packaged disk images such as DMG, SquashFS and WIM |
| [`virtual-machine.svg`](virtual-machine.svg) | Virtual disks and machine definitions such as QCOW2, VMDK and OVF |
| [`library.svg`](library.svg) | Linkable libraries such as SO, versioned SO, DLL and dylib |
| [`object.svg`](object.svg) | Object files and build resources such as `.o`, `.res` and `.pdb` |
| [`bytecode.svg`](bytecode.svg) | Compiled runtimes and bundles such as JVM classes, JAR and Python bytecode |
| [`webassembly.svg`](webassembly.svg) | WebAssembly modules and text representations |
| [`secret.svg`](secret.svg) | Key files, key stores and SSH identity metadata |
| [`certificate.svg`](certificate.svg) | Certificate and signing-request files such as PEM, CRT and CSR |
| [`signature.svg`](signature.svg) | Detached signatures such as SIG and MINISIG |
| [`encrypted.svg`](encrypted.svg) | Encrypted containers such as GPG, PGP and age |
| [`checksum.svg`](checksum.svg) | File integrity lists such as SHA256 and MD5 |
| [`torrent.svg`](torrent.svg) | BitTorrent metadata and magnet files |
| [`network.svg`](network.svg) | Network captures such as PCAP, PCAPNG and HAR |

## AI, data and storage

| SVG | Used for |
| --- | --- |
| [`neural-model.svg`](neural-model.svg) | Model weights and serialized estimators such as GGUF, ONNX, SafeTensors and PyTorch |
| [`prompt.svg`](prompt.svg) | Prompt templates with `.prompt`, `.prompty` or `.promptflow` suffixes |
| [`notebook.svg`](notebook.svg) | Jupyter notebooks |
| [`training-data.svg`](training-data.svg) | Line-oriented records and ML datasets such as JSONL, NDJSON and TFRecord |
| [`dataset.svg`](dataset.svg) | Numeric arrays and scientific data such as HDF5, NumPy and MAT |
| [`data.svg`](data.svg) | Structured data such as Parquet, Arrow, Avro, BSON and CBOR |
| [`csv.svg`](csv.svg) | Delimited tables such as CSV, TSV and PSV |
| [`database.svg`](database.svg) | Databases such as SQLite, DuckDB and Access |
| [`database-document.svg`](database-document.svg) | dBASE and OpenDocument database files |
| [`sql.svg`](sql.svg) | SQL queries, database definitions and Prisma schemas |
| [`graphql.svg`](graphql.svg) | GraphQL queries and schemas |

## Configuration, project files and tooling

| SVG | Used for |
| --- | --- |
| [`readme.svg`](readme.svg) | Repository introductions, contributor guides and author lists |
| [`license.svg`](license.svg) | License, copyright and notice documents |
| [`changelog.svg`](changelog.svg) | Release notes, change histories and news files |
| [`git.svg`](git.svg) | Git configuration, attributes and ignore files |
| [`patch.svg`](patch.svg) | Changes proposed in `.patch` and rejected hunks in `.rej` |
| [`branch.svg`](branch.svg) | Source differences saved as `.diff` |
| [`test-code.svg`](test-code.svg) | Recognized source files ending in a test or spec suffix such as `.test.ts` |
| [`type-definition.svg`](type-definition.svg) | TypeScript declaration files such as `.d.ts` and `.d.mts` |
| [`log.svg`](log.svg) | Diagnostic logs, execution traces and journals |
| [`settings.svg`](settings.svg) | General application settings, INI files, editor preferences and service definitions |
| [`environment.svg`](environment.svg) | Environment and local credential settings such as `.env.local` and `.npmrc` |
| [`lockfile.svg`](lockfile.svg) | Dependency snapshots such as Cargo.lock, yarn.lock and package-lock.json |
| [`json.svg`](json.svg) | JSON, JSONC, JSON5 and structured JSON MIME subtypes |
| [`yaml.svg`](yaml.svg) | YAML configuration and data files |
| [`toml.svg`](toml.svg) | TOML configuration files |
| [`xml.svg`](xml.svg) | XML documents, schemas, stylesheets, feeds and XML MIME subtypes |
| [`manifest.svg`](manifest.svg) | Application manifests such as AndroidManifest.xml and manifest.webmanifest |
| [`build.svg`](build.svg) | Build instructions such as Makefile, CMakeLists.txt and Gradle scripts |
| [`cargo.svg`](cargo.svg) | Rust manifests and toolchain configuration |
| [`npm.svg`](npm.svg) | JavaScript package and runtime manifests such as package.json and deno.json |
| [`python-project.svg`](python-project.svg) | Python packaging and dependency files such as pyproject.toml and requirements.txt |
| [`project.svg`](project.svg) | Project definitions such as Visual Studio solutions, Go modules and Xcode workspaces |
| [`container.svg`](container.svg) | Container recipes, Compose definitions and Docker ignore files |
| [`kubernetes.svg`](kubernetes.svg) | Kubernetes customization files, Helm chart definitions and kubeconfig |
| [`infrastructure.svg`](infrastructure.svg) | Infrastructure definitions such as Terraform, HCL, Nix and Bicep |
| [`api-definition.svg`](api-definition.svg) | OpenAPI and Swagger interface descriptions in JSON or YAML |

## Source code, web and scripts

| SVG | Used for |
| --- | --- |
| [`source.svg`](source.svg) | Other source files and recognized code MIME subtypes |
| [`html.svg`](html.svg) | HTML, XHTML and server-side HTML pages |
| [`css.svg`](css.svg) | CSS and PostCSS stylesheets |
| [`sass.svg`](sass.svg) | Sass, SCSS, Less and Stylus stylesheets |
| [`template.svg`](template.svg) | Web templates such as Jinja, Twig, Pug, Liquid and Astro |
| [`javascript.svg`](javascript.svg) | JavaScript source and ECMAScript modules |
| [`typescript.svg`](typescript.svg) | TypeScript source and modules |
| [`react.svg`](react.svg) | JSX and TSX components |
| [`vue.svg`](vue.svg) | Vue single-file components |
| [`svelte.svg`](svelte.svg) | Svelte components |
| [`rust.svg`](rust.svg) | Rust source files |
| [`python.svg`](python.svg) | Python scripts, type stubs and Cython sources |
| [`go.svg`](go.svg) | Go source files |
| [`c.svg`](c.svg) | C and Objective-C source files |
| [`cpp.svg`](cpp.svg) | C++, Objective-C++, Arduino and CUDA source files |
| [`header.svg`](header.svg) | C, C++ and CUDA headers |
| [`csharp.svg`](csharp.svg) | C# source, Razor components and views |
| [`java.svg`](java.svg) | Java source, JavaServer Pages and Groovy scripts |
| [`kotlin.svg`](kotlin.svg) | Kotlin source and scripts |
| [`swift.svg`](swift.svg) | Swift source files |
| [`dart.svg`](dart.svg) | Dart source files |
| [`scala.svg`](scala.svg) | Scala source and scripts |
| [`ruby.svg`](ruby.svg) | Ruby source, Rake tasks and gem specifications |
| [`php.svg`](php.svg) | PHP scripts, templates and PHAR bundles |
| [`perl.svg`](perl.svg) | Perl scripts, modules, documentation and Raku source |
| [`lua.svg`](lua.svg) | Lua and Luau scripts |
| [`r-lang.svg`](r-lang.svg) | R scripts, project files and saved data |
| [`julia.svg`](julia.svg) | Julia source files |
| [`zig.svg`](zig.svg) | Zig programs and ZON data |
| [`haskell.svg`](haskell.svg) | Haskell source, literate programs and Cabal descriptions |
| [`functional.svg`](functional.svg) | Functional-language sources such as Elixir, F#, OCaml, Erlang and Clojure |
| [`assembly.svg`](assembly.svg) | Assembly source and hardware descriptions such as VHDL |
| [`shader.svg`](shader.svg) | Graphics programs such as GLSL, HLSL, Metal and WGSL |
| [`terminal.svg`](terminal.svg) | Unix shell scripts and shell startup files |
| [`powershell.svg`](powershell.svg) | PowerShell scripts, modules and data files |
| [`batch.svg`](batch.svg) | Windows command and batch files |
| [`script.svg`](script.svg) | Other scripting formats such as Tcl, AWK, sed and AppleScript |
