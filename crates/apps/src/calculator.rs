//! `meridian-calculator`: Meridian's Calculator (blueprint 7.5, Milestone
//! 14; Scientific and Finance tabs from D97). Three tabs at the top:
//!
//! - **Basic** (as before): a large display with the expression above the
//!   result, the keys, and the **tape** on the right listing finished
//!   calculations (click one to reuse its result; Clear; the Tape button
//!   hides it). Works left to right like a desk calculator (D42).
//! - **Scientific** (D97): the same keys plus functions (sin, cos, tan and
//!   their inverses with **2nd**, ln, log, powers, roots, factorial, π, e,
//!   brackets, Ans), in school math order (2 + 3 × 4 = 14), degrees or
//!   radians. The tape works here too.
//! - **Finance** (D97, your choices): **Loan**, **Savings** and **Percent**
//!   forms; the answers appear as the boxes are filled in.
//!
//! Full keyboard support in Basic and Scientific, with the on-screen key
//! lighting up as it is typed; Copy puts the result on the clipboard (and
//! so in the clipboard history).
//!
//! The Basic arithmetic is in meridian-shell's `calc_math.rs` (Search uses
//! it too); Scientific's is in `sci_math.rs` and Finance's in
//! `fin_math.rs`, each with its tests.

mod fin_math;
mod sci_math;

/// Finance boxes side by side, or one under another when the window is
/// narrow (the Calculator starts narrow, D97 style pass):
/// `fields![c; box, box].spacing(10)`.
macro_rules! fields {
    ($c:expr; $($f:expr),+ $(,)?) => {
        Fields {
            narrow: $c.width < NARROW,
            items: vec![$($f),+],
        }
    };
}

struct Fields<'a> {
    narrow: bool,
    items: Vec<Element<'a, Message>>,
}

impl<'a> Fields<'a> {
    fn spacing(self, gap: u32) -> Element<'a, Message> {
        if self.narrow {
            Column::with_children(self.items).spacing(gap).into()
        } else {
            Row::with_children(self.items).spacing(gap).into()
        }
    }
}

use std::time::{Duration, Instant};

use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::{
    button, column, container, row, text, text_input, Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use meridian_config::words::{t, tf};
use meridian_shell::calc_math::{Calc, Dec, Op};
use meridian_shell::style::{over, solid, Look};

/// Below these widths the tape takes turns with the keys
/// (window-sizes.md): Basic has 4 columns of keys, Scientific 8.
const NARROW: f32 = 560.0;
const NARROW_SCIENTIFIC: f32 = 820.0;
const TAPE_W: f32 = 240.0;
/// The window's first size: narrow like a pocket calculator (your
/// picture). Scientific and Finance fit it too; a wider window gives them
/// more room.
const START: iced::Size = iced::Size::new(380.0, 520.0);
/// How long a key stays lit after being typed.
const FLASH: Duration = Duration::from_millis(160);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Basic,
    Scientific,
    Finance,
}

/// A Scientific key (the left block of the Scientific keypad).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum S {
    Second,
    Angle,
    Open,
    Close,
    Sin,
    Cos,
    Tan,
    Pi,
    Ln,
    Log,
    E,
    Fact,
    Square,
    Power,
    Root,
    Inverse,
    Ans,
    Exp,
    Ten,
    Cube,
}

/// A key on the keypad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum K {
    Digit(u8),
    Point,
    Op(Op),
    Percent,
    Negate,
    Back,
    Clear,
    Equals,
    Sci(S),
}

/// The keypad, row by row (Basic, and the right half of Scientific).
const KEYS: [[K; 4]; 5] = [
    [K::Clear, K::Back, K::Percent, K::Op(Op::Div)],
    [K::Digit(7), K::Digit(8), K::Digit(9), K::Op(Op::Mul)],
    [K::Digit(4), K::Digit(5), K::Digit(6), K::Op(Op::Sub)],
    [K::Digit(1), K::Digit(2), K::Digit(3), K::Op(Op::Add)],
    [K::Negate, K::Digit(0), K::Point, K::Equals],
];

/// The Scientific keys, row by row (the left half of Scientific).
const SCI_KEYS: [[K; 4]; 5] = [
    [
        K::Sci(S::Second),
        K::Sci(S::Angle),
        K::Sci(S::Open),
        K::Sci(S::Close),
    ],
    [
        K::Sci(S::Sin),
        K::Sci(S::Cos),
        K::Sci(S::Tan),
        K::Sci(S::Pi),
    ],
    [K::Sci(S::Ln), K::Sci(S::Log), K::Sci(S::E), K::Sci(S::Fact)],
    [
        K::Sci(S::Square),
        K::Sci(S::Power),
        K::Sci(S::Root),
        K::Sci(S::Inverse),
    ],
    [
        K::Sci(S::Ans),
        K::Sci(S::Exp),
        K::Sci(S::Ten),
        K::Sci(S::Cube),
    ],
];

/// A finished calculation on the tape: "200 + 10%" = "220".
#[derive(Debug, Clone)]
struct Line {
    expression: String,
    result: String,
    /// The result as plain digits, to use again.
    plain: String,
}

