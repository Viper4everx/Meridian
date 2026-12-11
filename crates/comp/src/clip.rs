//! Cuts an app's picture to its window's shape (stage 2 of D88).
//!
//! An app draws a plain rectangle. Without this, a window's bottom corners
//! were square whatever the theme's corners. `Clipped` wraps one piece of
//! the app's picture and draws it with the clip program in `shaders.rs`,
//! which leaves out the pixels outside the frame's rounded, cut or
//! hand-drawn corners.
//!
//! The same wrapper cuts the blurred wallpaper drawn behind see-through
//! windows (stage 3 of D88) to the window's shape.
//!
//! Rust concept: this type "wraps" another element and passes almost every
//! question straight on to it (delegation); only drawing and the opaque
//! areas change. It is generic: `Clipped<E>` works for any element `E`
//! that can say which texture it draws ([`ClipSource`]).

use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, WaylandSurfaceTexture,
};
use smithay::backend::renderer::element::{Element, Id, Kind, RenderElement, UnderlyingStorage};
use smithay::backend::renderer::gles::{
    GlesError, GlesFrame, GlesRenderer, GlesTexProgram, Uniform,
};
use smithay::backend::renderer::utils::{CommitCounter, DamageSet, OpaqueRegions};
use smithay::backend::renderer::Texture;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Scale, Transform};

/// What the clip program needs to know about the texture an element
/// draws: its size in pixels and whether it is stored upside down. `None`:
/// draw it uncut (a solid colour, say).
pub trait ClipSource {
    fn texture_info(&self) -> Option<((i32, i32), bool)>;
}

impl ClipSource for WaylandSurfaceRenderElement<GlesRenderer> {
    fn texture_info(&self) -> Option<((i32, i32), bool)> {
        match self.texture() {
            WaylandSurfaceTexture::Texture(texture) => {
                let size = texture.size();
                Some(((size.w, size.h), texture.is_y_inverted()))
            }
            WaylandSurfaceTexture::SolidColor(_) => None,
        }
    }
}

/// The blurred wallpaper behind a see-through window: a picture of known
/// size (pictures from memory are never stored upside down).
#[derive(Debug)]
pub struct Backdrop {
    pub inner: MemoryRenderBufferRenderElement<GlesRenderer>,
    pub size: (i32, i32),
}

impl ClipSource for Backdrop {
    fn texture_info(&self) -> Option<((i32, i32), bool)> {
        Some((self.size, false))
    }
}

/// An app's picture cut to its window's shape.
pub type ClippedSurface = Clipped<WaylandSurfaceRenderElement<GlesRenderer>>;
/// The blurred wallpaper cut to a window's shape.
pub type ClippedBackdrop = Clipped<Backdrop>;

/// One piece of a picture, cut to its window's shape.
#[derive(Debug)]
pub struct Clipped<E> {
    inner: E,
    program: GlesTexProgram,
    /// The window frame on the screen, in physical pixels.
    frame: Rectangle<f64, Physical>,
    radius: f32,
    /// Kind, cut size, border width, ink shadow (see `render::window_shape`).
    shape: [f32; 4],
    /// How far from the frame's bottom edge the corners reach: no part of
    /// the picture there counts as opaque.
    corner: f64,
}

impl<E> Clipped<E> {
    /// `frame` and the sizes are in physical pixels.
    pub fn new(
        inner: E,
        program: GlesTexProgram,
        frame: Rectangle<f64, Physical>,
        radius: f32,
        shape: [f32; 4],
    ) -> Self {
        let corner = f64::from(radius.max(shape[1]).max(16.0)) + f64::from(shape[2]);
        Self {
            inner,
            program,
            frame,
            radius,
            shape,
            corner,
        }
    }
}

/// Maps the texture position the GPU gives each pixel back to screen
/// pixels: `screen = v * scale + offset`, per axis. Only for pictures that
/// are not rotated (`None` otherwise; those are drawn uncut).
pub fn texture_to_screen(
    src: Rectangle<f64, Buffer>,
    dst: Rectangle<i32, Physical>,
    texture: (i32, i32),
    y_inverted: bool,
    transform: Transform,
) -> Option<[f32; 4]> {
    if transform != Transform::Normal
        || src.size.w <= 0.0
        || src.size.h <= 0.0
        || texture.0 <= 0
        || texture.1 <= 0
    {
        return None;
    }
    // Smithay: v = (src.loc + p * src.size / dst.size) / texture, with y
    // negated for upside-down textures. Solved for p, plus dst.loc.
    let kx = f64::from(dst.size.w) / src.size.w;
    let ky = f64::from(dst.size.h) / src.size.h;
    let sx = f64::from(texture.0) * kx;
    let mut sy = f64::from(texture.1) * ky;
    if y_inverted {
        sy = -sy;
    }
    let ox = f64::from(dst.loc.x) - src.loc.x * kx;
    let oy = f64::from(dst.loc.y) - src.loc.y * ky;
    Some([sx as f32, sy as f32, ox as f32, oy as f32])
}

