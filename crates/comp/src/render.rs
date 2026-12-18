//! What to draw on each screen, front to back.
//!
//! Order, from the front: the pointer; the lock screen (if locked, nothing
//! else is drawn); top panels; windows, each with its title bar and frame;
//! bottom panels; the wallpaper.
//!
//! The renderer compares this list with the previous frame's and only redraws
//! what changed ("damage tracking"), which matters on older laptops.

use std::collections::HashMap;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::surface::{
    render_elements_from_surface_tree, WaylandSurfaceRenderElement,
};
use smithay::backend::renderer::element::{AsRenderElements, Kind};
use smithay::backend::renderer::gles::element::PixelShaderElement;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::Renderer as _;
use smithay::desktop::{layer_map_for_output, Space, Window};
use smithay::input::pointer::{CursorImageAttributes, CursorImageStatus};
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{IsAlive, Logical, Physical, Point as SPoint, Rectangle, Scale, Transform};
use smithay::wayland::compositor::with_states;
use smithay::wayland::seat::WaylandFocus as _;
use smithay::wayland::shell::wlr_layer::Layer;
use tracing::warn;

use meridian_config::Tokens;
use meridian_wm::{Layout, Placement, Rect};

use crate::cursor::{Cursors, Shape};
use crate::deco::{FrameStyle, Hit, SHADOW};
use crate::shaders::{premultiplied, wallpaper_uniforms, FrameLook, Shaders};
use crate::state::{LockState, Managed, Meridian, PressedButton, SessionMode};
use crate::title::{TitleKey, TitleRenderer};

smithay::backend::renderer::element::render_elements! {
    pub MeridianElement<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Shader=PixelShaderElement,
    Memory=MemoryRenderBufferRenderElement<GlesRenderer>,
    Solid=smithay::backend::renderer::element::solid::SolidColorRenderElement,
    Texture=smithay::backend::renderer::element::texture::TextureRenderElement<smithay::backend::renderer::gles::GlesTexture>,
    Clipped=crate::clip::ClippedSurface,
    Backdrop=crate::clip::ClippedBackdrop,
    Film=smithay::backend::renderer::element::utils::RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>,
}

/// The parts of the state needed to draw, borrowed separately from the
/// backend (which owns the renderer).
///
/// Rust concept: a struct of references lets one function use many fields
/// of `Meridian` while another field (the backend) is borrowed elsewhere.
pub struct Scene<'a> {
    pub space: &'a Space<Window>,
    pub layout: &'a Layout,
    pub windows: &'a mut Vec<Managed>,
    pub tokens: &'a Tokens,
    pub window_layout: crate::deco::WindowLayout,
    pub titles: &'a mut TitleRenderer,
    pub shaders: &'a Option<Shaders>,
    pub wallpapers: &'a mut HashMap<String, PixelShaderElement>,
    pub wallpaper: &'a mut crate::wallpaper::Wallpapers,
    pub snap_target: Option<Rect>,
    pub snap_preview: &'a mut Option<(Rect, PixelShaderElement)>,
    pub lock: &'a LockState,
    pub cursor_status: &'a mut CursorImageStatus,
    pub cursor_override: Option<Shape>,
    pub cursors: &'a mut Cursors,
    pub cursor_buffers: &'a mut HashMap<(Shape, i32), MemoryRenderBuffer>,
    pub pointer: SPoint<f64, Logical>,
    pub mode: SessionMode,
    pub rtl: bool,
    pub hover: Option<(meridian_wm::WindowId, Hit)>,
    pub pressed: Option<PressedButton>,
    pub x11_popups: &'a [smithay::xwayland::X11Surface],
    pub bar_revealed: bool,
    /// The remote help frame around the screen (Milestone 13).
    pub remote_frame: &'a mut crate::remote_frame::RemoteFrame,
    /// The screen is dark after inactivity (Settings → Display).
    pub screen_dark: bool,
    /// Menus and panels opening (the visual pass, D29).
    pub motion: &'a crate::motion::Motion,
    /// Panels' boxes and their shadows.
    pub panel_boxes: &'a crate::panel_shadow::PanelBoxes,
    pub panel_shadows: &'a mut PanelShadows,
    pub video: &'a crate::video::Video,
}

/// What drawing panel shadows needs.
type ShadowArgs<'a> = (
    &'a crate::panel_shadow::PanelBoxes,
    &'a mut PanelShadows,
    &'a Option<Shaders>,
    &'a Tokens,
);

/// The shadows under panels, kept between frames (a new element every
/// frame would make the whole screen redraw).
#[derive(Debug, Default)]
pub struct PanelShadows {
    items: HashMap<
        smithay::reexports::wayland_server::backend::ObjectId,
        (FrameLook, PixelShaderElement),
    >,
    /// The dimmed screen behind the remote help request dialog.
    dims: HashMap<
        smithay::reexports::wayland_server::backend::ObjectId,
        (FrameLook, PixelShaderElement),
    >,
}

impl PanelShadows {
    pub fn forget(&mut self, id: &smithay::reexports::wayland_server::backend::ObjectId) {
        self.items.remove(id);
        self.dims.remove(id);
    }

    /// The screen dimmed behind a dialog (drawn here, so it never darkens
    /// as the dialog redraws; Milestone 13's lesson).
    fn dim(
        &mut self,
        shaders: &Shaders,
        id: &smithay::reexports::wayland_server::backend::ObjectId,
        screen: Rectangle<i32, Logical>,
        alpha: f32,
        strength: f32,
    ) -> PixelShaderElement {
        let look = FrameLook {
            rect: [0.0, 0.0, screen.size.w as f32, screen.size.h as f32],
            radius: 0.0,
            fill: [0.0, 0.0, 0.0, strength * alpha],
            border: [0.0; 4],
            ring: [0.0; 4],
            shadow: 0.0,
            shape: crate::shaders::PLAIN,
            ink: [0.0; 4],
            fill_h: crate::shaders::FILL_ALL,
            glow: [0.0; 4],
            glow2: [0.0; 4],
            sheen: 0.0,
            title_fx: [0.0; 4],
            title_color: [0.0; 4],
        };
        match self.dims.get_mut(id) {
            Some((old, element)) => {
                element.resize(screen, None);
                if *old != look {
                    element.update_uniforms(look.uniforms());
                    *old = look;
                }
                element.clone()
            }
            None => {
                let element = PixelShaderElement::new(
                    shaders.frame.clone(),
                    screen,
                    None,
                    1.0,
                    look.uniforms(),
                    Kind::Unspecified,
                );
                self.dims.insert(id.clone(), (look, element.clone()));
                element
            }
        }
    }

