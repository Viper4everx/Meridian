//! Colors and sizes, from theme/tokens.toml.

use iced::widget::{button, container, scrollable};
use iced::{Background, Border, Color, Theme};
use meridian_config::Tokens;

fn color(c: meridian_config::Color) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

/// Size of the bar's symbols, in pixels (24-unit grid scaled down).
pub const SYMBOL_PX: u32 = 18;

#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub bar_height: u32,
    pub bar_background: Color,
    /// Text and symbols on the top bar (the bar stays dark in every theme,
    /// decision D33), and the current pill's background.
    pub white: Color,
    /// The background of Meridian's own app windows (see-through as set).
    pub dark: Color,
    /// Text on the current pill.
    pub pill_text: Color,
    /// The current desktop pill (the bar's text colour unless the theme
    /// has its own, D88), the other pills (`None`: the text colour, faint),
    /// and how round they are.
    pub pill: Color,
    pub pill_idle: Option<Color>,
    pub pill_radius: f32,
    /// Leaning parallelogram pills (Mecha Cockpit, D88).
    pub pill_slant: bool,
    /// Hand-drawn pills with an ink edge (Swiss Ink, D88).
    pub pill_sketch: bool,
    /// The line under the top bar (all round a floating one), its width,
    /// and a glowing second line under it (D88).
    pub bar_line: Option<Color>,
    pub bar_line_w: f32,
    pub bar_glow: Option<Color>,
    /// The grid's upright lines' colour, and darker screen edges (D88).
    pub pattern_color_2: Option<Color>,
    /// The third star colour (Cosmic).
    pub pattern_color_3: Option<Color>,
    pub vignette: bool,
    /// Dividers drawn dashed (Swiss Ink, D88).
    pub dashed: bool,
    /// The current folder in Nexus's path: background and text (D88).
    pub crumb: Option<Color>,
    pub crumb_text: Option<Color>,
    pub crumb_box: Option<Color>,
    /// A font for titles only (Paper's serif, D88).
    pub title_font: Option<iced::Font>,
    /// The toolbar heading isn't bold ("regular" in the theme, D95).
    pub heading_regular: bool,
    /// Window titles in capitals (the theme's choice, D88).
    pub caps: bool,
    /// The window switcher button's shape (D88).
    pub orb: OrbShape,
    /// Floating islands with gaps (Smoked Bento, D88).
    pub islands: bool,
    /// The theme's canvas pattern (D88).
    pub pattern: Pattern,
    pub pattern_color: Color,
    pub pattern_size: f32,
    /// The folder icon's two colours (D88).
    pub folder_top: Color,
    pub folder_bottom: Color,
    /// The folder's shape, outline and mark (D88).
    pub folder_shape: meridian_icons::FolderShape,
    pub folder_stroke: Color,
    pub folder_mark: Color,
    /// Nexus's sidebar selection, section names, list details and footer
    /// (D95): see the theme settings of the same names.
    pub side_fill: Option<Color>,
    pub side_text: Option<Color>,
    pub side_bar: Option<Color>,
    pub side_box: Option<Color>,
    pub side_heading: Color,
    pub list_meta: Color,
    /// The list's names and column names (Paper's italic serif, D95).
    pub list_font: iced::Font,
    pub list_icon: Color,
    pub foot_text: Color,
    pub foot_mono: bool,
    pub foot_caps: bool,
    /// The window switcher button's own colours (D95), if the theme has.
    pub orb_colors: Option<(Color, Color, Color)>,
    pub surface: Color,
    pub surface_2: Color,
    pub surface_3: Color,
    pub text: Color,
    pub text_2: Color,
    pub accent: Color,
    /// The window outline's colour while the window is in front (the
    /// Window highlight color, the accent unless chosen).
    pub highlight: Color,
    /// Text on the accent colour (a selected button or chip).
    pub on_accent: Color,
    pub green: Color,
    pub red: Color,
    pub amber: Color,
    pub line: Color,
    /// The colour hover highlights are made of (use with a small alpha):
    /// white on dark themes, black on light ones, tinted with the accent
    /// (the visual pass's richer highlights, D29).
    pub ink: Color,
    pub radius: f32,
    /// The theme's own corner roundness (its window corners), for controls
    /// that should look like the theme: square in CRT Terminal, round in
    /// Grid Matte (the Calculator's keys, D97).
    pub corner: f32,
    /// How solid menus, panels and windows are (Appearance Studio).
    pub opacity: f32,
    pub light: bool,
    /// The chosen font.
    pub font: iced::Font,
    pub top_bar: meridian_config::appearance::TopBarStyle,
    pub island_shape: meridian_config::appearance::IslandShape,
    /// Islands with glowing coloured edges (your request after D34).
    pub island_outline: bool,
    /// Custom colour for glowing island outlines (None = theme accents).
    pub island_outline_color: Option<Color>,
    /// Messaging is on: the top bar shows its icon (D67).
    pub messages: bool,
    /// Clock centered in the top bar with a compact media icon on the right.
    pub clock_centered: bool,
    /// The theme's second accent: outlined islands alternate between it
    /// and the accent (the Neon theme's cyan and purple).
    pub accent_2: Color,
    /// Where the top bar ends (panels open below it).
    pub bar_bottom: f32,
}

