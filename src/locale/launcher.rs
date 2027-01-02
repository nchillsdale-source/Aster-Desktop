//! Start views, folder navigation and preferences.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "App views, folders and menu layout" => "Vistas, carpetas y disposición del menú",
        "Categories" => "Categorías",
        "Show all apps in alphabetical order." => "Ver todas las apps en orden alfabético.",
        "Show the apps you starred in this workspace." => {
            "Ver las apps marcadas con una estrella en este espacio de trabajo."
        }
        "Group apps by type. Apps without a recognized type appear in Other." => {
            "Agrupar por tipo de app. Las que no tengan un tipo reconocido aparecen en Otras."
        }
        "Group apps by first letter. Numbers and symbols appear under #." => {
            "Agrupar las apps por inicial. Los números y símbolos aparecen en #."
        }
        "Browse folders by app type (Ctrl+3)" => "Explorar carpetas por tipo de app (Ctrl+3)",
        "Browse by first letter (Ctrl+4)" => "Explorar por inicial (Ctrl+4)",
        "Back to folders (Alt+Up or Backspace in an empty search)" => {
            "Volver a las carpetas (Alt+↑ o Retroceso con el buscador vacío)"
        }
        "Use the arrow keys to select a folder and Enter to open it." => {
            "Elige una carpeta con las flechas y pulsa Intro para abrirla."
        }
        "Enter opens the app. Backspace returns to folders." => {
            "Intro abre la app. Retroceso vuelve a las carpetas."
        }
        "↑ ↓   Navigate       ↵   Open" => "↑ ↓   Navegar       ↵   Abrir",
        "Search favorites" => "Buscar en favoritas",
        "Search all apps" => "Buscar en todas las apps",
        "Search in" => "Buscar en",
        "No applications available" => "No hay apps disponibles",
        "Development" => "Desarrollo",
        "Games" => "Juegos",
        "Health" => "Salud",
        "Learning" => "Educación",
        "Media" => "Multimedia",
        "Office" => "Oficina",
        "Utilities" => "Utilidades",
        "Other" => "Otras",
        "Preview Start layout and accent" => "Vista previa del diseño y el color de Inicio",
        "List" => "Lista",
        "Grid" => "Cuadrícula",
        "Search Field" => "Buscador",
        "Open To" => "Vista inicial",
        "After Launch" => "Al abrir",
        "Close Menu" => "Cerrar menú",
        "Stay Open" => "Mantener abierto",
        "Show Power Button" => "Mostrar botón de energía",
        "Lock, suspend, sign out, restart or shut down" => {
            "Bloquear, suspender, cerrar sesión, reiniciar o apagar"
        }
        "Sign in to Aster to use these actions." => {
            "Inicia sesión en Aster para usar estas acciones."
        }
        "Accent" => "Color",
        "Apricot" => "Damasco",
        "Mint" => "Menta",
        "Lilac" => "Lila",
        "Restore menu settings and keep favorites, pins and ordering" => {
            "Restablecer el menú y conservar las favoritas, los anclajes y su orden"
        }
        "Return to Start" => "Volver a Inicio",
        "Close Start Settings" => "Cerrar los ajustes de Inicio",
        "Couldn’t save to disk" => "No se pudo guardar",
        "Saves automatically" => "Autoguardado",
        _ => text,
    }
}