    /// The shadow for a panel box (points, relative to the screen) at the
    /// given opacity (while opening).
    fn element(
        &mut self,
        shaders: &Shaders,
        tokens: &Tokens,
        id: &smithay::reexports::wayland_server::backend::ObjectId,
        panel: Rectangle<i32, Logical>,
        alpha: f32,
    ) -> PixelShaderElement {
        let look = FrameLook {
            rect: [
                SHADOW as f32,
                SHADOW as f32,
                panel.size.w as f32,
                panel.size.h as f32,
            ],
            radius: tokens.menu.radius_px as f32,
            fill: [0.0; 4],
            border: [0.0; 4],
            ring: [0.0; 4],
            // A little stronger than under unfocused windows.
            shadow: 0.30 * alpha,
            shape: crate::shaders::PLAIN,
            ink: [0.0; 4],
            fill_h: crate::shaders::FILL_ALL,
            glow: [0.0; 4],
            glow2: [0.0; 4],
            sheen: 0.0,
            title_fx: [0.0; 4],
            title_color: [0.0; 4],
        };
        let area = Rectangle::<i32, Logical>::new(
            (panel.loc.x - SHADOW, panel.loc.y - SHADOW).into(),
            (panel.size.w + 2 * SHADOW, panel.size.h + 2 * SHADOW).into(),
        );
        match self.items.get_mut(id) {
            Some((old, element)) => {
                element.resize(area, None);
                if *old != look {
                    element.update_uniforms(look.uniforms());
                    *old = look;
                }
                element.clone()
            }
            None => {
                let element = PixelShaderElement::new(
                    shaders.frame.clone(),
                    area,
                    None,
                    1.0,
                    look.uniforms(),
                    Kind::Unspecified,
                );
                self.items.insert(id.clone(), (look, element.clone()));
                element
            }
        }
    }
}

impl Meridian {
    /// Splits the state into the backend and everything needed to draw.
    pub fn split(&mut self) -> (&mut crate::backend::Backend, Scene<'_>) {
        let Meridian {
            backend,
            space,
            layout,
            windows,
            tokens,
            titles,
            shaders,
            wallpapers,
            wallpaper,
            snap_target,
            snap_preview,
            lock,
            cursor_status,
            cursor_override,
            cursors,
            cursor_buffers,
            pointer_location,
            mode,
            rtl,
            window_layout,
            hover,
            pressed_button,
            x11_popups,
            bar_revealed,
            remote_frame,
            screen_dark,
            motion,
            panel_boxes,
            panel_shadows,
            video,
            ..
        } = self;
        (
            backend,
            Scene {
                space,
                layout,
                windows,
                tokens,
                window_layout: *window_layout,
                titles,
                shaders,
                wallpapers,
                wallpaper,
                snap_target: *snap_target,
                snap_preview,
                lock,
                cursor_status,
                cursor_override: *cursor_override,
                cursors,
                cursor_buffers,
                pointer: *pointer_location,
                mode: *mode,
                rtl: *rtl,
                hover: *hover,
                pressed: *pressed_button,
                x11_popups,
                bar_revealed: *bar_revealed,
                remote_frame,
                screen_dark: *screen_dark,
                motion,
                panel_boxes,
                panel_shadows,
                video,
            },
        )
    }
}

fn to_physical(p: SPoint<i32, Logical>, scale: Scale<f64>) -> SPoint<i32, Physical> {
    p.to_f64().to_physical(scale).to_i32_round()
}

