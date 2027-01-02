//! One catalog drives the settings index, section sidebar, search and
//! command palette. Labels may change. The IDs are stable deep links.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Panel,
    Start,
    ThemeStudio,
    Wallpaper,
    LockScreen,
    Widgets,
    Windows,
    SnapZones,
    WindowTools,
    Effects,
    Canvas,
    Compatibility,
    Updates,
    Displays,
    DisplayProfiles,
    AudioProfiles,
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
    StartupApps,
    StartupInsights,
    FileSearch,
    Lumen,
    Transfers,
    Terminal,
    Clipboard,
    ProjectApps,
    Workspace,
    Mcp,
    Activity,
    AiTools,
    Help,
    Support,
    System,
    Presentation,
    Gaming,
    Session,
    TimeMachine,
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

impl Entry {
    /// Keep search and navigation available. Hide pages with user-entered
    /// names, previous activity, device identifiers or nearby networks.
    /// Adding a page requires an explicit decision before it can be shared.
    pub(in crate::shell) fn private_when_presenting(&self) -> bool {
        match self.section {
            ThemeStudio | Widgets | Wallpaper | LockScreen | Windows | WindowTools | SnapZones
            | DisplayProfiles | Displays | Audio | AudioProfiles | Network | Bluetooth
            | FileSearch | Workspace | ProjectApps | Mcp | Activity | AiTools | TimeMachine
            | Backups | Support | System | StartupInsights | StartupApps | Canvas | Transfers => {
                true
            }
            Panel | Start | Effects | Compatibility | Updates | Power | Graphics | Portals
            | Mouse | Layouts | Keyboard | Accessibility | Language | DefaultApps | Lumen
            | Terminal | Clipboard | Help | Presentation | Gaming | Session => false,
        }
    }

    /// Shorter labels keep the sidebar and index legible on a laptop.
    /// Search also recognizes them, including translated versions.
    pub(super) fn sidebar_label(&self) -> &'static str {
        match self.section {
            Windows => "Windows",
            Effects => "Effects",
            Compatibility => "Compatibility",
            Support => "Reports",
            Updates => "Updates",
            _ => self.label,
        }
    }

    pub(super) fn index_summary(&self) -> &'static str {
        match self.section {
            AudioProfiles => "Saved volume and outputs",
            DisplayProfiles => "Named display setups",
            Canvas => "Project desktops and windows",
            Transfers => "File transfers and downloads",
            TimeMachine => "Checkpoints and restores",
            Presentation => "Hide private details",
            WindowTools => "Groups, tabs, pins and undo",
            Wallpaper => "Dynamic scenes by display",
            Help => "Guide and setup",
            System => "Tasks and graphs",
            Updates => "RPM and Safe Mode",
            _ => self.summary,
        }
    }
}