/// The Scientific tab's state.
#[derive(Debug, Default)]
struct Sci {
    /// What was typed, one key at a time ("sin(" is one piece), so ⌫
    /// removes a whole key.
    pieces: Vec<String>,
    /// After =: the answer, or None for an error.
    result: Option<Option<f64>>,
    /// The last answer (Ans).
    ans: f64,
    /// 2nd: the keys show their second meaning (sin⁻¹, x³ ...).
    second: bool,
    /// Radians instead of degrees.
    radians: bool,
}

impl Sci {
    fn expression(&self) -> String {
        self.pieces.concat()
    }

    /// After an answer: a number or function starts afresh; an operation
    /// goes on from the answer (Ans).
    fn go_on(&mut self, from_answer: bool) {
        if let Some(r) = self.result.take() {
            self.pieces.clear();
            if from_answer && r.is_some() {
                self.pieces.push("Ans".into());
            }
        }
    }
}

/// The Finance forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Loan,
    Savings,
    Percent,
}

/// The boxes in the Finance forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum F {
    LoanAmount,
    LoanRate,
    LoanYears,
    SaveStart,
    SaveMonthly,
    SaveRate,
    SaveYears,
    ChangeFrom,
    ChangeTo,
    DiscountPrice,
    DiscountOff,
    MarkupCost,
    MarkupPercent,
}

const FIELDS: usize = 13;

struct Calculator {
    look: Look,
    rtl: bool,
    tab: Tab,
    calc: Calc,
    sci: Sci,
    form: Form,
    boxes: [String; FIELDS],
    /// Markup on cost (false) or profit margin on price (true).
    margin: bool,
    tape: Vec<Line>,
    tape_shown: bool,
    width: f32,
    /// The key lit up, and since when.
    lit: Option<(K, Instant)>,
    copied: Option<Instant>,
}

#[derive(Debug, Clone)]
enum Message {
    Tab(Tab),
    Press(K),
    Key(Key, Modifiers),
    Copy,
    ToggleTape,
    ClearTape,
    UseResult(usize),
    Form(Form),
    Typed(F, String),
    Margin(bool),
    Resized(iced::Size),
    Tick,
    /// The theme or look changed in Appearance Studio: follow it at once.
    LookChanged,
}

impl S {
    /// The key's label (`second`: 2nd is on).
    fn label(self, second: bool) -> &'static str {
        match (self, second) {
            (S::Second, _) => "2nd",
            (S::Angle, _) => "",
            (S::Open, _) => "(",
            (S::Close, _) => ")",
            (S::Sin, false) => "sin",
            (S::Sin, true) => "sin⁻¹",
            (S::Cos, false) => "cos",
            (S::Cos, true) => "cos⁻¹",
            (S::Tan, false) => "tan",
            (S::Tan, true) => "tan⁻¹",
            (S::Pi, _) => "π",
            (S::Ln, _) => "ln",
            (S::Log, _) => "log",
            (S::E, _) => "e",
            (S::Fact, _) => "x!",
            (S::Square, false) => "x²",
            (S::Square, true) => "x³",
            (S::Power, _) => "xʸ",
            (S::Root, _) => "√",
            (S::Inverse, _) => "1/x",
            (S::Ans, _) => "Ans",
            (S::Exp, _) => "eˣ",
            (S::Ten, _) => "10ˣ",
            (S::Cube, _) => "∛",
        }
    }
}

fn label(c: &Calculator, k: K) -> String {
    match k {
        K::Digit(d) => d.to_string(),
        K::Point => ".".into(),
        K::Op(op) => op.symbol().to_string(),
        K::Percent => "%".into(),
        K::Negate => "±".into(),
        K::Back => "⌫".into(),
        K::Clear => "AC".into(),
        K::Equals => "=".into(),
        K::Sci(S::Angle) => if c.sci.radians { "Rad" } else { "Deg" }.into(),
        K::Sci(s) => s.label(c.sci.second).into(),
    }
}

/// A key pressed in the Basic tab.
fn press_basic(c: &mut Calculator, k: K) {
    match k {
        K::Digit(d) => c.calc.digit(d),
        K::Point => c.calc.point(),
        K::Op(op) => c.calc.operation(op),
        K::Percent => c.calc.percent(),
        K::Negate => c.calc.negate(),
        K::Back => c.calc.backspace(),
        K::Clear => c.calc.clear(),
        K::Equals => {
            if let Some(line) = c.calc.equals() {
                c.tape.push(Line {
                    expression: line.expression,
                    result: line.result.display(),
                    plain: line.result.plain(),
                });
            }
        }
        // The Scientific keys aren't on this tab.
        K::Sci(_) => {}
    }
}

