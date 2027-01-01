//! Dynamic scenes and workspace-specific display choices.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Extra displays show a still frame of the default animation. Choose an animation for a display to play it there." =>
            "Las pantallas secundarias muestran un fotograma del fondo animado predeterminado. Elige una animación para reproducirla en una pantalla.",
        "Each display has its own wallpaper. Choose a display and select Use default to apply this choice." =>
            "Cada pantalla tiene su propio fondo. Elige una pantalla y selecciona Usar predeterminado para aplicar esta opción.",
        "Using a still frame of {title}. Choose an animation here to play it on this display." =>
            "Se muestra un fotograma de {title}. Elige una animación aquí para reproducirla en esta pantalla.",
        "Wallpaper for" => "Fondo para",
        "Workspace default" => "Predeterminado del espacio",
        "Use default" => "Usar predeterminado",
        "Primary" => "Principal",
        "Disconnected" => "Desconectada",
        "Displays without their own wallpaper use this selection." =>
            "Las pantallas sin fondo propio usan esta selección.",
        "Using {title}. Choose a wallpaper for this display or keep the workspace default." =>
            "Usando {title}. Elige un fondo para esta pantalla o conserva el predeterminado del espacio.",
        "This display has its own wallpaper and playback settings." =>
            "Esta pantalla tiene su propio fondo y ajustes de reproducción.",
        "Reconnect this display to change its wallpaper." =>
            "Vuelve a conectar esta pantalla para cambiar su fondo.",
        "Dynamic Wallpapers" => "Fondos dinámicos",
        "Lighting" => "Iluminación",
        "Local time" => "Hora local",
        "Sunrise" => "Amanecer",
        "Daylight" => "Luz del día",
        "Sunset" => "Puesta de sol",
        "Weather" => "Clima",
        "Changing skies" => "Cielo cambiante",
        "Clear skies" => "Despejado",
        "Fog" => "Niebla",
        "Rain" => "Lluvia",
        "Snow" => "Nieve",
        "Automatic changes are paused by Reduce motion. You can still choose lighting and weather." => "Reducir movimiento pausa los cambios automáticos. Aún puedes elegir la luz y el clima.",
        "Lighting can follow your local clock. Weather is simulated offline." =>
            "La luz puede seguir la hora local. El clima se simula sin conexión.",
        "Choose Dusk, Night, Plain, Daybreak, Breakwater, Northlight, Emberfall, Tidelight, Starveil, Jellylight, Cindergrove, Prismflow, Sunspoke, Overtone or Umbra." =>
            "Elige Dusk, Night, Plain, Daybreak, Breakwater, Northlight, Emberfall, Tidelight, Starveil, Jellylight, Cindergrove, Prismflow, Sunspoke, Overtone o Umbra.",
        _ => text,
    }
}