#[rustfmt::skip]
pub(in crate::shell) const ENTRIES: &[Entry] = &[
    Entry { section: Panel, id: "panel", label: "Taskbar & Dock", group: 0, icon: "aster-taskbar",
        summary: "Size, fonts and tray icons", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "layout appearance position alignment icons items size height width font fonts family weight bold text clock date system tray indicators notification notifications hide unhide app icons pinned tools behavior visibility auto-hide autohide auto hide covered opacity floating compact task bar screen edge show launched apps running apps windowed preview host desktop plasma live window previews hover preview task thumbnails miniaturas ventanas vistas previas en directo altura tamaño letra fuente grosor negrita bandeja ocultar iconos reloj notificaciones mostrar aplicaciones abiertas vista previa ventana dock wave magnification magnify on hover single icon zoom wave size flowing ripple mac macos hide and reveal reappear animation animations slide fade instant motion onda del dock ampliación ampliar al apuntar un icono zoom tamaño de la onda mostrar reaparecer visibilidad animación animaciones deslizar fundido instantáneo" },
    Entry { section: Start, id: "start", label: "Start Menu", group: 0, icon: "aster-start",
        summary: "App views, folders and menu layout", scope: "This Workspace", effect: "Applies Immediately",
        terms: "apps launcher list grid compact spacing favorite search accent color pin open to default view views by app type folders app folders grouped categories alphabetical a z a–z a-z first letter letters index all apps favorites show power button hide orden alfabético por tipo de aplicación carpetas categorías favoritas letras vista inicio primera letra todas las aplicaciones mostrar botón de energía ocultar boton de energia botón de encendido" },
    Entry { section: ThemeStudio, id: "theme-studio", label: "Theme Studio", group: 0, icon: "aster-theme",
        summary: "Colors, glass and window decorations", scope: "This Profile", effect: "Apply to use",
        terms: "theme studio themes appearance theme editor import export share save presets base accent color colour colours palette position efectos de cristal acento color de fondo importar exportar guardar tint glass glass effects @lumen frosted blur background blur transparency reflection reflections shadows shadow window decorations window controls title bar height titlebar button style placement buttons classic left right round colored corners radius minimize maximize close apariencia estudio de temas tema colores cristal vidrio desenfoque transparencia reflejos sombras decoraciones de ventana barra de título titulo altura de la barra estilo clásico redondo botones izquierda derecha cerrar maximizar minimizar esquinas radio" },
    Entry { section: Wallpaper, id: "wallpaper", label: "Wallpaper", group: 0, icon: "aster-wallpaper",
        summary: "Dynamic scenes and per-display backgrounds", scope: "This Workspace", effect: "Applies Immediately",
        terms: "dynamic wallpapers per monitor per display backgrounds monitor wallpaper display wallpaper multiple screens connector output changing skies lighting time of day weather sunrise sunset night sky clouds rain fog snow scenery daybreak breakwater daylight fondo pantalla monitor pantallas fondos dinámicos dinámico dinamico clima iluminación iluminacion atardecer amanecer nieve lluvia animated background svg motion smooth animation frames fps refresh rate dusk night plain northlight emberfall tidelight starveil jellylight cindergrove prismflow sunspoke overtone umbra still cartoon cartoony abstract glass future futuristic hyper realistic sci-fi space ocean alpine mountains cat fondo animado abstracto espacio pantalla pausa pause scale" },
    Entry { section: LockScreen, id: "lock-screen", label: "Lock Screen", group: 0, icon: "aster-lock",
        summary: "Wallpaper and unlock prompts", scope: "Aster Login", effect: "Next lock",
        terms: "background wallpaper picture image photo screen lock unlock fingerprint finger print scanner reader swipe touch password keyboard layout security biometric huella digital escáner lector biométrico bloqueo desbloqueo pantalla fondo imagen foto contraseña teclado" },
    Entry { section: Widgets, id: "widgets", label: "Widgets", group: 0, icon: crate::widgets::ICON,
        summary: "Add widgets and snap to grid", scope: "This Workspace", effect: "",
        terms: "snap to grid grid size sizes grid spacing alignment align edit arrange placement snapping move drag widgets ajustar a la cuadrícula cuadricula tamaño espaciado alinear alineación mover posición colocar organizar arrastrar editar clock system monitor notes git overview template create lock positions checklist tasks to-do todo focus timer countdown pomodoro unit converter conversion temperature distance speed storage calculator scientific arithmetic math memory calculations history degrees radians lista tareas temporizador enfoque conversor unidades calculadora científica cientifica matemáticas historial memoria temperatura longitud distancia velocidad descanso" },
    Entry { section: Windows, id: "windows", label: "Window Management", group: 0, icon: "aster-windows",
        summary: "Snap, save layouts and place apps", scope: "Profile & Workspace", effect: "Applies Immediately",
        terms: "placement rules snapping edges corners quarter half drag preview window positions restore arrange remember size sizes dimensions position reopen closed monitor recordar posiciones tamaños tamaño ventanas saved layouts project layouts workspace layouts diseños guardados por proyecto distribuciones de proyecto guardar posiciones actuales" },
    Entry { section: SnapZones, id: "snap-zones", label: "Snap Zones", group: 0, icon: "aster-snap-zones",
        summary: "Draw custom layouts for your windows", scope: "This Workspace", effect: "Applies Immediately",
        terms: "custom snap zones layout editor edit draw ultrawide shift wide center halves thirds quarters grid columns project snap zones workspace zones zonas de ajuste personalizadas diseño distribuir ventanas zonas por proyecto espacio de trabajo" },
    Entry { section: WindowTools, id: "window-tools", label: "Window Tools", group: 0, icon: "aster-window-tools",
        summary: "Window Groups, tabs, pins and Desktop Undo", scope: "Aster Session", effect: "Applies Immediately",
        terms: "window groups link move together minimize restore combine window tabs tabbed frame stack separate pin pinned always on top desktop undo last position resize group herramientas grupos pestañas de ventanas fijar siempre encima deshacer escritorio" },
    Entry { section: Canvas, id: "canvas", label: "Aster Canvas", group: 0, icon: "aster-canvas",
        summary: "Zoom out and move windows between projects", scope: "This Profile", effect: "Applies Immediately",
        terms: "starting scale motion animation window titles title names include minimized inicial escala movimiento animación animacion título nombres incluir minimizadas project desktops workspaces zoom move drag window map overview super shift space card size titles minimized animate proyectos escritorios mover arrastrar ventanas vista general títulos minimizadas tamaño animar" },
    Entry { section: Effects, id: "effects", label: "Desktop Effects", group: 0, icon: "aster-effects",
        summary: "Wobbly windows, opacity and animations", scope: "This Profile", effect: "Applies Immediately",
        terms: "3d alt-tab classic alt-tab 3d carousel classic gpu hardware acceleration 3d alt+tab carrusel clásico clasico aceleración hardware tarjetas @live window previews @thumbnails @window contents @icons only @icon only @vista previa @vistas previas de ventanas en directo en vivo @miniaturas @contenido @iconos solo alt tab previews carousel previews alt tab thumbnails live alt tab previews vistas previas del carrusel @canvas workspace workspaces workspace transitions project switching switcher alt tab alt+tab alt+shift+tab window switching transition transitions animations animated espacios de trabajo proyectos cambio cambiar animación animacion transiciones alternar ventanas window renderer gpu opengl es cairo software rendering renderizador de ventanas window effects wobble wobbly windows strength damping bounce spring drag dragging and drop moving opacity transparency transparent minimize maximize restore restoring minimized unminimize zoom fade slide transition duration speed animations motion efectos de escritorio al ventanas gelatinosas elásticas elasticas arrastrar mover opacidad transparencia intensidad amortiguación amortiguacion rebote minimizar maximizar restaurar minimizadas fundido deslizar duración duracion animaciones" },
    Entry { section: Displays, id: "displays", label: "Displays", group: 1, icon: "aster-displays",
        summary: "Layout, scale, color and HDR", scope: "Aster Session", effect: "Try Before Keeping",
        terms: "monitor display layout output arrangement fractional scale resolution rotation rotate orientation orientación rotación rotacion girar pantalla escala resolución resolucion frecuencia refresh hz primary vrr variable refresh rate adaptive sync adaptivesync freesync g sync gsync display flicker flickering screen static parpadeo interferencias frecuencia de actualización variable sincronización adaptativa color profile color profiles colour profile colour profiles icc icm srgb color intensity brightness accuracy calibrate calibration hdr hdr10 high dynamic range hdr calibration peak brightness paper white sdr nits luminance gamut pq fullscreen tearing screen tearing @x11 scaling @legacy scaling @xwayland scaling dpi custom scaling exact scale escala exacta display brightness brightness slider software dimming monitor settings perfil de color perfiles de color brillo intensidad srgb precisión precision calibración calibracion calibrar hdr alto rango dinámico dinamico blanco sdr luminancia desgarro de pantalla pantalla completa escalado @x11 aplicaciones antiguas" },
    Entry { section: DisplayProfiles, id: "display-profiles", label: "Display Profiles", group: 1, icon: "aster-display-profiles",
        summary: "Save and try named display setups", scope: "Aster Login", effect: "Try Before Keeping",
        terms: "display profiles monitor presets saved combinations gaming productivity movie night hdr refresh rate brightness scaling profiles layout ctrl alt d perfiles de pantalla ajustes guardados juegos productividad cine" },
    Entry { section: Audio, id: "audio", label: "Sound", group: 1, icon: "aster-speaker",
        summary: "App Mixer, speakers and microphone", scope: "This Computer", effect: "",
        terms: "audio output input speaker headphones microphone volume default mute unmute per app volume per app apps application applications mixer playback device routing move sound browser game music stream mezclador volumen aplicación aplicaciones apps salida audio silenciar reproducción auriculares altavoces" },
    Entry { section: AudioProfiles, id: "audio-profiles", label: "Audio Profiles", group: 1, icon: "aster-mixer",
        summary: "Remember app volume and restore outputs on reconnect", scope: "This Computer", effect: "",
        terms: "remember restore app volume reconnect device output routing headphones speakers ctrl alt u auriculares perfiles de audio sonido recordar restaurar reconectar salida volumen" },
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
        summary: "Screenshots, video recording and sharing", scope: "Aster Session", effect: "",
        terms: "screen share cast capture aster studio screenshot editor highlight highlighter marker permanent redact redaction extract text offline ocr recognition tesseract language privacy video edit trim clip cut gif export microphone mic desktop system sound audio hardware encoder acceleration gpu nvenc va-api vaapi instant replay buffer recorte recortar grabación micrófono microfono sonido audio escritorio aceleración aceleracion repetición repeticion instantánea instantanea grabar exportar gif resaltar censurar ocultar texto reconocer idioma reconocimiento picture in picture pip floating view float live video area imagen en imagen vista flotante screenshot screenshots print screen printscreen snip area window region draw annotate markup mark up pen arrow rectangle crop record video recording recorder screencast screencasts webm recording quality video quality smaller file balanced high detail compression bitrate output resolution recording scale 100% 75% 50% fps frame rate 15 24 30 60 fps 60fps calidad de grabación calidad de grabacion calidad de vídeo calidad de video escala de grabación resolución resolucion fotogramas por segundo compresión compresion tamaño detalle pointer mouse cursor timer delay permission privacy portal wayland pipewire captura capturas pantalla imprimir grabar grabación grabacion vídeo video dibujar recortar anotar lápiz lapiz puntero cursor retardo @review @color @read text @prefer @encoding @revisión @revision @resaltado @extraer @leer @del @sin @conexión @conexion @codificación @codificacion @preferir @por @y" },
    Entry { section: Mouse, id: "mouse", label: "Mouse", group: 3, icon: "aster-mouse",
        summary: "Pointer speed, buttons and scrolling", scope: "Aster Session", effect: "",
        terms: "mouse mice pointer cursor movement speed sensitivity acceleration accelerate adaptive flat smoothing smooth jitter swap buttons primary secondary left right handed click reverse natural scrolling scroll wheel trackball ratón raton puntero velocidad aceleración aceleracion sensibilidad suavizado invertir intercambiar botones derecho izquierdo zurdo clic desplazamiento rueda" },
    Entry { section: Layouts, id: "layouts", label: "Keyboard Layouts", group: 3, icon: "aster-keyboard",
        summary: "Input sources and layout switching", scope: "Aster Session", effect: "",
        terms: "language keymap input source xkb layout variant switch keyboard type international" },
    Entry { section: Keyboard, id: "keyboard", label: "Keyboard Shortcuts", group: 3, icon: "aster-keys",
        summary: "Set Super+A and find shortcuts", scope: "This Profile", effect: "",
        terms: "keyboard keys bindings hotkeys capture release quick launcher fullscreen super a win+a windows+a meta+a command palette paleta de comandos lanzador rápido atajos" },
    Entry { section: Accessibility, id: "accessibility", label: "Accessibility", group: 3, icon: "aster-accessibility",
        summary: "Text size, contrast and reduced motion", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "font type size large larger high contrast focus reduced motion zoom pause animation accessibility vision reading text accesibilidad contraste movimiento" },
    Entry { section: Language, id: "language", label: "Language & Time", group: 3, icon: "aster-language",
        summary: "Language, dates and clock format", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "spanish english region localization idioma español time date first day of week 12 24 hour format calendar event alarm task AM PM schedule calendario alarma hora" },
    Entry { section: DefaultApps, id: "default-apps", label: "Default Apps", group: 4, icon: "aster-apps",
        summary: "Web links, mail, files and folders", scope: "Your Account", effect: "",
        terms: "applications browser email text PDF open with file associations video audio image mime editor manager preferred programs default file manager show in folder reveal download downloads brave mostrar en carpeta descargas gestor de archivos" },
    Entry { section: StartupApps, id: "startup-apps", label: "Startup Manager", group: 4, icon: "aster-startup",
        summary: "Apps that open at Aster sign-in", scope: "Aster Login", effect: "Next Sign-In",
        terms: "session helpers networkmanager applet blueman applet bluetooth wifi xwayland bridge video automatic lock authentication helper status servicios de inicio asistentes de sesión aster login startup apps programs separate independent kde plasma xdg auto start login items inicio de aster independiente programas de inicio startup applications app launch programs automatically autostart auto start enable disable on boot login sign in sign-in session open at logon manage inicio automático arranque aplicaciones al iniciar sesión programas" },
    Entry { section: StartupInsights, id: "startup-insights", label: "Startup Insights", group: 4, icon: "aster-startup-insights",
        summary: "Sign-in memory and processes", scope: "Aster Login", effect: "",
        terms: "startup insights login sign in compare logins proportional memory pss app process origin why running why is this running what started this app launch source inspect processes compare memory at sign in sign ins system login usage startup history compare startups login history análisis del inicio sesión comparar memoria proporcional procesos origen historial arranque inspeccionar procesos comparar memoria al iniciar sesión por qué se está ejecutando" },
    Entry { section: FileSearch, id: "file-search", label: "File Search", group: 4, icon: "aster-file-search",
        summary: "Local files and external drives", scope: "This Profile", effect: "Applies Immediately",
        terms: "file search index refresh clear rebuild cache find files folders filename path command palette win super a ctrl f all results enabled hidden home only local system computer mounted removable usb ssd external hard drive drives disk f5 búsqueda buscar archivos nombres carpetas ruta paleta de comandos índice actualizar borrar reconstruir caché ocultos personal locales sistema unidades montadas discos externos disco duro externo advanced file search filters modified date time today yesterday this week file type size minimum maximum project drive saved searches @lumen ctrl g búsqueda avanzada filtros fecha modificación tipo tamaño mínimo máximo proyecto unidad búsquedas guardadas" },
    Entry { section: Transfers, id: "transfers", label: "Transfer Manager", group: 4, icon: "aster-transfers",
        summary: "File transfers and browser downloads", scope: "This Profile", effect: "Applies Immediately",
        terms: "transfers file tools @lumen copy queue simultaneous concurrent concurrency pause resume retry move folder progress speed bandwidth limit conflict compare replace skip rename history verification verify recovery interruptions notify notifications external usb mounted shares drives browser downloads web extension firefox brave origin brave downloads google chrome chromium ctrl j super shift j gestor de transferencias archivos descargas del navegador extensión copiar mover simultáneas cola pausar reanudar velocidad límite ancho de banda historial verificación verificar recuperar avisos notificaciones" },
    Entry { section: Lumen, id: "lumen", label: "Lumen", group: 4, icon: "aster-files",
        summary: "Thumbnails, folder sizes, views and tools", scope: "This Profile", effect: "",
        terms: "show folder sizes size folders hide enable disable turn on off automatic counting activar desactivar ocultar cache cached totals remember folder view views layout per folder default saved memory recordar vista de cada carpeta predeterminada caché tamaños guardar directory directories calculate recursive subfolders contents hidden files tamaño tamaños tamano tamanos carpetas carpeta subcarpetas calcular contenido ocultos drag to select files multiple selection rectangle box marquee rubber band arrastrar seleccionar selección múltiple archivos motion photo ultra hdr gain map still photo fotos con movimiento foto fija image editing edit draw on drawing pen brush markup annotate crop flip rotate save as jpeg jpg png photos editor edición de imágenes editar dibujar pincel lápiz recortar girar voltear guardar como drive drives space remaining free available total capacity usage mounted volume volumes disk storage espacio libre disponible restante capacidad disco unidades almacenamiento places devices sidebar side bar left column panel width resize divider splitter f9 shift drag bookmarks favorites barra lateral lugares dispositivos ancho columna izquierda cambiar tamaño ajustar separador marcadores favoritos appimage appimages .appimage .appimages app image run review portable executable ejecutar aplicaciones portátiles revisar permisos view views layout details compact tiles gallery icon size spacing density zoom vista detalles mosaicos galería tamaño espaciado show file thumbnails icons preview images photos videos audio album covers music portadas álbumes albumes música musica pdf grid list file browser manager tools split view switch dual pane panes folder copy move archive archives browse extraction extract zip tar batch bulk rename renaming live preview find finder duplicate duplicates disk usage space visualization storage color tags tag tagged items checksums checksum hash sha256 sha512 sha 256 512 network shares connect to server remote storage locations smb sftp webdav file shelf f2 f3 f6 f8 herramientas archivos vista dividida paneles extraer comprimidos lote renombrar duplicados uso espacio disco etiquetas color sumas verificación verificacion red compartidos servidor remoto estante mostrar miniaturas de archivos iconos vista previa imágenes imagenes fotos vídeos videos cuadrícula cuadricula lista explorador" },
    Entry { section: Terminal, id: "terminal", label: "Terminal", group: 4, icon: "aster-terminal",
        summary: "Font, opacity, size and position", scope: "All Workspaces", effect: "Applies Immediately",
        terms: "top attach detach anchor float move drag strip bottom tabs drawer tabs shell text font size family width height alignment position opacity transparency drop down f12" },
    Entry { section: Clipboard, id: "clipboard", label: "Clipboard & Trash", group: 4, icon: "aster-clipboard",
        summary: "History, privacy and deleted files", scope: "All Workspaces", effect: "",
        terms: "copies copy paste history pause privacy recycle bin empty manage items open gestionar abrir restore permanently delete clear trash vaciar papelera restaurar borrar" },
    Entry { section: Compatibility, id: "compatibility", label: "App Compatibility", group: 4, icon: "aster-compatibility",
        summary: "XWayland for older apps and games", scope: "This Profile", effect: "Next Session",
        terms: "legacy x11 xwayland xorg games support native x server steam proton kde xwaylandvideobridge video bridge screen sharing compartir pantalla juegos" },
    Entry { section: ProjectApps, id: "project-apps", label: "Project Apps", group: 5, icon: "aster-project-apps",
        summary: "Launch apps and assign windows", scope: "Profile & Workspace", effect: "",
        terms: "application launch workspace windows assign shortcuts folder set project windows hide other projects switch projects show shared windows every workspace move between projects remember focus ctrl m reopen project apps login overview reopen at sign in review apps hide inactive project windows hide windows from other projects show all windows share all windows move to project shared dialogs restore focus return to the last focused window ventanas de proyecto ocultar ventanas de otros proyectos mostrar todas las ventanas compartir todas las ventanas mover diálogos restaurar foco volver a la última ventana activa asignar todos los espacios cambiar enfoque reabrir al iniciar sesión revisar aplicaciones vista general" },
    Entry { section: Workspace, id: "workspace", label: "Workspace & AI", group: 5, icon: "aster-privacy",
        summary: "Workspace name and AI permissions", scope: "This Workspace", effect: "Save to Apply",
        terms: "search project files literal lines excerpt match case buscar archivos permisos permissions projects folders names file previews edits commands access privacy ollama local ai external clients agent center assistant chat history codex claude gemini antigravity context window length limit tokens quick reference guía rapida rápida 8k 16k 32k 8192 16384 32768 num ctx server default contexto de ventana tamaño longitud límite limite valor del servidor" },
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
    Entry { section: Support, id: "support", label: "Reports & Troubleshooting", group: 6, icon: "aster-troubleshoot",
        summary: "Review errors and ask Assistant", scope: "This Profile", effect: "",
        terms: "instant bug reporting report a bug file issue github codex ctrl alt b journal logs app errors compositor redact redaction evidence trouble intelligent troubleshooting troubleshoot with assistant local ollama explain hardware readings performance report informe fallos errores registros problema informar diagnóstico diagnostico rendimiento ocultar asistente @results @recent @messages @displays @graphics @open @drafts @for @new @explicar @resultados @de @un @con @el @datos @del @pantallas @gráficos @graficos @y @mensajes @recientes @abrir @formulario @en @revisar @borradores @para @nuevos informes" },
    Entry { section: System, id: "system", label: "System Monitor", group: 6, icon: "aster-computer",
        summary: "CPU, VRAM, tasks and performance", scope: "This Session", effect: "",
        terms: "system information use resources usage procesos finalizar tareas memoria gráfica grafica temperatura uso información informacion memory ram cpu gpu vram video graphics card nvidia amd intel sensors temperature temperatures thermals heat apps processes storage disk drive ollama tasks end task manager stop process pid running applications historical history graphs chart trends performance check diagnostics stutter stutters stuttering lag freeze spikes slow resource heavy applications bottleneck high peak latency frame times drops fps latencia prueba de rendimiento historial gráficos gráficas diagnóstico tirones lentitud diagnóstico de rendimiento" },
    Entry { section: Presentation, id: "presentation", label: "Presentation Mode", group: 6, icon: "aster-presentation",
        summary: "Hide private details while presenting", scope: "This Session", effect: "Applies Immediately",
        terms: "presenting present presenter project screen sharing private hide personal details privacy widgets banners clipboard previews ctrl alt h modo presentación presentacion presentar ocultar privacidad notificaciones portapapeles compartir pantalla" },
    Entry { section: Gaming, id: "gaming", label: "Gaming", group: 6, icon: "aster-gaming",
        summary: "Gaming Mode and Performance Overlay", scope: "This Profile", effect: "",
        terms: "game mode games fullscreen pause wallpaper silence notifications overlay hud fps frame times frame rate cpu gpu vram temperatures usage corner compact statistics steam proton modo de juego juegos pantalla completa pausa avisos superposición de rendimiento fps fotogramas tiempos temperaturas" },
    Entry { section: Session, id: "session", label: "Lock & Sleep", group: 6, icon: "aster-lock",
        summary: "Idle timer and lock", scope: "Aster Login", effect: "",
        terms: "suspend power off turn off shutdown sign out log out lock screen autolock timer idle password restart sleep" },
    Entry { section: TimeMachine, id: "time-machine", label: "Desktop Time Machine", group: 6, icon: "aster-time-machine",
        summary: "Compare checkpoints and restore settings", scope: "This Profile", effect: "",
        terms: "time machine history timeline snapshot checkpoints saved restore one setting automatic undo previous window windows positions arrangement differences compare changes revert super shift t máquina maquina del tiempo escritorio puntos de control historial comparar cambios restaurar ajustes opciones recuperar ventanas posiciones automáticos automaticos" },
    Entry { section: Backups, id: "backups", label: "Backup & Restore", group: 6, icon: "aster-restore",
        summary: "Save or load settings", scope: "This Profile", effect: "",
        terms: "backup restore transfer profile preferences export import rollback undo recover" },
    Entry { section: Updates, id: "updates", label: "Updates & Recovery", group: 6, icon: "aster-updates",
        summary: "Packages and safe mode", scope: "This Profile", effect: "",
        terms: "signed updates releases rpm safe start mode recovery rollback downgrade package signature key upgrade version beta prerelease fingerprint certificate actualizaciones paquete firmado firma clave huella digital certificado recuperación modo seguro arranque" },
];