/// Everything to draw on `output`, front first.
pub fn output_elements(
    renderer: &mut GlesRenderer,
    scene: &mut Scene<'_>,
    output: &Output,
) -> Vec<MeridianElement> {
    let mut elements: Vec<MeridianElement> = Vec::new();
    let Some(output_geo) = scene.space.output_geometry(output) else {
        return elements;
    };
    let scale = Scale::from(output.current_scale().fractional_scale());
    let int_scale = output.current_scale().integer_scale();
    let origin = output_geo.loc;

    // --- the screen is dark after inactivity: only black (any input wakes
    // it, input.rs)
    if scene.screen_dark {
        let black = smithay::backend::renderer::element::solid::SolidColorBuffer::new(
            output_geo.size,
            [0.0, 0.0, 0.0, 1.0],
        );
        elements.push(MeridianElement::Solid(
            smithay::backend::renderer::element::solid::SolidColorRenderElement::from_buffer(
                &black,
                (0, 0),
                scale,
                1.0,
                Kind::Unspecified,
            ),
        ));
        return elements;
    }

    // --- the pointer
    if output_geo.to_f64().contains(scene.pointer) {
        cursor_elements(renderer, scene, origin, scale, int_scale, &mut elements);
    }

    // --- the remote help frame, above everything but the pointer, the
    // lock screen included (IT may still be viewing)
    for (buffer, at) in scene.remote_frame.for_screen(output_geo.size) {
        elements.push(MeridianElement::Solid(
            smithay::backend::renderer::element::solid::SolidColorRenderElement::from_buffer(
                buffer,
                to_physical(*at, scale),
                scale,
                1.0,
                Kind::Unspecified,
            ),
        ));
    }

    // --- the lock screen covers everything else
    if scene.lock.is_locked() {
        if let LockState::Locked { surfaces, .. } = scene.lock {
            if let Some(surface) = surfaces.get(&output.name()) {
                elements.extend(
                    render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
                        renderer,
                        surface.wl_surface(),
                        SPoint::<i32, Physical>::from((0, 0)),
                        scale,
                        1.0,
                        Kind::Unspecified,
                    )
                    .into_iter()
                    .map(MeridianElement::from),
                );
            }
        }
        elements.extend(background(renderer, scene, output, output_geo.size, scale));
        return elements;
    }

    // --- panels above windows (a full-screen app covers the top bar
    // until it is revealed)
    let full_screen = scene.layout.full_screen_in_front().is_some();
    // The panels in front, then a film shown in the media panel (D105,
    // video.rs: under its controls, above the top bar), then the bar.
    let above = crate::state::layers_above(full_screen, scene.bar_revealed);
    let (front, rest) = above.split_at(above.len().min(1));
    layer_elements(
        renderer,
        output,
        scale,
        front,
        scene.motion,
        (
            scene.panel_boxes,
            scene.panel_shadows,
            scene.shaders,
            scene.tokens,
        ),
        &mut elements,
    );
    video_elements(renderer, scene.video, output, scale, &mut elements);
    layer_elements(
        renderer,
        output,
        scale,
        rest,
        scene.motion,
        (
            scene.panel_boxes,
            scene.panel_shadows,
            scene.shaders,
            scene.tokens,
        ),
        &mut elements,
    );

    // Blur themes (D88): the small blurred copy of this screen's wallpaper,
    // drawn under see-through windows and the top bar.
    let backdrop = if scene.tokens.dark.style.blur {
        let physical = output_geo.size.to_f64().to_physical(scale).to_i32_round::<i32>();
        scene
            .wallpaper
            .key_for(physical.w, physical.h)
            .and_then(|key| scene.wallpaper.blurred.get(&key).cloned())
    } else {
        None
    };
    // Under the top bar (not for islands: their gaps stay clear).
    let bar_shape = scene.tokens.dark.style.top_bar_shape.as_deref();
    if let (Some((buffer, size)), Some(shaders)) = (&backdrop, scene.shaders) {
        if bar_shape != Some("islands") && !(full_screen && !scene.bar_revealed) {
            let map = layer_map_for_output(output);
            let bar = map
                .layers()
                .find(|l| l.namespace() == "meridian-top-bar")
                .and_then(|l| map.layer_geometry(l));
            drop(map);
            if let Some(geo) = bar {
                let rect = Rect::new(geo.loc.x, geo.loc.y, geo.size.w, geo.size.h);
                let radius = if bar_shape == Some("floating") { 12.0 } else { 0.0 };
                let s = scale.x;
                let frame = Rectangle::<f64, Physical>::new(
                    (f64::from(rect.x) * s, f64::from(rect.y) * s).into(),
                    (f64::from(rect.w) * s, f64::from(rect.h) * s).into(),
                );
                let clip = (
                    shaders.clip.clone(),
                    frame,
                    radius * s as f32,
                    [0.0, 0.0, 0.0, 0.0],
                );
                if let Some(e) = backdrop_element(
                    renderer,
                    (buffer, *size),
                    rect,
                    output_geo.size,
                    scale,
                    1.0,
                    Some(&clip),
                ) {
                    elements.push(e);
                }
            }
        }
    }

    // --- X11 pop-ups (menus, tooltips) above the windows, top first
    for popup in scene.x11_popups.iter().rev() {
        let Some(surface) = popup.wl_surface() else {
            continue;
        };
        let at = popup.geometry().loc - origin;
        elements.extend(
            render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
                renderer,
                &surface,
                to_physical(at, scale),
                scale,
                1.0,
                Kind::Unspecified,
            )
            .into_iter()
            .map(MeridianElement::from),
        );
    }

    // --- windows, top first
    let records: Vec<_> = scene.layout.visible().cloned().collect();
    let focused = scene.layout.focused();
    for (index, record) in records.iter().rev().enumerate() {
        let Some(m) = scene.windows.iter_mut().find(|m| m.id == record.id) else {
            continue;
        };
        let full = record.placement == Placement::FullScreen;
        let style = FrameStyle {
            title_bar: scene.mode == SessionMode::Desktop
                && crate::state::wants_server_side(&m.window)
                && !full,
            maximized: full || record.placement == Placement::Maximized,
            rtl: scene.rtl,
            send_to: scene.layout.desktop_count() > 1,
            minimize_only: crate::deco::is_messages(&m.app),
            button_inset: crate::deco::corner_inset(
                scene.tokens,
                full || record.placement == Placement::Maximized,
            ),
            layout: scene.window_layout,
        };
        let client = style.client_rect(record.frame);
        // Opening: faded in over 0.15 s (your request).
        let fade = m
            .window
            .wl_surface()
            .map(|surface| {
                scene
                    .motion
                    .state(&surface.id(), std::time::Instant::now())
                    .0
            })
            .unwrap_or(1.0);
        let geo_loc = m.window.geometry().loc;
        let render_loc = SPoint::<i32, Logical>::from((
            client.x - origin.x - geo_loc.x,
            client.y - origin.y - geo_loc.y,
        ));
        // The app's own picture, with its menus.
        let surface_elements: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = m
            .window
            .render_elements(renderer, to_physical(render_loc, scale), scale, fade);
        // Cut to the window's corners (D88). Menus reaching outside the
        // window are left whole.
        let clip = match scene.shaders {
            Some(shaders) if style.title_bar && !style.maximized => {
                let s = scale.x;
                let f = record.frame;
                let frame = Rectangle::<f64, Physical>::new(
                    (
                        f64::from(f.x - origin.x) * s,
                        f64::from(f.y - origin.y) * s,
                    )
                        .into(),
                    (f64::from(f.w) * s, f64::from(f.h) * s).into(),
                );
                let mut shape = window_shape(scene.tokens);
                shape[1] *= s as f32;
                shape[2] *= s as f32;
                Some((
                    shaders.clip.clone(),
                    frame,
                    scene.tokens.window.radius_px as f32 * s as f32,
                    shape,
                ))
            }
            _ => None,
        };
        for element in surface_elements {
            let inside = clip.as_ref().is_some_and(|(_, frame, _, _)| {
                let g = smithay::backend::renderer::element::Element::geometry(&element, scale).to_f64();
                g.loc.x >= frame.loc.x - 1.0
                    && g.loc.y >= frame.loc.y - 1.0
                    && g.loc.x + g.size.w <= frame.loc.x + frame.size.w + 1.0
                    && g.loc.y + g.size.h <= frame.loc.y + frame.size.h + 1.0
            });
            match &clip {
                Some((program, frame, radius, shape)) if inside => {
                    elements.push(MeridianElement::Clipped(crate::clip::Clipped::new(
                        element,
                        program.clone(),
                        *frame,
                        *radius,
                        *shape,
                    )));
                }
                _ => elements.push(MeridianElement::from(element)),
            }
        }

        let is_focused = Some(record.id) == focused;
        if style.title_bar {
            if let Some(title) = title_element(
                renderer,
                scene.titles,
                scene.tokens,
                m,
                record.frame,
                style,
                is_focused,
                scene.hover,
                scene.pressed,
                origin,
                scale,
                int_scale,
                fade,
            ) {
                elements.push(MeridianElement::Memory(title));
            }
        }
        if let Some(shaders) = scene.shaders {
            if let Some(frame) = frame_element(
                shaders,
                scene.tokens,
                m,
                record.frame,
                style,
                is_focused,
                origin,
                fade,
            ) {
                elements.push(MeridianElement::Shader(frame));
            }
        }

        // The blurred desktop under the window (D88), cut to its shape.
        if let (Some((buffer, size)), true) = (&backdrop, style.title_bar) {
            let f = record.frame;
            let rect = Rect::new(f.x - origin.x, f.y - origin.y, f.w, f.h);
            if let Some(e) = backdrop_element(
                renderer,
                (buffer, *size),
                rect,
                output_geo.size,
                scale,
                fade,
                clip.as_ref(),
            ) {
                elements.push(e);
            }
        }

        // Where a dragged window would go, just under the window itself.
        if index == 0 {
            if let (Some(target), Some(shaders)) = (scene.snap_target, scene.shaders) {
                if let Some(preview) =
                    snap_preview(shaders, scene.tokens, scene.snap_preview, target, origin)
                {
                    elements.push(MeridianElement::Shader(preview));
                }
            }
        }
    }

    // --- panels below windows, then the wallpaper
    layer_elements(
        renderer,
        output,
        scale,
        crate::state::layers_below(full_screen, scene.bar_revealed),
        scene.motion,
        (
            scene.panel_boxes,
            scene.panel_shadows,
            scene.shaders,
            scene.tokens,
        ),
        &mut elements,
    );
    elements.extend(background(renderer, scene, output, output_geo.size, scale));
    elements
}

