use rune::Color;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    ClaudeLight,
    ClaudeDark,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub bg_root: Color,
    pub bg_sidebar: Color,
    pub bg_card: Color,
    pub bg_card_alt: Color,
    pub bg_input: Color,
    pub border_subtle: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub success_text: Color,
    pub danger_text: Color,
    pub selection: Color,
    pub hover: Color,
    pub primary_bg: Color,
    pub primary_fg: Color,
}

impl ThemePalette {
    pub fn from_mode(mode: ThemeMode) -> Self {
        let dark = matches!(mode, ThemeMode::ClaudeDark);
        // Hex 的视觉来自 OpenCode token，而不是手写的暖色板。
        let c = &rune_theme_opencode::kit(dark).c;
        Self {
            is_dark: dark,
            bg_root: c.page,
            bg_sidebar: c.bg_deep,
            bg_card: c.surface_raised_base,
            bg_card_alt: c.surface_weak,
            bg_input: c.surface_base,
            border_subtle: c.border_weak,
            text_primary: c.text_strong,
            text_secondary: c.text_base,
            text_muted: c.text_muted,
            accent: c.text_strong,
            accent_text: c.text_strong,
            success_text: c.success.fg,
            danger_text: c.danger.fg,
            selection: c.pressed,
            hover: c.hover,
            primary_bg: c.bg_inverse,
            primary_fg: c.text_inverse,
        }
    }
}

/// 生成内置 32x32 中性圆角 Moka 图标（零外部图片依赖）
pub fn build_moka_icon() -> Vec<u8> {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let bg = [23u8, 23u8, 23u8, 255u8];
    let fg = [255u8, 255u8, 255u8, 255u8];

    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let rx = (x as f32 - 15.5).abs() - 8.5;
            let ry = (y as f32 - 15.5).abs() - 8.5;
            let dist = rx.max(0.0).hypot(ry.max(0.0));
            if dist <= 7.0 {
                rgba[idx..idx + 4].copy_from_slice(&bg);
            }
            let in_left = (8..=10).contains(&x) && (8..=23).contains(&y);
            let in_right = (21..=23).contains(&x) && (8..=23).contains(&y);
            let in_diag_l =
                (11..=15).contains(&x) && (y as isize - (8 + (x as isize - 10) * 8 / 5)).abs() <= 1;
            let in_diag_r =
                (16..=20).contains(&x) && (y as isize - (8 + (21 - x as isize) * 8 / 5)).abs() <= 1;
            if in_left || in_right || in_diag_l || in_diag_r {
                rgba[idx..idx + 4].copy_from_slice(&fg);
            }
        }
    }

    rgba
}