/// Settings supports English and Spanish independently of the host locale.
/// Fold case and vowel accents at the primary sort level. Spanish ñ follows
/// n (including names starting with "nz") and precedes o.
pub(super) fn alphabetic_key(label: &str) -> Vec<u32> {
    glib::normalize(glib::casefold(label), glib::NormalizeMode::DefaultCompose)
        .chars()
        .map(|ch| {
            let base = match ch {
                'á' => 'a',
                'é' => 'e',
                'í' => 'i',
                'ó' => 'o',
                'ú' | 'ü' => 'u',
                'ñ' => 'n',
                _ => ch,
            };
            u32::from(base) * 2 + u32::from(ch == 'ñ')
        })
        .collect()
}

pub(super) fn groups() -> Vec<(usize, &'static Group)> {
    let mut groups: Vec<_> = GROUPS.iter().enumerate().collect();
    groups.sort_by_cached_key(|(_, group)| alphabetic_key(crate::locale::tr(group.label)));
    groups
}

fn tokens(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

// Keywords are separate search hints in several languages. Match from
// the start of a word so a search for Lumen never finds Spanish “volumen”.
// A keyword prefixed with @ needs another search word. This lets “Lumen
// glass” find Theme Studio while “Lumen” alone still finds just the app.
// Titles and descriptive text retain their ordinary substring matching.
pub(in crate::shell) fn keyword(terms: &str, word: &str, query: &str) -> bool {
    terms
        .match_indices(word)
        .any(|(i, _)| match terms[..i].chars().next_back() {
            Some('@') => query != word,
            previous => previous.is_none_or(|c| !c.is_alphanumeric()),
        })
}

struct SearchText {
    entry: &'static Entry,
    label: String,
    alias: String,
    summary: String,
    group: String,
}

impl SearchText {
    fn new(entry: &'static Entry) -> Self {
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
        let mut summary = searchable(entry.summary);
        if entry.index_summary() != entry.summary {
            summary.push(' ');
            summary.push_str(&searchable(entry.index_summary()));
        }
        Self {
            entry,
            label: searchable(entry.label),
            alias: if entry.sidebar_label() != entry.label {
                searchable(entry.sidebar_label())
            } else {
                String::new()
            },
            summary,
            group: searchable(GROUPS[entry.group].label),
        }
    }
}

/// Search only static interface text. Build it once per language, so a
/// live language change also works in an already-open Settings window.
fn index() -> &'static [SearchText] {
    use std::sync::OnceLock;
    static ENGLISH: OnceLock<Vec<SearchText>> = OnceLock::new();
    static SPANISH: OnceLock<Vec<SearchText>> = OnceLock::new();
    let cache = if crate::locale::spanish() {
        &SPANISH
    } else {
        &ENGLISH
    };
    cache.get_or_init(|| ENTRIES.iter().map(SearchText::new).collect())
}

