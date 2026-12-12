//! The Calculator's arithmetic (blueprint 7.5, Milestone 14), kept apart
//! from the window so it is tested on its own.
//!
//! - **Exact decimals:** numbers are whole multiples of 10⁻¹², held in a
//!   128-bit integer, so 0.1 + 0.2 is exactly 0.3 (ordinary computer
//!   "floating point" would give 0.30000000000000004).
//! - **Works like a desk calculator:** each operation is done as soon as the
//!   next one is pressed, left to right (2 + 3 × 4 = 20), which is what
//!   office staff expect from a calculator (decision D42).
//! - **Percent like accountants expect:** 200 + 10% = 220, 200 − 10% = 180,
//!   200 × 10% = 20, 200 ÷ 10% = 2,000; a percent alone is a hundredth.
//! - Dividing by zero, or a number too big to hold, shows "Error".

/// Digits kept after the decimal point.
const PLACES: u32 = 12;
const ONE: i128 = 1_000_000_000_000;

/// A decimal number: `units` × 10⁻¹².
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dec {
    units: i128,
}

// These return None on overflow (and div on zero), so they are plain
// methods rather than the + - × ÷ operators.
#[allow(clippy::should_implement_trait)]
impl Dec {
    pub const ZERO: Dec = Dec { units: 0 };

    pub fn from_int(n: i64) -> Dec {
        Dec {
            units: i128::from(n) * ONE,
        }
    }

    /// Reads "1234.5" or "-0.25". None for anything else.
    pub fn parse(text: &str) -> Option<Dec> {
        let (neg, body) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (whole, frac) = body.split_once('.').unwrap_or((body, ""));
        if whole.is_empty() && frac.is_empty() {
            return None;
        }
        if !whole
            .chars()
            .chain(frac.chars())
            .all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let whole: i128 = if whole.is_empty() {
            0
        } else {
            whole.parse().ok()?
        };
        let mut frac_units: i128 = 0;
        for (i, c) in frac.chars().take(PLACES as usize).enumerate() {
            let digit = i128::from(c.to_digit(10)?);
            frac_units += digit * 10i128.pow(PLACES - 1 - i as u32);
        }
        let units = whole.checked_mul(ONE)?.checked_add(frac_units)?;
        Some(Dec {
            units: if neg { -units } else { units },
        })
    }

    pub fn add(self, o: Dec) -> Option<Dec> {
        self.units.checked_add(o.units).map(|units| Dec { units })
    }

    pub fn sub(self, o: Dec) -> Option<Dec> {
        self.units.checked_sub(o.units).map(|units| Dec { units })
    }

    /// Rounded to the nearest 10⁻¹² (halves away from zero).
    pub fn mul(self, o: Dec) -> Option<Dec> {
        let p = self.units.checked_mul(o.units)?;
        Some(Dec {
            units: round_div(p, ONE),
        })
    }

    /// None when dividing by zero (shown as "Error").
    pub fn div(self, o: Dec) -> Option<Dec> {
        if o.units == 0 {
            return None;
        }
        let n = self.units.checked_mul(ONE)?;
        Some(Dec {
            units: round_div(n, o.units),
        })
    }

    pub fn neg(self) -> Dec {
        Dec { units: -self.units }
    }

    /// For people: thousands separators, no needless zeros:
    /// "1,234,567.5", "-0.25", "0".
    pub fn display(self) -> String {
        let neg = self.units < 0;
        let abs = self.units.unsigned_abs();
        let whole = abs / ONE as u128;
        let frac = abs % ONE as u128;
        let mut out = group(&whole.to_string());
        if frac != 0 {
            let digits = format!("{frac:0width$}", width = PLACES as usize);
            out.push('.');
            out.push_str(digits.trim_end_matches('0'));
        }
        if neg {
            out.insert(0, '-');
        }
        out
    }

    /// Plain text for copying ("1234567.5"), without separators.
    pub fn plain(self) -> String {
        self.display().replace(',', "")
    }
}

/// a ÷ b, rounded to the nearest whole number, halves away from zero.
fn round_div(a: i128, b: i128) -> i128 {
    let q = a / b;
    let r = a % b;
    if 2 * r.unsigned_abs() >= b.unsigned_abs() {
        q + if (a < 0) == (b < 0) { 1 } else { -1 }
    } else {
        q
    }
}

