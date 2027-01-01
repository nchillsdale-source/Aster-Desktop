//! Plain text shared by the desktop and its file and command reviews.
//! Keep ordinary right-to-left writing and joiners in user filenames.

/// Labels and typed names share one rule for control characters and
/// directional overrides. File operations always keep the original bytes.
pub(crate) fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(crate) fn clean(value: &str) -> String {
    if !value.chars().any(invisible) {
        return value.to_owned();
    }
    value
        .chars()
        .map(|c| if invisible(c) { '�' } else { c })
        .collect()
}

/// A clipped preview must never hide the direction of surrounding text.
/// Only the presentation changes. Preserve the original value for copying.
pub(crate) fn preview(value: &str, limit: usize) -> String {
    value
        .chars()
        .take(limit)
        .map(|c| if invisible(c) { ' ' } else { c })
        .collect()
}

/// Device and app labels also exclude zero-width formatting from external
/// sources. Keep the caller's bound so nearby devices cannot inflate a row.
pub(crate) fn external_label(value: &str, limit: usize) -> String {
    let label: String = value
        .chars()
        .take(limit)
        .map(|c| {
            if invisible(c) || matches!(c, '\u{200b}'..='\u{200d}' | '\u{feff}') {
                '�'
            } else {
                c
            }
        })
        .collect();
    if label.trim().len() == label.len() {
        label
    } else {
        label.trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_filenames_and_clipped_previews_keep_the_original_direction() {
        let filename = "عائلة 👪 👩\u{200d}💻\u{202e}gpj.exe";
        assert_eq!(clean(filename), "عائلة 👪 👩\u{200d}💻�gpj.exe");
        assert_eq!(preview("é\n\u{2067}abc", 4), "é  a");
        assert_eq!(external_label("  é\u{200b}\u{202a}ok ", 6), "é��o");
    }
}
