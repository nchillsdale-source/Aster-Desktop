//! Lumen's direct archive extraction prompt.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Extract…" => "Extraer…",
        "Extract Archive" => "Extraer archivo comprimido",
        "Extract" => "Extraer",
        "Existing files and folders stay untouched." => {
            "Se conservarán los archivos y carpetas existentes."
        }
        _ => text,
    }
}