/// "1234567" → "1,234,567".
fn group(digits: &str) -> String {
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

impl Op {
    pub fn symbol(self) -> char {
        match self {
            Op::Add => '+',
            Op::Sub => '−',
            Op::Mul => '×',
            Op::Div => '÷',
        }
    }

    fn apply(self, a: Dec, b: Dec) -> Option<Dec> {
        match self {
            Op::Add => a.add(b),
            Op::Sub => a.sub(b),
            Op::Mul => a.mul(b),
            Op::Div => a.div(b),
        }
    }
}

/// A finished calculation, for the tape: "200 + 10% = 220".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TapeLine {
    pub expression: String,
    pub result: Dec,
}

/// The calculator: what has been typed, and what is pending.
#[derive(Debug, Clone, Default)]
pub struct Calc {
    /// The running total, once an operation was pressed.
    acc: Option<Dec>,
    op: Option<Op>,
    /// The number being typed, as typed ("12.50").
    entry: String,
    /// The entry was turned into a percent ("10%").
    percent: bool,
    /// The expression so far, for the line above the result.
    expression: String,
    /// The last result is showing; typing a digit starts afresh.
    shown_result: Option<Dec>,
    error: bool,
}

const MAX_DIGITS: usize = 16;

impl Calc {
    /// The big line: the number being typed, the result, or "Error".
    pub fn display(&self) -> String {
        if self.error {
            return "Error".into();
        }
        if !self.entry.is_empty() {
            return entry_display(&self.entry, self.percent);
        }
        if let Some(r) = self.shown_result {
            return r.display();
        }
        self.acc.map_or_else(|| "0".into(), Dec::display)
    }

    /// The smaller line above: "200 + 10%".
    pub fn expression(&self) -> &str {
        &self.expression
    }

    pub fn is_error(&self) -> bool {
        self.error
    }

    /// The value on the big line, if it is a number.
    pub fn value(&self) -> Option<Dec> {
        if self.error {
            return None;
        }
        if !self.entry.is_empty() {
            return self.entry_value();
        }
        self.shown_result.or(self.acc).or(Some(Dec::ZERO))
    }

    fn entry_value(&self) -> Option<Dec> {
        let base = Dec::parse(if self.entry == "-" { "0" } else { &self.entry })?;
        if !self.percent {
            return Some(base);
        }
        let hundredth = base.div(Dec::from_int(100))?;
        match (self.acc, self.op) {
            // 200 + 10% → 200 + 20.
            (Some(a), Some(Op::Add | Op::Sub)) => a.mul(hundredth),
            _ => Some(hundredth),
        }
    }

    pub fn clear(&mut self) {
        *self = Calc::default();
    }

    fn fresh(&mut self) {
        if self.error || self.shown_result.is_some() {
            self.clear();
        }
    }

    pub fn digit(&mut self, d: u8) {
        self.fresh();
        if self.percent || d > 9 {
            return;
        }
        let digits = self.entry.chars().filter(char::is_ascii_digit).count();
        if digits >= MAX_DIGITS {
            return;
        }
        if self.entry == "0" {
            self.entry.clear();
        } else if self.entry == "-0" {
            self.entry = "-".into();
        }
        self.entry.push(char::from(b'0' + d));
    }

    pub fn point(&mut self) {
        self.fresh();
        if self.percent || self.entry.contains('.') {
            return;
        }
        if self.entry.is_empty() || self.entry == "-" {
            self.entry.push('0');
        }
        self.entry.push('.');
    }

    pub fn backspace(&mut self) {
        if self.error {
            self.clear();
            return;
        }
        if self.percent {
            self.percent = false;
            return;
        }
        self.entry.pop();
        if self.entry == "-" {
            self.entry.clear();
        }
    }

    /// ± : the number being typed (or the result) changes sign.
    pub fn negate(&mut self) {
        if self.error {
            return;
        }
        if self.entry.is_empty() {
            if let Some(r) = self.shown_result.take() {
                self.entry = r.neg().plain();
                self.expression.clear();
                return;
            }
            self.entry = "-".into();
            return;
        }
        if let Some(rest) = self.entry.strip_prefix('-') {
            self.entry = rest.to_string();
        } else {
            self.entry.insert(0, '-');
        }
    }

    pub fn percent(&mut self) {
        if self.error || self.entry.is_empty() || self.entry == "-" {
            return;
        }
        self.percent = true;
    }

    /// The typed number as it appears in the expression ("10%").
    fn entry_text(&self) -> String {
        entry_display(&self.entry, self.percent)
    }

    /// Does the pending operation with what was typed.
    fn settle(&mut self) -> bool {
        if self.entry.is_empty() {
            return true;
        }
        let Some(value) = self.entry_value() else {
            self.error = true;
            return false;
        };
        let text = self.entry_text();
        let total = match (self.acc, self.op) {
            (Some(a), Some(op)) => op.apply(a, value),
            _ => Some(value),
        };
        match total {
            Some(t) => {
                if !self.expression.is_empty() {
                    self.expression.push(' ');
                }
                self.expression.push_str(&text);
                self.acc = Some(t);
                self.entry.clear();
                self.percent = false;
                true
            }
            None => {
                self.error = true;
                false
            }
        }
    }

