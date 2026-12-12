//! `meridian-calculator`: Meridian's Calculator (blueprint 7.5, Milestone
//! 14). A large display with the expression above the result, the keys,
//! and the **tape** on the right listing finished calculations (click one
//! to reuse its result; Clear; the Tape button hides it). Full keyboard
//! support, with the on-screen key lighting up as it is typed; Copy puts the
//! result on the clipboard (and so in the clipboard history).
//!
//! The arithmetic is in meridian-shell's `calc_math.rs` (Search uses it
//! too), with its tests.

use std::time::{Duration, Instant};

use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::{button, column, container, scrollable, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use meridian_shell::calc_math::{Calc, Dec, Op, TapeLine};
use meridian_shell::style::{over, solid, Look};

/// Below this width the tape takes turns with the keys (window-sizes.md).
const NARROW: f32 = 560.0;
const TAPE_W: f32 = 240.0;
/// How long a key stays lit after being typed.
const FLASH: Duration = Duration::from_millis(160);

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
}

impl K {
    fn label(self) -> String {
        match self {
            K::Digit(d) => d.to_string(),
            K::Point => ".".into(),
            K::Op(op) => op.symbol().to_string(),
            K::Percent => "%".into(),
            K::Negate => "±".into(),
            K::Back => "⌫".into(),
            K::Clear => "C".into(),
            K::Equals => "=".into(),
        }
    }
}

/// The keypad, row by row.
const KEYS: [[K; 4]; 5] = [
    [K::Clear, K::Negate, K::Percent, K::Op(Op::Div)],
    [K::Digit(7), K::Digit(8), K::Digit(9), K::Op(Op::Mul)],
    [K::Digit(4), K::Digit(5), K::Digit(6), K::Op(Op::Sub)],
    [K::Digit(1), K::Digit(2), K::Digit(3), K::Op(Op::Add)],
    [K::Back, K::Digit(0), K::Point, K::Equals],
];

struct Calculator {
    look: Look,
    rtl: bool,
    calc: Calc,
    tape: Vec<TapeLine>,
    tape_shown: bool,
    width: f32,
    /// The key lit up, and since when.
    lit: Option<(K, Instant)>,
    copied: Option<Instant>,
}

#[derive(Debug, Clone)]
enum Message {
    Press(K),
    Key(Key, Modifiers),
    Copy,
    ToggleTape,
    ClearTape,
    UseResult(usize),
    Resized(iced::Size),
    Tick,
}

fn press(c: &mut Calculator, k: K) {
    c.lit = Some((k, Instant::now()));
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
                c.tape.push(line);
            }
        }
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
        Message::Press(k) => press(c, k),
        Message::Key(key, mods) => {
            if mods.control() && key.as_ref() == Key::Character("c") {
                return update(c, Message::Copy);
            }
            if let Some(k) = key_for(&key, mods) {
                press(c, k);
            }
        }
        Message::Copy => {
            if let Some(v) = c.calc.value() {
                c.copied = Some(Instant::now());
                return iced::clipboard::write(v.plain());
            }
        }
        Message::ToggleTape => c.tape_shown = !c.tape_shown,
        Message::ClearTape => c.tape.clear(),
        Message::UseResult(i) => {
            if let Some(line) = c.tape.get(i) {
                let r: Dec = line.result;
                c.calc.use_number(r);
                if c.width < NARROW {
                    c.tape_shown = false;
                }
            }
        }
        Message::Resized(size) => c.width = size.width,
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

fn key_button(c: &Calculator, k: K) -> Element<'_, Message> {
    let look = c.look;
    let lit = c.lit.is_some_and(|(l, _)| l == k);
    let (base, fg) = match k {
        K::Equals => (look.accent, look.on_accent),
        K::Op(_) => (over(look.accent, 0.22, solid(look.surface)), look.text),
        K::Clear | K::Negate | K::Percent | K::Back => (solid(look.surface_3), look.text),
        _ => (solid(look.surface_2), look.text),
    };
    button(
        container(text(k.label()).size(22).color(fg))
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
                over(look.ink, 0.22, base)
            } else if hover {
                over(look.ink, 0.08, base)
            } else {
                base
            })),
            text_color: fg,
            border: Border {
                radius: 10.0.into(),
                color: if lit { look.accent } else { Color::TRANSPARENT },
                width: if lit { 2.0 } else { 0.0 },
            },
            ..button::Style::default()
        }
    })
    .on_press(Message::Press(k))
    .into()
}

