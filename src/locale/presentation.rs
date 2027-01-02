//! Presentation Mode uses only fixed messages while private details are hidden.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Presentation Mode" => "Modo de presentación",
        "Hide private details" => "Ocultar datos privados",
        "Hide private details while presenting" => "Ocultar información privada al presentar",
        "Open Presentation Mode settings" => "Abrir ajustes del modo de presentación",
        "While presenting" => "Durante la presentación",
        "Ctrl+Alt+H · Hide private details until you end the presentation or sign out." =>
            "Ctrl+Alt+H · Oculta los datos privados hasta que termines la presentación o cierres sesión.",
        "What Aster hides" => "Qué oculta Aster",
        "Desktop widgets, clipboard previews, calendar entries and notification banners. New notifications still reach the inbox silently." =>
            "Widgets del escritorio, vistas previas del portapapeles, entradas del calendario y avisos. Las notificaciones siguen llegando en silencio a la bandeja.",
        "Project names and taskbar previews. The taskbar and Overview hide window titles. Aster covers private tools and Settings pages." =>
            "Nombres de proyectos y vistas previas de la barra de tareas. La barra de tareas y la vista general ocultan los títulos de las ventanas. Aster cubre las herramientas y los ajustes privados.",
        "Your clipboard history, Do Not Disturb and Gaming Mode preferences stay as you set them." =>
            "Se conservan tus preferencias del historial del portapapeles, No molestar y modo de juego.",
        "Before you share" => "Antes de compartir",
        "Your wallpaper, apps and their pop-ups stay visible. Check every display. Stop sharing before turning this off." =>
            "El fondo, las aplicaciones y sus avisos siguen visibles. Revisa cada pantalla. Deja de compartir antes de desactivar este modo.",
        "Presenting now. Check the mode again if Aster restarts." => "Presentación activa. Revisa el modo si se reinicia Aster.",
        "Presentation Mode off. Check again if Aster restarts." => "Modo de presentación desactivado. Compruébalo si se reinicia Aster.",
        "On · End the presentation here or on the taskbar or Dock." => "Activo · Termina la presentación aquí o en la barra de tareas o el dock.",
        "Off · Your usual desktop is visible." => "Desactivado · Se ve tu escritorio habitual.",
        "Hidden during presentation" => "Oculto durante la presentación",
        "Stop sharing first. Ending Presentation Mode shows private details again." =>
            "Deja de compartir primero. Al terminar la presentación se volverán a mostrar tus datos privados.",
        "End Presentation Mode" => "Terminar presentación",
        "End Presentation Mode · Ctrl+Alt+H" => "Terminar presentación · Ctrl+Alt+H",
        "End presentation" => "Terminar presentación",
        "Presentation Mode on · Ctrl+Alt+H to end" => "Modo de presentación activo · Ctrl+Alt+H para terminar",
        "Presentation Mode off" => "Modo de presentación desactivado",
        "Find commands, apps and settings" => "Buscar comandos, aplicaciones y ajustes",
        "End Presentation Mode to change workspaces." => "Termina la presentación para cambiar de espacio de trabajo.",
        "End Presentation Mode before preparing an agent task." => "Termina la presentación antes de preparar una tarea para un agente.",
        _ => text,
    }
}
