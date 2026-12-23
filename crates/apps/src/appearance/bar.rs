//! The top bar: its designs, blur and transparency.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

/// A small drawing of a top bar design: `design` is full, floating or
/// islands, `shape` the islands' shape, `edges` the glowing outline colours
/// (two, alternating) when that is on.
pub(super) fn bar_preview<'a>(
    design: &str,
    shape: &str,
    edges: Option<(Color, Color)>,
    look: Look,
) -> Element<'a, Message> {
    let dark = Color::from_rgba8(0x0A, 0x0B, 0x10, 0.75);
    let block = |w: Length, r: f32, edge: Option<Color>| -> Element<'a, Message> {
        container(Space::new())
            .width(w)
            .height(14)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(dark)),
                border: Border {
                    radius: r.into(),
                    color: edge.unwrap_or(Color::TRANSPARENT),
                    width: if edge.is_some() { 1.0 } else { 0.0 },
                },
                ..container::Style::default()
            })
            .into()
    };
    let island = |w: u32, i: usize| -> Element<'a, Message> {
        let edge = edges.map(|(a, b)| if i.is_multiple_of(2) { a } else { b });
        match shape {
            "parallelogram" => image(parallelogram(w, 14, dark, edge, i == 0, i == 3))
                .width(w as f32)
                .height(14)
                .into(),
            "rectangle" => block(Length::Fixed(w as f32), 1.0, edge),
            _ => block(Length::Fixed(w as f32), 7.0, edge),
        }
    };
    let bar: Element<'a, Message> = match design {
        "floating" => {
            let edge = edges.map(|(a, _)| a);
            container(block(Length::Fill, 6.0, edge)).padding(4).into()
        }
        "islands" => container(
            row![
                island(32, 0),
                Space::new().width(Length::Fill),
                island(28, 1),
                island(32, 2),
                island(26, 3),
            ]
            .spacing(2),
        )
        .padding(4)
        .into(),
        _ => {
            let line = edges.map(|(a, _)| {
                container(Space::new())
                    .width(Length::Fill)
                    .height(2)
                    .style(move |_: &Theme| container::Style {
                        background: Some(Background::Color(a)),
                        ..container::Style::default()
                    })
            });
            let mut b = column![block(Length::Fill, 0.0, None)];
            if let Some(l) = line {
                b = b.push(l);
            }
            b.into()
        }
    };
    container(column![bar, Space::new().height(Length::Fill)])
        .width(150)
        .height(56)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0x5A, 0x5E, 0x65))),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A small parallelogram picture (for the previews), `w` by `h` pixels,
/// leaning right as steeply as the bar's, filled with `fill` and edged with
/// `edge` if given. `upright_left` / `upright_right`: that side is straight
/// (the bar's outer ends).
pub(super) fn parallelogram(
    w: u32,
    h: u32,
    fill: Color,
    edge: Option<Color>,
    upright_left: bool,
    upright_right: bool,
) -> image::Handle {
    let skew = h as f32 * 0.75;
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (mut inside, mut line) = (0u32, 0u32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let fy = y as f32 + (sy as f32 + 0.5) / 4.0;
                    let shift = skew * (1.0 - fy / h as f32);
                    let l = if upright_left { 0.0 } else { shift };
                    let r = if upright_right {
                        w as f32
                    } else {
                        w as f32 - skew + shift
                    };
                    if fx < l || fx > r {
                        continue;
                    }
                    inside += 1;
                    let near = fx - l < 1.0 || r - fx < 1.0 || fy < 1.0 || fy > h as f32 - 1.0;
                    if edge.is_some() && near {
                        line += 1;
                    }
                }
            }
            let fill_a = fill.a * (inside - line) as f32 / 16.0;
            let line_a = line as f32 / 16.0;
            let e = edge.unwrap_or(fill);
            let a = fill_a + line_a;
            let mix = |f: f32, g: f32| {
                if a > 0.0 {
                    ((f * fill_a + g * line_a) / a * 255.0).round() as u8
                } else {
                    0
                }
            };
            px.extend_from_slice(&[
                mix(fill.r, e.r),
                mix(fill.g, e.g),
                mix(fill.b, e.b),
                (a.min(1.0) * 255.0).round() as u8,
            ]);
        }
    }
    image::Handle::from_rgba(w, h, px)
}

