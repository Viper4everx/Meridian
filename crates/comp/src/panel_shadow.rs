//! Shadows under menus and panels (the visual pass, D29). Panels are
//! full-screen see-through surfaces with the panel drawn somewhere inside,
//! so the compositor finds the panel's box from the picture itself (the
//! pixels that aren't see-through) and draws the same soft shadow as under
//! windows, with the window shader.

/// Each panel's box inside its surface: x, y, width, height in points.
pub type PanelBoxes = std::collections::HashMap<
    smithay::reexports::wayland_server::backend::ObjectId,
    (i32, i32, i32, i32),
>;

/// A box in a picture, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelBox {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The box around the pixels that are mostly solid (opacity above half),
/// in a 4-bytes-per-pixel picture whose opacity is byte `alpha_at` of each
/// pixel. None if the picture is all see-through.
pub fn solid_box(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    alpha_at: usize,
) -> Option<PixelBox> {
    let solid = |x: usize, y: usize| {
        data.get(y * stride + x * 4 + alpha_at)
            .is_some_and(|a| *a > 127)
    };
    let row_has = |y: usize| (0..width).any(|x| solid(x, y));
    let top = (0..height).find(|y| row_has(*y))?;
    let bottom = (0..height).rev().find(|y| row_has(*y))?;
    let col_has = |x: usize| (top..=bottom).any(|y| solid(x, y));
    let left = (0..width).find(|x| col_has(*x))?;
    let right = (0..width).rev().find(|x| col_has(*x))?;
    Some(PixelBox {
        x: left as i32,
        y: top as i32,
        w: (right - left + 1) as i32,
        h: (bottom - top + 1) as i32,
    })
}

/// The solid box in a surface's current picture, in the surface's own
/// points (`size`: the surface's size in points). Only shared-memory
/// pictures with an opacity channel can be read (Meridian's panels are).
pub fn surface_box(
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    size: (i32, i32),
) -> Option<(i32, i32, i32, i32)> {
    use smithay::backend::renderer::utils::with_renderer_surface_state;
    use smithay::reexports::wayland_server::protocol::wl_shm::Format;
    let buffer = with_renderer_surface_state(surface, |s| s.buffer().map(|b| (**b).clone()))??;
    smithay::wayland::shm::with_buffer_contents(&buffer, |ptr, len, data| {
        if data.format != Format::Argb8888 {
            return None;
        }
        let (w, h, stride) = (
            usize::try_from(data.width).ok()?,
            usize::try_from(data.height).ok()?,
            usize::try_from(data.stride).ok()?,
        );
        let offset = usize::try_from(data.offset).ok()?;
        if offset + stride * h > len || w == 0 || h == 0 {
            return None;
        }
        // Safety: smithay hands us the pool's memory, `len` bytes from
        // `ptr`, valid during this call; we only read inside the buffer
        // (checked just above).
        #[allow(unsafe_code)]
        let bytes = unsafe { std::slice::from_raw_parts(ptr.add(offset), stride * h) };
        let b = solid_box(bytes, w, h, stride, 3)?;
        if too_big(b, w, h) {
            return None;
        }
        // Picture pixels to surface points.
        let sx = f64::from(size.0) / w as f64;
        let sy = f64::from(size.1) / h as f64;
        Some((
            (f64::from(b.x) * sx).round() as i32,
            (f64::from(b.y) * sy).round() as i32,
            (f64::from(b.w) * sx).round() as i32,
            (f64::from(b.h) * sy).round() as i32,
        ))
    })
    .ok()?
}

/// Whether a surface's panel covers most of the screen (the drawer's dimmed
/// background, say): then it gets no shadow.
pub fn too_big(b: PixelBox, width: usize, height: usize) -> bool {
    (b.w as usize) * (b.h as usize) > width * height / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: usize, h: usize, solid: PixelBox) -> Vec<u8> {
        let mut d = vec![0u8; w * h * 4];
        for y in solid.y..solid.y + solid.h {
            for x in solid.x..solid.x + solid.w {
                d[(y as usize * w + x as usize) * 4 + 3] = 255;
            }
        }
        d
    }

    #[test]
    fn finds_the_panel_in_a_see_through_layer() {
        let b = PixelBox {
            x: 30,
            y: 5,
            w: 20,
            h: 12,
        };
        let d = picture(64, 40, b);
        assert_eq!(solid_box(&d, 64, 40, 64 * 4, 3), Some(b));
    }

    #[test]
    fn nothing_solid_is_no_box() {
        let d = vec![0u8; 16 * 16 * 4];
        assert_eq!(solid_box(&d, 16, 16, 64, 3), None);
    }

    #[test]
    fn faint_pixels_do_not_count() {
        let mut d = vec![0u8; 8 * 8 * 4];
        d[(2 * 8 + 2) * 4 + 3] = 40;
        assert_eq!(solid_box(&d, 8, 8, 32, 3), None);
    }

    #[test]
    fn full_screen_ones_are_too_big() {
        let b = PixelBox {
            x: 0,
            y: 0,
            w: 100,
            h: 90,
        };
        assert!(too_big(b, 100, 100));
        assert!(!too_big(
            PixelBox {
                x: 10,
                y: 10,
                w: 30,
                h: 40
            },
            100,
            100
        ));
    }
}