/// The window switcher button's shape (D88).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OrbShape {
    Circle,
    /// A box with corners this round.
    Square(f32),
    Hexagon,
    Octagon,
    Diamond,
}

impl OrbShape {
    pub fn parse(name: Option<&str>) -> Self {
        match name {
            Some("square") => OrbShape::Square(2.0),
            Some("rounded_square") => OrbShape::Square(8.0),
            Some("hexagon") => OrbShape::Hexagon,
            Some("octagon") => OrbShape::Octagon,
            Some("diamond") => OrbShape::Diamond,
            _ => OrbShape::Circle,
        }
    }
}

/// A theme's canvas pattern (D88): drawn faintly behind the content of
/// Meridian's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    None,
    /// A dot every `pattern_size` pixels.
    Dots,
    /// Thin lines both ways, `pattern_size` apart.
    Grid,
    /// Notebook lines with a red margin rule (Paper).
    Ruled,
    /// Close horizontal lines (CRT Terminal).
    Scanlines,
    /// Rings and a cross in the middle (Mecha Cockpit).
    Radar,
    /// A starfield: three scattered layers of tiny stars (Cosmic).
    Stars,
}

impl Pattern {
    pub fn parse(name: Option<&str>) -> Self {
        match name {
            Some("dots") => Pattern::Dots,
            Some("grid") => Pattern::Grid,
            Some("ruled") => Pattern::Ruled,
            Some("scanlines") => Pattern::Scanlines,
            Some("radar") => Pattern::Radar,
            Some("stars") => Pattern::Stars,
            _ => Pattern::None,
        }
    }
}

/// Corner radius for floating islands (Smoked Bento).
pub const ISLAND_RADIUS: f32 = 14.0;
/// Gap between floating islands.
pub const ISLAND_GAP: f32 = 4.0;

/// Vertical separator between a sidebar and main pane: an island gap, a
/// Story Book dashed line, or a subtle 1px line.
pub fn divider<'a, M: 'a>(look: Look, focused: bool) -> iced::Element<'a, M> {
    if look.islands {
        return iced::widget::Space::new().width(ISLAND_GAP).into();
    }
    if look.dashed {
        return crate::pattern::dashes(outline(look, focused), false).into();
    }
    iced::widget::container(iced::widget::Space::new())
        .width(1)
        .height(iced::Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.line)),
            ..container::Style::default()
        })
        .into()
}

