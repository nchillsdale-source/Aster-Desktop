//! Find token boundaries for the wallpaper player's CSS subset. Split only
//! at the requested nesting level so a comma inside a color function stays
//! part of that value. Strings and attribute selectors can also contain
//! delimiters. Scan iteratively with a depth limit to bound stack use.

use super::Result;
use std::borrow::Cow;

pub(super) fn comments(css: &str) -> Result<Cow<'_, str>> {
    if !css.contains("/*") {
        return Ok(Cow::Borrowed(css));
    }
    let mut clean = String::with_capacity(css.len());
    let mut quote = None;
    let mut chars = css.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' && quote.is_none() && chars.peek() == Some(&'*') {
            chars.next();
            loop {
                match chars.next() {
                    Some('*') if chars.peek() == Some(&'/') => break,
                    Some(_) => (),
                    None => return Err("Unclosed CSS comment".into()),
                }
            }
            chars.next();
            clean.push(' ');
        } else {
            clean.push(c);
            if c == '\\' {
                if let Some(escaped) = chars.next() {
                    clean.push(escaped);
                }
            } else if quote == Some(c) {
                quote = None;
            } else if quote.is_none() && matches!(c, '"' | '\'') {
                quote = Some(c);
            }
        }
    }
    Ok(Cow::Owned(clean))
}

/// With '}' as the separator, retain each complete block including its brace.
/// With ' ', accept all CSS whitespace. Empty entries are common after a final
/// semicolon and are harmless.
pub(super) fn split(text: &str, separator: char) -> Result<Vec<&str>> {
    let mut stack = Vec::new();
    let mut quote = None;
    let mut start = 0;
    let mut pieces = Vec::new();
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            chars.next();
            continue;
        }
        if let Some(end) = quote {
            if c == end {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' => stack.push(')'),
            '[' => stack.push(']'),
            '{' => stack.push('}'),
            ')' | ']' | '}' if stack.pop() != Some(c) => {
                return Err("Mismatched brackets in SVG CSS".into());
            }
            _ => (),
        }
        if stack.len() > 16 || pieces.len() > 2048 {
            return Err("The SVG stylesheet is too complex".into());
        }
        if stack.is_empty() && (c == separator || (separator == ' ' && c.is_ascii_whitespace())) {
            let end = if c == '}' { i + 1 } else { i };
            let piece = text[start..end].trim();
            if !piece.is_empty() {
                pieces.push(piece);
            }
            start = i + 1;
        }
    }
    if !stack.is_empty() || quote.is_some() {
        return Err("Unclosed string or block in SVG CSS".into());
    }
    let last = text[start..].trim();
    if !last.is_empty() {
        pieces.push(last);
    }
    Ok(pieces)
}

pub(super) fn block(text: &str) -> Result<(&str, &str)> {
    let (head, body) = text
        .strip_suffix('}')
        .and_then(|s| s.split_once('{'))
        .ok_or("Expected a CSS rule with braces")?;
    Ok((head.trim(), body.trim()))
}

pub(super) fn identifier(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

pub(super) fn number(text: &str) -> Result<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && n.abs() <= 1e9)
        .ok_or_else(|| "Expected a finite number in an SVG animation".into())
}
