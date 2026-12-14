use crate::model::Theme;
use rune::Color;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub surface: Color,
    pub hover: Color,
    pub active: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub success: Color,
    pub amber: Color,
}
pub fn palette(theme: &Theme) -> Palette {
    let ink = |dark, light| {
        Color::srgb(if matches!(theme, Theme::Dark) {
            dark
        } else {
            light
        })
    };
    Palette {
        bg: ink(0x0d1117, 0xffffff),
        surface: ink(0x161b22, 0xf5f7fa),
        hover: ink(0x1d2530, 0xeff3f8),
        active: ink(0x22334b, 0xe2edfc),
        border: ink(0x303a47, 0xd7dfe9),
        text: ink(0xf0f4fa, 0x0d1117),
        muted: ink(0xa0adbe, 0x526275),
        accent: ink(0x8dbdff, 0x184d87),
        on_accent: ink(0x0d1117, 0xffffff),
        danger: ink(0xff9394, 0xab282c),
        success: ink(0x70d6a1, 0x12633d),
        amber: ink(0xffc478, 0x8b4907),
    }
}