/// A key pressed in the Scientific tab.
fn press_sci(c: &mut Calculator, k: K) {
    let s = &mut c.sci;
    let piece: Option<String> = match k {
        K::Digit(d) => {
            s.go_on(false);
            Some(d.to_string())
        }
        K::Point => {
            s.go_on(false);
            Some(".".into())
        }
        K::Op(op) => {
            s.go_on(true);
            Some(
                match op {
                    Op::Add => "+",
                    Op::Sub => "−",
                    Op::Mul => "×",
                    Op::Div => "÷",
                }
                .into(),
            )
        }
        K::Percent => {
            s.go_on(true);
            Some("%".into())
        }
        K::Negate => {
            s.go_on(false);
            Some("−".into())
        }
        K::Back => {
            if s.result.take().is_none() {
                s.pieces.pop();
            }
            None
        }
        K::Clear => {
            s.pieces.clear();
            s.result = None;
            None
        }
        K::Equals => {
            if s.result.is_none() && !s.pieces.is_empty() {
                let expression = s.expression();
                let answer = sci_math::evaluate(&expression, s.ans, !s.radians);
                if let Some(v) = answer {
                    s.ans = v;
                    c.tape.push(Line {
                        expression,
                        result: sci_math::display(v),
                        plain: sci_math::plain(v),
                    });
                }
                c.sci.result = Some(answer);
            }
            None
        }
        K::Sci(S::Second) => {
            s.second = !s.second;
            None
        }
        K::Sci(S::Angle) => {
            s.radians = !s.radians;
            None
        }
        K::Sci(key) => {
            // Keys that go after a number go on from the answer; the
            // others start afresh after one.
            let after = matches!(key, S::Fact | S::Square | S::Power | S::Inverse | S::Close);
            s.go_on(after);
            let second = s.second;
            if matches!(key, S::Sin | S::Cos | S::Tan | S::Square) {
                s.second = false;
            }
            Some(
                match (key, second) {
                    (S::Open, _) => "(",
                    (S::Close, _) => ")",
                    (S::Sin, false) => "sin(",
                    (S::Sin, true) => "sin⁻¹(",
                    (S::Cos, false) => "cos(",
                    (S::Cos, true) => "cos⁻¹(",
                    (S::Tan, false) => "tan(",
                    (S::Tan, true) => "tan⁻¹(",
                    (S::Pi, _) => "π",
                    (S::Ln, _) => "ln(",
                    (S::Log, _) => "log(",
                    (S::E, _) => "e",
                    (S::Fact, _) => "!",
                    (S::Square, false) => "²",
                    (S::Square, true) => "³",
                    (S::Power, _) => "^",
                    (S::Root, _) => "√(",
                    (S::Inverse, _) => "⁻¹",
                    (S::Ans, _) => "Ans",
                    (S::Exp, _) => "e^(",
                    (S::Ten, _) => "10^(",
                    (S::Cube, _) => "∛(",
                    (S::Second | S::Angle, _) => "",
                }
                .into(),
            )
        }
    };
    if let Some(p) = piece.filter(|p| !p.is_empty()) {
        c.sci.pieces.push(p);
    }
}

fn press(c: &mut Calculator, k: K) {
    c.lit = Some((k, Instant::now()));
    match c.tab {
        Tab::Basic => press_basic(c, k),
        Tab::Scientific => press_sci(c, k),
        Tab::Finance => {}
    }
}

/// The keypad key for a key on the keyboard.
fn key_for(key: &Key, mods: Modifiers) -> Option<K> {
    if mods.control() || mods.alt() || mods.logo() {
        return None;
    }
    match key.as_ref() {
        Key::Character(s) => match s {
            "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                s.parse::<u8>().ok().map(K::Digit)
            }
            "." | "," => Some(K::Point),
            "+" => Some(K::Op(Op::Add)),
            "-" => Some(K::Op(Op::Sub)),
            "*" | "x" | "X" => Some(K::Op(Op::Mul)),
            "/" => Some(K::Op(Op::Div)),
            "%" => Some(K::Percent),
            "=" => Some(K::Equals),
            "c" | "C" => Some(K::Clear),
            "(" => Some(K::Sci(S::Open)),
            ")" => Some(K::Sci(S::Close)),
            "^" => Some(K::Sci(S::Power)),
            "!" => Some(K::Sci(S::Fact)),
            _ => None,
        },
        Key::Named(Named::Enter) => Some(K::Equals),
        Key::Named(Named::Backspace) => Some(K::Back),
        Key::Named(Named::Escape | Named::Delete) => Some(K::Clear),
        Key::Named(Named::F9) => Some(K::Negate),
        _ => None,
    }
}

