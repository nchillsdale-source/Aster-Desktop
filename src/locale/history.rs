//! Spanish strings for the live resource history.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Range" => "Período",
        "Graph time range" => "Período de los gráficos",
        "Pause" => "Pausar",
        "Resume" => "Reanudar",
        "Clear" => "Borrar",
        "Clear all readings?" => "¿Borrar todos los datos?",
        "Keep recording when History is closed" => "Seguir registrando datos al cerrar el historial",
        "Only for this session. Pause stops sampling in every view." => "Solo durante esta sesión. Pausar detiene el registro en todas las vistas.",
        "Collecting the first reading…" => "Obteniendo la primera lectura…",
        "Recording paused. Resume to collect readings." => "Registro en pausa. Reanuda para obtener datos.",
        "Graphics card for history" => "Tarjeta gráfica del historial",
        "GPU readings unavailable" => "Datos de GPU no disponibles",
        "Up to one hour in memory. CPU and RAM update every 2 seconds, sensors every 6 seconds. Gaps mark missing readings." => "Se conserva hasta una hora en memoria. La CPU y la RAM se actualizan cada 2 segundos y los sensores cada 6 segundos. Los espacios en blanco indican que faltan datos.",
        "Inspect readings with the pointer or arrow keys. Home selects the first reading. End returns to the latest." => "Consulta las lecturas con el puntero o las flechas. Inicio selecciona la primera lectura y Fin vuelve a la última.",
        "Avg {avg} · Peak {max}" => "Media {avg} · Pico {max}",
        "Reading at {time}" => "Lectura a las {time}",
        "CPU usage" => "Uso de CPU",
        "GPU usage" => "Uso de GPU",
        "CPU temperature (Tctl)" => "Temperatura de la CPU (Tctl)",
        "CPU temperature (package)" => "Temperatura de la CPU (encapsulado)",
        "CPU temperature (die)" => "Temperatura de la CPU (chip)",
        "CPU temperature (hottest core)" => "Temperatura de la CPU (núcleo más caliente)",
        _ => text,
    }
}