pub(super) fn bar_section(a: &App) -> Element<'_, Message> {
    use meridian_config::appearance::{IslandShape, TopBarStyle};
    let look = a.look;
    let can = a.can_change() && !a.managed("top_bar") && !a.managed("island_shape");
    let current_shape = match a.appearance.island_shape {
        IslandShape::Rounded => "rounded",
        IslandShape::Rectangle => "rectangle",
        IslandShape::Parallelogram => "parallelogram",
    };
    let current = match a.appearance.top_bar {
        TopBarStyle::Full => ("full", ""),
        TopBarStyle::Floating => ("floating", ""),
        TopBarStyle::Islands => ("islands", current_shape),
    };
    let c = a.appearance.colors;
    let edges = a.appearance.island_outline.then(|| {
        a.appearance
            .island_outline_color
            .map(iced)
            .map(|col| (col, col))
            .unwrap_or((iced(c.accent), iced(c.accent_2)))
    });
    // Every design as its own picture (your answer after D34).
    let mut designs = Row::new().spacing(10);
    for (design, shape, name) in [
        ("full", "", t("Full width")),
        ("floating", "", t("Floating")),
        ("islands", "rounded", t("Rounded islands")),
        ("islands", "rectangle", t("Rectangle islands")),
        ("islands", "parallelogram", t("Parallelogram islands")),
    ] {
        designs = designs.push(choice(
            look,
            column![
                bar_preview(design, shape, edges, look),
                text(name).size(13).color(look.text)
            ]
            .spacing(6)
            .into(),
            current == (design, shape),
            can.then_some(Message::SetBar(design, shape)),
        ));
    }
    let mut col = column![designs.wrap()].spacing(14);

    // Glowing outline for all top bar styles (bottom line on full width,
    // border all round on floating, edges on islands).
    {
        let can_edge = a.can_change() && !a.managed("island_outline");
        let on = a.appearance.island_outline;
        let mut row_edge = Row::new().spacing(10).align_y(Alignment::Center);
        row_edge = row_edge.push(
            column![
                text(t("Glowing outline")).size(14).color(look.text),
                text(t("Add a glowing coloured edge to the top bar."))
                    .size(12)
                    .color(look.text_2),
            ]
            .spacing(2)
            .width(Length::Fill),
        );
        for (key, name) in [("on", t("On")), ("off", t("Off"))] {
            row_edge = row_edge.push(choice(
                look,
                text(name).size(13).color(look.text).into(),
                on == (key == "on"),
                can_edge.then(|| Message::Set("island_outline", key.to_string())),
            ));
        }
        col = col.push(row_edge);

        // Let users choose a custom color for the glowing outline right below it.
        let can_edge_color = a.can_change() && !a.managed("island_outline_color");
        let raw_color = a.value("island_outline_color");
        let auto_color = raw_color == "auto" || raw_color.is_empty();
        let current_edge = a
            .appearance
            .island_outline_color
            .unwrap_or(a.appearance.colors.accent);
        let state_label = if a.managed("island_outline_color") {
            t("Managed").to_string()
        } else if auto_color {
            t("Automatic").to_string()
        } else {
            current_edge.hex()
        };
        let mut row_color = Row::new().spacing(10).align_y(Alignment::Center);
        row_color = row_color.push(
            text(t("Outline color"))
                .size(14)
                .color(look.text)
                .width(Length::Fill),
        );
        row_color = row_color.push(text(state_label).size(12).color(look.text_2));
        row_color = row_color.push(
            button(swatch(iced(current_edge), 44.0, 22.0))
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press_maybe(
                    can_edge_color.then_some(Message::Edit("island_outline_color")),
                ),
        );
        row_color = row_color.push(small_button(
            look,
            t("Reset"),
            (can_edge_color && !auto_color).then_some(Message::Reset("island_outline_color")),
        ));
        col = col.push(row_color);
        if a.editing
            .as_ref()
            .is_some_and(|e| e.key == "island_outline_color")
        {
            col = col.push(wheel_editor(a));
        }
    }

    let can_center = a.can_change() && !a.managed("top_bar_center");
    let clock_centered = a.appearance.clock_centered;
    let mut row_center = Row::new().spacing(10).align_y(Alignment::Center);
    row_center = row_center.push(
        column![
            text(t("Top bar layout")).size(14).color(look.text),
            text(t(
                "Keep the media icon centered, or center the clock with the media icon on the right.",
            ))
            .size(12)
            .color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [
        ("media", t("Media centered")),
        ("clock", t("Clock centered")),
    ] {
        row_center = row_center.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            clock_centered == (key == "clock"),
            can_center.then(|| Message::Set("top_bar_center", key.to_string())),
        ));
    }
    col = col.push(row_center);

    card(look, col.into())
}

