//! Only fixed interface text is translated. Checkpoint labels are private.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Desktop Time Machine"=>"Máquina del tiempo del escritorio",
        "Checkpoints and restores"=>"Puntos de control y restauración",
        "Compare checkpoints and restore settings"=>"Comparar puntos de control y restaurar ajustes",
        "New checkpoint"=>"Nuevo punto de control",
        "Checkpoint name (optional)"=>"Nombre del punto de control (opcional)",
        "Save Checkpoint"=>"Guardar punto de control",
        "Include window positions in this workspace"=>"Incluir la posición de las ventanas de este espacio de trabajo",
        "Positions include app and display IDs for up to 32 floating windows. Aster never takes a screenshot."=>"Se guardan los identificadores de aplicación y pantalla de hasta 32 ventanas flotantes. Aster no toma capturas de pantalla.",
        "Use an Aster login to include open windows. Settings are available in this preview."=>"Inicia sesión en Aster para incluir ventanas abiertas. En esta vista previa puedes guardar ajustes.",
        "Automatic checkpoints"=>"Puntos de control automáticos",
        "Save settings after changes. Keep the latest 24 automatic and up to 12 manual checkpoints."=>"Guarda los ajustes al cambiarlos. Se conservan los 24 puntos automáticos más recientes y hasta 12 manuales.",
        "Automatic checkpoints are paused in Safe Mode."=>"Los puntos de control automáticos están en pausa en el modo seguro.",
        "Automatic checkpoints enabled."=>"Puntos de control automáticos activados.",
        "Automatic checkpoints paused."=>"Puntos de control automáticos en pausa.",
        "Timeline"=>"Historial",
        "Save a checkpoint to compare settings or return to an earlier window layout."=>"Guarda un punto de control para comparar ajustes o recuperar una distribución anterior de las ventanas.",
        "Saved desktop preferences include the Home menu, panel, theme, accessibility and tool layouts. Personal files, notes, clipboard and permissions stay out."=>"Se guardan ajustes del menú de inicio, el panel, el tema, la accesibilidad y la distribución de herramientas. Se excluyen archivos personales, notas, portapapeles y permisos.",
        "Automatic checkpoint"=>"Punto de control automático",
        "Manual checkpoint"=>"Punto de control manual",
        "Reading checkpoints…"=>"Leyendo puntos de control…",
        "Reading window positions…"=>"Leyendo posiciones de ventanas…",
        "Checkpoint saved."=>"Punto de control guardado.",
        "Compare checkpoint"=>"Comparar punto de control",
        "Changes since the previous checkpoint"=>"Cambios desde el punto de control anterior",
        "change"=>"cambio",
        "Back to Timeline"=>"Volver al historial",
        "Window positions"=>"Posiciones de las ventanas",
        "Saved window layout"=>"Distribución de ventanas guardada",
        "Width × height and left / top are percentages of the usable display. Only matching open windows on the same display will move."=>"El ancho × alto y las distancias a los bordes izquierdo y superior son porcentajes del área útil. Solo se moverán las ventanas abiertas que coincidan en la misma pantalla.",
        "Switch to the original workspace to review and restore windows."=>"Vuelve al espacio de trabajo original para revisar y restaurar las ventanas.",
        "Restore Windows Now"=>"Restaurar ventanas ahora",
        "No matching windows are open on this display."=>"No hay ventanas abiertas que coincidan en esta pantalla.",
        "Press Super+Ctrl+Z to undo."=>"Pulsa Super+Ctrl+Z para deshacer.",
        "Saved settings"=>"Ajustes guardados",
        "These settings match the current profile."=>"Los ajustes coinciden con el perfil actual.",
        "Current value → checkpoint value. Select individual settings to restore on the next start. Other settings keep their latest values."=>"Valor actual → valor guardado. Elige qué ajustes restaurar al iniciar. Los demás conservarán sus valores más recientes.",
        "Select All Changes"=>"Seleccionar todos los cambios",
        "setting selected"=>"ajuste seleccionado",
        "settings selected"=>"ajustes seleccionados",
        "Select a setting to restore."=>"Elige un ajuste para restaurar.",
        "Restore status"=>"Estado de la restauración",
        "Restore on next start"=>"Restaurar al iniciar",
        "Reopen this profile to apply only the selected settings."=>"Vuelve a abrir este perfil para aplicar solo los ajustes seleccionados.",
        "Undo changes only the settings restored by Desktop Time Machine in the selected groups."=>"Al deshacer solo se modifican los ajustes de los grupos seleccionados que restauró la Máquina del tiempo del escritorio.",
        "Some settings are still unsaved. Check free space and permissions, then try again."=>"Hay ajustes sin guardar. Revisa el espacio libre y los permisos e inténtalo de nuevo.",
        "Restore scheduled. Reopen Aster to apply the selected settings."=>"Restauración programada. Vuelve a abrir Aster para aplicar los ajustes seleccionados.",
        "Another restore is scheduled in Backup & Restore."=>"Ya hay otra restauración programada en Copias de seguridad.",
        "Open Backup & Restore to check the recovery plan."=>"Abre Copias de seguridad para revisar el plan de recuperación.",
        "You can cancel before signing out. After a restore, use Review Undo in Backup & Restore."=>"Puedes cancelar antes de cerrar la sesión. Tras restaurar, usa Revisar y deshacer en Copias de seguridad.",
        "Clear Timeline…"=>"Borrar historial…",
        "Clear Timeline"=>"Borrar historial",
        "Clear the entire timeline?"=>"¿Borrar todo el historial?",
        "Delete all manual and automatic checkpoints for this profile and turn off automatic checkpoints. Scheduled restores stay unchanged."=>"Se eliminarán todos los puntos de control de este perfil y se desactivarán los automáticos. Se conservarán las restauraciones programadas.",
        "Timeline cleared."=>"Historial borrado.",
        "Delete Checkpoint…"=>"Eliminar punto de control…",
        "Delete Checkpoint"=>"Eliminar punto de control",
        "Delete this checkpoint?"=>"¿Eliminar este punto de control?",
        "Current settings and scheduled restores stay unchanged."=>"Se conservarán los ajustes actuales y las restauraciones programadas.",
        "Checkpoint deleted."=>"Punto de control eliminado.",
        "Automatic checkpoints are unavailable. Check your profile and try again."=>"No se pueden crear puntos automáticos. Revisa tu perfil e inténtalo de nuevo.",
        "Checkpoint history is unreadable. Your existing file has been left alone."=>"No se pudo leer el historial. El archivo original se conserva intacto.",
        "Checkpoint interrupted. Try saving again."=>"Se interrumpió el guardado. Inténtalo de nuevo.",
        "Restore interrupted. Review your selection and try again."=>"Se interrumpió la restauración. Revisa la selección e inténtalo de nuevo.",
        "Could not compare saved settings. Check your profile and try again."=>"No se pudieron comparar los ajustes guardados. Revisa tu perfil e inténtalo de nuevo.",
        "Could not finish the checkpoint operation. Try again."=>"No se pudo completar la operación. Inténtalo de nuevo.",
        "Could not read all desktop settings. No checkpoint was saved."=>"No se pudieron leer todos los ajustes del escritorio. No se guardó el punto de control.",
        "Could not save the checkpoint history. Check permissions and free space."=>"No se pudo guardar el historial. Revisa los permisos y el espacio disponible.",
        "The timeline changed. Refresh it before continuing."=>"El historial ha cambiado. Actualízalo antes de continuar.",
        "Timeline updated. Nothing was deleted."=>"Historial actualizado. No se ha eliminado nada.",
        "A selected setting changed. Compare the checkpoint again."=>"Ha cambiado un ajuste seleccionado. Vuelve a comparar el punto de control.",
        "Open a floating window or uncheck window positions to save just settings."=>"Abre una ventana flotante o desmarca la opción de posiciones para guardar solo los ajustes.",
        "Remove a manual checkpoint to make room for another."=>"Elimina un punto de control manual para hacer sitio para otro.",
        "Use up to 48 visible characters for the checkpoint name."=>"Usa un máximo de 48 caracteres visibles para el nombre.",
        "That setting is unavailable."=>"Ese ajuste no está disponible.",
        "The list of settings to restore is invalid."=>"La lista de ajustes que se van a restaurar no es válida.",
        "The selected settings have changed. Review them again."=>"Los ajustes seleccionados han cambiado. Revísalos de nuevo.",
        "Retry"=>"Reintentar",
        "Slide Animation (legacy)"=>"Animación de deslizamiento (versión anterior)",
        "Smooth Motion Between Frames"=>"Suavizar el movimiento entre fotogramas",
        "Sync"=>"Sincronizar con la pantalla",
        "Cover"=>"Rellenar",
        "Contain"=>"Ajustar",
        "Stretch"=>"Estirar",
        "Button position"=>"Posición de los botones",
        "Date format"=>"Formato de fecha",
        "Dock Wave"=>"Onda del Dock",
        "First day of the week"=>"Primer día de la semana",
        "Grid view"=>"Vista de cuadrícula",
        "Group by"=>"Agrupar por",
        "Hide delay"=>"Retraso al ocultar",
        "Icon size"=>"Tamaño de iconos",
        "Indicators"=>"Indicadores",
        "Magnification"=>"Ampliación",
        "Maximized"=>"Maximizada",
        "Open favorites first"=>"Abrir favoritos primero",
        "Panel at the top"=>"Panel en la parte superior",
        "Pointer speed"=>"Velocidad del puntero",
        "Reveal area"=>"Área de activación",
        "Reveal delay"=>"Retraso al mostrar",
        "Search at the bottom"=>"Búsqueda en la parte inferior",
        "Show keyboard layout"=>"Mostrar distribución del teclado",
        "Snap position"=>"Posición de acoplamiento",
        "Use Dock"=>"Usar Dock",
        "Wave size"=>"Tamaño de la onda",
        "Smoothing"=>"Suavizado",
        "Swap buttons"=>"Intercambiar botones",
        "Natural scroll"=>"Desplazamiento natural",
        "Scroll speed"=>"Velocidad de desplazamiento",
        "Acceleration"=>"Aceleración",
        "Keep open"=>"Mantener abierto",
        "Tray settings"=>"Ajustes de la bandeja",
        "Hide animation"=>"Animación al ocultar",
        "Font weight"=>"Grosor de letra",
        "Font size"=>"Tamaño de letra",
        "Paused"=>"En pausa",
        "Wallpaper Fit"=>"Ajuste del fondo",
        "Frame Rate"=>"Frecuencia de fotogramas",
        "Mode"=>"Modo",
        "Enable"=>"Activar",
        "Enabled"=>"Activado",
        "Duration"=>"Duración",
        "Month first"=>"Mes primero",
        "Day first"=>"Día primero",
        "Iso"=>"ISO",
        "Dodge active"=>"Evitar la ventana activa",
        "Slide fade"=>"Deslizar y desvanecer",
        "Opacity"=>"Opacidad",
        "Space"=>"Espacio",
        "Strength"=>"Intensidad",
        "Damping"=>"Amortiguación",
        "Wobble"=>"Ondulación",
        "Initial"=>"Inicial",
        _=>text,
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        backups::timeline::{update, Edit, Review},
        config,
        locale::{Language, Preferences, PREFS},
    };
    use serde_json::json;

    #[test]
    fn comparison_translates_stored_choices_when_the_review_is_displayed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let saved = update(root, Edit::Save("My desk".into(), None))
            .unwrap()
            .history
            .points
            .remove(0);
        for (file, settings) in [
            (
                "taskbar",
                json!({
                    "visibility": "dodge", "session": true, "keyboard": true, "trash": true,
                    "hours24": true, "animate": false, "bar_style": {"labels": true, "gap": 6}
                }),
            ),
            (
                "wallpaper",
                json!({"playback":{"smooth": true, "fit": "contain", "fps": 0}}),
            ),
            ("accessibility", json!({"size":"larger"})),
            ("launcher", json!({"group_by":"category"})),
            ("language", json!({"language":"spanish"})),
        ] {
            config::write(&root.join(format!("{file}.json")), &settings).unwrap();
        }
        // Reviews can be prepared by a worker with English defaults. Only
        // their fixed interface labels should change on the UI thread.
        let review = Review::read(root, saved).unwrap();
        let previous = PREFS.replace(Preferences {
            language: Language::Spanish,
            ..Preferences::default()
        });
        let translated: Vec<_> = review
            .changes
            .iter()
            .map(|c| (c.id.as_str(), c.label(), c.values()))
            .collect();
        PREFS.set(previous);
        assert_eq!(review.point.name, "My desk");
        for (id, label, value) in [
            (
                "taskbar:visibility",
                "Visibilidad",
                "Ocultar cuando esté cubierto",
            ),
            ("taskbar:session", "Sesión y energía", "Activada"),
            ("taskbar:keyboard", "Atajos de teclado", "Activada"),
            ("taskbar:trash", "Papelera", "Activada"),
            ("taskbar:hours24", "Reloj de 24 horas", "24 horas"),
            (
                "taskbar:animate",
                "Animación de deslizamiento (versión anterior)",
                "Desactivada",
            ),
            (
                "taskbar:bar_style.labels",
                "Barra de tareas · Mostrar etiquetas",
                "Activada",
            ),
            (
                "taskbar:bar_style.gap",
                "Barra de tareas · Margen del borde",
                "6 px",
            ),
            (
                "wallpaper:playback.smooth",
                "Suavizar el movimiento entre fotogramas",
                "Activada",
            ),
            ("wallpaper:playback.fit", "Ajuste del fondo", "Ajustar"),
            (
                "wallpaper:playback.fps",
                "Frecuencia de fotogramas",
                "Sincronizar con la pantalla",
            ),
            ("accessibility:size", "Tamaño del texto", "125%"),
            ("launcher:group_by", "Agrupar por", "Categorías"),
            ("language:language", "Idioma de la interfaz", "Español"),
        ] {
            let (_, title, values) = translated.iter().find(|p| p.0 == id).unwrap();
            assert_eq!(title, label, "{id}");
            assert_eq!(*values, format!("{value}  →  Por defecto"), "{id}");
        }
    }
}
