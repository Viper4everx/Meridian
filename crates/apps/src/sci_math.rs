//! The Calculator's Scientific tab (D97): works out a typed expression in
//! school math order, like any scientific calculator:
//!
//! - brackets first, then powers (`^`, `²`, `³`), then × and ÷, then + and −
//!   (so 2 + 3 × 4 = 14);
//! - `2π`, `3(4+1)` and `(1+2)(3+4)` multiply without a × sign;
//! - functions: sin, cos, tan and their inverses (in degrees or radians),
//!   ln, log (base 10), √, ∛, eˣ, 10ˣ; after a number: `!` (factorial), `²`,
//!   `³`, `⁻¹` (1 ÷ x) and `%` (a hundredth); constants π, e and `Ans` (the
//!   last answer);
//! - brackets left open are closed at the end, as on most calculators;
//! - anything impossible (√ of a negative, log 0, tan 90°, dividing by
//!   zero, a number too big) is an error, never a crash.
//!
//! Numbers are ordinary computer numbers ("floating point"), rounded to 12
//! significant digits for showing, so sin 180° shows 0 and 0.1 + 0.2 shows
//! 0.3. (The Basic tab keeps its exact decimals, D42.)

use std::f64::consts::{E, PI};

/// Function names as the keys type them, each followed by "(".
const FUNCTIONS: [&str; 12] = [
    "sin⁻¹", "cos⁻¹", "tan⁻¹", "sin", "cos", "tan", "ln", "log", "√", "∛", "e^", "10^",
];

/// Works out `expression`. `ans` is the last answer; `degrees` says how
/// sin, cos and tan read angles. None when it can't be worked out.
pub fn evaluate(expression: &str, ans: f64, degrees: bool) -> Option<f64> {
    let chars: Vec<char> = expression
        .chars()
        .filter(|c| *c != ' ' && *c != ',')
        .collect();
    if chars.is_empty() {
        return None;
    }
    let mut p = Parser {
        s: chars,
        at: 0,
        ans,
        degrees,
    };
    let value = p.expr()?;
    // Brackets left open are closed at the end; anything else left over
    // (a stray ")") is an error.
    if p.at != p.s.len() {
        return None;
    }
    value.is_finite().then_some(value)
}

struct Parser {
    s: Vec<char>,
    at: usize,
    ans: f64,
    degrees: bool,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.s.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn eat_str(&mut self, word: &str) -> bool {
        let w: Vec<char> = word.chars().collect();
        if self.s.get(self.at..self.at + w.len()) == Some(&w[..]) {
            self.at += w.len();
            true
        } else {
            false
        }
    }