/// The film in the media panel's area on this screen (D105).
fn video_elements(
    renderer: &mut GlesRenderer,
    video: &crate::video::Video,
    output: &Output,
    scale: Scale<f64>,
    elements: &mut Vec<MeridianElement>,
) {
    let (Some(window), Some(request)) = (&video.window, video.request) else {
        return;
    };
    // Picture-in-picture: in the corner of its screen, without the panel.
    let screen_size = output
        .current_mode()
        .map(|m| m.size.to_f64().to_logical(scale).to_i32_round());
    if request.pip {
        if video.pip_output.as_deref() != Some(output.name().as_str()) {
            return;
        }
        let Some(screen) = screen_size else { return };
        let area = crate::video::pip_box(screen);
        film_elements(renderer, window, area, scale, elements);
        return;
    }
    // Only while the media panel is on this screen (a panel that stopped
    // never leaves a film on the desktop), placed from where it is now.
    let map = layer_map_for_output(output);
    let panel = map
        .layers()
        .find(|l| l.namespace() == crate::video::PANEL)
        .and_then(|l| map.layer_geometry(l));
    drop(map);
    let Some(panel) = panel else {
        return;
    };
    let screen = screen_size.unwrap_or(panel.size);
    let area = crate::video::place(request, panel, screen);
    film_elements(renderer, window, area, scale, elements);
}

/// The film's picture fitted into `area`, on black.
fn film_elements(
    renderer: &mut GlesRenderer,
    window: &smithay::desktop::Window,
    area: smithay::utils::Rectangle<i32, Logical>,
    scale: Scale<f64>,
    elements: &mut Vec<MeridianElement>,
) {
    // The picture, made to fit the area whatever size mpv drew it (it may
    // not have caught up with a new size yet), in the middle, on black.
    let geo = window.geometry();
    let (gw, gh) = (f64::from(geo.size.w.max(1)), f64::from(geo.size.h.max(1)));
    let fit = (f64::from(area.size.w) / gw).min(f64::from(area.size.h) / gh);
    let shown = ((gw * fit).round() as i32, (gh * fit).round() as i32);
    let corner = SPoint::<i32, Logical>::from((
        area.loc.x + (area.size.w - shown.0) / 2,
        area.loc.y + (area.size.h - shown.1) / 2,
    ));
    let origin = to_physical(corner, scale);
    let at = to_physical(corner - geo.loc, scale);
    let pictures: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
        window.render_elements(renderer, at, scale, 1.0);
    elements.extend(pictures.into_iter().map(|e| {
        MeridianElement::Film(
            smithay::backend::renderer::element::utils::RescaleRenderElement::from_element(
                e,
                origin,
                Scale::from(fit),
            ),
        )
    }));
    let black = smithay::backend::renderer::element::solid::SolidColorBuffer::new(
        area.size,
        [0.0, 0.0, 0.0, 1.0],
    );
    elements.push(MeridianElement::Solid(
        smithay::backend::renderer::element::solid::SolidColorRenderElement::from_buffer(
            &black,
            to_physical(area.loc, scale),
            scale,
            1.0,
            Kind::Unspecified,
        ),
    ));
}

