//! Small, bounded expression language for the calculator. All input,
//! including paste and history, goes through this parser. No shell, file
//! access, arbitrary evaluation or implicit calls to external programs.
use std::f64::consts::{E, PI, TAU};

pub(super) const LIMIT: i32 = 256;
const DEPTH: usize = 40;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Error {
    Incomplete,
    Syntax,
    Zero,
    Domain,
    Range,
    Complexity,
    NoAnswer,
}

type Result<T> = std::result::Result<T, Error>;

fn finite(n: f64) -> Result<f64> {
    if n.is_nan() {
        Err(Error::Domain)
    } else if !n.is_finite() {
        Err(Error::Range)
    } else {
        Ok(n)
    }
}

/// Prefer ordinary notation for everyday quantities. Leave enough room
/// for an exponent, suppress negative zero and trim only fractional zeros.
pub(super) fn display(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    if n.fract() == 0. && n.abs() <= (1u64 << 53) as f64 {
        return n.to_string();
    }
    let numeric = |s: &str| {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            s.to_owned()
        }
    };
    if !(1e-8..1e15).contains(&n.abs()) {
        let value = format!("{n:.14e}");
        if let Some((m, e)) = value.split_once('e') {
            return format!("{}e{e}", numeric(m));
        }
    }
    let places = (14 - n.abs().log10().floor() as i32).max(0) as usize;
    numeric(&format!("{n:.places$}"))
}

// Work on short base-ten amounts before rounding the result once. For
// example, 0.29 × 100 should be an integer even when followed by !.
// A full-precision intermediate such as 1/3 must stay binary instead of
// turning into the exact decimal 0.3333333333333333 on the next key.
fn parts(n: f64) -> Option<(i128, u32)> {
    if !(1e-15..1e15).contains(&n.abs()) {
        return None;
    }
    let decimal = n.to_string();
    let scale = decimal.split_once('.').map_or(0, |(_, r)| r.len() as u32);
    let digits: i128 = decimal.replace('.', "").parse().ok()?;
    (scale <= 18 && digits.abs() < 1_000_000_000_000_000).then_some((digits, scale))
}

fn aligned(a: f64, b: f64) -> Option<(i128, i128, u32)> {
    let (x, i) = parts(a)?;
    let (y, j) = parts(b)?;
    let scale = i.max(j);
    // Each operand has at most 15 digits and 18 places to shift.
    Some((x * 10i128.pow(scale - i), y * 10i128.pow(scale - j), scale))
}

fn decimal(digits: i128, scale: u32) -> f64 {
    if scale == 0 {
        return digits as f64;
    }
    // Parsing the scaled number avoids separately rounding the integer
    // and its divisor before the division.
    format!("{digits}e-{scale}")
        .parse()
        .expect("decimal number")
}

pub(super) fn sum(a: f64, b: f64) -> f64 {
    aligned(a, b).map_or_else(|| a + b, |(x, y, scale)| decimal(x + y, scale))
}

// A non-zero product, quotient or power can underflow to zero. Reporting
// a range error keeps that zero out of history and subsequent calculations.
fn magnitude(n: f64, exact_zero: bool) -> Result<f64> {
    if n == 0. && !exact_zero {
        Err(Error::Range)
    } else {
        finite(n)
    }
}

fn product(a: f64, b: f64) -> Result<f64> {
    match (parts(a), parts(b)) {
        (Some((x, i)), Some((y, j))) => Ok(decimal(x * y, i + j)),
        _ => magnitude(a * b, a == 0. || b == 0.),
    }
}

fn quotient(a: f64, b: f64) -> Result<f64> {
    if b == 0. {
        return Err(Error::Zero);
    }
    if let Some((x, y, _)) = aligned(a, b) {
        if x.abs().max(y.abs()) <= 1 << 53 {
            return Ok(x as f64 / y as f64);
        }
    }
    magnitude(a / b, a == 0.)
}

fn power(base: f64, exponent: f64) -> Result<f64> {
    match exponent {
        _ if base == 0. && exponent < 0. => Err(Error::Zero),
        2. => product(base, base),
        3. => product(product(base, base)?, base),
        _ => magnitude(base.powf(exponent), base == 0.),
    }
}

#[derive(Clone, Copy)]
struct Value {
    n: f64,
    // A percentage immediately following + or − is relative to the
    // amount on its left. In products and powers it is a fraction.
    percent: bool,
}

impl Value {
    fn new(n: f64) -> Result<Self> {
        Ok(Self {
            n: finite(n)?,
            percent: false,
        })
    }
}

struct Parser<'a> {
    rest: &'a str,
    radians: bool,
    answer: Option<f64>,
}

