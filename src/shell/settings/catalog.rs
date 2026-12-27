//! One catalog drives the settings index, section sidebar, search and
//! command palette. Labels may change. The IDs are stable deep links.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Panel,
    Start,
    Wallpaper,
    Widgets,
    Windows,
    Effects,
    Compatibility,
    Updates,
    Displays,
    Audio,
    Power,
    Graphics,
    Network,
    Bluetooth,
    Portals,
    Mouse,
    Layouts,
    Keyboard,
    Accessibility,
    Language,
    DefaultApps,
    Lumen,
    Terminal,
    Clipboard,
    ProjectApps,
    Workspace,
    Mcp,
    Activity,
    AiTools,
    Help,
    System,
    Session,
    Backups,
}

pub(super) struct Group {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
}

pub(super) const GROUPS: &[Group] = &[
    Group {
        id: "desktop",
        label: "Desktop",
        icon: "aster-theme",
    },
    Group {
        id: "devices",
        label: "Devices",
        icon: "aster-devices",
    },
    Group {
        id: "connections",
        label: "Connections",
        icon: "aster-network",
    },
    Group {
        id: "input",
        label: "Input & Access",
        icon: "aster-input",
    },
    Group {
        id: "apps",
        label: "Apps & Tools",
        icon: "aster-apps",
    },
    Group {
        id: "projects",
        label: "Projects & AI",
        icon: "aster-projects",
    },
    Group {
        id: "system",
        label: "System",
        icon: "aster-computer",
    },
];

pub(in crate::shell) struct Entry {
    pub(super) section: Section,
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub terms: &'static str,
    pub(super) group: usize,
    pub(in crate::shell) summary: &'static str,
    pub(super) scope: &'static str,
    pub(super) effect: &'static str,
}

use Section::*;