/// One window alone, for screen sharing (D68): the app's own picture and
/// its menus, without the title bar, at the top left of the picture.
pub fn window_elements(
    renderer: &mut GlesRenderer,
    scene: &mut Scene<'_>,
    id: u64,
    scale: f64,
) -> Option<Vec<MeridianElement>> {
    let m = scene
        .windows
        .iter()
        .find(|m| m.id == meridian_wm::WindowId::from_raw(id))?;
    let geo_loc = m.window.geometry().loc;
    let at = SPoint::<i32, Logical>::from((-geo_loc.x, -geo_loc.y));
    let scale = Scale::from(scale);
    let elements: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
        m.window
            .render_elements(renderer, to_physical(at, scale), scale, 1.0);
    Some(elements.into_iter().map(MeridianElement::from).collect())
}

/// The wallpaper: the chosen picture when it is ready, otherwise the grey
/// (and the picture is asked for).
fn background(
    renderer: &mut GlesRenderer,
    scene: &mut Scene<'_>,
    output: &Output,
    size: smithay::utils::Size<i32, Logical>,
    scale: Scale<f64>,
) -> Option<MeridianElement> {
    let physical = size.to_f64().to_physical(scale).to_i32_round::<i32>();
    if let Some(key) = scene.wallpaper.key_for(physical.w, physical.h) {
        if let Some(buffer) = scene.wallpaper.ready.get(&key) {
            match MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                (0.0, 0.0),
                buffer,
                None,
                None,
                Some(size),
                Kind::Unspecified,
            ) {
                Ok(element) => return Some(MeridianElement::Memory(element)),
                Err(err) => warn!(?err, "could not draw the wallpaper"),
            }
        } else {
            scene.wallpaper.wanted.push(key);
        }
    }
    wallpaper_element(scene, output, size).map(MeridianElement::Shader)
}