fn small_button<'a>(look: Look, label: &'a str, msg: Message, on: bool) -> Element<'a, Message> {
    button(text(label).size(13))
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
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..button::Style::default()
        })
        .on_press(msg)
        .into()
}

fn display(c: &Calculator) -> Element<'_, Message> {
    let look = c.look;
    let big = c.calc.display();
    // Long numbers get a smaller size so they always fit on one line.
    let size = match big.chars().count() {
        0..=12 => 44,
        13..=17 => 34,
        _ => 26,
    };
    let align = if c.rtl {
        iced::alignment::Horizontal::Left
    } else {
        iced::alignment::Horizontal::Right
    };
    container(
        column![
            text(c.calc.expression().to_string())
                .size(15)
                .color(look.text_2)
                .wrapping(iced::widget::text::Wrapping::None)
                .width(Length::Fill)
                .align_x(align),
            text(big)
                .size(size)
                .color(if c.calc.is_error() {
                    look.red
                } else {
                    look.text
                })
                .wrapping(iced::widget::text::Wrapping::None)
                .width(Length::Fill)
                .align_x(align),
        ]
        .spacing(4),
    )
    .padding([14, 18])
    .width(Length::Fill)
    .clip(true)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(solid(look.surface_2))),
        border: Border {
            radius: 10.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

fn keypad(c: &Calculator) -> Element<'_, Message> {
    let mut rows = Column::new().spacing(8).height(Length::Fill);
    for r in KEYS {
        let mut keys: Vec<Element<'_, Message>> = r.iter().map(|k| key_button(c, *k)).collect();
        if c.rtl {
            keys.reverse();
        }
        rows = rows.push(Row::with_children(keys).spacing(8).height(Length::Fill));
    }
    rows.into()
}

fn tape(c: &Calculator) -> Element<'_, Message> {
    let look = c.look;
    let mut list = Column::new().spacing(2);
    if c.tape.is_empty() {
        list = list.push(
            text("Finished calculations appear here. Click one to use its result.")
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
                            .size(12)
                            .color(look.text_2)
                            .wrapping(iced::widget::text::Wrapping::None),
                        text(format!("= {}", line.result.display()))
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
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Message::UseResult(i)),
            );
    }
    let mut head = vec![
        text("Tape").size(14).color(look.text).into(),
        Space::new().width(Length::Fill).into(),
        small_button(look, "Clear", Message::ClearTape, false),
    ];
    if c.rtl {
        head.reverse();
    }
    column![
        Row::with_children(head).align_y(Alignment::Center),
        scrollable(list).height(Length::Fill),
    ]
    .spacing(8)
    .into()
}

fn view(c: &Calculator) -> Element<'_, Message> {
    let look = c.look;
    let narrow = c.width < NARROW;
    let mut tools = vec![
        small_button(
            look,
            if c.copied.is_some() { "Copied" } else { "Copy" },
            Message::Copy,
            false,
        ),
        Space::new().width(Length::Fill).into(),
        small_button(look, "Tape", Message::ToggleTape, c.tape_shown),
    ];
    if c.rtl {
        tools.reverse();
    }
    let main: Element<'_, Message> = if narrow && c.tape_shown {
        // Narrow: the tape takes the keys' place until a result is used.
        tape(c)
    } else {
        keypad(c)
    };
    let left = column![
        Row::with_children(tools).align_y(Alignment::Center),
        display(c),
        main
    ]
    .spacing(12)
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
    let mut subs = vec![events];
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
                    calc: Calc::default(),
                    tape: Vec::new(),
                    tape_shown: true,
                    width: 720.0,
                    lit: None,
                    copied: None,
                },
                Task::none(),
            )
        },
        update,
        view,
    )
    .title(|_: &Calculator| "Calculator".to_string())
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
        size: iced::Size::new(640.0, 520.0),
        // See docs/window-sizes.md: below 560 wide the tape takes turns
        // with the keys.
        min_size: Some(iced::Size::new(300.0, 440.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-calculator".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}