impl Element for Backdrop {
    fn id(&self) -> &Id {
        self.inner.id()
    }
    fn current_commit(&self) -> CommitCounter {
        self.inner.current_commit()
    }
    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.inner.location(scale)
    }
    fn src(&self) -> Rectangle<f64, Buffer> {
        self.inner.src()
    }
    fn transform(&self) -> Transform {
        self.inner.transform()
    }
    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.inner.geometry(scale)
    }
    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.inner.damage_since(scale, commit)
    }
    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        self.inner.opaque_regions(scale)
    }
    fn alpha(&self) -> f32 {
        self.inner.alpha()
    }
    fn kind(&self) -> Kind {
        self.inner.kind()
    }
}

impl RenderElement<GlesRenderer> for Backdrop {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        self.inner.draw(frame, src, dst, damage, opaque_regions)
    }
}

impl<E: Element> Element for Clipped<E> {
    fn id(&self) -> &Id {
        self.inner.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.inner.current_commit()
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.inner.location(scale)
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.inner.src()
    }

    fn transform(&self) -> Transform {
        self.inner.transform()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.inner.geometry(scale)
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.inner.damage_since(scale, commit)
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        // The corners are cut away, so what is under them must still be
        // drawn: nothing near the frame's bottom edge counts as opaque.
        let geo = self.inner.geometry(scale);
        let limit = (self.frame.loc.y + self.frame.size.h - self.corner).floor() as i32 - geo.loc.y;
        let keep = Rectangle::<i32, Physical>::new((0, 0).into(), (geo.size.w, limit.max(0)).into());
        self.inner
            .opaque_regions(scale)
            .iter()
            .filter_map(|r| r.intersection(keep))
            .collect()
    }

    fn alpha(&self) -> f32 {
        self.inner.alpha()
    }

    fn kind(&self) -> Kind {
        self.inner.kind()
    }
}

impl<E: RenderElement<GlesRenderer> + ClipSource> RenderElement<GlesRenderer> for Clipped<E> {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        let map = self.inner.texture_info().and_then(|(size, y_inverted)| {
            texture_to_screen(src, dst, size, y_inverted, self.inner.transform())
        });
        let Some(map) = map else {
            return self.inner.draw(frame, src, dst, damage, opaque_regions);
        };
        let f = self.frame;
        frame.override_default_tex_program(
            self.program.clone(),
            vec![
                Uniform::new("u_map", map),
                Uniform::new(
                    "u_rect",
                    [
                        f.loc.x as f32,
                        f.loc.y as f32,
                        f.size.w as f32,
                        f.size.h as f32,
                    ],
                ),
                Uniform::new("u_radius", self.radius),
                Uniform::new("u_shape", self.shape),
            ],
        );
        let result = self.inner.draw(frame, src, dst, damage, opaque_regions);
        frame.clear_tex_program_override();
        result
    }

    fn underlying_storage(&self, _renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        // Always drawn through the clip program, never handed to the
        // display hardware directly (that would skip the cut).
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_picture_maps_back_to_its_place() {
        // A 200×100 buffer drawn at (50, 30) at the same size.
        let src = Rectangle::<f64, Buffer>::new((0.0, 0.0).into(), (200.0, 100.0).into());
        let dst = Rectangle::<i32, Physical>::new((50, 30).into(), (200, 100).into());
        let m = texture_to_screen(src, dst, (200, 100), false, Transform::Normal);
        assert_eq!(m, Some([200.0, 100.0, 50.0, 30.0]));
        // v = (1, 1) is the bottom-right corner on the screen.
        let [sx, sy, ox, oy] = m.unwrap_or_default();
        assert_eq!((sx + ox, sy + oy), (250.0, 130.0));
    }

    #[test]
    fn scaled_cropped_and_flipped_pictures() {
        // Twice the size on screen (scale 2), cropped to its right half.
        let src = Rectangle::<f64, Buffer>::new((100.0, 0.0).into(), (100.0, 100.0).into());
        let dst = Rectangle::<i32, Physical>::new((0, 0).into(), (200, 200).into());
        let [sx, _, ox, _] =
            texture_to_screen(src, dst, (200, 100), false, Transform::Normal).unwrap_or_default();
        // v.x = 0.5 (the crop's left edge) lands at screen x 0.
        assert_eq!(0.5 * sx + ox, 0.0);
        // Upside-down textures count y the other way.
        let [_, sy, _, oy] =
            texture_to_screen(src, dst, (200, 100), true, Transform::Normal).unwrap_or_default();
        // v.y = -1 is the bottom edge then.
        assert_eq!(oy - sy, 200.0);
        // Rotated pictures are not cut.
        assert_eq!(texture_to_screen(src, dst, (200, 100), false, Transform::_90), None);
    }
}