#[rustfmt::skip]
pub(in crate::shell) const ENTRIES: &[Entry] = &[
    Entry { section: Panel, id: "panel", label: "Taskbar & Dock", group: 0, icon: "aster-taskbar",
        summary: "Size, fonts and tray icons", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "layout appearance position alignment icons items size height width font fonts family weight bold text clock date system tray indicators notification notifications hide unhide app icons pinned tools behavior visibility auto-hide autohide auto hide covered opacity floating compact task bar screen edge show launched apps running apps windowed preview host desktop plasma altura tamaño letra fuente grosor negrita bandeja ocultar iconos reloj notificaciones mostrar aplicaciones abiertas vista previa ventana" },
    Entry { section: Start, id: "start", label: "Start Menu", group: 0, icon: "aster-start",
        summary: "Menu layout, favorites and accent", scope: "This Workspace", effect: "Applies Immediately",
        terms: "apps launcher list grid compact spacing favorite search accent color pin" },
    Entry { section: Wallpaper, id: "wallpaper", label: "Wallpaper", group: 0, icon: "aster-wallpaper",
        summary: "Background, motion and speed", scope: "This Workspace", effect: "Applies Immediately",
        terms: "animated background svg motion smooth animation frames fps refresh rate dusk night plain northlight emberfall tidelight starveil jellylight cindergrove prismflow sunspoke overtone umbra still cartoon cartoony abstract glass future futuristic hyper realistic sci-fi space ocean alpine mountains cat fondo animado abstracto espacio pantalla pausa pause scale" },
    Entry { section: Widgets, id: "widgets", label: "Widgets", group: 0, icon: crate::widgets::ICON,
        summary: "Add, edit or arrange widgets", scope: "This Workspace", effect: "",
        terms: "clock system monitor notes git overview template create lock positions" },
    Entry { section: Windows, id: "windows", label: "Window Management", group: 0, icon: "aster-windows",
        summary: "Snap, save layouts and place apps", scope: "This Profile", effect: "Applies Immediately",
        terms: "placement rules snapping edges corners quarter half drag preview window positions restore arrange remember size sizes dimensions position reopen closed monitor recordar posiciones tamaños tamaño ventanas" },
    Entry { section: Effects, id: "effects", label: "Desktop Effects", group: 0, icon: "aster-effects",
        summary: "Wobbly windows, opacity and animations", scope: "This Profile", effect: "Applies Immediately",
        terms: "window renderer gpu opengl es cairo software rendering renderizador de ventanas window effects wobble wobbly windows strength damping bounce spring drag dragging and drop moving opacity transparency transparent minimize maximize restore restoring minimized unminimize zoom fade slide transition duration speed animations motion efectos de escritorio al ventanas gelatinosas elásticas elasticas arrastrar mover opacidad transparencia intensidad amortiguación amortiguacion rebote minimizar maximizar restaurar minimizadas fundido deslizar duración duracion animaciones" },
    Entry { section: Displays, id: "displays", label: "Displays", group: 1, icon: "aster-displays",
        summary: "Arrange, scale and rotate displays", scope: "Aster Session", effect: "Try Before Keeping",
        terms: "monitor display layout output arrangement fractional scale resolution rotate refresh Hz primary" },
    Entry { section: Audio, id: "audio", label: "Sound", group: 1, icon: "aster-speaker",
        summary: "Speakers, volume and microphone", scope: "This Computer", effect: "",
        terms: "audio output input speaker headphone microphone volume default mute" },
    Entry { section: Power, id: "power", label: "Power & Battery", group: 1, icon: "aster-battery",
        summary: "Battery, brightness and power mode", scope: "This Computer", effect: "",
        terms: "brightness battery power charge energy performance profiles backlight" },
    Entry { section: Graphics, id: "graphics", label: "Graphics", group: 1, icon: "aster-graphics",
        summary: "Wallpaper GPU acceleration and driver", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "hardware acceleration gpu renderer software cairo opengl driver performance fps diagnose" },
    Entry { section: Network, id: "network", label: "Network & Wi-Fi", group: 2, icon: "aster-wifi",
        summary: "Wi-Fi, Ethernet and nearby networks", scope: "This Computer", effect: "",
        terms: "wifi wi-fi wireless ethernet network internet connect" },
    Entry { section: Bluetooth, id: "bluetooth", label: "Bluetooth", group: 2, icon: "aster-bluetooth",
        summary: "Pair, connect or disconnect devices", scope: "This Computer", effect: "",
        terms: "bluetooth pair nearby wireless connect headphones devices" },
    Entry { section: Portals, id: "portals", label: "Screen Sharing", group: 2, icon: "aster-share",
        summary: "Screenshots and sharing permissions", scope: "Aster Session", effect: "",
        terms: "screen share cast capture screenshots print permission privacy portal wayland pipewire" },
    Entry { section: Mouse, id: "mouse", label: "Mouse", group: 3, icon: "aster-mouse",
        summary: "Pointer speed, buttons and scrolling", scope: "Aster Session", effect: "",
        terms: "mouse mice pointer cursor movement speed sensitivity acceleration accelerate adaptive flat smoothing smooth jitter swap buttons primary secondary left right handed click reverse natural scrolling scroll wheel trackball ratón raton puntero velocidad aceleración aceleracion sensibilidad suavizado invertir intercambiar botones derecho izquierdo zurdo clic desplazamiento rueda" },
    Entry { section: Layouts, id: "layouts", label: "Keyboard Layouts", group: 3, icon: "aster-keyboard",
        summary: "Input sources and layout switching", scope: "Aster Session", effect: "",
        terms: "language keymap input source xkb layout variant switch keyboard type international" },
    Entry { section: Keyboard, id: "keyboard", label: "Keyboard Shortcuts", group: 3, icon: "aster-keys",
        summary: "Find keyboard commands", scope: "This Session", effect: "",
        terms: "keyboard keys bindings hotkeys capture release quick launch fullscreen" },
    Entry { section: Accessibility, id: "accessibility", label: "Accessibility", group: 3, icon: "aster-accessibility",
        summary: "Text size, contrast and reduced motion", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "font type size large larger high contrast focus reduced motion zoom pause animation accessibility vision reading text accesibilidad contraste movimiento" },
    Entry { section: Language, id: "language", label: "Language & Time", group: 3, icon: "aster-language",
        summary: "Language, dates and clock format", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "spanish english region localization idioma español time date first day of week 12 24 hour format calendar event alarm task AM PM schedule calendario alarma hora" },
    Entry { section: DefaultApps, id: "default-apps", label: "Default Apps", group: 4, icon: "aster-apps",
        summary: "Web links, mail, files and folders", scope: "Your Account", effect: "",
        terms: "applications browser email text PDF open with file associations video audio image mime editor manager preferred programs default" },
    Entry { section: Lumen, id: "lumen", label: "Lumen", group: 4, icon: "aster-files",
        summary: "Views, icon sizes and thumbnails", scope: "This Profile", effect: "Applies Immediately",
        terms: "view views layout details compact tiles gallery icon size spacing density zoom vista detalles mosaicos galería tamaño espaciado show file thumbnails icons preview images photos videos audio album covers music portadas álbumes albumes música musica pdf grid list file browser manager mostrar miniaturas de archivos iconos vista previa imágenes imagenes fotos vídeos videos cuadrícula cuadricula lista explorador" },
    Entry { section: Terminal, id: "terminal", label: "Terminal", group: 4, icon: "aster-terminal",
        summary: "Font, opacity, size and position", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "top attach detach anchor float move drag strip bottom tabs drawer tabs shell text font size family width height alignment position opacity transparency drop down f12" },
    Entry { section: Clipboard, id: "clipboard", label: "Clipboard & Trash", group: 4, icon: "aster-clipboard",
        summary: "History, privacy and deleted files", scope: "All Workspaces", effect: "",
        terms: "copies copy paste history pause privacy recycle bin empty manage items open gestionar abrir restore permanently delete clear trash vaciar papelera restaurar borrar" },
    Entry { section: Compatibility, id: "compatibility", label: "App Compatibility", group: 4, icon: "aster-compatibility",
        summary: "XWayland for older apps and games", scope: "This Profile", effect: "Next Session",
        terms: "legacy x11 xwayland xorg games support native x server" },
    Entry { section: ProjectApps, id: "project-apps", label: "Project Apps", group: 5, icon: "aster-project-apps",
        summary: "Launch apps and assign windows", scope: "This Workspace", effect: "",
        terms: "application launch workspace windows assign shortcuts folder set" },
    Entry { section: Workspace, id: "workspace", label: "Workspace & AI", group: 5, icon: "aster-privacy",
        summary: "Workspace name and AI permissions", scope: "This Workspace", effect: "Save to Apply",
        terms: "search project files literal lines excerpt match case buscar archivos permisos permissions projects folders names file previews edits commands access privacy ollama local ai external clients agent center assistant chat history codex claude gemini antigravity context window length limit tokens 8k 16k 32k 8192 16384 32768 num ctx server default contexto de ventana tamaño longitud límite limite valor del servidor" },
    Entry { section: AiTools, id: "ai-tools", label: "AI Tools", group: 5, icon: "aster-ai-tools",
        summary: "Troubleshooting, models and handoff", scope: "", effect: "",
        terms: "debug diagnose errors fix troubleshooting terminal selection output ollama ram vram gpu speed tokens model monitor handoff notes resume session tools errores diagnóstico terminal memoria notas sesión" },
    Entry { section: Mcp, id: "mcp", label: "Local MCP", group: 5, icon: "aster-bridge",
        summary: "Local clients and approval requests", scope: "This Session", effect: "",
        terms: "permissions bridge client sharing requests tools stdio configure json model context protocol" },
    Entry { section: Activity, id: "agent-activity", label: "Agent Activity", group: 5, icon: "aster-agent-activity",
        summary: "Approvals, cancellation and undo", scope: "This Workspace", effect: "Applies Immediately",
        terms: "agent center history ai review record activity changes stop cancel undo copies retention" },
    Entry { section: Help, id: "help", label: "Help & Setup", group: 6, icon: "aster-user-guide",
        summary: "Aster User Guide and Quick Setup", scope: "This Profile", effect: "",
        terms: "welcome getting started documentation guide manual tutorial first time quick start setup help F1 tour shortcuts ayuda guía inicio rápido configuración" },
    Entry { section: System, id: "system", label: "System Monitor", group: 6, icon: "aster-computer",
        summary: "CPU, VRAM and tasks", scope: "This Session", effect: "",
        terms: "system information use resources usage procesos finalizar tareas memoria gráfica grafica temperatura uso información informacion memory ram cpu gpu vram video graphics card nvidia amd intel sensors temperature temperatures thermals heat apps processes storage disk drive ollama tasks end task manager stop process pid running applications" },
    Entry { section: Session, id: "session", label: "Lock & Sleep", group: 6, icon: "aster-lock",
        summary: "Idle timer and lock", scope: "Aster Login", effect: "",
        terms: "suspend power off turn off shutdown sign out log out lock screen autolock timer idle password restart sleep" },
    Entry { section: Backups, id: "backups", label: "Backup & Restore", group: 6, icon: "aster-restore",
        summary: "Save or load settings", scope: "This Profile", effect: "",
        terms: "backup restore transfer profile preferences export import rollback undo recover" },
    Entry { section: Updates, id: "updates", label: "Updates & Recovery", group: 6, icon: "aster-updates",
        summary: "Packages and safe mode", scope: "This Profile", effect: "",
        terms: "signed updates releases rpm safe start mode recovery rollback downgrade package signature key upgrade version" },
];
/// Search only this public catalog. Never probe a radio, read a project,
/// create the matching controls, or open a file while the user is typing.
fn tokens(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn results(query: &str) -> Vec<&'static Entry> {
    let words = tokens(query);
    // Keep English discoverable for people following setup guides even
    // while the locale is different. Only static interface text is translated.
    let searchable = |value: &str| {
        let local = crate::locale::tr(value);
        if local == value {
            tokens(value)
        } else {
            tokens(&format!("{local} {value}"))
        }
    };
    let mut ranked = Vec::new();
    if words.is_empty() {
        return Vec::new();
    }
    for entry in ENTRIES {
        let label = searchable(entry.label);
        let summary = searchable(entry.summary);
        let group = searchable(GROUPS[entry.group].label);
        let mut rank = 0;
        let matches = words.split_whitespace().all(|word| {
            let weight = if label.starts_with(word) {
                12
            } else if label.contains(word) {
                9
            } else if summary.contains(word) {
                6
            } else if group.contains(word) {
                4
            } else if entry.terms.contains(word) {
                2
            } else {
                return false;
            };
            rank += weight;
            true
        });
        if matches {
            ranked.push((rank, entry));
        }
    }
    ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    ranked.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_reachable_by_id_and_title() {
        let mut ids = std::collections::HashSet::new();
        for page in ENTRIES {
            assert!(ids.insert(page.id));
            assert_eq!(results(page.label)[0].id, page.id);
            assert!(crate::ui::system_icons::lookup(page.icon).is_some());
        }
        for (i, group) in GROUPS.iter().enumerate() {
            assert!(ENTRIES.iter().any(|page| page.group == i), "{}", group.id);
        }
    }

    #[test]
    fn matches_purpose_and_spelling_across_categories() {
        for (query, target) in [
            ("auTo-hide", "panel"),
            ("show launched apps", "panel"),
            ("dock font", "panel"),
            ("taskbar height", "panel"),
            ("hide tray icons", "panel"),
            ("gpu temperature", "system"),
            ("gpu memory", "system"),
            ("system info", "system"),
            ("GPU memory use", "system"),
            ("cartoony", "wallpaper"),
            ("hyper realistic", "wallpaper"),
            ("ocultar iconos bandeja", "panel"),
            ("finalizar tareas", "system"),
            ("vram", "system"),
            ("end task", "system"),
            ("task manager", "system"),
            ("running apps", "panel"),
            ("mostrar aplicaciones abiertas", "panel"),
            ("Wi‑Fi", "network"),
            ("wifi", "network"),
            ("pair headphones", "bluetooth"),
            ("speaker", "audio"),
            ("microphone", "audio"),
            ("keyboard layouts", "layouts"),
            ("Terminal opacity", "terminal"),
            ("GPU", "graphics"),
            ("window renderer", "effects"),
            ("window GPU", "effects"),
            ("renderizador de ventanas", "effects"),
            ("clipboard privacy", "clipboard"),
            ("empty recycle bin", "clipboard"),
            ("restore trash", "clipboard"),
            ("manage bin", "clipboard"),
            ("open bin", "clipboard"),
            ("gestionar papelera", "clipboard"),
            ("vaciar papelera", "clipboard"),
            ("Show File Thumbnails", "lumen"),
            ("album covers", "lumen"),
            ("audio thumbnails", "lumen"),
            ("portadas de álbumes", "lumen"),
            ("icon file preview", "lumen"),
            ("photos grid", "lumen"),
            ("image video PDF", "lumen"),
            ("miniaturas de archivos", "lumen"),
            ("vista previa imágenes", "lumen"),
            ("iconos cuadrícula", "lumen"),
            ("AI permissions", "workspace"),
            ("Ollama Context", "workspace"),
            ("32K tokens", "workspace"),
            ("Contexto de Ollama", "workspace"),
            ("límite de tokens", "workspace"),
            ("model context protocol", "mcp"),
            ("Starveil", "wallpaper"),
            ("Jellylight", "wallpaper"),
            ("Cindergrove", "wallpaper"),
            ("Prismflow", "wallpaper"),
            ("Sunspoke", "wallpaper"),
            ("Overtone", "wallpaper"),
            ("Umbra", "wallpaper"),
            ("file edits", "workspace"),
            ("undo copies", "agent-activity"),
            ("placement rules", "windows"),
            ("remember window size", "windows"),
            ("reopen position", "windows"),
            ("mouse acceleration", "mouse"),
            ("swap left right click", "mouse"),
            ("pointer smoothing", "mouse"),
            ("natural scroll speed", "mouse"),
            ("velocidad ratón", "mouse"),
            ("wobbly windows", "effects"),
            ("drag and drop transparency", "effects"),
            ("wobble strength", "effects"),
            ("window opacity", "effects"),
            ("minimize animation", "effects"),
            ("maximize spring", "effects"),
            ("ventanas elásticas", "effects"),
            ("animaciones al minimizar", "effects"),
            ("X11", "compatibility"),
            ("safe mode", "updates"),
            ("power mode", "power"),
        ] {
            assert_eq!(
                results(query).first().map(|e| e.id),
                Some(target),
                "{query}"
            );
        }
        assert!(results(" ! ").is_empty());
    }
}
