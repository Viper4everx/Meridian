//! Pictures made once and kept: symbols, folders, file pages, thumbnails.

use super::*;

pub(super) fn rgb(c: Color) -> (u8, u8, u8) {
    style::rgb(c)
}

impl Nexus {
    /// A picture, made once: kind 0 a symbol, 1 a folder, 2 a file page
    /// (`which` is the file kind's number then).
    pub(super) fn picture(
        &self,
        kind: u8,
        which: u8,
        px: u32,
        colour: (u8, u8, u8),
    ) -> image::Handle {
        let key = (kind * 64 + which, px, colour);
        self.pictures
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| match kind {
                1 => {
                    // `colour` is the folder's colour (its face's bottom);
                    // the theme's own folder has its own top (D88).
                    let top = if colour == rgb(self.look.folder_bottom) {
                        rgb(self.look.folder_top)
                    } else {
                        meridian_icons::folder_top(colour)
                    };
                    // In the theme's folder shape (D88).
                    image::Handle::from_rgba(
                        px,
                        px,
                        meridian_icons::folder_shaped_rgba(
                            px,
                            self.look.folder_shape,
                            top,
                            colour,
                            rgb(self.look.folder_stroke),
                            rgb(self.look.folder_mark),
                        ),
                    )
                }
                2 => {
                    let file_kind = FileKind::all()[usize::from(which).min(9)];
                    let pixels = meridian_icons::file_icon_rgba(file_kind, px)
                        .unwrap_or_else(|| vec![0; (px * px * 4) as usize]);
                    image::Handle::from_rgba(px, px, pixels)
                }
                // Sidebar and toolbar symbols: crisp 1.8-point lines at
                // any size (D94); drawn at twice the size for sharpness.
                3 => {
                    symbols::handle_with_line(SYMBOLS[usize::from(which)], px, px / 2, 2.4, colour)
                }
                _ => {
                    symbols::handle_with_line(SYMBOLS[usize::from(which)], px, px / 2, 1.8, colour)
                }
            })
            .clone()
    }

    pub(super) fn symbol(&self, s: Symbol, px: u32, colour: Color) -> Element<'_, Message> {
        let which = SYMBOLS.iter().position(|x| *x == s).unwrap_or(0) as u8;
        image(self.picture(0, which, px * 2, rgb(colour)))
            .width(px as f32)
            .height(px as f32)
            .into()
    }

    /// A bolder symbol (2.4-point lines): Back and Forward (D94).
    pub(super) fn bold_symbol(&self, s: Symbol, px: u32, colour: Color) -> Element<'_, Message> {
        let which = SYMBOLS.iter().position(|x| *x == s).unwrap_or(0) as u8;
        image(self.picture(3, which, px * 2, rgb(colour)))
            .width(px as f32)
            .height(px as f32)
            .into()
    }

    /// The list view's small picture (D95, as in your theme pictures): the
    /// theme's folder (a folder's colour shows as a dot instead), or a
    /// plain page symbol in the theme's colour.
    pub(super) fn list_picture(&self, e: &Entry, px: u32) -> Element<'_, Message> {
        if e.is_dir {
            return image(self.picture(1, 0, px * 2, rgb(self.look.folder_bottom)))
                .width(px as f32)
                .height(px as f32)
                .into();
        }
        self.symbol(Symbol::Document, px, self.look.list_icon)
    }

    /// The big picture of an entry: its thumbnail, a folder, or a page with
    /// the type written on it.
    pub(super) fn item_picture(&self, e: &Entry, px: u32) -> Element<'_, Message> {
        if let Some(Some(handle)) = self.thumbs.get(&e.path) {
            return container(image(handle.clone()).content_fit(iced::ContentFit::Contain))
                .width(px as f32)
                .height(px as f32)
                .center_x(px as f32)
                .center_y(px as f32)
                .into();
        }
        if e.is_dir {
            return image(self.picture(1, 0, px * 2, self.folder_colour(&e.path)))
                .width(px as f32)
                .height(px as f32)
                .into();
        }
        let file_kind = FileKind::from_name(&e.name);
        let which = FileKind::all()
            .iter()
            .position(|k| *k == file_kind)
            .unwrap_or(9) as u8;
        let page = image(self.picture(2, which, px * 2, (0, 0, 0)))
            .width(px as f32)
            .height(px as f32);
        // Small icons show the badge colour alone; the type is written
        // from 48 pixels up, where it fits.
        if px < 48 {
            return page.into();
        }
        // The type written on the badge (the blueprint: "a coloured badge
        // naming the type").
        let s = px as f32 / 24.0;
        let (bx, by, bw, bh) = art::BADGE;
        let label = container(
            text(files::type_label(&e.name))
                .size((bh * s * 0.62).max(9.0))
                .color(Color::WHITE)
                .font(iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..self.look.font
                }),
        )
        .width(bw * s)
        .height(bh * s)
        .center_x(bw * s)
        .center_y(bh * s);
        stack![page, pin(label).position(Point::new(bx * s, by * s))]
            .width(px as f32)
            .height(px as f32)
            .into()
    }
}

/// Every symbol Nexus uses, so pictures can be remembered by number.
pub(super) const SYMBOLS: [Symbol; 31] = [
    Symbol::Folder,
    Symbol::Apps,
    Symbol::Document,
    Symbol::Picture,
    Symbol::Music,
    Symbol::Download,
    Symbol::Cloud,
    Symbol::Server,
    Symbol::Usb,
    Symbol::Trash,
    Symbol::Grid,
    Symbol::List,
    Symbol::Back,
    Symbol::Up,
    Symbol::Plus,
    Symbol::Cut,
    Symbol::Copy,
    Symbol::Paste,
    Symbol::Pencil,
    Symbol::Share,
    Symbol::Info,
    Symbol::Screen,
    Symbol::Chevron,
    Symbol::ChevronLeft,
    Symbol::Eject,
    Symbol::FolderPlus,
    Symbol::Search,
    Symbol::Star,
    // The Trash's Restore and Delete Forever (D99).
    Symbol::Restore,
    Symbol::TrashForever,
    // A network drive's Forget (D99).
    Symbol::Close,
];