impl Look {
    /// The look chosen in Appearance Studio (decisions D32, D33).
    pub fn load() -> Self {
        let tokens = Tokens::installed_or_built_in();
        let a = meridian_config::appearance::Appearance::load(true);
        let c = a.colors;
        crate::symbols::set_pack(&a.icon_pack, a.flathub_own_icons);
        let opacity = a.panel_opacity as f32;
        let see_through = |col: Color| Color { a: opacity, ..col };
        let s = &a.style;
        let bar_text = s.top_bar_text.map(color).unwrap_or(Color::WHITE);
        Self {
            bar_height: tokens.top_bar.height_px,
            bar_background: Color {
                // The slider in Appearance Studio (your request).
                a: 1.0 - f32::from(a.top_bar_transparency) / 100.0,
                ..color(s.top_bar.unwrap_or(tokens.top_bar.background))
            },
            white: bar_text,
            dark: see_through(color(c.bar)),
            pill_text: s
                .pill_text
                .map(color)
                .unwrap_or(color(tokens.top_bar.background)),
            pill: s.pill.map(color).unwrap_or(bar_text),
            pill_idle: s.pill_idle.map(color),
            pill_radius: s.pill_radius.unwrap_or(10.0),
            pill_slant: s.pill_shape.as_deref() == Some("slant"),
            pill_sketch: s.pill_shape.as_deref() != Some("slant"),
            bar_line: s.top_bar_line.map(|l| Color {
                a: s.top_bar_line_opacity.unwrap_or(1.0) as f32,
                ..color(l)
            }),
            bar_line_w: s.top_bar_line_width.unwrap_or(1.0).max(1.0),
            bar_glow: s.top_bar_glow.map(color),
            pattern_color_2: s.pattern_color_2.map(|p| Color {
                a: s.pattern_opacity.unwrap_or(0.0) as f32,
                ..color(p)
            }),
            pattern_color_3: s.pattern_color_3.map(|p| Color {
                a: s.pattern_opacity.unwrap_or(0.0) as f32,
                ..color(p)
            }),
            vignette: s.vignette,
            dashed: s.dashed_lines,
            crumb: s.crumb.map(color),
            crumb_text: s.crumb_text.map(color),
            crumb_box: s.crumb_box.map(color),
            heading_regular: s.heading_weight.as_deref() == Some("regular"),
            title_font: s
                .title_font
                .as_deref()
                .map(|f| iced::Font::with_name(meridian_config::appearance::intern(f))),
            caps: s.caps,
            orb: OrbShape::parse(a.switcher_shape.as_deref().or(s.orb.as_deref())),
            islands: s.islands,
            pattern: Pattern::parse(s.pattern.as_deref()),
            pattern_color: Color {
                a: s.pattern_opacity.unwrap_or(0.0) as f32,
                ..color(s.pattern_color.unwrap_or(c.line))
            },
            pattern_size: s.pattern_size.unwrap_or(16).max(2) as f32,
            folder_top: color(s.folder_top.unwrap_or(tokens.folder.top)),
            folder_bottom: color(s.folder_bottom.unwrap_or(tokens.folder.bottom)),
            folder_shape: meridian_icons::FolderShape::parse(s.folder_shape.as_deref()),
            folder_stroke: color(s.folder_stroke.unwrap_or(c.accent)),
            folder_mark: color(s.folder_mark.unwrap_or(c.accent)),
            side_fill: s.side_fill.map(color),
            side_text: s.side_text.map(color),
            side_bar: s.side_bar.map(color),
            side_box: s.side_box.map(color),
            side_heading: color(s.side_heading.unwrap_or(c.text_2)),
            list_meta: color(s.list_meta.unwrap_or(c.text_2)),
            list_font: {
                let base = s.list_font.as_deref().map_or(
                    iced::Font::with_name(a.font_family),
                    |f| iced::Font::with_name(meridian_config::appearance::intern(f)),
                );
                if s.list_italic {
                    iced::Font {
                        style: iced::font::Style::Italic,
                        ..base
                    }
                } else {
                    base
                }
            },
            list_icon: color(s.list_icon.or(s.list_meta).unwrap_or(c.text_2)),
            foot_text: color(s.foot_text.unwrap_or(c.text_2)),
            foot_mono: s.foot_mono,
            foot_caps: s.foot_caps,
            orb_colors: match (s.orb_fill, s.orb_ring, s.orb_icon) {
                (Some(f), r, i) => Some((
                    color(f),
                    color(r.unwrap_or(c.accent)),
                    color(i.unwrap_or(c.accent)),
                )),
                _ => None,
            },
            surface: see_through(color(c.surface)),
            surface_2: see_through(color(c.surface_2)),
            surface_3: color(c.surface_3),
            text: color(c.text),
            text_2: color(c.text_2),
            accent: color(c.accent),
            highlight: color(c.highlight),
            on_accent: color(c.on_accent),
            green: color(c.green),
            red: color(c.red),
            amber: color(c.amber),
            line: Color {
                a: c.line_strong_opacity as f32,
                ..color(c.line)
            },
            ink: accent_tint(color(c.line), color(c.accent)),
            radius: tokens.menu.radius_px as f32,
            corner: s
                .radius
                .map_or(tokens.window.radius_px as f32, |r| r as f32),
            opacity,
            light: a.light,
            font: iced::Font::with_name(a.font_family),
            top_bar: a.top_bar,
            island_shape: a.island_shape,
            island_outline: a.island_outline,
            island_outline_color: a.island_outline_color.map(color),
            messages: a.messages,
            clock_centered: a.clock_centered,
            accent_2: color(c.accent_2),
            bar_bottom: crate::bar_style::bottom(a.top_bar, tokens.top_bar.height_px),
        }
    }