/// Live mini window preview for the Windows tab.
fn window_preview(a: &App) -> Element<'_, Message> {
    use appearance::TitlePos;
    let look = a.look;
    let th = a.title_bar_height.round().clamp(22.0, 40.0);
    let btns_left = a.appearance.window_buttons_left;
    let send_pos = a.appearance.send_to_pos;
    let title_pos = a.appearance.window_title_pos;

    let radius: f32 = match a.value("window_corners").as_str() {
        "round" => 12.0,
        "square" => 0.0,
        _ => a.appearance.style.radius.unwrap_or(10) as f32,
    };

    let circle_btns = a.appearance.style.button_boxes.as_deref() == Some("circle");
    let round_box_btns = a.appearance.style.button_boxes.as_deref() == Some("box")
        && radius > 0.0
        && a.appearance.style.corners.as_deref() != Some("cut");
    let btn_box = |sym: &'static str| -> Element<'_, Message> {
        let btn_r: f32 = if circle_btns {
            9.0
        } else if round_box_btns {
            5.0
        } else {
            2.0
        };
        container(text(sym).size(11).color(look.text_2))
            .width(18)
            .height(18)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(Alignment::Center)
            .style(move |_: &Theme| container::Style {
                border: Border {
                    radius: btn_r.into(),
                    color: look.line,
                    width: 1.0,
                },
                ..container::Style::default()
            })
            .into()
    };
    let make_btns = || -> Element<'_, Message> {
        row![btn_box("−"), btn_box("□"), btn_box("×")]
            .spacing(2)
            .align_y(Alignment::Center)
            .into()
    };
    let send_icon: Element<'_, Message> = container(text("↗").size(11).color(look.accent))
        .width(20)
        .height(18)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(Alignment::Center)
        .into();
    let title_el: Element<'_, Message> = text(t("Nexus — Home"))
        .size(12)
        .color(look.text)
        .into();

    let mut left_items: Vec<Element<'_, Message>> = Vec::new();
    let mut center_items: Vec<Element<'_, Message>> = Vec::new();
    let mut right_items: Vec<Element<'_, Message>> = Vec::new();

    if btns_left {
        left_items.push(make_btns());
    }
    match send_pos {
        TitlePos::Left => left_items.push(send_icon),
        TitlePos::Center => center_items.push(send_icon),
        TitlePos::Right => right_items.push(send_icon),
    }
    if !btns_left {
        right_items.push(make_btns());
    }

    match title_pos {
        TitlePos::Left => left_items.push(title_el),
        TitlePos::Right => {
            if !btns_left || send_pos == TitlePos::Right {
                right_items.insert(0, title_el);
            } else {
                right_items.push(title_el);
            }
        }
        TitlePos::Center => {
            if send_pos == TitlePos::Center {
                center_items.insert(0, title_el);
            } else {
                center_items.push(title_el);
            }
        }
    }

    let left_row = Row::with_children(left_items)
        .spacing(6)
        .align_y(Alignment::Center);
    let center_row = Row::with_children(center_items)
        .spacing(6)
        .align_y(Alignment::Center);
    let right_row = Row::with_children(right_items)
        .spacing(6)
        .align_y(Alignment::Center);

    let bar_row = row![
        container(left_row)
            .width(Length::FillPortion(1))
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(Alignment::Center),
        container(center_row)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(Alignment::Center),
        container(right_row)
            .width(Length::FillPortion(1))
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(Alignment::Center),
    ]
    .height(th)
    .padding(iced::Padding::from([0, 8]))
    .align_y(Alignment::Center);

    let title_bar = container(bar_row)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface_2)),
            ..container::Style::default()
        });
    let divider = container(Space::new())
        .width(Length::Fill)
        .height(1)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.accent)),
            ..container::Style::default()
        });
    let body = container(Space::new().height(34)).width(Length::Fill);

    container(column![title_bar, divider, body])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                radius: radius.into(),
                color: look.accent,
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// Windows tab: live preview, title bar height, window button side,
/// Send to desktop button placement, window title alignment, and switcher shape.
pub(super) fn windows_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let mut col = column![].spacing(16);

    // Live preview + Reset all
    let can_reset = a.can_change();
    col = col.push(
        column![
            row![
                text(t("Preview")).size(14).color(look.text).width(Length::Fill),
                small_button(
                    look,
                    t("Reset all"),
                    can_reset.then_some(Message::ResetWindows),
                ),
            ]
            .align_y(Alignment::Center),
            window_preview(a),
        ]
        .spacing(8),
    );

    // 1. Title bar height (bounded 22–40 px so it stays reasonable)
    let can_height = a.can_change() && !a.managed("title_bar_height");
    let standard_h = a.value("title_bar_height") == "standard";
    let h_px = a.title_bar_height.round() as i32;
    let h_slider: Element<'_, Message> = if can_height {
        slider(
            appearance::MIN_TITLE_BAR_HEIGHT as f32..=appearance::MAX_TITLE_BAR_HEIGHT as f32,
            a.title_bar_height,
            Message::TitleBarHeight,
        )
        .step(1.0_f32)
        .on_release(Message::TitleBarHeightDone)
        .into()
    } else {
        text(t("Managed")).size(12).color(look.text_2).into()
    };
    col = col.push(
        column![
            row![
                text(t("Title bar height"))
                    .size(14)
                    .color(look.text)
                    .width(Length::Fill),
                text(if standard_h {
                    format!("{h_px} px (standard)")
                } else {
                    format!("{h_px} px")
                })
                .size(12)
                .color(look.text_2),
                small_button(
                    look,
                    t("Standard"),
                    (can_height && !standard_h).then_some(Message::Reset("title_bar_height")),
                ),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            h_slider,
        ]
        .spacing(8),
    );

    // 2. Close / Maximize / Minimize side
    let can_side = a.can_change() && !a.managed("window_buttons_side");
    let btns_left = a.appearance.window_buttons_left;
    let mut row_side = Row::new().spacing(10).align_y(Alignment::Center);
    row_side = row_side.push(
        column![
            text(t("Window buttons")).size(14).color(look.text),
            text(t("Which side holds the close, maximize, and minimize buttons."))
                .size(12)
                .color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [("left", t("Left")), ("right", t("Right"))] {
        row_side = row_side.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            btns_left == (key == "left"),
            can_side.then(|| Message::Set("window_buttons_side", key.to_string())),
        ));
    }
    col = col.push(row_side);

    // 2b. Window button shape (Theme default, Circle, Square)
    let can_btn_shape = a.can_change() && !a.managed("window_buttons_shape");
    let now_btn_shape = match a.value("window_buttons_shape").as_str() {
        "circle" => "circle",
        "box" => "box",
        _ => "theme",
    };
    let mut row_bshape = Row::new().spacing(10).align_y(Alignment::Center);
    row_bshape = row_bshape.push(
        column![
            text(t("Button shape")).size(14).color(look.text),
            text(t("Use the theme default, or force circular or square buttons."))
                .size(12)
                .color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [
        ("theme", t("Theme default")),
        ("circle", t("Circle")),
        ("box", t("Square")),
    ] {
        row_bshape = row_bshape.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            now_btn_shape == key,
            can_btn_shape.then(|| Message::Set("window_buttons_shape", key.to_string())),
        ));
    }
    col = col.push(row_bshape);

    // 3. Send to desktop button position
    let can_send = a.can_change() && !a.managed("send_to_pos");
    let now_send = a.appearance.send_to_pos.as_str();
    let mut row_send = Row::new().spacing(10).align_y(Alignment::Center);
    row_send = row_send.push(
        column![
            text(t("Send to desktop button")).size(14).color(look.text),
            text(t("Where the Send to desktop icon sits on the title bar."))
                .size(12)
                .color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [
        ("left", t("Left")),
        ("center", t("Center")),
        ("right", t("Right")),
    ] {
        row_send = row_send.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            now_send == key,
            can_send.then(|| Message::Set("send_to_pos", key.to_string())),
        ));
    }
    col = col.push(row_send);

    // 4. Window title position
    let can_title = a.can_change() && !a.managed("window_title_pos");
    let now_title = a.appearance.window_title_pos.as_str();
    let mut row_title = Row::new().spacing(10).align_y(Alignment::Center);
    row_title = row_title.push(
        column![
            text(t("Window title")).size(14).color(look.text),
            text(t("Where the window title appears (never overlaps buttons or icons)."))
                .size(12)
                .color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [
        ("left", t("Left")),
        ("center", t("Center")),
        ("right", t("Right")),
    ] {
        row_title = row_title.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            now_title == key,
            can_title.then(|| Message::Set("window_title_pos", key.to_string())),
        ));
    }
    col = col.push(row_title);

    // 5. Window switcher shape
    let can_orb = a.can_change() && !a.managed("switcher_shape");
    let now_orb = a.appearance.switcher_shape.as_deref().unwrap_or("theme");
    let mut orb_choices = Row::new().spacing(8);
    for (key, name) in [
        ("theme", t("Theme default")),
        ("circle", t("Circle")),
        ("rounded_square", t("Rounded square")),
        ("square", t("Square")),
        ("hexagon", t("Hexagon")),
        ("octagon", t("Octagon")),
        ("diamond", t("Diamond")),
    ] {
        orb_choices = orb_choices.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            now_orb == key,
            can_orb.then(|| Message::Set("switcher_shape", key.to_string())),
        ));
    }
    col = col.push(
        column![
            text(t("Window switcher shape")).size(14).color(look.text),
            text(t("The shape of the floating window switcher button."))
                .size(12)
                .color(look.text_2),
            orb_choices.wrap(),
        ]
        .spacing(6),
    );

    card(look, col.into())
}