fn update(c: &mut Calculator, message: Message) -> Task<Message> {
    match message {
        Message::Tab(t) => c.tab = t,
        Message::Press(k) => press(c, k),
        Message::Key(key, mods) => {
            // Finance's boxes take the typing themselves.
            if c.tab == Tab::Finance {
                return Task::none();
            }
            if mods.control() && key.as_ref() == Key::Character("c") {
                return update(c, Message::Copy);
            }
            if let Some(k) = key_for(&key, mods) {
                press(c, k);
            }
        }
        Message::Copy => {
            let value = match c.tab {
                Tab::Basic => c.calc.value().map(Dec::plain),
                Tab::Scientific => match c.sci.result {
                    Some(Some(v)) => Some(sci_math::plain(v)),
                    _ => None,
                },
                Tab::Finance => None,
            };
            if let Some(v) = value {
                c.copied = Some(Instant::now());
                return iced::clipboard::write(v);
            }
        }
        Message::ToggleTape => c.tape_shown = !c.tape_shown,
        Message::ClearTape => c.tape.clear(),
        Message::UseResult(i) => {
            if let Some(line) = c.tape.get(i).cloned() {
                match c.tab {
                    Tab::Basic => {
                        if let Some(d) = Dec::parse(&line.plain) {
                            c.calc.use_number(d);
                        }
                    }
                    Tab::Scientific => {
                        c.sci.go_on(false);
                        c.sci.pieces.push(line.plain);
                    }
                    Tab::Finance => {}
                }
                if c.width < narrow_below(c.tab) {
                    c.tape_shown = false;
                }
            }
        }
        Message::Form(f) => c.form = f,
        Message::Typed(f, t) => c.boxes[f as usize] = t,
        Message::Margin(m) => c.margin = m,
        Message::Resized(size) => c.width = size.width,
        Message::LookChanged => c.look = Look::load(),
        Message::Tick => {
            if c.lit.is_some_and(|(_, t)| t.elapsed() > FLASH) {
                c.lit = None;
            }
            if c.copied
                .is_some_and(|t| t.elapsed() > Duration::from_secs(2))
            {
                c.copied = None;
            }
        }
    }
    Task::none()
}

/// Corner roundness from the theme (D97): square themes get square keys,
/// round ones round keys, never rounder than `most`.
fn corners(look: Look, most: f32) -> f32 {
    look.corner.min(most)
}

fn narrow_below(tab: Tab) -> f32 {
    if tab == Tab::Scientific {
        NARROW_SCIENTIFIC
    } else {
        NARROW
    }
}

/// A key's face colour, edge colour and text colour (your picture, D97
/// style pass): every key the same soft face with a thin edge; operators
/// tinted with the accent; = solid accent. Made from the theme's colours.
fn key_colors(look: Look, k: K) -> (Color, Color, Color) {
    let surface = solid(look.surface);
    match k {
        K::Equals => (look.accent, look.accent, look.on_accent),
        K::Op(_) => (
            over(look.accent, 0.20, surface),
            over(look.accent, 0.34, surface),
            over(look.accent, 0.45, look.text),
        ),
        _ => (
            over(look.ink, 0.07, surface),
            over(look.ink, 0.15, surface),
            look.text,
        ),
    }
}

/// The theme's font, a little heavier (the picture's keys and answer).
fn medium(look: Look) -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Medium,
        ..look.font
    }
}

fn key_button(c: &Calculator, k: K) -> Element<'_, Message> {
    let look = c.look;
    let lit = c.lit.is_some_and(|(l, _)| l == k) || (k == K::Sci(S::Second) && c.sci.second);
    let (base, edge, fg) = key_colors(look, k);
    let size = if matches!(k, K::Sci(_)) { 15 } else { 19 };
    button(
        container(text(label(c, k)).size(size).color(fg).font(medium(look)))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(0)
    .style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered);
        let pressed = lit || matches!(status, button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if pressed {
                over(look.ink, 0.20, base)
            } else if hover {
                over(look.ink, 0.08, base)
            } else {
                base
            })),
            text_color: fg,
            border: Border {
                radius: corners(look, 8.0).into(),
                color: if lit { look.accent } else { edge },
                width: if lit { 2.0 } else { 1.0 },
            },
            ..button::Style::default()
        }
    })
    .on_press(Message::Press(k))
    .into()
}

/// Choices joined into one switch (your picture): the chosen one filled
/// with the accent. Used for the tabs and Finance's forms.
fn switch<'a>(look: Look, rtl: bool, parts: Vec<(&'a str, Message, bool)>) -> Element<'a, Message> {
    let mut row_parts: Vec<Element<'a, Message>> = parts
        .into_iter()
        .map(|(name, msg, on)| {
            button(
                text(name)
                    .size(14)
                    .font(medium(look))
                    .color(if on { look.on_accent } else { look.text_2 })
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(move |_, status| button::Style {
                background: if on {
                    Some(Background::Color(look.accent))
                } else if status == button::Status::Hovered {
                    Some(Background::Color(over(look.ink, 0.08, solid(look.surface))))
                } else {
                    None
                },
                text_color: look.text,
                border: Border {
                    radius: corners(look, 8.0).into(),
                    ..Border::default()
                },
                ..button::Style::default()
            })
            .on_press(msg)
            .into()
        })
        .collect();
    if rtl {
        row_parts.reverse();
    }
    container(Row::with_children(row_parts).spacing(4))
        .padding(4)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(over(look.ink, 0.05, solid(look.surface)))),
            border: Border {
                radius: corners(look, 11.0).into(),
                color: over(look.ink, 0.12, solid(look.surface)),
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// A small text link inside the display ("Copy", "History").
fn link<'a>(look: Look, words: &'a str, msg: Message, on: bool) -> Element<'a, Message> {
    button(
        text(words)
            .size(13)
            .font(look.font)
            .color(if on { look.accent } else { look.text_2 }),
    )
    .padding([2, 6])
    .style(move |_, status| button::Style {
        background: (status == button::Status::Hovered).then_some(Background::Color(over(
            look.ink,
            0.08,
            solid(look.surface),
        ))),
        text_color: look.text_2,
        border: Border {
            radius: corners(look, 5.0).into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .on_press(msg)
    .into()
}

fn small_button<'a>(look: Look, label: &'a str, msg: Message, on: bool) -> Element<'a, Message> {
    button(text(label).size(13).font(look.font))
        .padding([6, 12])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(over(
                look.ink,
                if on || status == button::Status::Hovered {
                    0.14
                } else {
                    0.06
                },
                solid(look.surface),
            ))),
            text_color: look.text,
            border: Border {
                radius: corners(look, 8.0).into(),
                color: if on { look.accent } else { look.line },
                width: 1.0,
            },
            ..button::Style::default()
        })
        .on_press(msg)
        .into()
}

