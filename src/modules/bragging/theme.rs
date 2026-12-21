use gpui::{rgb, Rgba, WindowAppearance};

#[derive(Copy, Clone, Debug)]
pub struct Palette {
    pub surface: Rgba,
    pub fg: Rgba,
    pub muted: Rgba,
    pub border: Rgba,
    pub accent: Rgba,
    pub error: Rgba,
    pub focus_ring: Rgba,
    pub selection: Rgba,
    pub cursor: Rgba,
    pub placeholder: Rgba,
}

fn with_alpha(mut color: Rgba, alpha: f32) -> Rgba {
    color.a = alpha;
    color
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            surface: rgb(0x2a2a2d),
            fg: rgb(0xf5f5f7),
            muted: rgb(0xa1a1a6),
            border: rgb(0x3d3d42),
            accent: rgb(0x4c9aff),
            error: rgb(0xff6b6b),
            focus_ring: with_alpha(rgb(0x4c9aff), 0.22),
            selection: with_alpha(rgb(0x4c9aff), 0.32),
            cursor: rgb(0x4c9aff),
            placeholder: with_alpha(rgb(0xa1a1a6), 0.75),
        }
    } else {
        Palette {
            surface: rgb(0xffffff),
            fg: rgb(0x1c1c1e),
            muted: rgb(0x6e6e73),
            border: rgb(0xd8d8dc),
            accent: rgb(0x3b82f6),
            error: rgb(0xc0392b),
            focus_ring: with_alpha(rgb(0x3b82f6), 0.22),
            selection: with_alpha(rgb(0x3b82f6), 0.25),
            cursor: rgb(0x3b82f6),
            placeholder: with_alpha(rgb(0x6e6e73), 0.75),
        }
    }
}

pub fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
