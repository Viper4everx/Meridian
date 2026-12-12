//! The Calculator's Finance tab (D97, your choices): loans and mortgages,
//! savings growth, and percent change / discount / markup / margin.
//!
//! Each is a small form: the numbers typed in the boxes go in, the answers
//! come out. Amounts may be typed with separators or a currency sign
//! ("250,000", "$1,200"), rates with or without "%".
//!
//! - **Loan:** the usual monthly payment for a loan paid off in equal
//!   monthly amounts (interest worked out monthly from the yearly rate).
//! - **Savings:** what savings grow to with interest added every month, and
//!   an optional deposit at the end of each month.
//! - **Percent:** percent change from one number to another; a price after
//!   a discount; a price after a markup (on cost) or for a profit margin
//!   (on price).

/// A number typed in a box: separators, spaces, currency signs and "%" are
/// ignored. None when it isn't a number.
pub fn parse(typed: &str) -> Option<f64> {
    let clean: String = typed
        .chars()
        .filter(|c| !matches!(c, ',' | ' ' | '$' | '€' | '£' | '¥' | '%'))
        .collect();
    if clean.is_empty() {
        return None;
    }
    clean.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Money for showing: two decimals and separators ("1,234.50").
pub fn money(x: f64) -> String {
    let cents = (x * 100.0).round();
    let negative = cents < 0.0;
    let s = format!("{:.2}", cents.abs() / 100.0);
    let (whole, frac) = s.split_once('.').unwrap_or((&s, "00"));
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{}{grouped}.{frac}", if negative { "-" } else { "" })
}

/// A percent for showing: up to two decimals ("12.5%").
pub fn percent(x: f64) -> String {
    let s = format!("{:.2}", (x * 100.0).round() / 100.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}%", if s == "-0" { "0" } else { s })
}

/// A loan: (monthly payment, total paid, total interest).
pub fn loan(amount: f64, yearly_rate: f64, years: f64) -> Option<(f64, f64, f64)> {
    if amount <= 0.0 || yearly_rate < 0.0 || years <= 0.0 {
        return None;
    }
    let months = (years * 12.0).round();
    if months < 1.0 {
        return None;
    }
    let r = yearly_rate / 100.0 / 12.0;
    let monthly = if r == 0.0 {
        amount / months
    } else {
        amount * r / (1.0 - (1.0 + r).powf(-months))
    };
    let total = monthly * months;
    monthly
        .is_finite()
        .then_some((monthly, total, total - amount))
}

/// Savings: (final amount, total put in, interest earned).
pub fn savings(start: f64, monthly: f64, yearly_rate: f64, years: f64) -> Option<(f64, f64, f64)> {
    if start < 0.0 || monthly < 0.0 || yearly_rate < 0.0 || years <= 0.0 {
        return None;
    }
    if start == 0.0 && monthly == 0.0 {
        return None;
    }
    let months = (years * 12.0).round();
    let r = yearly_rate / 100.0 / 12.0;
    let grow = (1.0 + r).powf(months);
    let from_deposits = if r == 0.0 {
        monthly * months
    } else {
        monthly * (grow - 1.0) / r
    };
    let end = start * grow + from_deposits;
    let put_in = start + monthly * months;
    end.is_finite().then_some((end, put_in, end - put_in))
}

/// Percent change from `from` to `to` (+25 means 25% more).
pub fn change(from: f64, to: f64) -> Option<f64> {
    (from != 0.0).then(|| (to - from) / from.abs() * 100.0)
}

/// A price after a discount: (new price, amount saved).
pub fn discount(price: f64, off: f64) -> Option<(f64, f64)> {
    if price < 0.0 || !(0.0..=100.0).contains(&off) {
        return None;
    }
    let saved = price * off / 100.0;
    Some((price - saved, saved))
}

/// A price with a markup on cost: (price, profit).
pub fn markup(cost: f64, up: f64) -> Option<(f64, f64)> {
    if cost < 0.0 || up < 0.0 {
        return None;
    }
    let profit = cost * up / 100.0;
    Some((cost + profit, profit))
}

/// The price for a profit margin (a share of the price): (price, profit).
pub fn margin(cost: f64, share: f64) -> Option<(f64, f64)> {
    if cost < 0.0 || !(0.0..100.0).contains(&share) {
        return None;
    }
    let price = cost / (1.0 - share / 100.0);
    Some((price, price - cost))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_numbers() {
        assert_eq!(parse("250,000"), Some(250_000.0));
        assert_eq!(parse("$1,200.50"), Some(1200.5));
        assert_eq!(parse("5%"), Some(5.0));
        assert_eq!(parse(" 7 "), Some(7.0));
        assert_eq!(parse(""), None);
        assert_eq!(parse("abc"), None);
    }

    #[test]
    fn money_and_percent_look_right() {
        assert_eq!(money(1234.5), "1,234.50");
        assert_eq!(money(0.005), "0.01");
        assert_eq!(money(-42.0), "-42.00");
        assert_eq!(money(1_000_000.0), "1,000,000.00");
        assert_eq!(percent(12.5), "12.5%");
        assert_eq!(percent(-20.0), "-20%");
        assert_eq!(percent(33.3333), "33.33%");
    }

    #[test]
    fn a_mortgage_and_a_loan_without_interest() {
        // 200,000 over 30 years at 6%: the well-known 1,199.10 a month.
        let Some((monthly, total, interest)) = loan(200_000.0, 6.0, 30.0) else {
            panic!("no answer");
        };
        assert_eq!(money(monthly), "1,199.10");
        assert_eq!(money(total), "431,676.38");
        assert_eq!(money(interest), "231,676.38");
        // No interest: just divided by the months.
        assert_eq!(
            loan(1200.0, 0.0, 1.0).map(|l| money(l.0)).as_deref(),
            Some("100.00")
        );
        assert_eq!(loan(0.0, 5.0, 10.0), None);
        assert_eq!(loan(1000.0, 5.0, 0.0), None);
    }

    #[test]
    fn savings_grow() {
        // 10,000 at 5% for 10 years, monthly interest: 16,470.09.
        let Some((end, put_in, earned)) = savings(10_000.0, 0.0, 5.0, 10.0) else {
            panic!("no answer");
        };
        assert_eq!(money(end), "16,470.09");
        assert_eq!(money(put_in), "10,000.00");
        assert_eq!(money(earned), "6,470.09");
        // 100 a month for a year without interest is 1,200.
        assert_eq!(
            savings(0.0, 100.0, 0.0, 1.0).map(|s| money(s.0)).as_deref(),
            Some("1,200.00")
        );
        // With interest, deposits earn some too.
        assert!(savings(0.0, 100.0, 5.0, 1.0).is_some_and(|s| s.0 > 1200.0));
        assert_eq!(savings(0.0, 0.0, 5.0, 1.0), None);
    }

    #[test]
    fn percent_tools() {
        assert_eq!(change(80.0, 100.0), Some(25.0));
        assert_eq!(change(100.0, 80.0), Some(-20.0));
        assert_eq!(change(0.0, 5.0), None);
        assert_eq!(discount(80.0, 25.0), Some((60.0, 20.0)));
        assert_eq!(discount(80.0, 120.0), None);
        assert_eq!(markup(50.0, 40.0), Some((70.0, 20.0)));
        // A 20% margin on a cost of 80 needs a price of 100.
        assert_eq!(
            margin(80.0, 20.0).map(|m| money(m.0)).as_deref(),
            Some("100.00")
        );
        assert_eq!(margin(80.0, 100.0), None);
    }
}
