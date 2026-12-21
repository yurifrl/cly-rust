use gpui::{rgb, Rgba, WindowAppearance};

#[derive(Copy, Clone, Debug)]
pub struct Palette {
    pub page: Rgba,
    pub surface: Rgba,
    pub fg: Rgba,
    pub muted: Rgba,
    pub border: Rgba,
    pub accent: Rgba,
    pub error: Rgba,
    pub input_bg: Rgba,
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
            page: rgb(0x121214),
            surface: rgb(0x1c1c1e),
            fg: rgb(0xf2f2f4),
            muted: rgb(0x9a9aa2),
            border: rgb(0x3a3a3e),
            accent: rgb(0x5b9dff),
            error: rgb(0xff6b6b),
            input_bg: rgb(0x232326),
            selection: with_alpha(rgb(0x5b9dff), 0.32),
            cursor: rgb(0x5b9dff),
            placeholder: with_alpha(rgb(0x9a9aa2), 0.75),
        }
    } else {
        Palette {
            page: rgb(0xe9e9ee),
            surface: rgb(0xffffff),
            fg: rgb(0x1c1c1e),
            muted: rgb(0x6e6e73),
            border: rgb(0xd8d8dc),
            accent: rgb(0x3b82f6),
            error: rgb(0xc0392b),
            input_bg: rgb(0xffffff),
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