/// Window corners (D107): the theme's own shape, or always round or
/// always square (some themes look better square).
pub(super) fn corners_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("window_corners");
    let now = match a.value("window_corners").as_str() {
        "round" => "round",
        "square" => "square",
        _ => "theme",
    };
    let mut row_corners = Row::new().spacing(10).align_y(Alignment::Center);
    row_corners = row_corners.push(
        column![
            text(t("Window corners")).size(14).color(look.text),
            text(t("Use the theme's default corners, or make every window rounded or square."))
                .size(12)
                .color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [
        ("theme", t("Theme default")),
        ("round", t("Rounded")),
        ("square", t("Square")),
    ] {
        row_corners = row_corners.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            now == key,
            can.then(|| Message::Set("window_corners", key.to_string())),
        ));
    }
    card(look, row_corners.into())
}

/// Blur behind see-through windows and the top bar (stage 3 of D88): on
/// or off. Only some themes have blur; the others say so.
pub(super) fn blur_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("blur");
    let on = a.appearance.blur;
    let has = a.appearance.style.blur;
    let note = if has {
        t("The desktop shows softly blurred behind translucent windows and the top bar. Turning it off can improve performance on older hardware.")
    } else {
        t("This theme has no blur. Story Book is solid paper by design.")
    };
    let mut row_blur = Row::new().spacing(10).align_y(Alignment::Center);
    row_blur = row_blur.push(
        column![
            text(t("Blur")).size(14).color(look.text),
            text(note).size(12).color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [("on", t("On")), ("off", t("Off"))] {
        row_blur = row_blur.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            on == (key == "on"),
            can.then(|| Message::Set("blur", key.to_string())),
        ));
    }
    card(look, row_blur.into())
}

