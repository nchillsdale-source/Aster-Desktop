//! Alt+Tab feedback and device availability in Desktop Effects.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Alt+Tab switcher" => "Selector de ventanas de Alt+Tab",
        "3D Carousel" => "Carrusel 3D",
        "Live window previews" => "Vistas previas de ventanas en directo",
        "3D Carousel shows previews if Screen Sharing allows capture. They stay hidden while locked or presenting. Turn off for app icons." =>
            "El carrusel 3D muestra vistas previas si Compartir pantalla permite las capturas. Se ocultan al bloquear la sesión o al presentar. Desactiva esta opción para usar iconos.",
        "3D Alt+Tab carousel" => "Carrusel 3D de Alt+Tab",
        "Workspace animations and the Alt+Tab switcher" =>
            "Animaciones de espacios de trabajo y selector de ventanas de Alt+Tab",
        "Classic is active while Aster checks 3D support." =>
            "Se usa el modo clásico mientras Aster comprueba la compatibilidad con 3D.",
        "Classic is selected. 3D needs an Aster login with hardware acceleration." =>
            "El modo clásico está seleccionado. El modo 3D requiere una sesión de Aster con aceleración por hardware.",
        "Safe Mode uses Classic." => "El modo seguro usa el selector clásico.",
        "Software rendering uses Classic. 3D needs hardware acceleration." =>
            "El renderizado por software usa el modo clásico. El modo 3D requiere aceleración por hardware.",
        "Classic is active. Aster could not confirm desktop hardware acceleration." =>
            "Se usa el modo clásico. Aster no pudo confirmar la aceleración por hardware del escritorio.",
        "Classic is active. Aster could not start 3D on the desktop graphics device." =>
            "Se usa el modo clásico. Aster no pudo iniciar el modo 3D en la tarjeta gráfica del escritorio.",
        "Presentation Mode uses Classic and hides window titles." =>
            "El modo de presentación usa el selector clásico y oculta los títulos de las ventanas.",
        "Reduce Motion pauses 3D. Alt+Tab uses Classic." =>
            "La opción Reducir movimiento pausa el modo 3D. Alt+Tab usa el modo clásico.",
        "Gaming Mode pauses 3D. Alt+Tab uses Classic." =>
            "El modo de juego pausa el modo 3D. Alt+Tab usa el modo clásico.",
        "Turn on Desktop Effects to use the 3D carousel." =>
            "Activa los efectos de escritorio para usar el carrusel 3D.",
        "Choose an Alt+Tab animation under Switching to use 3D." =>
            "Elige una animación de Alt+Tab en Transiciones para usar el modo 3D.",
        "3D Carousel is active. Switching duration controls the turn speed." =>
            "El carrusel 3D está activo. La duración de las transiciones controla la velocidad de giro.",
        "Classic is active. Choose its animation under Switching." =>
            "El modo clásico está activo. Elige la animación en Transiciones.",
        "3D starts when available unless you select Classic." =>
            "El modo 3D se activa cuando está disponible a menos que elijas el modo clásico.",
        _ => text,
    }
}
