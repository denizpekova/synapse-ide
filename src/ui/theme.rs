use gpui::{Rgba, rgb, rgba};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiCustomization {
    pub custom_window: Option<u32>,
    pub custom_sidebar: Option<u32>,
    pub custom_pane: Option<u32>,
    pub panel_radius: f32,
    pub font_size: f32,
    pub sidebar_width: f32,
    pub glass_alpha: u8,
}

impl Default for UiCustomization {
    fn default() -> Self {
        Self {
            custom_window: None,
            custom_sidebar: None,
            custom_pane: None,
            panel_radius: 14.0,
            font_size: 13.5,
            sidebar_width: 256.0,
            glass_alpha: 0x82,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub id: &'static str,
    pub label: &'static str,
    pub window: u32,
    pub sidebar: u32,
    pub pane: u32,
    pub accent: u32,
    pub accent_soft: u32,
}

impl ThemePalette {
    pub fn presets() -> &'static [ThemePalette] {
        &[
            ThemePalette {
                id: "iris",
                label: "Iris",
                window: 0x0a0a0f,
                sidebar: 0x111119,
                pane: 0x0e0d15,
                accent: 0x8b6cf6,
                accent_soft: 0xb79eff,
            },
            ThemePalette {
                id: "midnight-blue",
                label: "Midnight Blue",
                window: 0x070d18,
                sidebar: 0x0d1626,
                pane: 0x0a1220,
                accent: 0x3b82f6,
                accent_soft: 0x7bb0ff,
            },
            ThemePalette {
                id: "aurora",
                label: "Aurora",
                window: 0x071214,
                sidebar: 0x0c1b1e,
                pane: 0x091619,
                accent: 0x14b8a6,
                accent_soft: 0x5eead4,
            },
            ThemePalette {
                id: "graphite",
                label: "Graphite",
                window: 0x111111,
                sidebar: 0x181818,
                pane: 0x141414,
                accent: 0xd4a373,
                accent_soft: 0xe8c49a,
            },
            ThemePalette {
                id: "obsidian",
                label: "Obsidian",
                window: 0x050506,
                sidebar: 0x0c0c0e,
                pane: 0x09090b,
                accent: 0xd4d4d8,
                accent_soft: 0xf4f4f5,
            },
        ]
    }

    pub fn by_id(id: &str) -> ThemePalette {
        let normalized = match id {
            "zeron" => "iris",
            "tokyo" | "tokyo-night" => "midnight-blue",
            "ocean" => "aurora",
            "gruvbox" => "graphite",
            other => other,
        };
        Self::presets()
            .iter()
            .copied()
            .find(|p| p.id == normalized)
            .unwrap_or(Self::presets()[0])
    }
}

pub struct ZeronTheme;

impl ZeronTheme {
    // Exact palette matched to user's reference screenshot
    pub const WINDOW_BG: u32 = 0x0a0a0c;
    pub const SIDEBAR_BG: u32 = 0x131315;
    pub const GLASS_PANE_BG: u32 = 0x120f14;
    pub const DIFF_CARD_BG: u32 = 0x18181b;
    pub const COMPOSER_OUTER: u32 = 0x18181a;
    pub const COMPOSER_OUTER_BORDER: u32 = 0x28282c;
    pub const COMPOSER_INNER: u32 = 0x141416;
    pub const COMPOSER_INNER_BORDER: u32 = 0x26262a;
    pub const USER_BUBBLE_BG: u32 = 0x242428;
    pub const ACTIVE_ROW_BG: u32 = 0x242428;
    pub const TAB_PILL_BG: u32 = 0x252529;
    pub const SUB_TAB_BG: u32 = 0x2a2a2f;
    pub const HOVER_BG: u32 = 0x1f1f23;
    pub const INPUT_BG: u32 = 0x1e1e22;
    pub const CODE_BG: u32 = 0x221c27;

    // Hairlines & borders
    pub const DIVIDER: u32 = 0x1e1e22;
    pub const BORDER: u32 = 0x222226;
    pub const PANE_BORDER: u32 = 0x281e27;

    // Text hierarchy
    pub const TEXT_PRIMARY: u32 = 0xededef;
    pub const TEXT_SECONDARY: u32 = 0x9b9ba2;
    pub const TEXT_MUTED: u32 = 0x6b6b73;
    pub const PLACEHOLDER: u32 = 0x5f5f67;