/// How see-through the top bar is (your request after D34), shown with the
/// window transparency (D83).
pub(super) fn bar_transparency(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can_see = a.can_change() && !a.managed("top_bar_transparency");
    let auto = a.value("top_bar_transparency") == "auto";
    let percent = a.bar_transparency.round() as u8;
    let bar_slider: Element<'_, Message> = if can_see {
        slider(
            0.0..=f32::from(appearance::MAX_BAR_TRANSPARENCY),
            a.bar_transparency,
            Message::BarTransparency,
        )
        .step(1.0_f32)
        .on_release(Message::BarTransparencyDone)
        .into()
    } else {
        text(t("Managed")).size(12).color(look.text_2).into()
    };
    column![
            row![
                text(t("Top bar transparency"))
                    .size(14)
                    .color(look.text)
                    .width(Length::Fill),
                text(if auto {
                    format!("{percent}% (standard)")
                } else if percent == 0 {
                    t("0% (solid)").to_string()
                } else {
                    format!("{percent}%")
                })
                .size(12)
                .color(look.text_2),
                small_button(
                    look,
                    t("Standard"),
                    (can_see && !auto).then_some(Message::Reset("top_bar_transparency"))
                ),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            bar_slider,
            slider_legend(look, can_see, appearance::MAX_BAR_TRANSPARENCY),
        ]
        .spacing(10)
        .into()
}