/// The display: the expression above, the number or answer below.
fn display(c: &Calculator) -> Element<'_, Message> {
    let look = c.look;
    let (small, big, error, note) = match c.tab {
        Tab::Scientific => {
            let s = &c.sci;
            let expression = s.expression();
            let mode = format!(
                "{}{}",
                if s.radians { "Rad" } else { "Deg" },
                if s.second { " · 2nd" } else { "" }
            );
            match s.result {
                None => (
                    String::new(),
                    if expression.is_empty() {
                        "0".into()
                    } else {
                        expression
                    },
                    false,
                    mode,
                ),
                Some(Some(v)) => (format!("{expression} ="), sci_math::display(v), false, mode),
                Some(None) => (expression, t("Error").into(), true, mode),
            }
        }
        _ => (
            c.calc.expression().to_string(),
            c.calc.display(),
            c.calc.is_error(),
            String::new(),
        ),
    };
    // Long numbers get a smaller size so they always fit on one line.
    let size = match big.chars().count() {
        0..=10 => 40,
        11..=15 => 32,
        16..=24 => 24,
        _ => 18,
    };
    let align = if c.rtl {
        iced::alignment::Horizontal::Left
    } else {
        iced::alignment::Horizontal::Right
    };
    // The top line: Deg/Rad as a chip (Scientific), Copy, and History
    // on the far side (your picture).
    let chip: Element<'_, Message> = if note.is_empty() {
        Space::new().width(0).into()
    } else {
        container(
            text(note.to_uppercase())
                .size(11)
                .font(medium(look))
                .color(look.text_2),
        )
        .padding([2, 7])
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(over(look.ink, 0.12, solid(look.surface)))),
            border: Border {
                radius: corners(look, 4.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
    };
    let mut top = vec![
        chip,
        link(
            look,
            if c.copied.is_some() { t("Copied") } else { t("Copy") },
            Message::Copy,
            false,
        ),
        Space::new().width(Length::Fill).into(),
        link(look, t("History"), Message::ToggleTape, c.tape_shown),
    ];
    if c.rtl {
        top.reverse();
    }
    // A touch darker than the window (lighter on light themes), with a
    // thin edge: the picture's display.
    let face = if look.light {
        over(Color::WHITE, 0.55, solid(look.surface))
    } else {
        over(Color::BLACK, 0.18, solid(look.surface))
    };
    container(
        column![
            Row::with_children(top)
                .spacing(6)
                .align_y(Alignment::Center),
            text(small)
                .size(14)
                .font(look.font)
                .color(look.text_2)
                .wrapping(iced::widget::text::Wrapping::None)
                .width(Length::Fill)
                .align_x(align),
            text(big)
                .size(size)
                .font(iced::Font {
                    weight: iced::font::Weight::Semibold,
                    ..look.font
                })
                .color(if error { look.red } else { look.text })
                .wrapping(iced::widget::text::Wrapping::None)
                .width(Length::Fill)
                .align_x(align),
        ]
        .spacing(2),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .clip(true)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(face)),
        border: Border {
            radius: corners(look, 12.0).into(),
            color: over(look.ink, 0.12, solid(look.surface)),
            width: 1.0,
        },
        ..container::Style::default()
    })
    .into()
}

fn key_block<'a>(c: &'a Calculator, keys: &[[K; 4]; 5]) -> Element<'a, Message> {
    let mut rows = Column::new().spacing(7).height(Length::Fill);
    for r in keys {
        let mut keys: Vec<Element<'_, Message>> = r.iter().map(|k| key_button(c, *k)).collect();
        if c.rtl {
            keys.reverse();
        }
        rows = rows.push(Row::with_children(keys).spacing(7).height(Length::Fill));
    }
    rows.into()
}

fn keypad(c: &Calculator) -> Element<'_, Message> {
    if c.tab != Tab::Scientific {
        return key_block(c, &KEYS);
    }
    let mut halves = vec![key_block(c, &SCI_KEYS), key_block(c, &KEYS)];
    if c.rtl {
        halves.reverse();
    }
    Row::with_children(halves)
        .spacing(14)
        .height(Length::Fill)
        .into()
}