#[allow(clippy::too_many_arguments)]
fn layer_elements(
    renderer: &mut GlesRenderer,
    output: &Output,
    scale: Scale<f64>,
    kinds: &[Layer],
    motion: &crate::motion::Motion,
    shadows: ShadowArgs<'_>,
    elements: &mut Vec<MeridianElement>,
) {
    let (boxes, cache, shaders, tokens) = shadows;
    let map = layer_map_for_output(output);
    let now = std::time::Instant::now();
    let screen = output.name();
    for kind in kinds {
        // Closed panels fading out, above the open ones (your request).
        for ghost in motion
            .ghosts
            .iter()
            .filter(|g| g.snapshot.layer == *kind && g.snapshot.output == screen)
        {
            let (alpha, dy) = ghost
                .snapshot
                .curve
                .disappear(now.saturating_duration_since(ghost.start));
            let s = &ghost.snapshot;
            let at = s.at + s.view.offset;
            let mut location = at.to_f64().to_physical(scale);
            location.y += dy * scale.y;
            elements.push(MeridianElement::Texture(
                smithay::backend::renderer::element::texture::TextureRenderElement::from_static_texture(
                    ghost.id.clone(),
                    renderer.context_id(),
                    location,
                    s.texture.clone(),
                    s.scale,
                    s.transform,
                    Some(alpha),
                    Some(s.view.src),
                    Some(s.view.dst),
                    None,
                    Kind::Unspecified,
                ),
            ));
            if let (Some(b), Some(shaders)) = (s.shadow, shaders.as_ref()) {
                let panel = Rectangle::<i32, Logical>::new(
                    (s.at.x + b.0, s.at.y + b.1 + dy.round() as i32).into(),
                    (b.2, b.3).into(),
                );
                elements.push(MeridianElement::Shader(
                    cache.element(shaders, tokens, &ghost.key, panel, alpha),
                ));
            }
        }
        for layer in map.layers_on(*kind).rev() {
            let Some(geo) = map.layer_geometry(layer) else {
                continue;
            };
            // Opening: faded and a little above its place (D29).
            let (alpha, dy) = motion.state(&layer.wl_surface().id(), now);
            let mut at = to_physical(geo.loc, scale);
            at.y += (dy * scale.y).round() as i32;
            let items: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                layer.render_elements(renderer, at, scale, alpha);
            elements.extend(items.into_iter().map(MeridianElement::from));
            // Keep its picture, to fade it out when it closes.
            if crate::motion::animates(layer.namespace()) {
                let context = renderer.context_id();
                let picture = smithay::backend::renderer::utils::with_renderer_surface_state(
                    layer.wl_surface(),
                    |st| {
                        Some((
                            st.texture::<smithay::backend::renderer::gles::GlesTexture>(context)?
                                .clone(),
                            st.view()?,
                            st.buffer_scale(),
                            st.buffer_transform(),
                        ))
                    },
                )
                .flatten();
                if let Some((texture, view, buffer_scale, transform)) = picture {
                    motion.remember(
                        layer.wl_surface().id(),
                        crate::motion::Snapshot {
                            texture,
                            view,
                            scale: buffer_scale,
                            transform,
                            at: geo.loc,
                            output: screen.clone(),
                            layer: *kind,
                            shadow: boxes.get(&layer.wl_surface().id()).copied(),
                            curve: crate::motion::Curve::of(layer.namespace()),
                        },
                    );
                }
            }
            // Its shadow, just below it (the visual pass, D29). The drawer
            // never had one (it used to cover the screen), and keeps none.
            let id = layer.wl_surface().id();
            let drawer = layer.namespace() == "meridian-drawer";
            if drawer {
                // The screen dimmed behind it, below the top bar, as the
                // drawer itself drew it when it covered the screen (D89).
                if let Some(shaders) = shaders.as_ref() {
                    elements.push(MeridianElement::Shader(cache.dim(
                        shaders,
                        &id,
                        map.non_exclusive_zone(),
                        alpha,
                        0.30,
                    )));
                }
            }
            if let (Some(b), Some(shaders), false) = (boxes.get(&id), shaders.as_ref(), drawer) {
                let panel = Rectangle::<i32, Logical>::new(
                    (geo.loc.x + b.0, geo.loc.y + b.1 + dy.round() as i32).into(),
                    (b.2, b.3).into(),
                );
                elements.push(MeridianElement::Shader(
                    cache.element(shaders, tokens, &id, panel, alpha),
                ));
            }
            // Remote help's request dialog dims the screen behind it.
            if layer.namespace() == "meridian-remote-help" {
                if let Some(shaders) = shaders.as_ref() {
                    elements.push(MeridianElement::Shader(cache.dim(
                        shaders,
                        &id,
                        Rectangle::new((0, 0).into(), geo.size),
                        alpha,
                        0.45,
                    )));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn title_element(
    renderer: &mut GlesRenderer,
    titles: &mut TitleRenderer,
    tokens: &Tokens,
    m: &mut Managed,
    frame: Rect,
    style: FrameStyle,
    focused: bool,
    hover: Option<(meridian_wm::WindowId, Hit)>,
    pressed: Option<PressedButton>,
    origin: SPoint<i32, Logical>,
    scale: Scale<f64>,
    int_scale: i32,
    fade: f32,
) -> Option<MemoryRenderBufferRenderElement<GlesRenderer>> {
    let mut title = crate::desktop::window_title(&m.window);
    if tokens.dark.style.caps {
        // Themes with capital titles (D88).
        title = title.to_uppercase();
    }
    let key = TitleKey {
        title,
        width: frame.w,
        focused,
        maximized: style.maximized,
        hover: match hover {
            Some((id, Hit::Button(b))) if id == m.id => Some(b),
            _ => None,
        },
        pressed: pressed.filter(|p| p.id == m.id).map(|p| p.button),
        rtl: style.rtl,
        scale: int_scale,
        send_to: style.send_to,
        minimize_only: style.minimize_only,
        inset: style.button_inset,
        layout: style.layout,
    };
    let stale = m.title_buffer.as_ref().is_none_or(|(old, _)| old != &key);
    if stale {
        let (pixels, w, h) = titles.draw(&key, tokens)?;
        let buffer = MemoryRenderBuffer::from_slice(
            &pixels,
            Fourcc::Abgr8888,
            (w, h),
            int_scale,
            Transform::Normal,
            None,
        );
        m.title_buffer = Some((key, buffer));
    }
    let (_, buffer) = m.title_buffer.as_ref()?;
    let loc = SPoint::<i32, Logical>::from((frame.x - origin.x, frame.y - origin.y));
    match MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        loc.to_f64().to_physical(scale),
        buffer,
        (fade < 1.0).then_some(fade),
        None,
        None,
        Kind::Unspecified,
    ) {
        Ok(element) => Some(element),
        Err(err) => {
            warn!(?err, "could not draw a title bar");
            None
        }
    }
}

/// How to cut a picture to a window's shape: the clip program, the frame
/// in physical pixels, its corner radius and shape (D88).
type ClipArgs = (
    smithay::backend::renderer::gles::GlesTexProgram,
    Rectangle<f64, Physical>,
    f32,
    [f32; 4],
);

/// A piece of the blurred wallpaper (D88) covering `rect` (points, from
/// the screen's top left), cut to a shape when `clip` is given: the clip
/// program, the frame in physical pixels, its corner radius and shape.
fn backdrop_element(
    renderer: &mut GlesRenderer,
    (buffer, (sw, sh)): (&MemoryRenderBuffer, (i32, i32)),
    rect: Rect,
    screen: smithay::utils::Size<i32, Logical>,
    scale: Scale<f64>,
    alpha: f32,
    clip: Option<&ClipArgs>,
) -> Option<MeridianElement> {
    let (sw_f, sh_f) = (f64::from(sw), f64::from(sh));
    let (out_w, out_h) = (f64::from(screen.w.max(1)), f64::from(screen.h.max(1)));
    let (x, y) = (f64::from(rect.x), f64::from(rect.y));
    // The same part of the small blurred picture.
    let src = Rectangle::<f64, Logical>::new(
        (x / out_w * sw_f, y / out_h * sh_f).into(),
        (
            f64::from(rect.w) / out_w * sw_f,
            f64::from(rect.h) / out_h * sh_f,
        )
            .into(),
    );
    let at = SPoint::<f64, Physical>::from((x * scale.x, y * scale.y));
    let element = match MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        at,
        buffer,
        Some(alpha),
        Some(src),
        Some((rect.w, rect.h).into()),
        Kind::Unspecified,
    ) {
        Ok(element) => element,
        Err(err) => {
            warn!(?err, "could not draw the blur");
            return None;
        }
    };
    Some(match clip {
        Some((program, frame, radius, shape)) => {
            MeridianElement::Backdrop(crate::clip::Clipped::new(
                crate::clip::Backdrop {
                    inner: element,
                    size: (sw, sh),
                },
                program.clone(),
                *frame,
                *radius,
                *shape,
            ))
        }
        None => MeridianElement::Memory(element),
    })
}

/// The theme's window shape for the shaders (D88): kind (0 round, 1 cut,
/// 2 hand-drawn), cut size, border width, ink shadow.
pub fn window_shape(tokens: &Tokens) -> [f32; 4] {
    let s = &tokens.dark.style;
    let kind = match s.corners.as_deref() {
        Some("cut") => 1.0,
        Some("sketch") => 2.0,
        _ => 0.0,
    };
    [
        kind,
        s.cut.unwrap_or(0) as f32,
        s.border.unwrap_or(1).max(1) as f32,
        if s.stacked_sheets {
            2.0
        } else if s.ink_shadow {
            1.0
        } else {
            0.0
        },
    ]
}

#[allow(clippy::too_many_arguments)]
fn frame_element(
    shaders: &Shaders,
    tokens: &Tokens,
    m: &mut Managed,
    frame: Rect,
    style: FrameStyle,
    focused: bool,
    origin: SPoint<i32, Logical>,
    fade: f32,
) -> Option<PixelShaderElement> {
    let palette = &tokens.dark;
    let transparent = [0.0; 4];
    // Floating islands (Smoked Bento, D88): the frame is only the title
    // bar, rounded at the top; the app draws its own islands below, with
    // gaps between them.
    let islands = tokens.dark.style.islands && style.title_bar && !style.maximized;
    let blur = tokens.dark.style.blur && style.title_bar;
    let ts = &tokens.dark.style;
    // Glow and sheen only on framed, unmaximized windows.
    let plain_frame = style.title_bar && !style.maximized;
    let (frame_x, frame_w, frame_h) = if islands {
        let b = style.border();
        (SHADOW + b, (frame.w - 2 * b).max(1), style.title_h().min(frame.h))
    } else {
        (SHADOW, frame.w, frame.h)
    };
    let mut look = FrameLook {
        rect: [frame_x as f32, SHADOW as f32, frame_w as f32, frame_h as f32],
        radius: if style.maximized {
            0.0
        } else {
            tokens.window.radius_px as f32
        },
        // Apps drawing their own title bar get only the focus ring.
        // Blur themes (D88): a see-through title bar, and the blurred
        // desktop shows under the app.
        fill: if !style.title_bar {
            transparent
        } else if blur {
            premultiplied(palette.surface, palette.panel_opacity.unwrap_or(1.0) as f32)
        } else {
            premultiplied(palette.surface, 1.0)
        },
        border: if style.maximized || !style.title_bar {
            transparent
        } else if focused {
            premultiplied(palette.accent, 1.0)
        } else {
            premultiplied(
                palette
                    .line
                    .unwrap_or(meridian_config::Color::new(255, 255, 255)),
                palette.line_strong_opacity as f32,
            )
        },
        ring: if focused && !style.maximized {
            premultiplied(palette.accent, 0.55)
        } else {
            transparent
        },
        shadow: if style.maximized || !style.title_bar || islands {
            0.0
        } else if focused {
            0.45
        } else {
            0.24
        },
        shape: if style.maximized || !style.title_bar {
            crate::shaders::PLAIN
        } else if islands {
            [3.0, 0.0, 1.0, 0.0]
        } else {
            window_shape(tokens)
        },
        // Swiss Ink's solid ink; Paper's sheet edges are fainter.
        ink: premultiplied(
            palette
                .line
                .unwrap_or(meridian_config::Color::new(0x14, 0x14, 0x14)),
            if tokens.dark.style.stacked_sheets {
                palette.line_strong_opacity as f32
            } else {
                1.0
            },
        ),
        fill_h: if blur {
            style.title_h() as f32
        } else {
            crate::shaders::FILL_ALL
        },
        // The theme's glow, on the window in front (D88).
        glow: match (&ts.glow, focused && plain_frame) {
            (Some(c), true) => premultiplied(*c, ts.glow_opacity.unwrap_or(0.15) as f32),
            _ => transparent,
        },
        glow2: match (&ts.glow_2, focused && plain_frame) {
            (Some(c), true) => premultiplied(*c, ts.glow_2_opacity.unwrap_or(0.1) as f32),
            _ => transparent,
        },
        sheen: if plain_frame {
            ts.sheen.unwrap_or(0.0) as f32
        } else {
            0.0
        },
        title_fx: [
            match (ts.title_fx.as_deref(), style.title_bar) {
                (Some("fade"), true) => 1.0,
                (Some("stripes"), true) => 2.0,
                _ => 0.0,
            },
            style.title_h() as f32,
            0.0,
            0.0,
        ],
        title_color: match ts.title_fx_color {
            Some(c) => premultiplied(c, ts.title_fx_opacity.unwrap_or(0.12) as f32),
            None => transparent,
        },
    };
    // A window opening fades in with its frame and shadow (the colours
    // are premultiplied, so each part is simply scaled).
    if fade < 1.0 {
        for colour in [&mut look.fill, &mut look.border, &mut look.ring] {
            for part in colour.iter_mut() {
                *part *= fade;
            }
        }
        look.shadow *= fade;
    }
    let area = Rectangle::<i32, Logical>::new(
        (frame.x - origin.x - SHADOW, frame.y - origin.y - SHADOW).into(),
        (frame.w + 2 * SHADOW, frame.h + 2 * SHADOW).into(),
    );
    match &mut m.frame_element {
        Some((old, element)) => {
            element.resize(area, None);
            if *old != look {
                element.update_uniforms(look.uniforms());
                *old = look;
            }
        }
        None => {
            let element = PixelShaderElement::new(
                shaders.frame.clone(),
                area,
                None,
                1.0,
                look.uniforms(),
                Kind::Unspecified,
            );
            m.frame_element = Some((look, element));
        }
    }
    m.frame_element.as_ref().map(|(_, e)| e.clone())
}

fn snap_preview(
    shaders: &Shaders,
    tokens: &Tokens,
    cache: &mut Option<(Rect, PixelShaderElement)>,
    target: Rect,
    origin: SPoint<i32, Logical>,
) -> Option<PixelShaderElement> {
    let inset = 6;
    let rect = Rect::new(
        target.x - origin.x + inset,
        target.y - origin.y + inset,
        target.w - 2 * inset,
        target.h - 2 * inset,
    );
    let area = Rectangle::<i32, Logical>::new((rect.x, rect.y).into(), (rect.w, rect.h).into());
    let look = FrameLook {
        rect: [0.0, 0.0, rect.w as f32, rect.h as f32],
        radius: tokens.menu.radius_px as f32,
        fill: premultiplied(tokens.dark.accent, 0.16),
        border: premultiplied(tokens.dark.accent, 0.7),
        ring: [0.0; 4],
        shadow: 0.0,
        shape: crate::shaders::PLAIN,
        ink: [0.0; 4],
        fill_h: crate::shaders::FILL_ALL,
        glow: [0.0; 4],
        glow2: [0.0; 4],
        sheen: 0.0,
        title_fx: [0.0; 4],
        title_color: [0.0; 4],
    };
    match cache {
        Some((old, element)) if *old == rect => Some(element.clone()),
        _ => {
            let element = PixelShaderElement::new(
                shaders.frame.clone(),
                area,
                None,
                1.0,
                look.uniforms(),
                Kind::Unspecified,
            );
            *cache = Some((rect, element.clone()));
            Some(element)
        }
    }
}

fn wallpaper_element(
    scene: &mut Scene<'_>,
    output: &Output,
    size: smithay::utils::Size<i32, Logical>,
) -> Option<PixelShaderElement> {
    let shaders = scene.shaders.as_ref()?;
    let area = Rectangle::<i32, Logical>::from_size(size);
    let element = scene.wallpapers.entry(output.name()).or_insert_with(|| {
        PixelShaderElement::new(
            shaders.wallpaper.clone(),
            area,
            Some(vec![area]),
            1.0,
            wallpaper_uniforms(scene.tokens),
            Kind::Unspecified,
        )
    });
    element.resize(area, Some(vec![area]));
    Some(element.clone())
}

fn cursor_elements(
    renderer: &mut GlesRenderer,
    scene: &mut Scene<'_>,
    origin: SPoint<i32, Logical>,
    scale: Scale<f64>,
    int_scale: i32,
    elements: &mut Vec<MeridianElement>,
) {
    let local = scene.pointer - origin.to_f64();

    // An app-provided pointer picture.
    if scene.cursor_override.is_none() {
        if let CursorImageStatus::Surface(surface) = &*scene.cursor_status {
            if !surface.alive() {
                *scene.cursor_status = CursorImageStatus::default_named();
            } else {
                let hotspot = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<std::sync::Mutex<CursorImageAttributes>>()
                        .and_then(|a| a.lock().ok().map(|a| a.hotspot))
                        .unwrap_or_default()
                });
                let at = (local - hotspot.to_f64()).to_physical(scale).to_i32_round();
                elements.extend(
                    render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
                        renderer,
                        surface,
                        at,
                        scale,
                        1.0,
                        Kind::Cursor,
                    )
                    .into_iter()
                    .map(MeridianElement::from),
                );
                return;
            }
        }
    }

    let shape = match (scene.cursor_override, &*scene.cursor_status) {
        (Some(shape), _) => shape,
        (None, CursorImageStatus::Hidden) => return,
        (None, CursorImageStatus::Named(icon)) => Shape::for_icon(*icon),
        (None, CursorImageStatus::Surface(_)) => Shape::Arrow,
    };
    let key = (shape, int_scale);
    if !scene.cursor_buffers.contains_key(&key) {
        let Some(image) = scene.cursors.get(shape, int_scale) else {
            return;
        };
        let buffer = MemoryRenderBuffer::from_slice(
            &image.pixels,
            Fourcc::Abgr8888,
            (image.size, image.size),
            int_scale,
            Transform::Normal,
            None,
        );
        scene.cursor_buffers.insert(key, buffer);
    }
    let Some(buffer) = scene.cursor_buffers.get(&key) else {
        return;
    };
    let (hx, hy) = shape.hotspot();
    let at = SPoint::<f64, Logical>::from((local.x - f64::from(hx), local.y - f64::from(hy)));
    if let Ok(element) = MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        at.to_physical(scale),
        buffer,
        None,
        None,
        None,
        Kind::Cursor,
    ) {
        elements.push(MeridianElement::Memory(element));
    }
}