    /// The toolkit's own colours (text boxes, sliders) for this look, so
    /// they read well on light themes too.
    pub fn theme(self) -> Theme {
        Theme::custom(
            "Meridian",
            iced::theme::Palette {
                background: Color {
                    a: 1.0,
                    ..self.surface
                },
                text: self.text,
                primary: self.accent,
                success: self.green,
                warning: self.amber,
                danger: self.red,
            },
        )
    }

    pub fn bar(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(self.bar_background)),
            text_color: Some(self.white),
            ..container::Style::default()
        }
    }

    /// A desktop pill. `glow` (0 to 1) brightens it while it pulses.
    pub fn pill(
        self,
        current: bool,
        glow: f32,
    ) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let (background, text) = if current {
                (self.pill, self.pill_text)
            } else if let Some(idle) = self.pill_idle {
                // The theme's own colour for the other pills (D88).
                let lift = if hovered { 0.25 } else { 0.0 } + 0.5 * glow;
                (over(self.pill, lift.min(1.0), idle), self.white)
            } else {
                let base = if hovered { 0.24 } else { 0.12 };
                (
                    Color {
                        a: base + 0.5 * glow,
                        ..self.white
                    },
                    self.white,
                )
            };
            if self.pill_sketch {
                // Swiss Ink: uneven corners and an ink edge, like a pen.
                return button::Style {
                    background: Some(Background::Color(background)),
                    text_color: text,
                    border: Border {
                        radius: iced::border::Radius {
                            top_left: 9.0,
                            top_right: 4.0,
                            bottom_right: 10.0,
                            bottom_left: 5.0,
                        },
                        color: self.white,
                        width: 1.5,
                    },
                    ..button::Style::default()
                };
            }
            button::Style {
                background: Some(Background::Color(background)),
                text_color: text,
                border: Border {
                    radius: self.pill_radius.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        }
    }

    /// The thin divider between the tools and the status symbols.
    pub fn divider(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.35,
                ..self.white
            })),
            ..container::Style::default()
        }
    }

    /// The live notice card.
    pub fn card(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            // Depth (D29), like the panels.
            background: Some(self.depth()),
            border: Border {
                color: self.line,
                width: 1.0,
                radius: self.radius.into(),
            },
            text_color: Some(self.text),
            ..container::Style::default()
        }
    }

    /// A sidebar or main pane style: a rounded floating island when `islands`
    /// is active, or a flat `fill` otherwise.
    pub fn pane(self, fill: Color) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: if self.islands {
                Border {
                    radius: ISLAND_RADIUS.into(),
                    color: self.line,
                    width: 1.0,
                }
            } else {
                Border::default()
            },
            ..container::Style::default()
        }
    }

    /// Sidebar item corner radius scaled to the theme's window radius.
    pub fn item_radius(self) -> f32 {
        (self.radius - 4.0).clamp(0.0, 8.0)
    }

    pub fn primary(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => Color {
                    a: 0.85,
                    ..self.accent
                },
                button::Status::Disabled => Color {
                    a: 0.4,
                    ..self.accent
                },
                _ => self.accent,
            })),
            text_color: self.on_accent,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }

    pub fn secondary(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| button::Style {
            background: Some(Background::Color(match status {
                // Richer highlights (D29): an accent-tinted hover.
                button::Status::Hovered | button::Status::Pressed => {
                    over(self.accent, 0.22, solid(self.surface_2))
                }
                _ => self.surface_2,
            })),
            // Unavailable buttons are faded.
            text_color: if status == button::Status::Disabled {
                Color {
                    a: 0.45,
                    ..self.text_2
                }
            } else {
                self.text
            },
            // A gentle accent glow on hover: the edge lights up.
            border: Border {
                color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    over(self.accent, 0.75, solid(self.surface_2))
                } else {
                    self.line
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        }
    }

    /// Depth on panels (D29): the surface, a touch lighter at the top.
    pub fn depth(self) -> Background {
        let top = Color {
            a: self.surface.a,
            ..over(Color::WHITE, 0.06, solid(self.surface))
        };
        Background::Gradient(iced::Gradient::Linear(
            // π: from the top edge to the bottom edge.
            iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
                .add_stop(0.0, top)
                .add_stop(1.0, self.surface),
        ))
    }

    /// The same look with solid panels (the media player: songs and
    /// buttons stay readable over busy windows, as in your design).
    pub fn solid(mut self) -> Self {
        self.surface.a = 1.0;
        self.surface_2.a = 1.0;
        self
    }

    /// Meridian's scroll bar (your choice, D106): nothing shows until the
    /// Meridian's scroll bar: a crisp bordered track rail and edged thumb
    /// (`2px` corners) that highlights in the theme's accent when hovered or
    /// dragged. Use with [`scroll_bar`].
    pub fn scroller(self) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
        move |_, status| {
            use scrollable::Status;
            let (v_hot, h_hot) = match status {
                Status::Active { .. } => (false, false),
                Status::Hovered {
                    is_vertical_scrollbar_hovered: v,
                    is_horizontal_scrollbar_hovered: h,
                    ..
                } => (v, h),
                Status::Dragged {
                    is_vertical_scrollbar_dragged: v,
                    is_horizontal_scrollbar_dragged: h,
                    ..
                } => (v, h),
            };
            let rail = |hot: bool| -> scrollable::Rail {
                let thumb_bg = if hot {
                    self.accent
                } else {
                    Color {
                        a: 0.30,
                        ..self.text_2
                    }
                };
                let thumb_border = if hot {
                    Color {
                        a: 0.55,
                        ..self.text
                    }
                } else {
                    Color {
                        a: 0.28,
                        ..self.text_2
                    }
                };
                scrollable::Rail {
                    background: Some(Background::Color(self.surface_2)),
                    border: Border {
                        radius: 3.0.into(),
                        color: self.line,
                        width: 1.0,
                    },
                    scroller: scrollable::Scroller {
                        background: Background::Color(thumb_bg),
                        border: Border {
                            radius: 2.0.into(),
                            color: thumb_border,
                            width: 1.0,
                        },
                    },
                }
            };
            scrollable::Style {
                container: container::Style::default(),
                vertical_rail: rail(v_hot),
                horizontal_rail: rail(h_hot),
                gap: None,
                auto_scroll: scrollable::AutoScroll {
                    background: Background::Color(self.surface),
                    border: Border {
                        radius: 99.0.into(),
                        color: self.line,
                        width: 1.0,
                    },
                    shadow: iced::Shadow::default(),
                    icon: self.text,
                },
            }
        }
    }

    /// The shared panel box: depth, the accent border, rounded corners.
    pub fn panel(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(self.depth()),
            border: Border {
                color: Color {
                    a: 0.45,
                    ..self.accent
                },
                width: 1.0,
                radius: self.radius.into(),
            },
            text_color: Some(self.text),
            ..container::Style::default()
        }
    }

    /// The faint accent glow along a panel's top edge (D29): a line that
    /// is brightest in the middle and fades out towards the corners.
    pub fn glow_edge<'a, M: 'a>(self) -> iced::Element<'a, M> {
        let glow = Color {
            a: 0.75,
            ..self.accent
        };
        let clear = Color { a: 0.0, ..glow };
        container(iced::widget::Space::new())
            .width(iced::Length::Fill)
            .height(1)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Gradient(iced::Gradient::Linear(
                    // π/2: from the left edge to the right edge.
                    iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
                        .add_stop(0.0, clear)
                        .add_stop(0.5, glow)
                        .add_stop(1.0, clear),
                ))),
                ..container::Style::default()
            })
            .padding(0)
            .into()
    }
}