fn tape(c: &Calculator) -> Element<'_, Message> {
    let look = c.look;
    let mut list = Column::new().spacing(2);
    if c.tape.is_empty() {
        list = list.push(
            text(t("Finished calculations appear here. Click one to use its result."))
                .size(13)
                .color(look.text_2),
        );
    }
    for (i, line) in c.tape.iter().enumerate().rev() {
        list =
            list.push(
                button(
                    column![
                        text(line.expression.clone())
                            .font(look.font)
                            .size(12)
                            .color(look.text_2)
                            .wrapping(iced::widget::text::Wrapping::None),
                        text(format!("= {}", line.result))
                            .font(look.font)
                            .size(15)
                            .color(look.text)
                            .wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .spacing(2),
                )
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |_, status| button::Style {
                    background: (status == button::Status::Hovered)
                        .then_some(Background::Color(over(look.ink, 0.08, solid(look.surface)))),
                    text_color: look.text,
                    border: Border {
                        radius: corners(look, 6.0).into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Message::UseResult(i)),
            );
    }
    let mut head = vec![
        text(t("History"))
            .size(14)
            .font(medium(look))
            .color(look.text)
            .into(),
        Space::new().width(Length::Fill).into(),
        small_button(look, t("Clear"), Message::ClearTape, false),
    ];
    if c.rtl {
        head.reverse();
    }
    column![
        Row::with_children(head).align_y(Alignment::Center),
        meridian_shell::style::scroll(look, list).height(Length::Fill),
    ]
    .spacing(8)
    .into()
}

// ------------------------------------------------------------- Finance

/// A labelled box in a Finance form.
fn field<'a>(c: &'a Calculator, label: &'a str, f: F, hint: &'a str) -> Element<'a, Message> {
    column![
        text(label).size(13).color(c.look.text_2).font(c.look.font),
        // "e.g." so an example isn't mistaken for a value typed in.
        text_input(&tf("e.g. {hint}", &[("hint", &hint)]), &c.boxes[f as usize])
            .on_input(move |t| Message::Typed(f, t))
            .padding([7, 10])
            .size(15),
    ]
    .spacing(4)
    .width(Length::Fill)
    .into()
}