    /// + and −.
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat('+') {
                v += self.term()?;
            } else if self.eat('−') || self.eat('-') {
                v -= self.term()?;
            } else {
                return Some(v);
            }
        }
    }

    /// Does a number, bracket, constant or function start here (for
    /// multiplying without a × sign)?
    fn starts_value(&self) -> bool {
        match self.peek() {
            Some(c)
                if c.is_ascii_digit() || matches!(c, '.' | '(' | 'π' | 'e' | 'A' | '√' | '∛') =>
            {
                true
            }
            Some(_) => FUNCTIONS.iter().any(|f| {
                let w: Vec<char> = format!("{f}(").chars().collect();
                self.s.get(self.at..self.at + w.len()) == Some(&w[..])
            }),
            None => false,
        }
    }

    /// × and ÷, and side by side.
    fn term(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat('×') || self.eat('*') {
                v *= self.unary()?;
            } else if self.eat('÷') || self.eat('/') {
                let d = self.unary()?;
                if d == 0.0 {
                    return None;
                }
                v /= d;
            } else if self.starts_value() {
                v *= self.unary()?;
            } else {
                return Some(v);
            }
        }
    }

    /// A sign in front: −2² is −4, as in school.
    fn unary(&mut self) -> Option<f64> {
        if self.eat('−') || self.eat('-') {
            return Some(-self.unary()?);
        }
        if self.eat('+') {
            return self.unary();
        }
        self.power()
    }

    /// Powers, worked right to left: 2^3^2 is 2^9.
    fn power(&mut self) -> Option<f64> {
        let base = self.postfix()?;
        if self.eat('^') {
            let exponent = self.unary()?;
            let v = base.powf(exponent);
            return v.is_finite().then_some(v);
        }
        Some(base)
    }

    /// !, ², ³, ⁻¹ and % after a value.
    fn postfix(&mut self) -> Option<f64> {
        let mut v = self.primary()?;
        loop {
            if self.eat('!') {
                v = factorial(v)?;
            } else if self.eat('²') {
                v *= v;
            } else if self.eat('³') {
                v = v * v * v;
            } else if self.eat_str("⁻¹") {
                if v == 0.0 {
                    return None;
                }
                v = 1.0 / v;
            } else if self.eat('%') {
                v /= 100.0;
            } else {
                return Some(v);
            }
        }
    }

    /// What's inside a function's brackets; the ")" may be missing at the
    /// very end.
    fn inside(&mut self) -> Option<f64> {
        let v = self.expr()?;
        if !self.eat(')') && self.at != self.s.len() {
            return None;
        }
        Some(v)
    }

    fn angle_in(&self, x: f64) -> f64 {
        if self.degrees {
            x.to_radians()
        } else {
            x
        }
    }

    fn angle_out(&self, x: f64) -> f64 {
        if self.degrees {
            x.to_degrees()
        } else {
            x
        }
    }

    fn primary(&mut self) -> Option<f64> {
        if self.eat('(') {
            return self.inside();
        }
        if self.eat('π') {
            return Some(PI);
        }
        if self.eat_str("Ans") {
            return Some(self.ans);
        }
        // A function is its name and "(" ("e^(" is eˣ; "e^2" is e squared).
        for f in FUNCTIONS {
            if self.eat_str(&format!("{f}(")) {
                let x = self.inside()?;
                return self.apply(f, x);
            }
        }
        if self.eat('e') {
            return Some(E);
        }
        self.number()
    }

    fn apply(&self, f: &str, x: f64) -> Option<f64> {
        let v = match f {
            "sin" => clean(self.angle_in(x).sin()),
            "cos" => clean(self.angle_in(x).cos()),
            "tan" => {
                let a = self.angle_in(x);
                // tan 90° has no answer.
                if clean(a.cos()) == 0.0 {
                    return None;
                }
                clean(a.tan())
            }
            "sin⁻¹" if (-1.0..=1.0).contains(&x) => self.angle_out(x.asin()),
            "cos⁻¹" if (-1.0..=1.0).contains(&x) => self.angle_out(x.acos()),
            "tan⁻¹" => self.angle_out(x.atan()),
            "ln" if x > 0.0 => x.ln(),
            "log" if x > 0.0 => x.log10(),
            "√" if x >= 0.0 => x.sqrt(),
            "∛" => x.cbrt(),
            "e^" => x.exp(),
            "10^" => 10f64.powf(x),
            _ => return None,
        };
        v.is_finite().then_some(v)
    }

    fn number(&mut self) -> Option<f64> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.at += 1;
        }
        if self.at == start {
            return None;
        }
        let text: String = self.s[start..self.at].iter().collect();
        text.parse().ok()
    }
}

/// Tiny leftovers of rounding (sin 180° is 0.000…0001) become 0.
fn clean(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        0.0
    } else {
        x
    }
}

/// n! for whole numbers 0 to 170 (171! is too big for the computer).
fn factorial(n: f64) -> Option<f64> {
    if n < 0.0 || n.fract() != 0.0 || n > 170.0 {
        return None;
    }
    Some((1..=n as u32).fold(1.0, |acc, k| acc * f64::from(k)))
}

/// Rounded to 12 significant digits, so computer leftovers don't show.
fn rounded(x: f64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    format!("{x:.11e}").parse().unwrap_or(x)
}

