//! Spanish text for the per-display refresh policy and the display editor.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Adaptive Sync (VRR)" => "Sincronización adaptativa (VRR)",
        "Automatic" => "Automática",
        "On" => "Activada",
        "Current Layout" => "Distribución actual",
        "Nested Aster" => "Aster en ventana",
        "Refresh displays and discard unsaved changes" => "Actualizar las pantallas y descartar los cambios sin guardar",
        "Drag screens to join their edges." => "Arrastra las pantallas para unir sus bordes.",
        "Row" => "Fila",
        "Column" => "Columna",
        "Display" => "Pantalla",
        "Virtual Display" => "Pantalla virtual",
        "Resolution" => "Resolución",
        "Refresh Rate" => "Frecuencia de actualización",
        "Scale" => "Escala",
        "Rotation" => "Rotación",
        "90° Left" => "90° izquierda",
        "90° Right" => "90° derecha",
        "Position" => "Posición",
        "logical pixels" => "píxeles lógicos",
        "GTK scale" => "Escala de GTK",
        " · Off" => " · Desactivada",
        "Enable Display" => "Activar pantalla",
        "Disable Display" => "Desactivar pantalla",
        "Enable this display to choose a mode." => "Activa esta pantalla para elegir un modo.",
        "Primary Desktop" => "Escritorio principal",
        "Apply or reset your layout first." => "Primero aplica o restablece la distribución.",
        "Move the Aster desktop and panel immediately." => "Mueve el escritorio y el panel de Aster de inmediato.",
        "Desktop preference saved." => "Se guardó la preferencia del escritorio.",
        "Changes revert after 15 seconds unless confirmed." => "Los cambios se revierten en 15 segundos si no los confirmas.",
        "Only this window scales. Confirm within 15 seconds to keep it." => "Solo cambia la escala de esta ventana. Confirma en 15 segundos para guardarla.",
        "Waiting for a display…" => "Esperando una pantalla…",
        "Refresh unavailable" => "Frecuencia no disponible",
        "virtual refresh. Resize the outer window to change resolution." => "de frecuencia virtual. Cambia el tamaño de la ventana exterior para ajustar la resolución.",
        "The Plasma preview reports the displays visible to Aster. Use KDE System Settings to change the host layout." => "La vista previa en Plasma muestra las pantallas visibles para Aster. Usa las Preferencias del sistema de KDE para cambiar la distribución.",
        "Aster display controls are unavailable. Check the session and refresh to reconnect." => "Los controles de pantalla de Aster no están disponibles. Comprueba la sesión y pulsa Actualizar para volver a conectar.",
        "This session cannot configure displays. Resize the outer window to change the virtual display." => "Esta sesión no puede configurar pantallas. Cambia el tamaño de la ventana exterior para ajustar la pantalla virtual.",
        "Displays changed. Check the current arrangement before applying." => "Las pantallas cambiaron. Revisa la distribución antes de aplicar los cambios.",
        "Display settings kept." => "Se guardaron los ajustes de pantalla.",
        "Previous layout restored." => "Se restauró la distribución anterior.",
        "Previous settings restored on connected displays." => "Se restauraron los ajustes anteriores de las pantallas conectadas.",
        "Displays changed. The previous layout could not be restored safely." => "Las pantallas cambiaron. No se pudo restaurar la distribución anterior de forma segura.",
        "Could not restore all displays. Check the current layout." => "No se pudieron restaurar todas las pantallas. Revisa la distribución actual.",
        "Aster rejected or cancelled the layout. Review the current displays." => "Aster rechazó o canceló la distribución. Revisa las pantallas actuales.",
        "Variable refresh rate is available on supported displays in an Aster login." => {
            "La frecuencia de actualización variable está disponible en pantallas compatibles al iniciar sesión en Aster."
        }
        "Apply and confirm this display first to check its variable refresh options." => {
            "Aplica y confirma esta pantalla para consultar las opciones de frecuencia variable."
        }
        "This display and connection report no variable refresh support." => {
            "Esta pantalla y conexión no indican compatibilidad con la frecuencia variable."
        }
        "Aster could not verify the current Adaptive Sync options." => {
            "Aster no pudo verificar las opciones actuales de sincronización adaptativa."
        }
        "On uses VRR across the desktop. If you see flicker or static, press Esc during the preview and try Automatic or Off." => {
            "Activada usa VRR en todo el escritorio. Si ves parpadeos o interferencias, pulsa Esc durante la prueba y elige Automática o Desactivada."
        }
        "This display requires a mode change for VRR. If you see flicker or static, press Esc during the preview and choose Off." => {
            "Esta pantalla requiere un cambio de modo para usar VRR. Si ves parpadeos o interferencias, pulsa Esc durante la prueba y elige Desactivada."
        }
        "On requests a variable refresh rate. This connection requires a mode change, so Automatic is unavailable." => {
            "Activada solicita una frecuencia variable. Esta conexión exige un cambio de modo, por lo que no admite la opción Automática."
        }
        "Automatic uses variable refresh for full-screen apps. On requests it across the desktop." => {
            "Automática usa una frecuencia variable en aplicaciones a pantalla completa. Activada la solicita en todo el escritorio."
        }
        "Choose an Adaptive Sync setting supported by this display." => {
            "Elige una opción de sincronización adaptativa compatible con esta pantalla."
        }
        "The previous display mode was restored. Adaptive Sync is unavailable." => {
            "Se restauró el modo de pantalla anterior. La sincronización adaptativa no está disponible."
        }
        _ => text,
    }
}