    pub fn operation(&mut self, op: Op) {
        if self.error {
            return;
        }
        if let Some(r) = self.shown_result.take() {
            // Go on from the last result.
            self.acc = Some(r);
            self.expression = r.display();
        } else if self.entry.is_empty() && self.acc.is_none() {
            self.acc = Some(Dec::ZERO);
            self.expression = "0".into();
        }
        if !self.entry.is_empty() && !self.settle() {
            return;
        }
        if self.entry.is_empty()
            && self.op.is_some()
            && self.expression.ends_with(|c| "+−×÷".contains(c))
        {
            // Changed mind about the operation: replace it.
            self.expression.pop();
            self.expression = self.expression.trim_end().to_string();
        }
        self.op = Some(op);
        self.expression.push(' ');
        self.expression.push(op.symbol());
    }

    /// = : finishes the calculation. Returns the line for the tape.
    pub fn equals(&mut self) -> Option<TapeLine> {
        if self.error || self.op.is_none() {
            return None;
        }
        if self.entry.is_empty() {
            // "200 + =" uses 200 again, like most calculators.
            self.entry = self.acc?.plain();
        }
        if !self.settle() {
            self.expression.clear();
            return None;
        }
        let result = self.acc?;
        let expression = self.expression.clone();
        self.expression = format!("{expression} =");
        self.shown_result = Some(result);
        self.acc = None;
        self.op = None;
        Some(TapeLine { expression, result })
    }

    /// Puts a number (from the tape) on the big line, ready to use.
    pub fn use_number(&mut self, n: Dec) {
        if self.error || self.shown_result.is_some() {
            self.clear();
        }
        self.entry = n.plain();
        self.percent = false;
    }
}

/// A sum typed into Search ("12*8", "200 + 10%", "1,250 / 4"), worked out
/// the same way as the Calculator: left to right, percent like
/// accountants expect (D96). Returns the sum as the Calculator shows it
/// ("12 × 8") and the answer ("96", or "Error" for dividing by zero).
/// Anything that isn't a sum (letters, a lone number, "1+") gives None, so
/// Search goes on finding apps and files.
pub fn sum(typed: &str) -> Option<(String, String)> {
    let mut calc = Calc::default();
    let mut ops = 0;
    // A number must come before each operation and at the end.
    let mut number_before = false;
    let mut last_was_op = false;
    for c in typed.trim().chars() {
        match c {
            '0'..='9' => {
                calc.digit(c as u8 - b'0');
                number_before = true;
                last_was_op = false;
            }
            '.' => calc.point(),
            // Thousands separators: "1,250" is 1250.
            ',' if number_before && !last_was_op => {}
            '%' if number_before && !last_was_op => calc.percent(),
            '+' | '-' | '\u{2212}' | '*' | 'x' | 'X' | '\u{d7}' | '/' | '\u{f7}' => {
                if !number_before || last_was_op {
                    return None;
                }
                calc.operation(match c {
                    '+' => Op::Add,
                    '-' | '\u{2212}' => Op::Sub,
                    '*' | 'x' | 'X' | '\u{d7}' => Op::Mul,
                    _ => Op::Div,
                });
                ops += 1;
                last_was_op = true;
            }
            ' ' => {}
            _ => return None,
        }
    }
    if ops == 0 || !number_before || last_was_op {
        return None;
    }
    let line = calc.equals();
    let answer = if calc.is_error() {
        "Error".to_string()
    } else {
        line.as_ref().map(|l| l.result.display())?
    };
    let shown = match line {
        Some(l) => l.expression,
        None => calc.expression().trim_end_matches(" =").to_string(),
    };
    Some((shown, answer))
}

