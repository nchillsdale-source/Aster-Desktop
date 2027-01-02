//! Spanish text for the per-display refresh policy and the display editor.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Reading displays…" => "Leyendo las pantallas…",
        "White level reference" => "Referencia de blancos",
        "Max" => "Máx.",
        "Compare SDR and PQ white. The last two peak steps should look alike." => "Compara el blanco SDR con el PQ. Los dos últimos tonos deberían verse iguales.",
        "SDR white steps only. Check desktop brightness on the selected display." => "Solo tonos blancos SDR. Comprueba el brillo del escritorio en la pantalla elegida.",
        "For calibration, set brightness to 100% and move Settings to this screen before Apply. Compare the white steps during the trial." => "Para calibrar, pon el brillo al 100 % y mueve Ajustes a esta pantalla antes de aplicar. Compara los tonos blancos durante la prueba.",
        "Disabled" => "Desactivada",
        "Offline" => "Sin conexión",
        "Display arrangement" => "Distribución de pantallas",
        "Drag screens, or focus the diagram and use the arrow keys." => "Arrastra las pantallas o usa las flechas con el foco en el diagrama.",
        "Use the arrow keys to move the selected display. Hold Shift to adjust its alignment." => "Usa las flechas para mover la pantalla seleccionada. Mantén pulsada Mayús para ajustar su alineación.",
        "Jump to {section}" => "Ir a {section}",
        "Color & HDR" => "Color y HDR",
        "Motion" => "Movimiento",
        "An Aster login can adjust brightness, color profiles and HDR on supported displays." => "En una sesión de Aster puedes ajustar el brillo, los perfiles de color y el HDR de las pantallas compatibles.",
        "Unsaved changes. Apply to try them for 15 seconds." => "Hay cambios sin guardar. Aplícalos para probarlos durante 15 segundos.",
        "Enable and confirm this display to check its picture settings." => "Activa y confirma esta pantalla para consultar sus ajustes de imagen.",
        "Aster could not read this display’s picture settings. Check that the shell and compositor are up to date." => "Aster no pudo leer los ajustes de imagen de esta pantalla. Comprueba que el escritorio y el compositor estén actualizados.",
        "This display and connection do not offer brightness, color profiles or HDR." => "Esta pantalla y su conexión no ofrecen ajustes de brillo, perfiles de color ni HDR.",
        "Brightness" => "Brillo",
        "Dim the image in software. The monitor’s backlight stays at its current level." => "Atenúa la imagen por software. La retroiluminación del monitor se mantiene en su nivel actual.",
        "High dynamic range (HDR)" => "Alto rango dinámico (HDR)",
        "HDR10 output is selected. Turn HDR off to choose an SDR color profile." => "Has elegido la salida HDR10. Desactiva el HDR para elegir un perfil de color SDR.",
        "Use HDR10 output in place of the SDR profile. Check the picture during the trial." => "Usa la salida HDR10 en lugar del perfil SDR. Revisa la imagen durante la prueba.",
        "This mode, display and connection do not offer HDR10 output." => "Este modo, la pantalla y su conexión no ofrecen salida HDR10.",
        "HDR peak brightness" => "Brillo máximo en HDR",
        "Match your display’s peak luminance. Check the display specifications if it is unknown." => "Usa la luminancia máxima de la pantalla. Si la desconoces, consulta las especificaciones.",
        "Use reported peak · {nits} nits" => "Usar máximo detectado · {nits} nits",
        "SDR white" => "Blanco SDR",
        "Set how bright white looks in standard apps while HDR is on. Start at 203 nits." => "Ajusta el brillo del blanco en las apps estándar con el HDR activado. Empieza con 203 nits.",
        "sRGB color intensity" => "Intensidad de color sRGB",
        "Keep standard colors at 0%. Raise the value to extend them toward BT.2020." => "El 0 % conserva los colores estándar. Sube el valor para ampliarlos hacia BT.2020.",
        "Keep sRGB colors at 0%. Raise the value to use more of your display’s native color range." => "El 0 % conserva los colores sRGB. Sube el valor para aprovechar más la gama de colores nativa de la pantalla.",
        "Prefer color accuracy" => "Priorizar la precisión del color",
        "Use dithering for smoother gradients. This can increase GPU work." => "Usa tramado para suavizar los degradados. Esto puede aumentar la carga de la GPU.",
        "Color profile" => "Perfil de color",
        "Built-in" => "Integrado",
        "Choose ICC…" => "Elegir ICC…",
        "Choose a display profile" => "Elegir un perfil de pantalla",
        "Reading color profile…" => "Leyendo el perfil de color…",
        "Use native colors or choose an ICC or ICM profile made for this display." => "Usa los colores nativos o elige un perfil ICC o ICM creado para esta pantalla.",
        "Use the display’s native colors without correction." => "Usa los colores nativos de la pantalla sin corrección.",
        "Use the display’s reported primaries to reproduce sRGB colors." => "Usa los colores primarios detectados de la pantalla para reproducir los colores sRGB.",
        "Aster uses the profile’s RGB matrix and tone curves. The original file stays in place." => "Aster usa la matriz RGB y las curvas de tono del perfil. El archivo original se conserva en su ubicación.",
        "Only this display’s built-in colors are available." => "Solo están disponibles los colores nativos de esta pantalla.",
        "Could not read this profile. Choose a local file up to 8 MiB." => "No se pudo leer el perfil. Elige un archivo local de hasta 8 MiB.",
        "Choose an ICC v2 or v4 RGB monitor profile with a matrix and tone curves." => "Elige un perfil ICC v2 o v4 para monitor RGB con matriz y curvas de tono.",
        "Allow fullscreen tearing" => "Permitir desgarro de imagen a pantalla completa",
        "Let compatible fullscreen apps trade visible tears for lower latency." => "Permite que las apps compatibles a pantalla completa reduzcan la latencia a costa de posibles cortes visibles en la imagen.",
        "Fullscreen tearing" => "Desgarro de imagen a pantalla completa",
        "This connection does not offer asynchronous fullscreen updates." => "Esta conexión no ofrece actualizaciones asíncronas a pantalla completa.",
        "X11 scaling" => "Escalado de X11",
        "Aster scales apps" => "Aster aplica el escalado",
        "Apps scale themselves" => "Cada app aplica el escalado",
        "X11 scaling is unavailable in this session. Check XWayland in Apps & Tools → Compatibility. Changes take effect next session." => "El escalado de X11 no está disponible en esta sesión. Revisa XWayland en Apps y herramientas → Compatibilidad. Los cambios se aplicarán en la próxima sesión.",
        "Applies to legacy X11 apps on every display. System scaling can make text blurry. Native Wayland apps keep their own scale." => "Afecta a las apps X11 en todas las pantallas. El escalado del sistema puede difuminar el texto. Las apps nativas de Wayland conservan su escala.",
        "Choose picture settings supported by this display." => "Elige ajustes de imagen compatibles con esta pantalla.",
        "Set HDR peak brightness at least as high as SDR white." => "El brillo máximo HDR debe ser igual o superior al blanco SDR.",
        "Choose one X11 scaling policy for all displays." => "Elige el mismo escalado de X11 para todas las pantallas.",
        "The previous display mode was restored. Picture settings are unavailable." => "Se restauró el modo de pantalla anterior. Los ajustes de imagen no están disponibles.",
        "Waiting for an active display." => "Esperando una pantalla activa.",
        "Scaling is available only for a single nested Aster window." => "El escalado solo está disponible en una única ventana de Aster.",
        "A virtual window cannot act as a login display." => "Una ventana virtual no puede actuar como pantalla de inicio de sesión.",
        "Mirroring is active. Switch to extended displays before editing this layout." => "Las pantallas están duplicadas. Activa el modo extendido para editar esta distribución.",
        "Aster did not report a restorable layout. No changes are available." => "Aster no encontró una distribución que pueda restaurar. No hay cambios disponibles.",
        "The displays changed. Review the new layout." => "Las pantallas cambiaron. Revisa la nueva distribución.",
        "Only the virtual display scale can change here." => "Aquí solo puedes cambiar la escala de la pantalla virtual.",
        "Choose a supported rotation." => "Elige una rotación compatible.",
        "Select a resolution and refresh rate offered by this display." => "Elige una resolución y una frecuencia de actualización compatibles con esta pantalla.",
        "Choose a scale from 100% to 400%." => "Elige una escala del 100 % al 400 %.",
        "Arrange the displays closer together." => "Acerca las pantallas.",
        "Keep at least one display enabled." => "Mantén al menos una pantalla activada.",
        "Keep one display at least 700 × 480 logical pixels so Settings stays usable." => "Mantén una pantalla de al menos 700 × 480 píxeles lógicos para poder usar Ajustes.",
        "Displays overlap. Move them apart or align them in a row." => "Las pantallas se superponen. Sepáralas o alínéalas en una fila.",
        "Join the display edges so the pointer can reach every screen." => "Une los bordes para que el puntero pueda llegar a todas las pantallas.",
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
        "Exact scale (%)" => "Escala exacta (%)",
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
