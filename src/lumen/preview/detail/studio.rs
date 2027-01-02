//! Defaults for Print Screen, also used by the local report image editor.
//! Neither this file nor the review persists a screenshot or extracted text.
mod ocr;
use super::*;
use crate::{config, ui::preferences::group};
pub(super) use ocr::recognize;
use serde::{Deserialize, Serialize};

const KEY: &str = "studio-images";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Language {
    English,
    Spanish,
    Both,
    #[default]
    #[serde(other)]
    Desktop,
}

impl Language {
    const CHOICES: [(Self, &'static str); 4] = [
        (Self::Desktop, "Aster language"),
        (Self::English, "English"),
        (Self::Spanish, "Spanish"),
        (Self::Both, "English + Spanish"),
    ];

    /// Resolve the profile on the GTK thread, before starting the worker.
    pub(super) fn resolved(self) -> Self {
        match self {
            Self::Desktop if crate::locale::spanish() => Self::Spanish,
            Self::Desktop => Self::English,
            language => language,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Spanish => "spa",
            Self::Both => "eng+spa",
            Self::English | Self::Desktop => "eng",
        }
    }

    pub(super) fn combo(self, id: &str) -> gtk::ComboBoxText {
        choices(&Self::CHOICES, self, id, "Text Language")
    }

    pub(super) fn selected(combo: &gtk::ComboBoxText) -> Self {
        selection(&Self::CHOICES, combo)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Highlight {
    Green,
    Cyan,
    Pink,
    #[default]
    #[serde(other)]
    Yellow,
}

impl Highlight {
    const CHOICES: [(Self, &'static str); 4] = [
        (Self::Yellow, "Yellow"),
        (Self::Green, "Green"),
        (Self::Cyan, "Cyan"),
        (Self::Pink, "Pink"),
    ];

    pub(super) fn channels(self) -> [f64; 3] {
        let rgb = match self {
            Self::Yellow => [255, 221, 32],
            Self::Green => [76, 221, 114],
            Self::Cyan => [67, 215, 255],
            Self::Pink => [255, 95, 176],
        };
        rgb.map(|v| f64::from(v) / 255.)
    }

    pub(super) fn combo(self, id: &str) -> gtk::ComboBoxText {
        choices(&Self::CHOICES, self, id, "Highlight Color")
    }

    pub(super) fn selected(combo: &gtk::ComboBoxText) -> Self {
        selection(&Self::CHOICES, combo)
    }
}

fn choices<T: Copy + PartialEq>(
    choices: &[(T, &str)],
    selected: T,
    id: &str,
    label: &str,
) -> gtk::ComboBoxText {
    let combo = gtk::ComboBoxText::new();
    combo.set_widget_name(id);
    ui::accessible_name(&combo, tr(label));
    ui::preferences::scroll_page_first(&combo);
    combo.set_tooltip_text(Some(tr(label)));
    for (i, &(item, name)) in choices.iter().enumerate() {
        combo.append_text(tr(name));
        if item == selected {
            combo.set_active(Some(i as u32));
        }
    }
    combo
}

fn selection<T: Copy + Default>(choices: &[(T, &str)], combo: &gtk::ComboBoxText) -> T {
    combo
        .active()
        .and_then(|i| choices.get(i as usize))
        .map(|&(v, _)| v)
        .unwrap_or_default()
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Options {
    pub language: Language,
    pub highlight: Highlight,
}

impl Options {
    pub(super) fn load() -> Self {
        config::load(KEY)
    }
}

pub(crate) fn screenshot_preferences() -> gtk::Widget {
    let card = group(tr("Screenshot Review"));
    card.set_widget_name("studio-image-preferences");
    card.add(&ui::paragraph(tr("Press Print and take a screenshot. Highlight draws attention to text. Redact covers private details with solid black in the saved or copied image."),"pref-help"));
    let initial = Options::load();
    let color = initial.highlight.combo("studio-highlight-default");
    let language = initial.language.combo("studio-language-default");
    let sizes = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    for (label, combo) in [("Highlight Color", &color), ("Text Language", &language)] {
        let row = ui::hbox(12);
        let title = ui::paragraph(tr(label), "pref-value");
        title.set_mnemonic_widget(Some(combo));
        sizes.add_widget(combo);
        row.pack_start(&title, true, true, 0);
        row.add(combo);
        card.add(&row);
    }
    card.add(&ui::paragraph(tr("Extract Text uses offline OCR. Select a block of text, review the result and copy only what you need. Changes in the editor apply to one image."), "pref-help"));
    let error = ui::paragraph(
        tr("Could not save capture settings. Previous values restored."),
        "pref-help",
    );
    error.set_no_show_all(true);
    if let Some(info) = error.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    card.add(&error);
    let saved = Rc::new(Cell::new(initial));
    for combo in [&color, &language] {
        combo.connect_changed(glib::clone!(@weak color, @weak language, @weak error, @strong saved => move |_| {
            let next = Options {
                highlight: Highlight::selected(&color),
                language: Language::selected(&language),
            };
            let previous = saved.get();
            if previous == next { return; }
            if config::save(KEY, &next).is_ok() {
                saved.set(next);
                error.hide();
            } else {
                // Only one combo changed. Restoring it synchronously signals
                // the old value, which is already the saved state.
                color.set_active(Highlight::CHOICES.iter().position(|(v,_)| *v == previous.highlight).map(|i|i as u32));
                language.set_active(Language::CHOICES.iter().position(|(v,_)| *v == previous.language).map(|i|i as u32));
                error.show();
            }
        }));
    }
    card.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_profiles_and_unknown_values_have_safe_defaults() {
        let unknown: Options =
            serde_json::from_str(r#"{"highlight":"purple","language":"custom/path"}"#).unwrap();
        assert_eq!(unknown, Options::default());
        let changed = Options {
            language: Language::Both,
            highlight: Highlight::Green,
        };
        let json = serde_json::to_string(&changed).unwrap();
        assert_eq!(serde_json::from_str::<Options>(&json).unwrap(), changed);
        assert_eq!(changed.language.code(), "eng+spa");
        assert_eq!(changed.highlight.channels()[1], 221. / 255.);
    }
}