/// Never probe a radio, read a project, create the matching controls,
/// or open a file while the user is typing.
pub(super) fn results(query: &str) -> Vec<&'static Entry> {
    let mut words = tokens(query);
    if words.is_empty() {
        return Vec::new();
    }
    // A–Z is the name of one view. Single-letter matches otherwise make
    // unrelated page titles (e.g. Snap Zones) outrank the view itself.
    match words.as_str() {
        // In Spanish the start of “Perfiles” otherwise wins the English
        // prefix “per”. Current levels live in Sound in either language.
        "per app volume" | "volumen por aplicación" | "volumen por aplicacion" => {
            words = "app mixer".to_owned()
        }
        // "File manager" means choosing the app that opens folders.
        // "Transfer Manager" has a separate queue and browser settings.
        "file manager" => words = "default file manager".to_owned(),
        "a z" => words = "alphabetical".to_owned(),
        "win a" | "windows a" | "meta a" | "start a" => words = "super a".to_owned(),
        _ => {}
    }
    let mut ranked = Vec::new();
    for SearchText {
        entry,
        label,
        alias,
        summary,
        group,
    } in index()
    {
        let mut rank = 0;
        let mut keywords_only = true;
        let matches = words.split_whitespace().all(|word| {
            let weight = if label.starts_with(word) || alias.starts_with(word) {
                12
            } else if label.contains(word) || alias.contains(word) {
                9
            } else if summary.contains(word) {
                6
            } else if group.contains(word) {
                4
            } else if keyword(entry.terms, word, &words) {
                2
            } else {
                return false;
            };
            keywords_only &= weight == 2;
            rank += weight;
            true
        });
        if matches {
            // "App folders" belongs together in Start, even though Default
            // Apps separately mentions both apps and opening folders.
            if words.contains(' ') && entry.terms.contains(&words) {
                // A control named only in the keywords should still outrank
                // a coincidental title fragment ("de" in Desktop Effects
                // for "ventanas de proyecto", "Apps" for "All Apps").
                rank += if keywords_only { 12 } else { 5 };
            }
            ranked.push((rank, *entry));
        }
    }
    // The static catalog breaks relevance ties. For instance, GPU
    // temperature should still prefer System Monitor over Gaming.
    ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    ranked.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphabetical_navigation_obeys_ui_labels_and_spanish_accents() {
        let mut labels = [
            "Páginas",
            "Ñandú",
            "Énfasis",
            "Aplicación",
            "Nube",
            "óptica",
            "entorno",
            "pantalla",
        ];
        labels.sort_by_cached_key(|s| alphabetic_key(s));
        assert_eq!(
            labels,
            [
                "Aplicación",
                "Énfasis",
                "entorno",
                "Nube",
                "Ñandú",
                "óptica",
                "Páginas",
                "pantalla"
            ]
        );
        assert_eq!(alphabetic_key("U\u{308}NICO"), alphabetic_key("único"));
        assert_eq!(
            groups().into_iter().map(|(_, g)| g.id).collect::<Vec<_>>(),
            [
                "apps",
                "connections",
                "desktop",
                "devices",
                "input",
                "projects",
                "system"
            ]
        );
    }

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
    fn visible_short_forms_are_searchable() {
        for entry in ENTRIES {
            for query in [entry.sidebar_label(), entry.index_summary()] {
                assert!(
                    results(query).iter().any(|hit| hit.id == entry.id),
                    "{query} missed {}",
                    entry.id
                );
            }
        }
        assert_eq!(results("Windows")[0].id, "windows");
        assert_eq!(results("Dynamic scenes by display")[0].id, "wallpaper");
    }

    #[test]
    fn live_window_previews_find_both_independent_settings() {
        let hits = results("live window previews");
        assert_eq!(hits[0].id, "panel");
        assert!(hits.iter().any(|hit| hit.id == "effects"));
        assert_eq!(results("taskbar live window previews")[0].id, "panel");
        assert_eq!(results("Alt+Tab live window previews")[0].id, "effects");
        assert_eq!(
            results("vistas previas de ventanas en directo")[0].id,
            "effects"
        );
    }

    #[test]
    fn matches_purpose_and_spelling_across_categories() {
        for (query, target) in [
            ("beta key", "updates"),
            ("prerelease fingerprint", "updates"),
            ("clave beta", "updates"),
            ("huella digital beta", "updates"),
            ("desktop time machine", "time-machine"),
            ("checkpoint", "time-machine"),
            ("restore one setting", "time-machine"),
            ("máquina del tiempo", "time-machine"),
            ("punto de control", "time-machine"),
            ("presentation mode", "presentation"),
            ("hide private details", "presentation"),
            ("modo presentación", "presentation"),
            ("volumen por aplicación", "audio"),
            ("remember app volume", "audio-profiles"),
            ("headphones reconnect", "audio-profiles"),
            ("perfiles de audio", "audio-profiles"),
            ("named display setups", "display-profiles"),
            ("movie night", "display-profiles"),
            ("perfiles de pantalla", "display-profiles"),
            ("auTo-hide", "panel"),
            ("rotación", "displays"),
            ("show launched apps", "panel"),
            ("dock font", "panel"),
            ("theme studio", "theme-studio"),
            ("color de acento", "theme-studio"),
            ("efectos de cristal", "theme-studio"),
            ("button position", "theme-studio"),
            ("base color", "theme-studio"),
            ("importar tema", "theme-studio"),
            ("glass effects", "theme-studio"),
            ("Lumen glass", "theme-studio"),
            ("Lumen blur", "theme-studio"),
            ("transparencia de Lumen", "theme-studio"),
            ("blur", "theme-studio"),
            ("corner radius", "theme-studio"),
            ("title bar height", "theme-studio"),
            ("decoraciones de ventana", "theme-studio"),
            ("dynamic wallpapers", "wallpaper"),
            ("per-monitor wallpaper", "wallpaper"),
            ("fondos dinámicos", "wallpaper"),
            ("workspace transitions", "effects"),
            ("Alt+Tab animations", "effects"),
            ("3D Alt-Tab", "effects"),
            ("Classic Alt-Tab", "effects"),
            ("3D Alt+Tab", "effects"),
            ("Alt+Tab previews", "effects"),
            ("live Alt+Tab previews", "effects"),
            ("carousel previews", "effects"),
            ("Alt-Tab thumbnails", "effects"),
            ("3D window contents", "effects"),
            ("carousel icons only", "effects"),
            ("vistas previas del carrusel", "effects"),
            ("miniaturas de Alt+Tab", "effects"),
            ("vista previa en vivo 3D", "effects"),
            ("Aster Canvas", "canvas"),
            ("Transfer Manager", "transfers"),
            ("Browser Downloads", "transfers"),
            ("Descargas del navegador", "transfers"),
            ("Alt+Shift+Tab", "effects"),
            ("lock screen", "lock-screen"),
            ("fingerprint scanner", "lock-screen"),
            ("lock wallpaper", "lock-screen"),
            ("huella digital", "lock-screen"),
            ("app folders", "start"),
            ("app type", "start"),
            ("by app type", "start"),
            ("All Apps", "start"),
            ("Todas", "start"),
            ("A–Z", "start"),
            ("A-Z", "start"),
            ("first letter", "start"),
            ("alphabetical", "start"),
            ("categorías", "start"),
            ("Show Power Button", "start"),
            ("hide power button", "start"),
            ("botón de energía", "start"),
            ("boton de energia", "start"),
            ("botón de encendido", "start"),
            ("calculator", "widgets"),
            ("calculadora científica", "widgets"),
            ("unit converter", "widgets"),
            ("focus timer", "widgets"),
            ("checklist", "widgets"),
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
            ("CPU history", "system"),
            ("historical system monitor graphs", "system"),
            ("performance diagnostics", "system"),
            ("Performance check", "system"),
            ("Gaming Mode", "gaming"),
            ("Performance Overlay", "gaming"),
            ("FPS HUD", "gaming"),
            ("Modo de juego", "gaming"),
            ("superposición de rendimiento", "gaming"),
            ("Prueba de rendimiento", "system"),
            ("high CPU usage", "system"),
            ("peak memory", "system"),
            ("frame drops", "system"),
            ("FPS drops", "system"),
            ("latency", "system"),
            ("performance", "system"),
            ("drag to select", "lumen"),
            ("print screen", "portals"),
            ("instant bug reporting", "support"),
            ("report a bug", "support"),
            ("intelligent troubleshooting", "support"),
            ("explain logs", "support"),
            ("Informar de un error", "support"),
            ("Diagnóstico con el Asistente", "support"),
            ("Reports", "support"),
            ("Informes", "support"),
            ("Explain Results", "support"),
            ("Explicar resultados", "support"),
            ("Displays and graphics", "support"),
            ("Pantallas y gráficos", "support"),
            ("Recent messages", "support"),
            ("Mensajes recientes", "support"),
            ("Draft for Codex", "support"),
            ("Borrador para Codex", "support"),
            ("offline ocr", "portals"),
            ("OCR sin conexión", "portals"),
            ("Screenshot Review", "portals"),
            ("Revisión de capturas", "portals"),
            ("Highlight Color", "portals"),
            ("Color de resaltado", "portals"),
            ("Read Text", "portals"),
            ("Extraer texto", "portals"),
            ("Prefer hardware encoding", "portals"),
            ("Preferir codificación por hardware", "portals"),
            ("instant replay", "portals"),
            ("aster studio", "portals"),
            ("trim gif", "portals"),
            ("desktop audio", "portals"),
            ("hardware encoder", "portals"),
            ("color", "theme-studio"),
            ("displays", "displays"),
            ("highlight screenshot", "portals"),
            ("redact screenshot", "portals"),
            ("screen recording", "portals"),
            ("video recording quality", "portals"),
            ("recording scale", "portals"),
            ("60 fps", "portals"),
            ("calidad de grabación", "portals"),
            ("escala de grabación", "portals"),
            ("mark up screenshots", "portals"),
            ("grabar pantalla", "portals"),
            ("multiple selection", "lumen"),
            ("arrastrar seleccionar", "lumen"),
            ("edit images", "lumen"),
            ("motion photo", "lumen"),
            ("ultra hdr", "lumen"),
            ("fotos con movimiento", "lumen"),
            ("draw on images", "lumen"),
            ("dibujar imágenes", "lumen"),
            ("drive space", "lumen"),
            ("folder sizes", "lumen"),
            ("folder size", "lumen"),
            ("disable folder size", "lumen"),
            ("Show Folder Sizes", "lumen"),
            ("desactivar tamaños de carpetas", "lumen"),
            ("folder size cache", "lumen"),
            ("remember folder view", "lumen"),
            ("per folder", "lumen"),
            ("recordar vista de cada carpeta", "lumen"),
            ("directory size", "lumen"),
            ("tamaño de carpeta", "lumen"),
            ("tamaños de carpetas", "lumen"),
            ("free space", "lumen"),
            ("disk capacity", "lumen"),
            ("espacio libre", "lumen"),
            ("sidebar width", "lumen"),
            ("resize places", "lumen"),
            ("left column", "lumen"),
            ("ancho barra lateral", "lumen"),
            ("ancho de lugares", "lumen"),
            ("AppImage", "lumen"),
            (".appimages", "lumen"),
            ("review appimages", "lumen"),
            ("ejecutar appimage", "lumen"),
            ("stutters", "system"),
            ("diagnóstico de rendimiento", "system"),
            ("display brightness", "displays"),
            ("backlight", "power"),
            ("exact scale", "displays"),
            ("HDR10", "displays"),
            ("HDR", "displays"),
            ("high dynamic range", "displays"),
            ("ICC", "displays"),
            ("color profile", "displays"),
            ("colour profiles", "displays"),
            ("calibrate HDR brightness", "displays"),
            ("sRGB color intensity", "displays"),
            ("SDR white", "displays"),
            ("screen tearing", "displays"),
            ("X11 scaling", "displays"),
            ("legacy scaling", "displays"),
            ("XWayland scaling", "displays"),
            ("legacy", "compatibility"),
            ("perfil de color", "displays"),
            ("alto rango dinámico", "displays"),
            ("brillo", "displays"),
            ("calibrar HDR", "displays"),
            ("escalado X11", "displays"),
            ("VRR", "displays"),
            ("screen flicker", "displays"),
            ("parpadeo", "displays"),
            ("variable refresh rate", "displays"),
            ("Adaptive Sync", "displays"),
            ("G-SYNC", "displays"),
            ("sincronización adaptativa", "displays"),
            ("startup", "startup-apps"),
            ("startup apps", "startup-apps"),
            ("startup insights", "startup-insights"),
            ("compare logins", "startup-insights"),
            ("why running", "startup-insights"),
            ("why is this running", "startup-insights"),
            ("what started this app", "startup-insights"),
            ("por qué se está ejecutando", "startup-insights"),
            ("Inspect Processes", "startup-insights"),
            ("Compare memory at sign-in", "startup-insights"),
            ("Inspeccionar procesos", "startup-insights"),
            ("proportional memory", "startup-insights"),
            ("análisis del inicio", "startup-insights"),
            ("memoria proporcional", "startup-insights"),
            ("project windows", "project-apps"),
            ("Reopen at Sign-In", "project-apps"),
            ("Show All Windows", "project-apps"),
            ("Share All Windows", "project-apps"),
            ("Hide windows from other projects", "project-apps"),
            ("Return to the last focused window", "project-apps"),
            ("Compartir todas las ventanas", "project-apps"),
            ("Volver a la última ventana activa", "project-apps"),
            ("Hide inactive project windows", "project-apps"),
            ("Move to project", "project-apps"),
            ("Reabrir al iniciar sesión", "project-apps"),
            ("Ocultar ventanas de otros proyectos", "project-apps"),
            ("Mostrar todas las ventanas", "project-apps"),
            ("reopen project apps", "project-apps"),
            ("shared windows", "project-apps"),
            ("ventanas de proyecto", "project-apps"),
            ("project snap zones", "snap-zones"),
            ("zonas por proyecto", "snap-zones"),
            ("saved layouts", "windows"),
            ("project layouts", "windows"),
            ("distribuciones de proyecto", "windows"),
            ("KDE startup programs", "startup-apps"),
            ("separate startup apps", "startup-apps"),
            ("inicio de Aster", "startup-apps"),
            ("programas de inicio", "startup-apps"),
            ("session helpers", "startup-apps"),
            ("blueman applet", "startup-apps"),
            ("networkmanager applet", "startup-apps"),
            ("servicios de inicio", "startup-apps"),
            ("snap to grid", "widgets"),
            ("widget grid size", "widgets"),
            ("alinear widgets", "widgets"),
            ("ajustar a la cuadrícula", "widgets"),
            ("autostart", "startup-apps"),
            ("inicio automático", "startup-apps"),
            ("running apps", "panel"),
            ("dock wave", "panel"),
            ("wave size", "panel"),
            ("onda del dock", "panel"),
            ("hide and reveal", "panel"),
            ("slide and fade", "panel"),
            ("animaciones del dock", "panel"),
            ("file search", "file-search"),
            ("advanced file search", "file-search"),
            ("saved searches", "file-search"),
            ("Lumen filters", "file-search"),
            ("modified date", "file-search"),
            ("búsqueda avanzada", "file-search"),
            ("búsquedas guardadas", "file-search"),
            ("external hard drives", "file-search"),
            ("search USB", "file-search"),
            ("disco duro externo", "file-search"),
            ("buscar archivos", "file-search"),
            ("refresh index", "file-search"),
            ("mostrar aplicaciones abiertas", "panel"),
            ("Wi‑Fi", "network"),
            ("wifi", "network"),
            ("pair headphones", "bluetooth"),
            ("speaker", "audio"),
            ("app mixer", "audio"),
            ("per app volume", "audio"),
            ("application output", "audio"),
            ("mezclador de aplicaciones", "audio"),
            ("microphone", "audio"),
            ("keyboard layouts", "layouts"),
            ("Win+A", "keyboard"),
            ("Super+A", "keyboard"),
            ("Command Palette", "keyboard"),
            ("Quick Launcher", "keyboard"),
            ("Paleta de comandos", "keyboard"),
            ("Lanzador rápido", "keyboard"),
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
            ("split view", "lumen"),
            ("batch rename", "lumen"),
            ("disk usage", "lumen"),
            ("find duplicates", "lumen"),
            ("show in folder", "default-apps"),
            ("Brave downloads", "transfers"),
            ("Brave Origin downloads", "transfers"),
            ("Brave show in folder", "default-apps"),
            ("descargas", "default-apps"),
            ("file manager", "default-apps"),
            ("file shelf", "lumen"),
            ("color tags", "lumen"),
            ("extract zip", "lumen"),
            ("connect to server", "lumen"),
            ("checksums", "lumen"),
            ("vista dividida", "lumen"),
            ("sftp", "lumen"),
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
            ("custom snap zones", "snap-zones"),
            ("zonas de ajuste", "snap-zones"),
            ("window groups", "window-tools"),
            ("window tabs", "window-tools"),
            ("always on top", "window-tools"),
            ("desktop undo", "window-tools"),
            ("siempre encima", "window-tools"),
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
            ("live window previews", "panel"),
            ("vistas previas en directo", "panel"),
            ("Picture-in-Picture", "portals"),
            ("PiP", "portals"),
            ("imagen en imagen", "portals"),
            ("X11", "compatibility"),
            ("XWayland Video Bridge", "compatibility"),
            ("xwaylandvideobridge", "compatibility"),
            ("Steam games", "compatibility"),
            ("compartir pantalla X11", "compatibility"),
            ("safe mode", "updates"),
            ("power mode", "power"),
        ] {
            assert_eq!(
                results(query).first().map(|e| e.id),
                Some(target),
                "{query}"
            );
        }
        assert!(results("mostrar en carpeta")
            .iter()
            .any(|e| e.id == "default-apps"));
        assert!(results(" ! ").is_empty());
        assert_eq!(
            results("lumen")
                .iter()
                .map(|entry| entry.id)
                .collect::<Vec<_>>(),
            ["lumen"]
        );
        assert_eq!(results("volumen")[0].id, "audio");
    }
}
