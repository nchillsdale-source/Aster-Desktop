//! Desktop Effects and the keyboard window switcher.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Switching" => "Transiciones",
        "Switching duration" => "Duración de las transiciones",
        "Animate project wallpapers and the Alt+Tab indicator. Gaming Mode pauses both." =>
            "Anima los fondos de los proyectos y el indicador de Alt+Tab. El modo de juego pausa ambos efectos.",
        "This preview animates Aster tools and project wallpapers. Your desktop handles Alt+Tab." =>
            "En esta vista previa se animan las herramientas de Aster y los fondos de los proyectos. Tu escritorio controla Alt+Tab.",
        _ => text,
    }
}