/// The answers of a form: the first one large.
fn answers<'a>(look: Look, lines: Vec<(&'a str, String)>, empty: &'a str) -> Element<'a, Message> {
    let inner: Element<'a, Message> = if lines.is_empty() {
        text(empty)
            .size(13)
            .color(look.text_2)
            .font(look.font)
            .into()
    } else {
        let mut col = Column::new().spacing(6);
        for (i, (name, value)) in lines.into_iter().enumerate() {
            col = col.push(
                row![
                    text(name)
                        .size(14)
                        .color(look.text_2)
                        .font(look.font)
                        .width(Length::Fill),
                    text(value)
                        .font(look.font)
                        .size(if i == 0 { 24 } else { 16 })
                        .color(look.text),
                ]
                .align_y(Alignment::Center),
            );
        }
        col.into()
    };
    container(inner)
        .padding([12, 14])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(solid(look.surface_2))),
            border: Border {
                radius: corners(look, 10.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn number(c: &Calculator, f: F) -> Option<f64> {
    fin_math::parse(&c.boxes[f as usize])
}

/// A heading inside a form.
fn subheading(look: Look, words: &str) -> Element<'_, Message> {
    text(words).size(15).color(look.text).font(look.font).into()
}

fn finance(c: &Calculator) -> Element<'_, Message> {
    let look = c.look;
    let forms = switch(
        look,
        c.rtl,
        vec![
            (t("Loan"), Message::Form(Form::Loan), c.form == Form::Loan),
            (
                t("Savings"),
                Message::Form(Form::Savings),
                c.form == Form::Savings,
            ),
            (
                t("Percent"),
                Message::Form(Form::Percent),
                c.form == Form::Percent,
            ),
        ],
    );
    let body: Element<'_, Message> = match c.form {
        Form::Loan => {
            let result = match (
                number(c, F::LoanAmount),
                number(c, F::LoanRate),
                number(c, F::LoanYears),
            ) {
                (Some(a), Some(r), Some(y)) => fin_math::loan(a, r, y),
                _ => None,
            };
            column![
                subheading(look, t("Loan or mortgage")),
                fields![c;
                    field(c, t("Amount borrowed"), F::LoanAmount, "250,000"),
                    field(c, t("Yearly interest rate (%)"), F::LoanRate, "6"),
                    field(c, t("Years"), F::LoanYears, "30"),
                ]
                .spacing(10),
                answers(
                    look,
                    result
                        .map(|(m, total, i)| {
                            vec![
                                (t("Monthly payment"), fin_math::money(m)),
                                (t("Total paid"), fin_math::money(total)),
                                (t("Total interest"), fin_math::money(i)),
                            ]
                        })
                        .unwrap_or_default(),
                    t("Fill in the amount, the yearly interest rate and the years."),
                ),
            ]
            .spacing(12)
            .into()
        }
        Form::Savings => {
            let monthly = if c.boxes[F::SaveMonthly as usize].trim().is_empty() {
                Some(0.0)
            } else {
                number(c, F::SaveMonthly)
            };
            let start = if c.boxes[F::SaveStart as usize].trim().is_empty() {
                Some(0.0)
            } else {
                number(c, F::SaveStart)
            };
            let result = match (
                start,
                monthly,
                number(c, F::SaveRate),
                number(c, F::SaveYears),
            ) {
                (Some(s), Some(m), Some(r), Some(y)) => fin_math::savings(s, m, r, y),
                _ => None,
            };
            column![
                subheading(look, t("Savings growth")),
                fields![c;
                    field(c, t("Starting amount"), F::SaveStart, "10,000"),
                    field(c, t("Each month (optional)"), F::SaveMonthly, "100"),
                ]
                .spacing(10),
                fields![c;
                    field(c, t("Yearly interest rate (%)"), F::SaveRate, "5"),
                    field(c, t("Years"), F::SaveYears, "10"),
                ]
                .spacing(10),
                answers(
                    look,
                    result
                        .map(|(e, p, i)| {
                            vec![
                                (t("You'll have"), fin_math::money(e)),
                                (t("You put in"), fin_math::money(p)),
                                (t("Interest earned"), fin_math::money(i)),
                            ]
                        })
                        .unwrap_or_default(),
                    t("Fill in a starting amount or a monthly amount, the yearly interest rate and the years. Interest is added every month."),
                ),
            ]
            .spacing(12)
            .into()
        }
        Form::Percent => {
            let change = match (number(c, F::ChangeFrom), number(c, F::ChangeTo)) {
                (Some(a), Some(b)) => fin_math::change(a, b),
                _ => None,
            };
            let discount = match (number(c, F::DiscountPrice), number(c, F::DiscountOff)) {
                (Some(p), Some(o)) => fin_math::discount(p, o),
                _ => None,
            };
            let markup = match (number(c, F::MarkupCost), number(c, F::MarkupPercent)) {
                (Some(cost), Some(p)) if c.margin => fin_math::margin(cost, p),
                (Some(cost), Some(p)) => fin_math::markup(cost, p),
                _ => None,
            };
            let kinds = switch(
                look,
                c.rtl,
                vec![
                    (t("Markup on cost"), Message::Margin(false), !c.margin),
                    (t("Profit margin on price"), Message::Margin(true), c.margin),
                ],
            );
            column![
                subheading(look, t("Percent change")),
                fields![c;
                    field(c, t("From"), F::ChangeFrom, "80"),
                    field(c, t("To"), F::ChangeTo, "100"),
                ]
                .spacing(10),
                answers(
                    look,
                    change
                        .map(|p| vec![(
                            t("Change"),
                            format!("{}{}", if p > 0.0 { "+" } else { "" }, fin_math::percent(p))
                        )])
                        .unwrap_or_default(),
                    t("Fill in both numbers."),
                ),
                subheading(look, t("Discount")),
                fields![c;
                    field(c, t("Price"), F::DiscountPrice, "80"),
                    field(c, t("Discount (%)"), F::DiscountOff, "25"),
                ]
                .spacing(10),
                answers(
                    look,
                    discount
                        .map(|(p, s)| {
                            vec![
                                (t("New price"), fin_math::money(p)),
                                (t("You save"), fin_math::money(s)),
                            ]
                        })
                        .unwrap_or_default(),
                    t("Fill in the price and the discount."),
                ),
                subheading(look, t("Markup or margin")),
                kinds,
                fields![c;
                    field(c, t("Cost"), F::MarkupCost, "50"),
                    field(
                        c,
                        if c.margin { t("Margin (%)") } else { t("Markup (%)") },
                        F::MarkupPercent,
                        "40"
                    ),
                ]
                .spacing(10),
                answers(
                    look,
                    markup
                        .map(|(p, profit)| {
                            vec![
                                (t("Price"), fin_math::money(p)),
                                (t("Profit"), fin_math::money(profit)),
                            ]
                        })
                        .unwrap_or_default(),
                    t("Fill in the cost and the percent."),
                ),
            ]
            .spacing(12)
            .into()
        }
    };
    column![
        forms,
        meridian_shell::style::scroll(look, container(body).padding(iced::Padding::ZERO.right(12))).height(Length::Fill),
    ]
    .spacing(14)
    .height(Length::Fill)
    .into()
}

