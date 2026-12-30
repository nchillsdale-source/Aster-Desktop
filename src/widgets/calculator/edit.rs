//! GTK reports editable positions in Unicode characters. Insert at the
//! caret or replace the selection, including after ×, ÷, π and −.
use super::engine::LIMIT;

pub(super) fn close(text: &str) -> String {
    let mut depth = 0i32;
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if !(0..=40).contains(&depth) {
            return text.into();
        }
    }
    let mut closed = text.trim().to_owned();
    closed.extend(std::iter::repeat_n(')', depth as usize));
    closed
}

fn operand(chars: &[char], end: usize) -> usize {
    let mut i = end;
    while i > 0 && matches!(chars[i - 1], '%' | '!' | '²' | '³') {
        i -= 1;
    }
    if i == 0 {
        return end;
    }
    if chars[i - 1] == ')' {
        let mut depth = 1;
        i -= 1;
        while i > 0 {
            i -= 1;
            match chars[i] {
                ')' => depth += 1,
                '(' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
        while i > 0 && chars[i - 1].is_ascii_alphabetic() {
            i -= 1;
        }
    } else if chars[i - 1].is_ascii_alphabetic() || chars[i - 1] == 'π' {
        while i > 0 && (chars[i - 1].is_ascii_alphabetic() || chars[i - 1] == 'π') {
            i -= 1;
        }
    } else {
        while i > 0 && matches!(chars[i - 1], '0'..='9' | '.' | ',') {
            i -= 1;
        }
        let exp = i - usize::from(i > 0 && matches!(chars[i - 1], '+' | '-' | '−'));
        if exp >= 2 && matches!(chars[exp - 1], 'e' | 'E') && chars[exp - 2].is_ascii_digit() {
            i = exp - 1;
            while i > 0 && matches!(chars[i - 1], '0'..='9' | '.' | ',') {
                i -= 1;
            }
        }
    }
    i
}

fn unary_minus(text: &[char]) -> bool {
    let Some(('-' | '−', before)) = text.split_last() else {
        return false;
    };
    matches!(
        before.iter().rev().find(|c| !c.is_whitespace()),
        None | Some('(' | '^' | '+' | '-' | '−' | '×' | '*' | '÷' | '/')
    )
}

fn negate(chars: &[char], start: &mut usize, end: usize, selected: bool) -> String {
    let input = &chars[*start..end];
    let arg: String = input.iter().collect();
    if selected {
        // Negate the entire selection, even if it is a sum or difference.
        return format!("(-({arg}))");
    }
    if unary_minus(&chars[..*start]) {
        *start -= 1;
        return arg;
    }
    if input.is_empty() {
        return "-".into();
    }
    // Unwrap only a negated single operand. (-2+3) is not -(2+3).
    if let ['(', '-', inner @ .., ')'] = input {
        if !inner.is_empty() && operand(inner, inner.len()) == 0 {
            return inner.iter().collect();
        }
    }
    format!("(-{arg})")
}

fn number_or_name(c: char) -> bool {
    // An ASCII x is a multiplication sign in the expression language.
    matches!(c.to_ascii_lowercase(), '0'..='9' | '.' | ',' | 'π' | 'a'..='w' | 'y'..='z')
}

fn ends_value(c: char) -> bool {
    number_or_name(c) || matches!(c, ')' | '!' | '%' | '²' | '³')
}

pub(super) fn edit(
    text: &str,
    selection: (i32, i32),
    key: &str,
    recalled: Option<f64>,
) -> Option<(String, i32)> {
    let mut chars: Vec<_> = text.chars().collect();
    let clamp = |p: i32| (p.max(0) as usize).min(chars.len());
    let mut start = clamp(selection.0.min(selection.1));
    let end = clamp(selection.0.max(selection.1));
    let selected = start != end;
    let previous = chars[..start]
        .iter()
        .rev()
        .copied()
        .find(|c| !c.is_whitespace());
    let part = match key {
        "⌫" => {
            if start == end {
                start = start.saturating_sub(1);
            }
            String::new()
        }
        "Ans" | "MR" => {
            // A recalled number is a complete operand. Appending 7 to
            // the input 3 should never silently turn that input into 37.
            let mut value = literal(recalled?);
            if previous.is_some_and(ends_value) {
                value.insert(0, '×');
            }
            let next = chars[end..].iter().copied().find(|c| !c.is_whitespace());
            if next.is_some_and(|c| number_or_name(c) || matches!(c, '(' | '√')) {
                value.push('×');
            }
            value
        }
        "±" => {
            if !selected {
                start = operand(&chars, end);
            }
            negate(&chars, &mut start, end, selected)
        }
        // Keep the constant key distinct from an exponent typed as 2e+3.
        "e" | "π" if previous.is_some_and(ends_value) => {
            format!("×{key}")
        }
        "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
            if matches!(previous, Some('π' | 'e' | ')' | '!' | '²' | '³' | '%')) =>
        {
            format!("×{key}")
        }
        "√" | "∛" | "1/x" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "log" | "ln"
        | "exp" | "abs" | "10ˣ" => {
            if start == end {
                start = operand(&chars, end);
            }
            let name = match key {
                "√" => "sqrt",
                "∛" => "cbrt",
                "1/x" => "inv",
                "10ˣ" => "10^",
                _ => key,
            };
            let arg: String = chars[start..end].iter().collect();
            if key == "10ˣ" && !arg.is_empty() {
                // This key applies a complete function to the operand.
                // A following square or minus must act on the whole power.
                format!("(10^({arg}))")
            } else if arg.is_empty() {
                format!("{name}(")
            } else {
                format!("{name}({arg})")
            }
        }
        "x²" | "x³" | "xʸ" | "n!" | "%" => {
            let op = match key {
                "x²" => "²",
                "x³" => "³",
                "xʸ" => "^",
                "n!" => "!",
                _ => "%",
            };
            // Consecutive function keys apply to the previous result.
            // Write (2³)³ so the expression cannot be read as 2^33.
            if !selected
                && matches!(
                    (chars[..end].last(), op),
                    (Some('²' | '³'), "²" | "³") | (Some('!'), "!")
                )
            {
                start = operand(&chars, end);
            }
            if start < end {
                let arg: String = chars[start..end].iter().collect();
                format!("({arg}){op}")
            } else {
                op.into()
            }
        }
        "." if start == 0
            || matches!(
                chars[start - 1],
                '(' | '^' | '+' | '-' | '−' | '×' | '*' | '÷' | '/'
            ) =>
        {
            "0.".into()
        }
        _ => key.into(),
    };
    let caret = start + part.chars().count();
    if caret + chars.len() - end > LIMIT as usize {
        return None;
    }
    chars.splice(start..end, part.chars());
    Some((chars.into_iter().collect(), caret as i32))
}

pub(super) fn literal(value: f64) -> String {
    // The display rounds to fit the card. A value inserted into another
    // calculation must round-trip, including very small exponents.
    let number = if value == 0. {
        "0".into()
    } else if (1e-8..1e15).contains(&value.abs()) {
        value.to_string()
    } else {
        format!("{value:e}")
    };
    if value < 0. {
        format!("({number})")
    } else {
        number
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operations_respect_the_selection_and_binary_minus() {
        use super::super::engine::evaluate;
        for (key, result) in [
            ("±", -5.),
            ("x²", 25.),
            ("x³", 125.),
            ("n!", 120.),
            ("%", 0.05),
        ] {
            let (s, _) = edit("2+3", (3, 0), key, None).unwrap();
            assert_eq!(evaluate(&s, false, None), Ok(result), "{s}");
        }
        let end = |s: &str, k: &str| edit(s, (999, 999), k, None).unwrap().0;
        assert_eq!(end("7−", "±"), "7−-");
        assert_eq!(end("7−-", "±"), "7−");
        assert_eq!(evaluate(&end("(-2+3)", "±"), false, None), Ok(-1.));
        assert_eq!(end("2", "e"), "2×e");
        assert_eq!(end("π", "2"), "π×2");
        assert_eq!(evaluate("2e+3", false, None), Ok(2_000.));
    }
    #[test]
    fn recall_and_keypad_functions_are_whole_operands() {
        use super::super::engine::evaluate;
        let end = |s: &str, k: &str| edit(s, (999, 999), k, Some(7.)).unwrap().0;
        for (s, keys, expected) in [
            ("2", ["x³", "x³"], 512.),
            ("2", ["x³", "4"], 32.),
            ("4", ["x³", "√"], 8.),
            ("3", ["10ˣ", "x²"], 1e6),
            ("2", ["10ˣ", "±"], -100.),
            ("3", ["Ans", "x²"], 147.),
            ("2+", ["MR", "x³"], 345.),
        ] {
            let expression = keys.into_iter().fold(s.to_owned(), |s, key| end(&s, key));
            assert_eq!(
                evaluate(&expression, false, None),
                Ok(expected),
                "{expression}"
            );
        }
        assert_eq!(end("π", "MR"), "π×7");
        assert_eq!(end("2³", "x³"), "(2³)³");
        assert_eq!(end("3×4²", "x³"), "3×(4²)³");
        assert_eq!(end("3!", "n!"), "(3!)!");
        assert_eq!(end("2+ ", "Ans"), "2+ 7");
        assert_eq!(edit("27", (1, 1), "MR", Some(4.)).unwrap().0, "2×4×7");
        assert_eq!(edit("2+3", (2, 3), "Ans", Some(-2.)).unwrap().0, "2+(-2)");
    }

    #[test]
    fn chained_answers_keep_full_precision_and_sign() {
        use super::super::engine::evaluate;
        for n in [1. / 3., -2. / 7., 1e-308, f64::MAX, -0.] {
            let text = literal(n);
            assert!(text.len() < 30);
            assert_eq!(evaluate(&text, false, None), Ok(n));
        }
        assert_eq!(
            evaluate(&format!("{}×3", literal(1. / 3.)), false, None),
            Ok(1.)
        );
        assert_eq!(
            evaluate(&format!("{}^2", literal(-2.)), false, None),
            Ok(4.)
        );
    }

    #[test]
    fn caret_unicode_and_wrapping() {
        let end = |s: &str, k: &str| edit(s, (999, 999), k, None).unwrap().0;
        assert_eq!(end("3×π", "⌫"), "3×");
        assert_eq!(end("2+9", "√"), "2+sqrt(9)");
        assert_eq!(end("2+sqrt(9)", "sin"), "2+sin(sqrt(9))");
        assert_eq!(end("2+1e-2", "±"), "2+(-1e-2)");
        assert_eq!(end("2+(-1e-2)", "±"), "2+1e-2");
        assert_eq!(end("", "±"), "-");
        assert_eq!(end("-4", "±"), "4");
        assert_eq!(end("9+", "."), "9+0.");
        assert_eq!(close("sin(30+sqrt(9"), "sin(30+sqrt(9))");
        assert_eq!(
            edit("3×π+2", (2, 3), "Ans", Some(-3.0)),
            Some(("3×(-3)+2".into(), 6))
        );
    }
}
