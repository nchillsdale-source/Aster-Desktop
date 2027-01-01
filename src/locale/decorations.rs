//! Window controls in Theme Studio. Other apps retain their own chrome.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Window Decorations" => "Decoraciones de ventana",
        "Title bar height" => "Altura de la barra",
        "Corner radius" => "Radio de esquinas",
        "Buttons" => "Botones",
        "Button style" => "Estilo",
        "Classic" => "Clásico",
        "Round" => "Redondo",
        "These controls style Aster and Lumen windows. Other apps can draw their own title bars." =>
            "Estos ajustes se aplican a las ventanas de Aster y Lumen. Otras aplicaciones pueden dibujar sus propias barras de título.",
        _ => text,
    }
}