    // Accents & semantic badges
    pub const ACCENT: u32 = 0x9b72f2;
    pub const ACCENT_SOFT: u32 = 0xc4a7ff;
    pub const PRO_BG: u32 = 0x2a1f3d;
    pub const PRO_BORDER: u32 = 0x4b3670;
    pub const ACCOUNT_BORDER: u32 = 0x7c5cd6;
    pub const FULL_ACCESS_BG: u32 = 0x2a181b;
    pub const FULL_ACCESS_BORDER: u32 = 0x4d262c;
    pub const FULL_ACCESS_TEXT: u32 = 0xd97a7f;
    pub const QUEST_BG: u32 = 0x1b1e2e;
    pub const QUEST_BORDER: u32 = 0x364166;
    pub const QUEST_TEXT: u32 = 0x8db4ff;
    pub const WORKSPACE_BG: u32 = 0x292117;
    pub const WORKSPACE_BORDER: u32 = 0x523f24;
    pub const WORKSPACE_TEXT: u32 = 0xe9a64b;
    pub const CTA_BG: u32 = 0xececee;
    pub const CTA_INK: u32 = 0x0b0b0c;
    pub const SUCCESS: u32 = 0x5dc496;
    pub const SUCCESS_WASH: u32 = 0x1e2e26;
    pub const DANGER: u32 = 0xf07178;
    pub const AMBER: u32 = 0xe9a64b;
    pub const TEAL: u32 = 0x58c2b2;
    pub const CLAUDE: u32 = 0xd97757;

    pub fn window_bg_for(transparent: bool) -> Rgba {
        if transparent {
            Self::wash(Self::WINDOW_BG, 0x98)
        } else {
            rgb(Self::WINDOW_BG)
        }
    }
    pub fn sidebar_bg_for(transparent: bool) -> Rgba {
        if transparent {
            Self::wash(Self::SIDEBAR_BG, 0x82)
        } else {
            rgb(Self::SIDEBAR_BG)
        }
    }
    pub fn pane_bg_for(transparent: bool) -> Rgba {
        if transparent {
            Self::wash(Self::GLASS_PANE_BG, 0x6a)
        } else {
            rgb(0x141417)
        }
    }
    pub fn diff_card_bg() -> Rgba {
        rgb(Self::DIFF_CARD_BG)
    }
    pub fn composer_outer() -> Rgba {
        rgb(Self::COMPOSER_OUTER)
    }
    pub fn composer_outer_border() -> Rgba {
        rgb(Self::COMPOSER_OUTER_BORDER)
    }
    pub fn composer_inner() -> Rgba {
        rgb(Self::COMPOSER_INNER)
    }
    pub fn composer_inner_border() -> Rgba {
        rgb(Self::COMPOSER_INNER_BORDER)
    }
    pub fn user_bubble_bg() -> Rgba {
        rgb(Self::USER_BUBBLE_BG)
    }
    pub fn active_row_bg() -> Rgba {
        rgb(Self::ACTIVE_ROW_BG)
    }
    pub fn tab_pill_bg() -> Rgba {
        rgb(Self::TAB_PILL_BG)
    }
    pub fn sub_tab_bg() -> Rgba {
        rgb(Self::SUB_TAB_BG)
    }
    pub fn hover_bg() -> Rgba {
        rgb(Self::HOVER_BG)
    }
    pub fn input_bg() -> Rgba {
        rgb(Self::INPUT_BG)
    }
    pub fn code_bg() -> Rgba {
        rgb(Self::CODE_BG)
    }
    pub fn divider() -> Rgba {
        rgb(Self::DIVIDER)
    }
    pub fn border() -> Rgba {
        rgb(Self::BORDER)
    }
    pub fn pane_border() -> Rgba {
        rgb(Self::PANE_BORDER)
    }
    pub fn text_primary() -> Rgba {
        rgb(Self::TEXT_PRIMARY)
    }
    pub fn text_secondary() -> Rgba {
        rgb(Self::TEXT_SECONDARY)
    }
    pub fn text_muted() -> Rgba {
        rgb(Self::TEXT_MUTED)
    }
    pub fn placeholder() -> Rgba {
        rgb(Self::PLACEHOLDER)
    }
    pub fn wash(hex_rgb: u32, alpha: u32) -> Rgba {
        rgba((hex_rgb << 8) | (alpha & 0xff))
    }
}