/// The hover colour: the theme's light-or-dark ink, a third of the way to
/// the accent, so hover and selection carry the accent's hue.
pub fn accent_tint(ink: Color, accent: Color) -> Color {
    Color {
        a: 1.0,
        ..over(accent, 0.35, ink)
    }
}

/// Tells when the look changes (Appearance Studio saved something), so
/// long-running parts (the top bar, the switcher) can redraw in it.
pub fn appearance_changes() -> impl futures_util::Stream<Item = ()> {
    iced::stream::channel(4, async |mut out| {
        use futures_util::StreamExt;
        let Ok(conn) = zbus::Connection::session().await else {
            return;
        };
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.meridian.Settings1")
            .and_then(|b| b.member("Changed"))
            .map(|b| b.build());
        let Ok(rule) = rule else { return };
        let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await
        else {
            return;
        };
        while let Some(Ok(message)) = signals.next().await {
            if let Ok((section, _key)) = message.body().deserialize::<(String, String)>() {
                // The switcher's style and colours too (Milestone 14).
                if section == "appearance" || section == "switcher" {
                    let _ = out.try_send(());
                }
            }
        }
    })
}

/// An iced colour as the (r, g, b) the symbol drawing takes.
/// A clearly visible line: the theme's line colour moved a third of the
/// way toward the text colour, so it shows on every theme (Nexus's
/// toolbar line, the Messages drop-down's border).
/// The window outline's colour (your request): the highlight while the
/// window is in front, the theme's line colour when it is not, the same
/// as the compositor draws.
pub fn outline(look: Look, focused: bool) -> Color {
    if focused {
        look.highlight
    } else {
        look.line
    }
}

