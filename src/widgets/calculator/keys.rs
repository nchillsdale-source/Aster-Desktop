use super::{key, Pad};
use gtk::prelude::*;
use std::rc::Rc;

const BASIC: [[&str; 5]; 5] = [
    ["AC", "(", ")", "%", "⌫"],
    ["7", "8", "9", "÷", "√"],
    ["4", "5", "6", "×", "x²"],
    ["1", "2", "3", "−", "Ans"],
    ["±", "0", ".", "+", "="],
];

fn description(value: &str) -> &str {
    match value {
        "AC" => "Clear calculation",
        "(" => "Open parenthesis",
        ")" => "Close parenthesis",
        "⌫" => "Backspace",
        "±" => "Change sign",
        "." => "Decimal point",
        "÷" => "Divide",
        "×" => "Multiply",
        "+" => "Plus",
        "−" => "Subtract",
        "=" => "Equals",
        "%" => "Percent",
        "√" => "Square root",
        "∛" => "Cube root",
        "x²" => "Square",
        "x³" => "Cube",
        "Ans" => "Previous answer",
        "1/x" => "Reciprocal",
        "2nd" => "Alternate functions",
        "xʸ" => "Raise to a power",
        "n!" => "Factorial",
        "log" => "Base 10 logarithm",
        "ln" => "Natural logarithm",
        "exp" => "Exponential",
        "10ˣ" => "Ten to a power",
        "abs" => "Absolute value",
        "sin" => "Sine",
        "cos" => "Cosine",
        "tan" => "Tangent",
        "asin" => "Inverse sine",
        "acos" => "Inverse cosine",
        "atan" => "Inverse tangent",
        "π" => "Pi",
        "e" => "Euler’s number",
        other => other,
    }
}

impl Pad {
    pub(super) fn keys(self: &Rc<Self>, scientific: bool, alternate: bool) -> gtk::Grid {
        let grid = gtk::Grid::new();
        grid.set_row_homogeneous(true);
        grid.set_column_homogeneous(true);
        grid.set_row_spacing(4);
        grid.set_column_spacing(4);
        let add = |col: i32, row: i32, value: &'static str| {
            // The default Fedora sans fonts do not all cover these symbols.
            // Fixed artwork also preserves the accessible, translated name.
            let b = if matches!(value, "⌫" | "∛") {
                let b = key("", description(value));
                let icon = if value == "⌫" {
                    "aster-backspace"
                } else {
                    "aster-cube-root"
                };
                b.set_always_show_image(true);
                b.set_image(Some(&crate::ui::icon(icon, 18)));
                b
            } else {
                key(value, description(value))
            };
            let class = match value {
                "=" => "calc-equals",
                "AC" | "⌫" => "calc-clear",
                "÷" | "×" | "−" | "+" => "calc-op",
                "2nd" if alternate => "calc-active",
                _ if matches!(value.as_bytes(), [b'0'..=b'9'] | [b'.']) => "calc-number",
                _ => "calc-function",
            };
            if let Some(label) = b.child().and_downcast::<gtk::Label>() {
                label.set_ellipsize(pango::EllipsizeMode::End);
                label.set_width_chars(1);
            }
            b.style_context().add_class(class);
            b.connect_clicked(glib::clone!(@weak self as pad => move |_| pad.press(value)));
            grid.attach(&b, col, row, 1, 1);
        };
        let offset = i32::from(scientific);
        if scientific {
            let top = if alternate {
                ["2nd", "asin", "acos", "atan", "10ˣ", "exp"]
            } else {
                ["2nd", "sin", "cos", "tan", "log", "ln"]
            };
            for (i, item) in top.into_iter().enumerate() {
                add(i as i32, 0, item);
            }
            for (i, item) in ["π", "e", "xʸ", "n!", if alternate { "abs" } else { "1/x" }]
                .into_iter()
                .enumerate()
            {
                add(0, i as i32 + 1, item);
            }
        }
        for (y, row) in BASIC.iter().enumerate() {
            for (x, &value) in row.iter().enumerate() {
                let value = match (value, alternate) {
                    ("√", true) => "∛",
                    ("x²", true) => "x³",
                    _ => value,
                };
                add(x as i32 + offset, y as i32 + offset, value);
            }
        }
        grid
    }
}