/// The answer for copying or using again: plain digits, no separators
/// ("1234.5", "-0.25", "1.5e20").
pub fn plain(x: f64) -> String {
    let x = rounded(x);
    if x != 0.0 && (x.abs() >= 1e15 || x.abs() < 1e-9) {
        return format!("{x:e}");
    }
    let mut s = format!("{x:.12}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

/// The answer for showing: "1,234.5", or "1.5 × 10²⁰" for very big or very
/// small numbers.
pub fn display(x: f64) -> String {
    let p = plain(x);
    if let Some((mantissa, exponent)) = p.split_once('e') {
        let sup: String = exponent
            .chars()
            .map(|c| match c {
                '-' => '⁻',
                '0' => '⁰',
                '1' => '¹',
                '2' => '²',
                '3' => '³',
                '4' => '⁴',
                '5' => '⁵',
                '6' => '⁶',
                '7' => '⁷',
                '8' => '⁸',
                '9' => '⁹',
                other => other,
            })
            .collect();
        return format!("{mantissa} × 10{sup}");
    }
    let (sign, body) = match p.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", p.as_str()),
    };
    let (whole, frac) = match body.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (body, None),
    };
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(s: &str) -> Option<String> {
        evaluate(s, 0.0, true).map(display)
    }

    #[test]
    fn school_math_order() {
        assert_eq!(calc("2+3×4").as_deref(), Some("14"));
        assert_eq!(calc("(2+3)×4").as_deref(), Some("20"));
        assert_eq!(calc("10−4−3").as_deref(), Some("3"));
        assert_eq!(calc("2^3^2").as_deref(), Some("512"));
        assert_eq!(calc("−2²").as_deref(), Some("-4"));
        assert_eq!(calc("0.1+0.2").as_deref(), Some("0.3"));
    }

    #[test]
    fn side_by_side_multiplies_and_open_brackets_close() {
        assert_eq!(
            calc("2π").map(|s| s.starts_with("6.28318530718")),
            Some(true)
        );
        assert_eq!(calc("3(4+1)").as_deref(), Some("15"));
        assert_eq!(calc("(1+2)(3+4)").as_deref(), Some("21"));
        assert_eq!(calc("2×(3+4").as_deref(), Some("14"));
        assert_eq!(calc("√(16").as_deref(), Some("4"));
    }

    #[test]
    fn functions_in_degrees_and_radians() {
        assert_eq!(calc("sin(30)").as_deref(), Some("0.5"));
        assert_eq!(calc("sin(180)").as_deref(), Some("0"));
        assert_eq!(calc("cos(60)").as_deref(), Some("0.5"));
        assert_eq!(calc("tan(45)").as_deref(), Some("1"));
        assert_eq!(calc("tan(90)"), None);
        assert_eq!(calc("sin⁻¹(1)").as_deref(), Some("90"));
        assert_eq!(
            evaluate("sin(π÷2)", 0.0, false).map(display).as_deref(),
            Some("1")
        );
        assert_eq!(calc("log(1000)").as_deref(), Some("3"));
        assert_eq!(calc("ln(e)").as_deref(), Some("1"));
        assert_eq!(calc("e^(0)").as_deref(), Some("1"));
        assert_eq!(calc("10^(3)").as_deref(), Some("1,000"));
        assert_eq!(calc("∛(27)").as_deref(), Some("3"));
        assert_eq!(calc("5!").as_deref(), Some("120"));
        assert_eq!(calc("4⁻¹").as_deref(), Some("0.25"));
        assert_eq!(calc("3²+4²").as_deref(), Some("25"));
        assert_eq!(calc("2³").as_deref(), Some("8"));
        assert_eq!(calc("50%").as_deref(), Some("0.5"));
        assert_eq!(
            evaluate("Ans×2", 21.0, true).map(display).as_deref(),
            Some("42")
        );
        assert_eq!(calc("e^2").map(|s| s.starts_with("7.389")), Some(true));
        assert_eq!(calc("10^2").as_deref(), Some("100"));
    }

    #[test]
    fn impossible_things_are_errors_not_crashes() {
        for s in [
            "1÷0",
            "√(−4)",
            "log(0)",
            "ln(−1)",
            "171!",
            "2.5!",
            "sin⁻¹(2)",
            "0⁻¹",
            "(",
            ")",
            "×5",
            "2+",
            "10^(400)",
            "abc",
        ] {
            assert_eq!(evaluate(s, 0.0, true), None, "{s}");
        }
    }

    #[test]
    fn answers_are_shown_tidily() {
        assert_eq!(display(1234567.5), "1,234,567.5");
        assert_eq!(display(-0.25), "-0.25");
        assert_eq!(display(1.5e20), "1.5 × 10²⁰");
        assert_eq!(display(2.5e-12), "2.5 × 10⁻¹²");
        assert_eq!(plain(1234567.5), "1234567.5");
        assert_eq!(display(1.0 / 3.0), "0.333333333333");
    }
}