pub fn strong_line(look: Look) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * 0.35;
    Color {
        r: mix(look.line.r, look.text.r),
        g: mix(look.line.g, look.text.g),
        b: mix(look.line.b, look.text.b),
        a: 1.0,
    }
}

/// `top` laid over `under` at strength `alpha`, as one solid colour.
/// Surfaces that redraw often (remote help's countdown and timer) use only
/// solid colours: on the software renderer, see-through layers get painted
/// over themselves on every redraw and darken.
pub fn over(top: Color, alpha: f32, under: Color) -> Color {
    let mix = |t: f32, u: f32| u + (t - u) * alpha;
    Color {
        r: mix(top.r, under.r),
        g: mix(top.g, under.g),
        b: mix(top.b, under.b),
        a: 1.0,
    }
}

/// The same colour, fully solid.
pub fn solid(c: Color) -> Color {
    Color { a: 1.0, ..c }
}

pub fn rgb(c: Color) -> (u8, u8, u8) {
    let v = |x: f32| (x * 255.0).round().clamp(0.0, 255.0) as u8;
    (v(c.r), v(c.g), v(c.b))
}

/// The font chosen in Appearance Studio (decision D33).
pub fn font() -> iced::Font {
    iced::Font::with_name(meridian_config::appearance::Appearance::load(true).font_family)
}

/// Right-to-left languages mirror the bar.
pub fn is_rtl() -> bool {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default();
    let code = lang.split(['_', '.', '@']).next().unwrap_or_default();
    matches!(
        code,
        "ar" | "he" | "fa" | "ur" | "yi" | "ps" | "dv" | "ckb" | "sd" | "ug"
    )
}

/// The system's name, from /etc/os-release.
pub fn os_name() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|l| l.strip_prefix("NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "this system".to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rtl_languages_are_recognised() {
        // Only the language part counts.
        for (lang, rtl) in [
            ("ar_EG.UTF-8", true),
            ("he_IL", true),
            ("en_US.UTF-8", false),
            ("fr", false),
        ] {
            let code = lang.split(['_', '.', '@']).next().unwrap_or_default();
            let found = matches!(
                code,
                "ar" | "he" | "fa" | "ur" | "yi" | "ps" | "dv" | "ckb" | "sd" | "ug"
            );
            assert_eq!(found, rtl, "{lang}");
        }
    }
}

#[cfg(test)]
mod visual_tests {
    use super::*;

    #[test]
    fn hover_ink_leans_toward_the_accent() {
        let white = Color::WHITE;
        let blue = Color::from_rgb8(0x5B, 0x9B, 0xFF);
        let ink = accent_tint(white, blue);
        // Still light (it is a highlight on a dark theme)...
        assert!(ink.r > 0.7 && ink.g > 0.8 && ink.b > 0.95);
        // ...but bluer than plain white.
        assert!(ink.r < white.r && ink.b >= ink.r);
    }

    #[test]
    fn solid_mixing() {
        let c = over(Color::WHITE, 0.5, Color::BLACK);
        assert!((c.r - 0.5).abs() < 1e-6 && c.a == 1.0);
    }
}

/// How wide Meridian's scroll bar is when pointed at (half that, thin).
const BAR: f32 = 8.0;

/// Meridian's scroll bar's size (D106): goes with [`Look::scroller`].
pub fn scroll_bar() -> scrollable::Direction {
    scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(BAR)
            .scroller_width(BAR)
            .margin(2),
    )
}

/// A scrolling area with Meridian's scroll bar (D106), in place of iced's
/// `scrollable(...)`.
pub fn scroll<'a, M: 'a>(
    look: Look,
    content: impl Into<iced::Element<'a, M>>,
) -> iced::widget::Scrollable<'a, M> {
    iced::widget::scrollable(content)
        .direction(scroll_bar())
        .style(look.scroller())
}