fn view(c: &Calculator) -> Element<'_, Message> {
    let look = c.look;
    let narrow = c.width < narrow_below(c.tab);
    let tools = switch(
        look,
        c.rtl,
        vec![
            (t("Standard"), Message::Tab(Tab::Basic), c.tab == Tab::Basic),
            (
                t("Scientific"),
                Message::Tab(Tab::Scientific),
                c.tab == Tab::Scientific,
            ),
            (t("Finance"), Message::Tab(Tab::Finance), c.tab == Tab::Finance),
        ],
    );
    if c.tab == Tab::Finance {
        return container(column![tools, finance(c)].spacing(14))
            .padding(16)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }
    let main: Element<'_, Message> = if narrow && c.tape_shown {
        // Narrow: the tape takes the keys' place until a result is used.
        tape(c)
    } else {
        keypad(c)
    };
    let left = column![tools, display(c), main]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill);
    let body: Element<'_, Message> = if c.tape_shown && !narrow {
        let line = container(Space::new().width(1).height(Length::Fill)).style(move |_: &Theme| {
            container::Style {
                background: Some(Background::Color(solid(look.line))),
                ..container::Style::default()
            }
        });
        let mut parts: Vec<Element<'_, Message>> = vec![
            left.into(),
            line.into(),
            container(tape(c)).width(TAPE_W).into(),
        ];
        if c.rtl {
            parts.reverse();
        }
        Row::with_children(parts).spacing(14).into()
    } else {
        left.into()
    };
    container(body)
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn subscription(c: &Calculator) -> Subscription<Message> {
    let events = iced::event::listen_with(|event, _, _| match event {
        // `modified_key` is the key with Shift applied ("+" rather than
        // "="), so +, * and % can be typed on any keyboard.
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            modified_key,
            modifiers,
            ..
        }) => Some(Message::Key(modified_key, modifiers)),
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        _ => None,
    });
    let mut subs = vec![
        events,
        Subscription::run(meridian_shell::style::appearance_changes).map(|()| Message::LookChanged),
    ];
    if c.lit.is_some() || c.copied.is_some() {
        subs.push(iced::time::every(Duration::from_millis(50)).map(|_| Message::Tick));
    }
    Subscription::batch(subs)
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();
    let look = Look::load();
    iced::application(
        move || {
            (
                Calculator {
                    look,
                    rtl: meridian_shell::style::is_rtl(),
                    tab: Tab::Basic,
                    calc: Calc::default(),
                    sci: Sci::default(),
                    form: Form::Loan,
                    boxes: Default::default(),
                    margin: false,
                    tape: Vec::new(),
                    // History opens with the History link (your picture).
                    tape_shown: false,
                    width: 380.0,
                    lit: None,
                    copied: None,
                },
                Task::none(),
            )
        },
        update,
        view,
    )
    .title(|_: &Calculator| t("Calculator").to_string())
    .theme(|c: &Calculator| c.look.theme())
    .style(|c: &Calculator, _t: &Theme| iced::theme::Style {
        background_color: c.look.surface,
        text_color: c.look.text,
    })
    .default_font(look.font)
    .subscription(subscription)
    .window(iced::window::Settings {
        // See-through themes, with blur behind (D88).
        transparent: true,
        size: START,
        // See docs/window-sizes.md: below 560 wide (820 in Scientific) the
        // history takes turns with the keys.
        min_size: Some(iced::Size::new(300.0, 440.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-calculator".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calculator() -> Calculator {
        Calculator {
            look: Look::load(),
            rtl: false,
            tab: Tab::Scientific,
            calc: Calc::default(),
            sci: Sci::default(),
            form: Form::Loan,
            boxes: Default::default(),
            margin: false,
            tape: Vec::new(),
            tape_shown: true,
            width: 900.0,
            lit: None,
            copied: None,
        }
    }

    fn keys(c: &mut Calculator, ks: &[K]) {
        for k in ks {
            press(c, *k);
        }
    }

    #[test]
    fn scientific_keys_build_the_expression() {
        let mut c = calculator();
        keys(
            &mut c,
            &[
                K::Sci(S::Sin),
                K::Digit(3),
                K::Digit(0),
                K::Sci(S::Close),
                K::Op(Op::Add),
                K::Digit(2),
                K::Sci(S::Square),
            ],
        );
        assert_eq!(c.sci.expression(), "sin(30)+2²");
        press(&mut c, K::Equals);
        assert_eq!(c.sci.result, Some(Some(4.5)));
        assert_eq!(c.tape.len(), 1);
        // An operation goes on from the answer...
        keys(&mut c, &[K::Op(Op::Mul), K::Digit(2), K::Equals]);
        assert_eq!(c.sci.result, Some(Some(9.0)));
        // ...a number starts afresh.
        keys(&mut c, &[K::Digit(7)]);
        assert_eq!(c.sci.expression(), "7");
    }

    #[test]
    fn second_gives_the_inverse_once_and_back_removes_a_whole_key() {
        let mut c = calculator();
        keys(&mut c, &[K::Sci(S::Second), K::Sci(S::Sin)]);
        assert_eq!(c.sci.expression(), "sin⁻¹(");
        assert!(!c.sci.second);
        press(&mut c, K::Back);
        assert_eq!(c.sci.expression(), "");
    }

    #[test]
    fn errors_show_and_clear() {
        let mut c = calculator();
        keys(
            &mut c,
            &[K::Digit(1), K::Op(Op::Div), K::Digit(0), K::Equals],
        );
        assert_eq!(c.sci.result, Some(None));
        assert!(c.tape.is_empty());
        press(&mut c, K::Digit(5));
        assert_eq!(c.sci.expression(), "5");
    }

    #[test]
    fn basic_is_unchanged() {
        let mut c = calculator();
        c.tab = Tab::Basic;
        keys(
            &mut c,
            &[
                K::Digit(2),
                K::Op(Op::Add),
                K::Digit(3),
                K::Op(Op::Mul),
                K::Digit(4),
                K::Equals,
            ],
        );
        assert_eq!(c.calc.display(), "20");
        assert_eq!(c.tape.first().map(|l| l.plain.as_str()), Some("20"));
    }
}