/// After a frame is shown: tell apps on this screen they may draw their next
/// picture (otherwise they would wait forever), and finish locking.
pub fn after_frame(state: &mut Meridian, output: &Output) {
    // Keep drawing while menus and panels are opening.
    if state.motion.tidy(std::time::Instant::now()) {
        state.queue_redraw();
    }
    for id in std::mem::take(&mut state.motion.ended) {
        state.panel_shadows.forget(&id);
    }
    crate::wallpaper::load_wanted(state);
    let time = state.start_time.elapsed();
    let throttle = Some(Duration::from_secs(1));
    for window in state.space.elements() {
        window.send_frame(output, time, throttle, |_, _| Some(output.clone()));
    }
    for layer in layer_map_for_output(output).layers() {
        layer.send_frame(output, time, throttle, |_, _| Some(output.clone()));
    }
    if let Some(window) = &state.video.window {
        window.send_frame(output, time, throttle, |_, _| Some(output.clone()));
    }
    if let LockState::Locked { surfaces, .. } = &state.lock {
        if let Some(surface) = surfaces.get(&output.name()) {
            smithay::desktop::utils::send_frames_surface_tree(
                surface.wl_surface(),
                output,
                time,
                throttle,
                |_, _| Some(output.clone()),
            );
        }
    }
    if let CursorImageStatus::Surface(surface) = &state.cursor_status {
        if surface.is_alive() {
            smithay::desktop::utils::send_frames_surface_tree(
                surface,
                output,
                time,
                throttle,
                |_, _| Some(output.clone()),
            );
        }
    }
    finish_locking(state);
}

/// The lock is confirmed to the lock program only after a frame with
/// everything covered has been shown, as the protocol requires.
fn finish_locking(state: &mut Meridian) {
    if let LockState::Locking(locker) = &mut state.lock {
        if let Some(locker) = locker.take() {
            locker.lock();
        }
        let surfaces = std::mem::take(&mut state.pending_lock_surfaces);
        state.lock = LockState::Locked {
            surfaces,
            since: std::time::Instant::now(),
        };
        state.update_keyboard_focus();
        state.queue_redraw();
    }
    // A covered picture has been shown: sleep may go ahead.
    if matches!(state.lock, LockState::Locked { .. }) && state.sleep_gate.is_waiting() {
        tracing::info!("screen covered: sleep may go ahead");
        state.sleep_gate.covered();
    }
}