/// "1234.5" while typing → "1,234.5"; keeps a trailing point or zeros.
fn entry_display(entry: &str, percent: bool) -> String {
    let (neg, body) = match entry.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, entry),
    };
    let (whole, frac) = match body.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (body, None),
    };
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&group(if whole.is_empty() { "0" } else { whole }));
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    if percent {
        out.push('%');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(keys: &str) -> Calc {
        let mut c = Calc::default();
        for k in keys.chars() {
            match k {
                '0'..='9' => c.digit(k as u8 - b'0'),
                '.' => c.point(),
                '+' => c.operation(Op::Add),
                '-' => c.operation(Op::Sub),
                '*' => c.operation(Op::Mul),
                '/' => c.operation(Op::Div),
                '%' => c.percent(),
                '=' => {
                    c.equals();
                }
                'n' => c.negate(),
                'b' => c.backspace(),
                ' ' => {}
                other => panic!("key {other}"),
            }
        }
        c
    }

    #[test]
    fn percent_like_accountants() {
        assert_eq!(run("200+10%=").display(), "220");
        assert_eq!(run("200-10%=").display(), "180");
        assert_eq!(run("200*10%=").display(), "20");
        assert_eq!(run("200/10%=").display(), "2,000");
        assert_eq!(run("50%").display(), "50%");
        assert_eq!(run("50%+1=").display(), "1.5");
    }

    #[test]
    fn exact_decimals() {
        assert_eq!(run("0.1+0.2=").display(), "0.3");
        assert_eq!(run("1/3=").display(), "0.333333333333");
        assert_eq!(run("2/3=").display(), "0.666666666667");
        assert_eq!(run("1.10*3=").display(), "3.3");
    }

    #[test]
    fn left_to_right_like_a_desk_calculator() {
        assert_eq!(run("2+3*4=").display(), "20");
        assert_eq!(run("10-4-3=").display(), "3");
        // The expression line.
        let c = run("200+10%=");
        assert_eq!(c.expression(), "200 + 10% =");
    }

    #[test]
    fn divide_by_zero_is_error_and_clears_on_typing() {
        let mut c = run("5/0=");
        assert!(c.is_error());
        assert_eq!(c.display(), "Error");
        c.digit(7);
        assert_eq!(c.display(), "7");
    }

    #[test]
    fn thousands_separators() {
        assert_eq!(run("1234567").display(), "1,234,567");
        assert_eq!(run("1234567.50").display(), "1,234,567.50");
        assert_eq!(run("1000*1000=").display(), "1,000,000");
        assert_eq!(
            Dec::parse("-1234.5").map(Dec::display),
            Some("-1,234.5".into())
        );
    }

    #[test]
    fn plus_minus_backspace_and_point() {
        assert_eq!(run("5n").display(), "-5");
        assert_eq!(run("5nn").display(), "5");
        assert_eq!(run("8-5n=").display(), "13");
        assert_eq!(run("123b").display(), "12");
        assert_eq!(run(".5").display(), "0.5");
        assert_eq!(run("1..2").display(), "1.2");
        assert_eq!(run("007").display(), "7");
    }

    #[test]
    fn results_go_on_and_new_numbers_start_afresh() {
        assert_eq!(run("2+3=*4=").display(), "20");
        assert_eq!(run("2+3=9").display(), "9");
        // A changed mind about the operation.
        let c = run("6+*2=");
        assert_eq!(c.display(), "12");
        assert_eq!(c.expression(), "6 × 2 =");
    }

    #[test]
    fn tape_lines() {
        let mut c = run("200+10%");
        let line = c.equals().unwrap_or_else(|| panic!());
        assert_eq!(line.expression, "200 + 10%");
        assert_eq!(line.result.display(), "220");
        // Reusing a result from the tape.
        c.use_number(line.result);
        c.operation(Op::Mul);
        c.digit(2);
        c.equals();
        assert_eq!(c.display(), "440");
    }

    #[test]
    fn too_big_is_error_not_a_crash() {
        let mut c = Calc::default();
        for _ in 0..16 {
            c.digit(9);
        }
        for _ in 0..3 {
            c.operation(Op::Mul);
            for _ in 0..16 {
                c.digit(9);
            }
        }
        c.equals();
        assert!(c.is_error());
    }

    #[test]
    fn sums_typed_in_search() {
        let answer = |t: &str| sum(t).map(|(_, a)| a);
        assert_eq!(answer("12*8").as_deref(), Some("96"));
        assert_eq!(answer("12 x 8").as_deref(), Some("96"));
        assert_eq!(answer("200 + 10%").as_deref(), Some("220"));
        assert_eq!(answer("1,250 / 4").as_deref(), Some("312.5"));
        assert_eq!(answer("0.1+0.2").as_deref(), Some("0.3"));
        assert_eq!(answer("5/0").as_deref(), Some("Error"));
        // Left to right, as on the Calculator (D42).
        assert_eq!(answer("2+3*4").as_deref(), Some("20"));
        assert_eq!(sum("12*8").map(|(s, _)| s).as_deref(), Some("12 \u{d7} 8"));
    }

    #[test]
    fn not_a_sum_is_left_to_search() {
        for t in ["", "firefox", "12", "1+", "+5", "2++3", "x5", "tax 2025", "3 boxes"] {
            assert_eq!(sum(t), None, "{t}");
        }
    }

}