pub(super) fn evaluate(text: &str, radians: bool, answer: Option<f64>) -> Result<f64> {
    if text.chars().count() > LIMIT as usize {
        return Err(Error::Complexity);
    }
    let normal: String = text
        .chars()
        .map(|c| match c {
            '×' | '·' | '⋅' => '*',
            '÷' => '/',
            '−' => '-',
            ',' => '.',
            _ => c.to_ascii_lowercase(),
        })
        .collect();
    let mut p = Parser {
        rest: normal.trim(),
        radians,
        answer,
    };
    let result = p.expression(0, 0)?;
    if !p.rest.trim().is_empty() {
        return Err(Error::Syntax);
    }
    Ok(result.n)
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    fn consume(&mut self, c: char) {
        self.rest = &self.rest[c.len_utf8()..];
    }

    fn number(&mut self) -> Result<f64> {
        let input = self.rest;
        let mut digits = input.bytes().take_while(u8::is_ascii_digit).count();
        if input[digits..].starts_with('.') {
            digits += 1;
            digits += input[digits..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
        }
        if &input[..digits] == "." {
            return Err(Error::Incomplete);
        }
        // An e followed by an exponent differs from Euler's constant.
        if let Some(tail) = input[digits..].strip_prefix('e') {
            let sign = usize::from(tail.starts_with(['+', '-']));
            let exp = tail[sign..].bytes().take_while(u8::is_ascii_digit).count();
            if exp != 0 {
                digits += 1 + sign + exp;
            } else if sign != 0 {
                return Err(Error::Incomplete);
            }
        }
        let (token, rest) = input.split_at(digits);
        self.rest = rest;
        let n = token.parse::<f64>().map_err(|_| Error::Syntax)?;
        if n == 0.
            && token
                .split('e')
                .next()
                .is_some_and(|t| t.contains(['1', '2', '3', '4', '5', '6', '7', '8', '9']))
        {
            return Err(Error::Range);
        }
        finite(n)
    }

    fn group(&mut self, depth: usize) -> Result<Value> {
        if self.peek().is_none() {
            return Err(Error::Incomplete);
        }
        if !self.rest.starts_with('(') {
            return Err(Error::Syntax);
        }
        self.consume('(');
        let arg = self.expression(0, depth + 1)?;
        match self.peek() {
            Some(')') => {
                self.consume(')');
                Ok(arg)
            }
            None => Err(Error::Incomplete),
            _ => Err(Error::Syntax),
        }
    }

    fn atom(&mut self, depth: usize) -> Result<Value> {
        let first = self.peek().ok_or(Error::Incomplete)?;
        let n = match first {
            '-' | '+' => {
                self.consume(first);
                let mut item = self.expression(5, depth + 1)?;
                if first == '-' {
                    item.n = -item.n;
                }
                return Ok(item);
            }
            '(' => return self.group(depth),
            '0'..='9' | '.' => self.number()?,
            'π' => {
                self.consume(first);
                PI
            }
            '√' => {
                self.consume(first);
                self.expression(5, depth + 1)?.n.sqrt()
            }
            'a'..='z' => {
                let count = self
                    .rest
                    .bytes()
                    .take_while(u8::is_ascii_alphabetic)
                    .count();
                let (word, rest) = self.rest.split_at(count);
                self.rest = rest;
                match word {
                    "ans" => self.answer.ok_or(Error::NoAnswer)?,
                    "pi" => PI,
                    "e" => E,
                    _ => {
                        let arg = self.group(depth)?.n;
                        function(word, arg, self.radians)?
                    }
                }
            }
            _ => return Err(Error::Syntax),
        };
        Value::new(n)
    }

    // Binding powers implement right-associative powers, unary signs,
    // products, then sums. Limit nesting even for long chains of signs.
    fn expression(&mut self, min: u8, depth: usize) -> Result<Value> {
        if depth > DEPTH {
            return Err(Error::Complexity);
        }
        let mut a = self.atom(depth)?;
        while let Some(op) = self.peek() {
            let (left, right, implicit) = match op {
                '+' | '-' => (1, 2, false),
                '*' | '/' | 'x' => (3, 4, false),
                '(' | 'π' | '√' | 'a'..='w' | 'y'..='z' => (3, 4, true),
                '^' => (5, 5, false),
                '!' | '%' | '²' | '³' => (7, 8, false),
                _ => break,
            };
            if min > left {
                break;
            }
            if !implicit {
                self.consume(op);
            }
            match op {
                '!' => {
                    a = Value::new(factorial(a.n)?)?;
                    continue;
                }
                '²' | '³' => {
                    a = Value::new(power(a.n, if op == '²' { 2. } else { 3. })?)?;
                    continue;
                }
                '%' => {
                    a.n = quotient(a.n, 100.)?;
                    a.percent = true;
                    continue;
                }
                _ => {}
            }
            let b = self.expression(right, depth + 1)?;
            a = Value::new(match op {
                '+' | '-' => {
                    let part = if b.percent { product(a.n, b.n)? } else { b.n };
                    sum(a.n, if op == '+' { part } else { -part })
                }
                '/' => quotient(a.n, b.n)?,
                '^' => power(a.n, b.n)?,
                _ => product(a.n, b.n)?,
            })?;
        }
        Ok(a)
    }
}

fn factorial(n: f64) -> Result<f64> {
    if n < 0. || n.fract() != 0. {
        return Err(Error::Domain);
    }
    if n > 170. {
        return Err(Error::Range);
    }
    Ok((1..=n as u32).map(f64::from).product())
}

// Keep exact values exact when copied to memory or used in a new
// expression. Never snap nearby inputs to a landmark or a pole.
fn trig(name: &str, n: f64, radians: bool) -> Result<f64> {
    let degrees = if radians {
        (n % TAU).to_degrees().round()
    } else {
        n % 360.
    };
    if !radians || degrees.to_radians() == n % TAU {
        let sign = degrees.signum();
        match (name, degrees.abs()) {
            ("sin" | "tan", 0. | 180.) | ("cos", 90. | 270.) => return Ok(0.),
            ("tan", 90. | 270.) => return Err(Error::Domain),
            ("sin", 30. | 150.) => return Ok(sign * 0.5),
            ("sin", 210. | 330.) => return Ok(-sign * 0.5),
            ("cos", 60. | 300.) => return Ok(0.5),
            ("cos", 120. | 240.) => return Ok(-0.5),
            ("tan", 45. | 225.) => return Ok(sign),
            ("tan", 135. | 315.) => return Ok(-sign),
            _ => {}
        }
    }
    let angle = if radians { n } else { degrees.to_radians() };
    finite(match name {
        "sin" => angle.sin(),
        "cos" => angle.cos(),
        "tan" => angle.tan(),
        _ => return Err(Error::Syntax),
    })
}

fn function(name: &str, n: f64, radians: bool) -> Result<f64> {
    let inverse = |v: f64| if radians { v } else { v.to_degrees() };
    finite(match name {
        "sin" | "cos" | "tan" => return trig(name, n, radians),
        "asin" if n.abs() == 0.5 => n.signum() * if radians { PI / 6. } else { 30. },
        "acos" if n.abs() == 0.5 => {
            let degrees: f64 = if n > 0. { 60. } else { 120. };
            if radians {
                degrees.to_radians()
            } else {
                degrees
            }
        }
        "asin" => inverse(n.asin()),
        "acos" => inverse(n.acos()),
        "atan" => inverse(n.atan()),
        "sqrt" => n.sqrt(),
        "cbrt" => n.cbrt(),
        "abs" => n.abs(),
        "ln" | "log" if n <= 0. => return Err(Error::Domain),
        "ln" => n.ln(),
        "log" => n.log10(),
        "exp" => return magnitude(n.exp(), false),
        "inv" => return quotient(1., n),
        _ => return Err(Error::Syntax),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nonzero_scientific_results_do_not_silently_underflow() {
        for text in [
            "1e-300 * 1e-300",
            "1e-300 / 1e100",
            "10^-999",
            "1e-200²",
            "1e-323%",
            "exp(-1000)",
        ] {
            assert_eq!(evaluate(text, false, None), Err(Error::Range), "{text}");
        }
        for text in ["1e-300 × 0", "0 / 1e300", "0^2", "0%", "0³"] {
            assert_eq!(evaluate(text, false, None), Ok(0.), "{text}");
        }
        assert_eq!(evaluate("1e-300/1e8", false, None), Ok(1e-308));
    }

    #[test]
    fn decimal_arithmetic_and_precise_intermediates() {
        for (text, expected) in [
            ("0.1*3-0.3", 0.),
            ("(0.3/0.1)!", 6.),
            ("(0.29×100)!", factorial(29.).unwrap()),
            ("1/3×3", 1.),
            ("1/3 + 2/3", 1.),
            ("(0.3² - 0.09)", 0.),
            ("(0.1³ - 0.001)", 0.),
            ("(500-12.2%)*0.1", 43.9),
            ("1.5e-14 × 1e-10", 1.5e-24),
            ("-2/0.4", -5.),
            ("3+1e-16", 3.),
        ] {
            assert_eq!(evaluate(text, false, None), Ok(expected), "{text}");
        }
        assert_eq!(
            evaluate("3.000000000000001!", false, None),
            Err(Error::Domain)
        );
    }

    #[test]
    fn order_of_operations_and_everyday_percentages() {
        for (text, expected) in [
            ("2^3^2", 512.),
            ("-2^2", -4.),
            ("(-2)^2", 4.),
            ("2^-3", 0.125),
            ("1+2×3", 7.),
            ("(2+4)÷3", 2.),
            ("20% × 40", 8.),
            ("150 + 10%", 165.),
            ("200−15%", 170.),
            ("200 + 10% + 10%", 242.),
            ("0.1+0.2-0.3", 0.),
            ("2(3 + 4)", 14.),
            ("(1+2)(3+2)", 15.),
            ("ANS*3", 21.),
            ("0,125 + 3,25", 3.375),
            ("1e3+2E-2", 1000.02),
            ("5!+3²", 129.),
        ] {
            assert_eq!(evaluate(text, false, Some(7.)), Ok(expected), "{text}");
        }
    }

    #[test]
    fn exact_angles_remain_usable_in_chained_calculations() {
        for (text, radians, expected) in [
            ("sin(30)", false, 0.5),
            ("sin(-210)", false, 0.5),
            ("sin(510)", false, 0.5),
            ("sin(-330)", false, 0.5),
            ("cos(-240)", false, -0.5),
            ("cos(300)", false, 0.5),
            ("tan(225)", false, 1.),
            ("tan(-135)", false, 1.),
            ("asin(sin(-30))", false, -30.),
            ("acos(cos(120))", false, 120.),
            ("(sin(30)*6)!", false, 6.),
            ("sin(π/6)", true, 0.5),
            ("cos(-π/3)", true, 0.5),
            ("tan(π/4)", true, 1.),
        ] {
            assert_eq!(evaluate(text, radians, None), Ok(expected), "{text}");
        }
        assert_ne!(evaluate("sin(30.000001)", false, None), Ok(0.5));
        assert_ne!(evaluate("sin(0.52359877559)", true, None), Ok(0.5));
        assert!(evaluate("tan(π/2 - 1e-14)", true, None).unwrap() > 1e12);
    }

    #[test]
    fn scientific_angles_constants_and_domains() {
        assert_eq!(evaluate("sin(1e-16)", true, None), Ok(1e-16));
        assert_eq!(evaluate("1/sin(1e-16)", true, None), Ok(1e16));
        assert_eq!(evaluate("tan(-3π/2)", true, None), Err(Error::Domain));
        assert_eq!(evaluate("cos(270)", false, None), Ok(0.));
        for (text, radians, expected) in [
            ("sin(30)+cos(60)", false, 1.),
            ("sin(π/2)", true, 1.),
            ("cos(180)", false, -1.),
            ("sin(-360)", false, 0.),
            ("2π", false, 2. * PI),
            ("asin(.5)", false, 30.),
            ("tan(π/4)", true, 1.),
            ("ln(e)", true, 1.),
            ("log(100)", false, 2.),
            ("√81", true, 9.),
            ("cbrt(-27)", false, -3.),
            ("inv(4)", false, 0.25),
            ("abs(-4)", false, 4.),
            ("acos(0)", false, 90.),
            ("atan(1)", false, 45.),
        ] {
            assert!(
                (evaluate(text, radians, None).unwrap() - expected).abs() < 1e-12,
                "{text}"
            );
        }
        for (text, err) in [
            ("1/0", Error::Zero),
            ("inv(0)", Error::Zero),
            ("1/(-0)", Error::Zero),
            ("tan(90)", Error::Domain),
            ("sqrt(-1)", Error::Domain),
            ("ln(0)", Error::Domain),
            ("9^999", Error::Range),
            ("171!", Error::Range),
            ("2.3!", Error::Domain),
            ("foo(2)", Error::Syntax),
            ("1.2.3", Error::Syntax),
            ("1+", Error::Incomplete),
            ("(1+2", Error::Incomplete),
            ("ans", Error::NoAnswer),
        ] {
            assert_eq!(evaluate(text, false, None), Err(err), "{text}");
        }
    }

    #[test]
    fn bounds_and_display() {
        assert_eq!(
            evaluate(&"-".repeat(180), false, None),
            Err(Error::Complexity)
        );
        assert_eq!(
            evaluate(&"1".repeat(400), false, None),
            Err(Error::Complexity)
        );
        for (v, s) in [
            (10.0, "10"),
            (-0., "0"),
            (1000000000000001., "1000000000000001"),
            (1. / 3., "0.333333333333333"),
            (1e-15, "1e-15"),
            (2e20, "2e20"),
        ] {
            assert_eq!(display(v), s);
        }
    }
}
