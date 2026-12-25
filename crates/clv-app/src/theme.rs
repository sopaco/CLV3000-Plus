//! CLV3000 Plus design tokens and multi-theme skin system.

use clv_core::ThemePreference;
use gpui_kit::component::{Theme, ThemeColor, ThemeMode, ThemeTokens, scroll::ScrollbarMode};
use gpui_kit::{App, Hsla, Pixels, WindowAppearance, px, rgb};
use std::sync::{LazyLock, RwLock};

/// Active palette — updated when the user switches themes.
static PALETTE: LazyLock<RwLock<ThemePalette>> =
    LazyLock::new(|| RwLock::new(ThemePalette::defender()));

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemePalette {
    pub accent: u32,
    pub accent_bg: u32,
    pub accent_bg_hover: u32,
    pub accent_bg_pressed: u32,
    pub accent_active: u32,
    pub accent_pressed: u32,
    pub accent_secondary: u32,
    /// Text / icon color drawn **on** a solid accent fill. All five skins
    /// paint white here so primary buttons read as white-on-accent everywhere.
    pub on_accent: u32,
    /// Accent tuned for use as **text** on `bg_card` (links, active nav labels,
    /// numbers). Several accents are fill-safe but too light to read as text.
    pub accent_text: u32,
    /// Text / icon color drawn **on** a solid danger fill. White fails 4.5:1 on
    /// `#ef4444` (3.76) and `#f43f5e` (3.67), so those palettes carry near
    /// black; Fluent's `#c42b1c` needs white.
    pub on_danger: u32,
    /// Same contract for success fills: white is unreadable on the mint /
    /// emerald greens (1.7–2.5), Fluent's dark `#0f7b0f` needs white.
    pub on_success: u32,
    pub bg_app: u32,
    pub bg_sidebar: u32,
    pub bg_titlebar: u32,
    pub bg_card: u32,
    /// "Raised" surface: the third step of the surface ladder
    /// (page → card → raised). Used for wells and tiles that sit *inside* a
    /// card or next to it — one shade off the card, never a second border.
    ///
    /// On light skins this is painted literally (`colors::glass_bg_soft`). Dark
    /// skins express the same step as a translucent white over the card, so the
    /// card's own gradient stays continuous instead of turning into a flat
    /// patch; the value here still records where the step belongs and is locked
    /// by `surfaces_form_a_three_step_ladder`.
    pub bg_raised: u32,
    pub border: u32,
    pub panel_divider: u32,
    pub safe_green: u32,
    pub green: u32,
    pub warn_orange: u32,
    pub red: u32,
    pub red_bg: u32,
    pub red_border: u32,
    /// Solid destructive fill (danger buttons, not danger text). Deliberately
    /// darker than `red`: the solid tier paints white on it, and `red` is tuned
    /// for *text* on a near-white tint, where white would fail AA. Every
    /// palette's value is locked at ≥ 4.5:1 against white by
    /// `danger_fill_carries_white_text`.
    pub danger_fill: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub gradient_hero_start: u32,
    pub gradient_hero_alt_start: u32,
    pub gradient_sidebar_start: u32,
    pub gradient_sidebar_end: u32,
    pub gradient_content_start: u32,
    pub gradient_content_end: u32,
    pub gradient_titlebar_end: u32,
    pub gradient_warm_start: u32,
    pub status_bar_bg: u32,
    pub risk_safe_bg: u32,
    pub risk_safe_border: u32,
    pub risk_caution_bg: u32,
    pub risk_caution_border: u32,
    pub risk_caution_fg: u32,
    pub corner_control: f32,
    pub corner_md: f32,
    pub corner_card: f32,
    pub font_base: f32,
    pub is_light: bool,
    pub ring_center_bg: u32,
}

impl ThemePalette {
    fn defender() -> Self {
        Self {
            accent: 0x3aa0e0,
            accent_bg: 0x113247,
            accent_bg_hover: 0x1a4360,
            accent_bg_pressed: 0x0d2840,
            accent_active: 0x2d8bc4,
            accent_pressed: 0x2478ad,
            accent_secondary: 0xa78bfa,
            on_accent: 0xffffff,
            accent_text: 0x3aa0e0,
            on_danger: 0x000000,
            on_success: 0x000000,
            bg_app: 0x0b1220,
            bg_sidebar: 0x0a1628,
            bg_titlebar: 0x0c1a2e,
            bg_card: 0x132337,
            bg_raised: 0x16283e,
            border: 0x1e3a5f,
            panel_divider: 0x152238,
            safe_green: 0x34d399,
            green: 0x22c55e,
            warn_orange: 0xfb923c,
            red: 0xef4444,
            red_bg: 0x2a1416,
            red_border: 0x502024,
            danger_fill: 0xdc2626,
            text_primary: 0xf0f9ff,
            text_secondary: 0x94a3b8,
            text_muted: 0x64748b,
            gradient_hero_start: 0x1e3a5f,
            gradient_hero_alt_start: 0x0f172a,
            gradient_sidebar_start: 0x0c1222,
            gradient_sidebar_end: 0x101c30,
            gradient_content_start: 0x0b1120,
            gradient_content_end: 0x111b2e,
            gradient_titlebar_end: 0x0d1b2e,
            gradient_warm_start: 0x818cf8,
            status_bar_bg: 0x0a1628,
            risk_safe_bg: 0x0f2a1a,
            risk_safe_border: 0x1a4d2e,
            risk_caution_bg: 0x2a2414,
            risk_caution_border: 0x4d3d1a,
            risk_caution_fg: 0xf59e0b,
            corner_control: 6.,
            corner_md: 8.,
            corner_card: 0.,
            font_base: 16.,
            is_light: false,
            ring_center_bg: 0x0a2540,
        }
    }

    /// Soft rose & lavender — light cherry-blossom palette on airy white-pink bases.
    fn blossom() -> Self {
        Self {
            accent: 0xf43f5e,
            accent_bg: 0xfff1f5,
            accent_bg_hover: 0xffe4e6,
            accent_bg_pressed: 0xfecdd3,
            accent_active: 0xe11d48,
            accent_pressed: 0xbe123c,
            accent_secondary: 0xc4b5fd,
            on_accent: 0xffffff,
            accent_text: 0xbe123c,
            on_danger: 0x000000,
            on_success: 0x000000,
            bg_app: 0xfff7f9,
            bg_sidebar: 0xfff1f5,
            bg_titlebar: 0xfffafb,
            bg_card: 0xffffff,
            bg_raised: 0xfff9fb,
            border: 0xfbcfe8,
            panel_divider: 0xfce7f3,
            safe_green: 0x10b981,
            green: 0x059669,
            warn_orange: 0xf59e0b,
            red: 0xef4444,
            red_bg: 0xfff1f2,
            red_border: 0xfecaca,
            danger_fill: 0xe11d48,
            text_primary: 0x1f2937,
            text_secondary: 0x6b7280,
            text_muted: 0x9ca3af,
            gradient_hero_start: 0xffe4e6,
            gradient_hero_alt_start: 0xfff1f5,
            gradient_sidebar_start: 0xfffafb,
            gradient_sidebar_end: 0xfff1f5,
            gradient_content_start: 0xfff7f9,
            gradient_content_end: 0xfff1f5,
            gradient_titlebar_end: 0xfff1f5,
            gradient_warm_start: 0xf9a8d4,
            status_bar_bg: 0xfff1f5,
            risk_safe_bg: 0xd1fae5,
            risk_safe_border: 0xa7f3d0,
            risk_caution_bg: 0xfef3c7,
            risk_caution_border: 0xfde68a,
            risk_caution_fg: 0xd97706,
            corner_control: 8.,
            corner_md: 12.,
            corner_card: 0.,
            font_base: 16.,
            is_light: true,
            ring_center_bg: 0xffffff,
        }
    }

    /// Electric cyan & purple — high-energy youth aesthetic.
    fn neon() -> Self {
        Self {
            accent: 0x22d3ee,
            accent_bg: 0x1e1b4b,
            accent_bg_hover: 0x2a2560,
            accent_bg_pressed: 0x151238,
            accent_active: 0x06b6d4,
            accent_pressed: 0x0891b2,
            accent_secondary: 0xa855f7,
            on_accent: 0xffffff,
            accent_text: 0x22d3ee,
            on_danger: 0x000000,
            on_success: 0x000000,
            bg_app: 0x09090f,
            bg_sidebar: 0x0c0c18,
            bg_titlebar: 0x0e0e1a,
            bg_card: 0x141428,
            bg_raised: 0x181830,
            border: 0x312e81,
            panel_divider: 0x1a1a30,
            safe_green: 0x4ade80,
            green: 0x22c55e,
            warn_orange: 0xfbbf24,
            red: 0xf43f5e,
            red_bg: 0x2a1020,
            red_border: 0x4a1830,
            danger_fill: 0xd81b60,
            text_primary: 0xf0fdfa,
            text_secondary: 0x94a3b8,
            text_muted: 0x64748b,
            gradient_hero_start: 0x312e81,
            gradient_hero_alt_start: 0x0a0a14,
            gradient_sidebar_start: 0x080810,
            gradient_sidebar_end: 0x12122a,
            gradient_content_start: 0x09090f,
            gradient_content_end: 0x141428,
            gradient_titlebar_end: 0x12122a,
            gradient_warm_start: 0xa855f7,
            status_bar_bg: 0x0c0c18,
            risk_safe_bg: 0x0f2a1a,
            risk_safe_border: 0x1a4d2e,
            risk_caution_bg: 0x2a2414,
            risk_caution_border: 0x4d3d1a,
            risk_caution_fg: 0xfbbf24,
            corner_control: 4.,
            corner_md: 6.,
            corner_card: 0.,
            font_base: 16.,
            is_light: false,
            ring_center_bg: 0x0a2540,
        }
    }

    /// Fresh mint & sky — light airy greens on white-mint bases.
    fn aurora() -> Self {
        Self {
            accent: 0x14b8a6,
            accent_bg: 0xccfbf1,
            accent_bg_hover: 0x99f6e4,
            accent_bg_pressed: 0x5eead4,
            accent_active: 0x0d9488,
            accent_pressed: 0x0f766e,
            accent_secondary: 0x38bdf8,
            on_accent: 0xffffff,
            accent_text: 0x0f766e,
            on_danger: 0x000000,
            on_success: 0x000000,
            bg_app: 0xf0fdf9,
            bg_sidebar: 0xecfdf5,
            bg_titlebar: 0xf5fffe,
            bg_card: 0xffffff,
            bg_raised: 0xf7fffd,
            border: 0xa7f3d0,
            panel_divider: 0xd1fae5,
            safe_green: 0x10b981,
            green: 0x059669,
            warn_orange: 0xf59e0b,
            red: 0xef4444,
            red_bg: 0xfff1f2,
            red_border: 0xfecaca,
            danger_fill: 0xdc2626,
            text_primary: 0x134e4a,
            text_secondary: 0x4b5563,
            text_muted: 0x6b7280,
            gradient_hero_start: 0xccfbf1,
            gradient_hero_alt_start: 0xecfdf5,
            gradient_sidebar_start: 0xf5fffe,
            gradient_sidebar_end: 0xecfdf5,
            gradient_content_start: 0xf0fdf9,
            gradient_content_end: 0xe6fffa,
            gradient_titlebar_end: 0xecfdf5,
            gradient_warm_start: 0x7dd3fc,
            status_bar_bg: 0xecfdf5,
            risk_safe_bg: 0xd1fae5,
            risk_safe_border: 0xa7f3d0,
            risk_caution_bg: 0xfef3c7,
            risk_caution_border: 0xfde68a,
            risk_caution_fg: 0xd97706,
            corner_control: 8.,
            corner_md: 10.,
            corner_card: 0.,
            font_base: 16.,
            is_light: true,
            ring_center_bg: 0xffffff,
        }
    }

    /// Neutral grays with the Windows system blue — calm, office-friendly
    /// light skin.
    ///
    /// F1a rework: the surfaces now form one explicit ladder
    /// `bg_app` (page) → `bg_card` (card) → `bg_raised` (well / tile), each one
    /// step apart, hairline borders, and a **neutral** hover / pressed wash so
    /// blue stays reserved for selection and primary actions. Text tones were
    /// raised to pass 4.5:1 on all three surfaces (`text_secondary` 7.8:1,
    /// `text_muted` 5.1:1 on white and 4.6:1 on the page); the old `#9e9e9e`
    /// muted tone was 2.6:1 and read as noise rather than as context.
    ///
    /// `font_base` is a global rem baseline, not a Fluent token: it stays at
    /// 16px like every other skin — WinUI's 14px body text would scale the
    /// whole UI (all `.text_*()` steps are rem-based) down by 12.5%.
    fn fluent() -> Self {
        Self {
            accent: 0x0067c0,
            accent_bg: 0xe8f1fb,
            // Neutral hover / pressed: Win11 tints a hovered row, it does not
            // turn it blue. Selection keeps the blue `accent_bg`.
            accent_bg_hover: 0xf0f0f0,
            accent_bg_pressed: 0xe2e2e2,
            accent_active: 0x1975c5,
            accent_pressed: 0x005ba1,
            accent_secondary: 0x8a8886,
            on_accent: 0xffffff,
            accent_text: 0x0067c0,
            on_danger: 0xffffff,
            on_success: 0xffffff,
            bg_app: 0xf3f3f3,
            bg_sidebar: 0xfafafa,
            bg_titlebar: 0xfafafa,
            bg_card: 0xffffff,
            bg_raised: 0xf9f9f9,
            border: 0xe3e3e3,
            panel_divider: 0xededed,
            safe_green: 0x0f7b0f,
            green: 0x107c10,
            warn_orange: 0x9d5d00,
            red: 0xc42b1c,
            red_bg: 0xfdf3f4,
            red_border: 0xf5c6c4,
            danger_fill: 0xc42b1c,
            text_primary: 0x1a1a1a,
            text_secondary: 0x525252,
            text_muted: 0x6e6e6e,
            gradient_hero_start: 0xd5e8f8,
            gradient_hero_alt_start: 0xf3f9fd,
            gradient_sidebar_start: 0xfafafa,
            gradient_sidebar_end: 0xf3f3f3,
            gradient_content_start: 0xf3f3f3,
            gradient_content_end: 0xffffff,
            gradient_titlebar_end: 0xededed,
            gradient_warm_start: 0x7fba00,
            status_bar_bg: 0xf3f3f3,
            risk_safe_bg: 0xe6f2e6,
            risk_safe_border: 0xc3dcc3,
            risk_caution_bg: 0xfdf6ec,
            risk_caution_border: 0xf0d9b5,
            risk_caution_fg: 0x8a5a00,
            corner_control: 4.,
            corner_md: 8.,
            corner_card: 8.,
            font_base: 16.,
            is_light: true,
            ring_center_bg: 0xffffff,
        }
    }

    /// Map a **concrete** preference to its palette. `System` must be resolved
    /// through [`clv_core::resolve_theme`] first (see [`apply_theme`]); if it
    /// slips through anyway, the dark default is the safe fallback.
    pub fn for_preference(pref: ThemePreference) -> Self {
        match pref {
            ThemePreference::Defender => Self::defender(),
            ThemePreference::Blossom => Self::blossom(),
            ThemePreference::Neon => Self::neon(),
            ThemePreference::Aurora => Self::aurora(),
            ThemePreference::Fluent => Self::fluent(),
            ThemePreference::System => Self::defender(),
        }
    }

    /// Preview swatches for the settings theme picker (accent, secondary, card bg).
    pub fn preview_swatches(self) -> [u32; 3] {
        [self.accent, self.accent_secondary, self.bg_card]
    }
}

fn palette() -> ThemePalette {
    *PALETTE.read().unwrap_or_else(|e| e.into_inner())
}

fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

// ── Design tokens ────────────────────────────────────────────────────────────
//
// One token set for the whole app: spacing, radii, type, elevation and control
// sizes all live here. Pages and shared components read these; nothing else may
// invent its own step. The scales are locked by the tests at the bottom of this
// file so a stray `px(18.)` cannot creep back in.

/// Spacing — 4px base. Only these steps exist: 4 / 8 / 12 / 16 / 20 / 24 / 32.
pub mod space {
    use super::*;

    /// The one step below the scale. Not rhythm: a seam. Two things that must
    /// read as one block (the two lines of a tile, a badge's vertical padding,
    /// the rail between nav icons) collapse to a hairline instead of the
    /// smallest gap, which would push them apart.
    pub fn hairline() -> Pixels {
        px(2.)
    }
    /// Icon-to-label, inline gaps inside one control.
    pub fn x1() -> Pixels {
        px(4.)
    }
    /// Tight pair: label + value on one line.
    pub fn x2() -> Pixels {
        px(8.)
    }
    /// Row-level gutter between peer controls.
    pub fn x3() -> Pixels {
        px(12.)
    }
    /// Standard gap between blocks inside a card.
    pub fn x4() -> Pixels {
        px(16.)
    }
    /// Card padding / section gap.
    pub fn x5() -> Pixels {
        px(20.)
    }
    /// Page inset.
    pub fn x6() -> Pixels {
        px(24.)
    }
    /// The one step above the page inset — empty states, hero copy.
    pub fn x8() -> Pixels {
        px(32.)
    }

    /// Outer page inset — every page shares this.
    pub fn page() -> Pixels {
        x6()
    }
    /// Gap between two sections of the same page.
    pub fn section() -> Pixels {
        x5()
    }
    /// Inner padding of a card.
    pub fn card() -> Pixels {
        x5()
    }
}

/// Corner radii — four steps plus the capsule. A control never picks its own.
pub mod radius {
    use super::*;

    /// Small components: chips, badges, the share-rule fill.
    pub fn sm() -> Pixels {
        px(4.)
    }
    /// Controls: buttons, inputs, switches.
    pub fn control() -> Pixels {
        px(palette().corner_control)
    }
    /// Cards and panels — palette driven (Fluent keeps Win11's 8px).
    pub fn card() -> Pixels {
        px(palette().corner_card)
    }
    /// Overlays: dialogs, popovers, context menus.
    pub fn overlay() -> Pixels {
        px(palette().corner_md)
    }
    /// Capsule: filter pills, tags, the active nav indicator.
    pub fn pill() -> Pixels {
        px(999.)
    }
}

/// Type scale — five steps. gpui-kit's own widgets keep their internal 14px
/// step (`.text_sm()`); everywhere the app renders copy it picks one of these.
/// The one exception is the dashboard hero, which is locked by its own spec and
/// stays on gpui-kit's steps for now.
pub mod type_scale {
    use super::*;

    /// Hero / dialog headline.
    pub fn display() -> Pixels {
        px(24.)
    }
    /// Page title.
    pub fn page() -> Pixels {
        px(20.)
    }
    /// Row subject / section heading — one step above body so the name, not
    /// its path, is the anchor of a row.
    pub fn title() -> Pixels {
        px(15.)
    }
    /// Body copy, list rows, controls.
    pub fn body() -> Pixels {
        px(13.)
    }
    /// Meta: numbers, timestamps, captions.
    pub fn meta() -> Pixels {
        px(12.)
    }
}

/// Elevation — three levels only, and light surfaces never stack shadows.
pub mod elevation {
    use super::*;
    use gpui_kit::Styled as _;

    /// Level 1 — card. Light skins carry a 1px hairline and **no** shadow
    /// (stacked drop shadows were the main source of the coarse look); dark
    /// skins add a soft shadow because a 1px line all but disappears there.
    pub fn card(el: gpui_kit::Div) -> gpui_kit::Div {
        if palette().is_light {
            el
        } else {
            el.shadow_md()
        }
    }
    // Level 0 (flat / hairline) is the default: no call needed.
    // Level 2 (overlay) is owned by gpui-kit's dialog / popover surfaces.
}

/// Control sizes — one button set, one input, one row height.
pub mod control {
    use super::*;

    /// Standard control height (buttons, text fields).
    pub fn height() -> Pixels {
        px(38.)
    }
    /// Compact in-row action (ghost / text button).
    pub fn height_sm() -> Pixels {
        px(30.)
    }
    /// Primary / CTA height.
    pub fn height_lg() -> Pixels {
        px(42.)
    }
    /// Text field height — the same box as a standard button.
    pub fn input_height() -> Pixels {
        height()
    }
    /// One list row height for every page.
    pub fn row_height() -> Pixels {
        px(56.)
    }
    /// Icon size inside a control.
    pub fn icon() -> Pixels {
        px(16.)
    }
}

/// Card / panel corner radius — token alias for [`radius::card`].
pub fn corner() -> Pixels {
    radius::card()
}

/// Subtle radius for tags, badges and labels — alias for [`radius::sm`].
pub fn corner_sm() -> Pixels {
    radius::sm()
}

/// Overlay radius (dialogs, popovers) — alias for [`radius::overlay`].
pub fn corner_md() -> Pixels {
    radius::overlay()
}

/// gpui-kit control radius (buttons, Switch, …) — alias for [`radius::control`].
pub fn corner_control() -> Pixels {
    radius::control()
}

/// Capsule radius for filter pills, tags and the active nav indicator.
pub fn corner_pill() -> Pixels {
    radius::pill()
}

/// Row / section title size — alias for [`type_scale::title`].
pub fn font_title() -> Pixels {
    type_scale::title()
}

/// Body text size — alias for [`type_scale::body`].
pub fn font_body() -> Pixels {
    type_scale::body()
}

/// Meta / caption size — alias for [`type_scale::meta`].
pub fn font_meta() -> Pixels {
    type_scale::meta()
}

/// Page title size — alias for [`type_scale::page`].
pub fn font_page_title() -> Pixels {
    type_scale::page()
}

/// Display size — alias for [`type_scale::display`].
pub fn font_display() -> Pixels {
    type_scale::display()
}

/// Base UI font size / rem baseline — all skins share 16px.
///
/// gpui-kit feeds this into `window.set_rem_size`, so every `.text_*()` step
/// (`text_sm` = 0.875rem, `text_base` = 1rem, ...) scales with it. Letting one
/// skin diverge shrinks the entire UI, not just component defaults.
pub fn font_base() -> Pixels {
    px(palette().font_base)
}

/// Design token colors — read from the active theme palette.
pub mod colors {
    use gpui_kit::Hsla;

    pub fn bg_app() -> Hsla {
        super::hex(super::palette().bg_app)
    }
    pub fn bg_sidebar() -> Hsla {
        super::hex(super::palette().bg_sidebar)
    }
    pub fn bg_titlebar() -> Hsla {
        super::hex(super::palette().bg_titlebar)
    }
    pub fn bg_card() -> Hsla {
        super::hex(super::palette().bg_card)
    }
    /// Third step of the surface ladder: well / tile inside a card.
    pub fn bg_raised() -> Hsla {
        super::hex(super::palette().bg_raised)
    }
    pub fn border() -> Hsla {
        super::hex(super::palette().border)
    }
    pub fn panel_divider() -> Hsla {
        super::hex(super::palette().panel_divider)
    }
    pub fn accent_blue() -> Hsla {
        super::hex(super::palette().accent)
    }
    pub fn accent_cyan() -> Hsla {
        accent_blue()
    }
    pub fn accent_secondary() -> Hsla {
        super::hex(super::palette().accent_secondary)
    }
    pub fn accent_blue_bg() -> Hsla {
        super::hex(super::palette().accent_bg)
    }
    pub fn accent_blue_bg_hover() -> Hsla {
        super::hex(super::palette().accent_bg_hover)
    }
    pub fn accent_blue_bg_pressed() -> Hsla {
        super::hex(super::palette().accent_bg_pressed)
    }
    pub fn accent_blue_pressed() -> Hsla {
        super::hex(super::palette().accent_pressed)
    }
    /// Text and icon color on filled accent / primary buttons.
    pub fn on_accent() -> Hsla {
        super::hex(super::palette().on_accent)
    }
    /// Accent tuned for text on card surfaces (links, active nav label, numbers).
    /// Use [`accent_blue`] for fills and borders; several accents are fill-safe
    /// but too light to read as small text.
    pub fn accent_text() -> Hsla {
        super::hex(super::palette().accent_text)
    }
    pub fn accent_filled_hover() -> Hsla {
        super::hex(super::palette().accent_active)
    }
    pub fn accent_filled_pressed() -> Hsla {
        super::hex(super::palette().accent_pressed)
    }
    pub fn safe_green() -> Hsla {
        super::hex(super::palette().safe_green)
    }
    pub fn green() -> Hsla {
        super::hex(super::palette().green)
    }
    pub fn warn_orange() -> Hsla {
        super::hex(super::palette().warn_orange)
    }
    pub fn red() -> Hsla {
        super::hex(super::palette().red)
    }
    pub fn red_bg() -> Hsla {
        super::hex(super::palette().red_bg)
    }
    pub fn red_border() -> Hsla {
        super::hex(super::palette().red_border)
    }
    pub fn text_primary() -> Hsla {
        super::hex(super::palette().text_primary)
    }
    pub fn text_secondary() -> Hsla {
        super::hex(super::palette().text_secondary)
    }
    pub fn text_muted() -> Hsla {
        super::hex(super::palette().text_muted)
    }
    pub fn status_bar_bg() -> Hsla {
        super::hex(super::palette().status_bar_bg)
    }
    pub fn risk_safe_bg() -> Hsla {
        super::hex(super::palette().risk_safe_bg)
    }
    pub fn risk_safe_border() -> Hsla {
        super::hex(super::palette().risk_safe_border)
    }
    pub fn risk_caution_bg() -> Hsla {
        super::hex(super::palette().risk_caution_bg)
    }
    pub fn risk_caution_border() -> Hsla {
        super::hex(super::palette().risk_caution_border)
    }
    pub fn risk_caution_fg() -> Hsla {
        super::hex(super::palette().risk_caution_fg)
    }
    pub fn gradient_hero_start() -> Hsla {
        super::hex(super::palette().gradient_hero_start)
    }
    pub fn gradient_hero_alt_start() -> Hsla {
        super::hex(super::palette().gradient_hero_alt_start)
    }
    pub fn gradient_sidebar_start() -> Hsla {
        super::hex(super::palette().gradient_sidebar_start)
    }
    pub fn gradient_sidebar_end() -> Hsla {
        super::hex(super::palette().gradient_sidebar_end)
    }
    pub fn gradient_content_start() -> Hsla {
        super::hex(super::palette().gradient_content_start)
    }
    pub fn gradient_content_end() -> Hsla {
        super::hex(super::palette().gradient_content_end)
    }
    pub fn gradient_titlebar_end() -> Hsla {
        super::hex(super::palette().gradient_titlebar_end)
    }
    pub fn gradient_warm_start() -> Hsla {
        super::hex(super::palette().gradient_warm_start)
    }

    pub fn is_light() -> bool {
        super::palette().is_light
    }

    pub fn ring_center_bg() -> Hsla {
        let p = super::palette();
        if p.is_light {
            super::hex(p.ring_center_bg)
        } else {
            super::hex(p.ring_center_bg).opacity(0.75)
        }
    }

    /// Elevated card / glass surface border. Light skins use the palette's
    /// hairline verbatim; dark skins use a translucent white line, because a
    /// 1px palette border all but disappears on a dark card.
    pub fn glass_border() -> Hsla {
        let p = super::palette();
        if p.is_light {
            super::hex(p.border)
        } else {
            super::hex(0xffffff).opacity(0.1)
        }
    }

    /// Elevated card / glass surface background.
    pub fn glass_bg() -> Hsla {
        let p = super::palette();
        if p.is_light {
            super::hex(p.bg_card)
        } else {
            super::hex(0xffffff).opacity(0.06)
        }
    }

    pub fn glass_bg_hover() -> Hsla {
        let p = super::palette();
        if p.is_light {
            super::hex(p.accent_bg_hover)
        } else {
            super::hex(0xffffff).opacity(0.09)
        }
    }

    pub fn glass_bg_active() -> Hsla {
        let p = super::palette();
        if p.is_light {
            super::hex(p.accent_bg)
        } else {
            super::hex(0xffffff).opacity(0.05)
        }
    }

    pub fn glass_bg_soft() -> Hsla {
        let p = super::palette();
        if p.is_light {
            // A well / tile is the third step of the ladder, not the page
            // colour: on a white card the page grey read as a hole.
            super::hex(p.bg_raised)
        } else {
            super::hex(0xffffff).opacity(0.04)
        }
    }

    pub fn from_hex(v: u32) -> Hsla {
        super::hex(v)
    }
}

/// Darken an sRGB color by `factor` (0..=1), channel by channel.
///
/// Pressed states need a deeper tone of the same hue, but the palette only
/// carries the resting fill; deriving it keeps `red` / `green` as the single
/// source and guarantees the hue cannot drift between themes.
fn shade_rgb(rgb: u32, factor: f32) -> u32 {
    let f = factor.clamp(0., 1.);
    let channel = |shift: u32| (((rgb >> shift) & 0xff) as f32 * f).round() as u32;
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

fn shade(rgb: u32, factor: f32) -> Hsla {
    gpui_kit::rgb(shade_rgb(rgb, factor)).into()
}

fn build_gpui_palette(p: ThemePalette) -> ThemeColor {
    let mut t = if p.is_light {
        *ThemeColor::light()
    } else {
        *ThemeColor::dark()
    };
    let accent = hex(p.accent);
    let accent_bg = hex(p.accent_bg);
    let accent_active = hex(p.accent_active);
    let accent_pressed = hex(p.accent_pressed);
    let accent_bg_hover = hex(p.accent_bg_hover);
    let accent_bg_pressed = hex(p.accent_bg_pressed);
    // One foreground for every solid accent fill. White fails 4.5:1 on the
    // lighter accents (blossom / aurora / neon), so the palette carries the
    // answer instead of assuming white.
    let on_accent = hex(p.on_accent);
    // Same reasoning for the semantic fills: white is unreadable on #ef4444 /
    // #f43f5e (3.7:1) and black is unreadable on Fluent's #c42b1c / #0f7b0f.
    let on_danger = hex(p.on_danger);
    let on_success = hex(p.on_success);

    t.background = hex(p.bg_app);
    t.sidebar = hex(p.bg_sidebar);
    t.foreground = hex(p.text_primary);
    t.muted_foreground = hex(p.text_secondary);
    t.popover = hex(p.bg_card);
    t.popover_foreground = hex(p.text_primary);
    t.border = hex(p.border);
    t.input = hex(p.border);
    t.muted = hex(p.bg_card);
    t.secondary = accent_bg;
    t.secondary_foreground = hex(p.text_secondary);
    t.secondary_hover = accent_bg_hover;
    t.secondary_active = accent_bg_pressed;
    t.primary = accent;
    t.primary_foreground = on_accent;
    t.primary_hover = accent_active;
    t.primary_active = accent_pressed;
    t.accent = accent_bg;
    t.accent_foreground = hex(p.accent_text);
    // Button tokens — gpui-kit 的内置 Default / Primary 变体只读这些字段。
    // 不显式设置就会回落到 gpui-kit 默认主题色（浅色主题下主按钮会变成默认蓝紫）。
    t.button = hex(p.bg_card);
    t.button_hover = accent_bg_hover;
    t.button_active = accent_bg_pressed;
    t.button_foreground = hex(p.text_primary);
    t.button_primary = accent;
    t.button_primary_hover = accent_active;
    t.button_primary_active = accent_pressed;
    t.button_primary_foreground = on_accent;
    t.button_secondary = accent_bg;
    t.button_secondary_hover = accent_bg_hover;
    t.button_secondary_active = accent_bg_pressed;
    t.button_secondary_foreground = hex(p.accent_text);
    // Danger is two tiers, both token-driven:
    //   solid  = `danger_fill` + white (dialog confirm, page-level destructive
    //            CTA). White on `red` fails AA (#ef4444 → 3.8:1), so the solid
    //            tier has its own darker fill;
    //   ghost  = `danger` text on transparent, hover tint via `danger_bg`.
    // gpui-kit's `ButtonVariant::Danger` reads `button_danger*` for its resting,
    // hover and pressed fills, so a solid danger button needs no custom variant
    // (whose static state is blended 20% toward transparent).
    t.button_danger = hex(p.danger_fill);
    t.button_danger_hover = shade(p.danger_fill, 0.9);
    t.button_danger_active = shade(p.danger_fill, 0.8);
    t.button_danger_foreground = hex(0xffffff);
    t.info = accent;
    t.info_foreground = on_accent;
    t.info_hover = accent_active;
    t.info_active = accent_pressed;
    t.success = hex(p.safe_green);
    t.success_foreground = on_success;
    t.success_hover = hex(p.green);
    t.success_active = shade(p.green, 0.82);
    t.danger = hex(p.red);
    t.danger_foreground = on_danger;
    t.danger_hover = hex(p.red);
    // NOT `red_bg`: on the light palettes that is a near-white tint
    // (#fff1f2), so a pressed danger button painted its label on white. A
    // darker shade of the same fill keeps the hue and the contrast.
    t.danger_active = shade(p.red, 0.82);
    t.sidebar_foreground = hex(p.text_secondary);
    t.sidebar_accent = accent_bg;
    t.sidebar_accent_foreground = hex(p.accent_text);
    t.sidebar_primary = accent;
    t.sidebar_primary_foreground = on_accent;
    t.sidebar_border = hex(p.panel_divider);
    t.list = hex(p.bg_card);
    t.list_hover = accent_bg;
    t.list_active = accent_bg_pressed;
    t.list_active_border = accent;
    t.table = hex(p.bg_card);
    t.table_head = hex(p.bg_app);
    t.table_hover = accent_bg;
    t.table_active = accent_bg_pressed;
    t.table_active_border = accent;
    t.scrollbar = hex(p.bg_sidebar);
    t.scrollbar_thumb = hex(p.border);
    t.scrollbar_thumb_hover = accent;
    t.ring = accent;
    t.link = hex(p.accent_text);
    t.link_hover = hex(p.accent_text);
    t.link_active = hex(p.accent_text);
    t.progress_bar = accent;
    t.selection = accent_bg;
    t.caret = accent;
    t.drag_border = accent;
    t.drop_target = accent_bg;
    t.switch = if p.is_light {
        hex(0xd1d5db)
    } else {
        hex(p.border)
    };
    t.switch_thumb = hex(0xffffff);
    t.slider_bar = accent;
    t.slider_thumb = hex(0xffffff);
    t.chart_1 = accent;
    t.chart_2 = accent_active;
    t.chart_3 = accent_bg_hover;
    t.chart_4 = accent_bg;
    t.chart_5 = hex(p.border);
    t.blue = accent;
    t.blue_light = accent;
    t.cyan = accent;
    t.cyan_light = accent;
    t.title_bar = hex(p.bg_titlebar);
    t.title_bar_border = hex(p.panel_divider);
    t
}

/// Apply the selected visual theme to gpui-kit and internal tokens.
///
/// `ThemePreference::System` is resolved against the current OS appearance
/// (dark → Defender, light → Fluent); every caller funnels through here, so
/// startup, manual switching, and OS appearance flips share one code path.
pub fn apply_theme(preference: ThemePreference, cx: &mut App) {
    let preference =
        clv_core::resolve_theme(preference, appearance_is_dark(cx.window_appearance()));
    let palette = ThemePalette::for_preference(preference);
    if let Ok(mut guard) = PALETTE.write() {
        *guard = palette;
    }
    Theme::change(
        if palette.is_light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
    let theme = Theme::global_mut(cx);
    // gpui-kit 的组件 token 是 `ThemeColor` 的一次性派生：只改 `colors` 会让
    // `tokens` 停在默认主题，内置按钮变体（Default / Primary）就会用默认色。
    // 必须显式重算，先用局部变量避开同时借用 `theme` 与其字段。
    let colors = build_gpui_palette(palette);
    theme.tokens = ThemeTokens::from(&colors);
    theme.colors = colors;
    theme.radius = corner_control();
    theme.radius_lg = corner_md();
    theme.scrollbar_mode = ScrollbarMode::Hover;
    theme.font_size = font_base();
    theme.shadow = !palette.is_light;
}

/// Apply the default defender theme (alias for startup).
pub fn apply_clv_theme(cx: &mut App) {
    apply_theme(ThemePreference::Defender, cx);
}

/// Whether a GPUI window appearance reports a dark system style. gpui-pre
/// 0.3.4 has no `WindowAppearance::is_dark`, so cover its four variants here.
pub fn appearance_is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [ThemePreference; 5] = [
        ThemePreference::Defender,
        ThemePreference::Blossom,
        ThemePreference::Neon,
        ThemePreference::Aurora,
        ThemePreference::Fluent,
    ];

    /// gpui-kit 的内置按钮变体只读 `theme.tokens`，而 tokens 是 `ThemeColor`
    /// 的一次性派生。若 `apply_theme` 只写 `colors` 而不重算 `tokens`，主按钮
    /// 就会渲染成 gpui-kit 默认主题色。这条测试锁住"token 跟随调色板"。
    ///
    /// 同时锁住**不透明度**：`PartialEq` 比较包含 alpha 分量，所以与
    /// `hex(accent)`（alpha=1）相等即证明静态填充不是 0.8 半透明。
    #[test]
    fn button_tokens_follow_the_active_palette() {
        for pref in ALL {
            let palette = ThemePalette::for_preference(pref);
            let colors = build_gpui_palette(palette);
            let tokens = ThemeTokens::from(&colors);

            assert_eq!(
                tokens.button_primary,
                hex(palette.accent).into(),
                "{pref:?}: button_primary 必须等于当前调色板的 accent（且 alpha=1）"
            );
            assert_eq!(
                tokens.button_primary_hover,
                hex(palette.accent_active).into(),
                "{pref:?}: hover 必须跟随 accent_active"
            );
            assert_eq!(
                tokens.button_primary_active,
                hex(palette.accent_pressed).into(),
                "{pref:?}: active 必须跟随 accent_pressed"
            );
            assert_eq!(
                tokens.button,
                hex(palette.bg_card).into(),
                "{pref:?}: 次级按钮底色必须跟随 bg_card"
            );

            // 显式断言 alpha：gpui-kit 的 `ButtonCustomVariant` 会与透明混合 20%
            // （`button.rs`: `colors.color.mix_oklab(transparent, 0.2)`），
            // 未点击态因此透出页面背景而发灰。内置变体不得重蹈覆辙。
            assert_eq!(
                colors.button_primary.a, 1.0,
                "{pref:?}: 主按钮静态填充必须完全不透明"
            );
            assert_eq!(
                colors.button_primary_foreground.a, 1.0,
                "{pref:?}: 主按钮文字色必须完全不透明"
            );
        }
    }

    /// Fluent 是"跟随系统"在浅色下的目标皮肤：必须是浅色模式，否则系统浅色
    /// 会切到暗色调色板。Defender 是深色侧的目标，同样锁住。
    #[test]
    fn system_resolution_targets_have_matching_modes() {
        assert!(
            ThemePalette::for_preference(ThemePreference::Fluent).is_light,
            "Fluent 必须是浅色皮肤（系统浅色的映射目标）"
        );
        assert!(
            !ThemePalette::for_preference(ThemePreference::Defender).is_light,
            "Defender 必须是深色皮肤（系统深色的映射目标）"
        );
        assert_eq!(
            clv_core::resolve_theme(ThemePreference::System, true),
            ThemePreference::Defender
        );
        assert_eq!(
            clv_core::resolve_theme(ThemePreference::System, false),
            ThemePreference::Fluent
        );
    }

    /// gpui-pre 0.3.4 没有 `WindowAppearance::is_dark`，本地实现必须覆盖
    /// 全部四个变体，否则系统浅色（含 VibrantLight）会被误判为深色。
    #[test]
    fn appearance_is_dark_covers_all_variants() {
        assert!(!appearance_is_dark(WindowAppearance::Light));
        assert!(!appearance_is_dark(WindowAppearance::VibrantLight));
        assert!(appearance_is_dark(WindowAppearance::Dark));
        assert!(appearance_is_dark(WindowAppearance::VibrantDark));
    }

    /// Fluent 色板逐字段锁定 F1a 重做后的基准表（Win11 中性分层：page → card →
    /// raised、1px 细线、系统蓝强调色、悬停/按下为中性灰而非蓝色）。任何漂移
    /// 都是缺陷。
    ///
    /// `font_base` 是全局 rem 基准而非 Fluent 颜色 token，统一取 16px。
    #[test]
    fn fluent_palette_matches_pinned_table() {
        let spec = ThemePalette {
            accent: 0x0067c0,
            accent_bg: 0xe8f1fb,
            accent_bg_hover: 0xf0f0f0,
            accent_bg_pressed: 0xe2e2e2,
            accent_active: 0x1975c5,
            accent_pressed: 0x005ba1,
            accent_secondary: 0x8a8886,
            on_accent: 0xffffff,
            accent_text: 0x0067c0,
            on_danger: 0xffffff,
            on_success: 0xffffff,
            bg_app: 0xf3f3f3,
            bg_sidebar: 0xfafafa,
            bg_titlebar: 0xfafafa,
            bg_card: 0xffffff,
            bg_raised: 0xf9f9f9,
            border: 0xe3e3e3,
            panel_divider: 0xededed,
            safe_green: 0x0f7b0f,
            green: 0x107c10,
            warn_orange: 0x9d5d00,
            red: 0xc42b1c,
            red_bg: 0xfdf3f4,
            red_border: 0xf5c6c4,
            danger_fill: 0xc42b1c,
            text_primary: 0x1a1a1a,
            text_secondary: 0x525252,
            text_muted: 0x6e6e6e,
            gradient_hero_start: 0xd5e8f8,
            gradient_hero_alt_start: 0xf3f9fd,
            gradient_sidebar_start: 0xfafafa,
            gradient_sidebar_end: 0xf3f3f3,
            gradient_content_start: 0xf3f3f3,
            gradient_content_end: 0xffffff,
            gradient_titlebar_end: 0xededed,
            gradient_warm_start: 0x7fba00,
            status_bar_bg: 0xf3f3f3,
            risk_safe_bg: 0xe6f2e6,
            risk_safe_border: 0xc3dcc3,
            risk_caution_bg: 0xfdf6ec,
            risk_caution_border: 0xf0d9b5,
            risk_caution_fg: 0x8a5a00,
            corner_control: 4.,
            corner_md: 8.,
            corner_card: 8.,
            font_base: 16.,
            is_light: true,
            ring_center_bg: 0xffffff,
        };
        assert_eq!(
            ThemePalette::fluent(),
            spec,
            "Fluent 色板必须与 F1a 基准表一致"
        );
    }

    /// F1a 的间距刻度：4px 基数，只允许 4/8/12/16/20/24/32。任何新增档位都
    /// 意味着又回到了「每页自己拍一个数」的老路。
    #[test]
    fn spacing_scale_is_multiples_of_four_and_capped() {
        let steps = [
            space::x1(),
            space::x2(),
            space::x3(),
            space::x4(),
            space::x5(),
            space::x6(),
            space::x8(),
        ];
        let expected = [4., 8., 12., 16., 20., 24., 32.];
        for (step, want) in steps.iter().zip(expected) {
            assert_eq!(f32::from(*step), want, "spacing step drifted from {want}px");
            assert_eq!(
                want % 4.,
                0.,
                "spacing step {want}px is not a multiple of 4"
            );
        }
        // The three semantic aliases must stay on the scale.
        for (name, value) in [
            ("page", space::page()),
            ("section", space::section()),
            ("card", space::card()),
        ] {
            assert!(
                expected.contains(&f32::from(value)),
                "space::{name} = {}px is off the scale",
                f32::from(value)
            );
        }
        assert_eq!(f32::from(space::card()), 20.);
    }

    /// F1a 的圆角：四个角色（小控件 / 控件 / 卡片 / 浮层）+ 胶囊。
    ///
    /// 约束的是**角色数量**而不是数值 —— 五套皮肤各有自己的视觉语言（直角
    /// 皮肤卡片就是 0px，Fluent 是 8px），但每个角色只能有一档，页面不再自己
    /// 拍数字。访问器读的是当前生效皮肤，因此这里逐皮肤校验角色的单调关系，
    /// 数值本身由 `fluent_palette_matches_pinned_table` 锁定。
    #[test]
    fn radius_roles_are_the_only_steps() {
        assert_eq!(f32::from(radius::sm()), 4.);
        assert_eq!(f32::from(radius::pill()), 999.);

        for pref in ALL {
            let p = ThemePalette::for_preference(pref);
            // 控件不能比浮层更圆：否则一段长文本按钮会像药丸，而对话框像方块。
            assert!(
                p.corner_control <= p.corner_md,
                "{pref:?} 控件圆角 {} 大于浮层圆角 {}",
                p.corner_control,
                p.corner_md
            );
            assert!(
                p.corner_card <= p.corner_md,
                "{pref:?} 卡片圆角 {} 大于浮层圆角 {}",
                p.corner_card,
                p.corner_md
            );
            // 任何皮肤都不该出现超过 12px 的圆角：那已经不是圆角而是形状。
            for (role, v) in [
                ("control", p.corner_control),
                ("card", p.corner_card),
                ("overlay", p.corner_md),
            ] {
                assert!(v <= 12., "{pref:?} 的 {role} 圆角 {v}px 超出四档范围");
            }
        }

        // 访问器必须就是当前皮肤的四档，不能自己写死数字。
        assert_eq!(f32::from(radius::control()), palette().corner_control);
        assert_eq!(f32::from(radius::card()), palette().corner_card);
        assert_eq!(f32::from(radius::overlay()), palette().corner_md);
    }

    /// F1a 的字号刻度必须单调递增，且页面标题 / 正文 / 元信息三档都存在。
    #[test]
    fn type_scale_is_ordered() {
        let steps = [
            type_scale::meta(),
            type_scale::body(),
            type_scale::title(),
            type_scale::page(),
            type_scale::display(),
        ];
        let values: Vec<f32> = steps.iter().map(|p| f32::from(*p)).collect();
        for pair in values.windows(2) {
            assert!(pair[0] < pair[1], "type scale is not ordered: {values:?}");
        }
        assert_eq!(font_body(), type_scale::body());
        assert_eq!(font_title(), type_scale::title());
        assert_eq!(font_meta(), type_scale::meta());
    }

    /// 分层表面：三块表面必须两两不同，否则「card on page」读不出层次。
    /// 亮色皮肤是 page < raised < card（raised 是卡片里的浅井），暗色皮肤是
    /// card < raised（raised 是比卡片更亮一档的浮起面），两者都不能和邻居撞色。
    #[test]
    fn surfaces_form_a_three_step_ladder() {
        for pref in ALL {
            let p = ThemePalette::for_preference(pref);
            assert_ne!(p.bg_app, p.bg_card, "{pref:?} page 与 card 同色");
            assert_ne!(p.bg_card, p.bg_raised, "{pref:?} card 与 raised 同色");
            assert_ne!(p.bg_app, p.bg_raised, "{pref:?} page 与 raised 同色");

            let (app, card, raised) = (
                wcag_luminance(p.bg_app),
                wcag_luminance(p.bg_card),
                wcag_luminance(p.bg_raised),
            );
            if p.is_light {
                assert!(
                    raised < card && raised > app,
                    "{pref:?} raised 必须落在 page 与 card 之间：app {app:.3} raised {raised:.3} card {card:.3}"
                );
            } else {
                assert!(
                    raised > card,
                    "{pref:?} raised 必须比暗色卡片更亮：raised {raised:.3} card {card:.3}"
                );
            }
        }
    }

    /// F1a 把 Fluent 的正文 / 次要 / 弱化文字调到了 4.5:1 以上；弱化色在
    /// 页面底色上最差，必须仍然达标，否则元信息又变回噪音。
    #[test]
    fn fluent_text_tones_clear_aa_on_every_surface() {
        let p = ThemePalette::fluent();
        for (name, fg) in [
            ("primary", p.text_primary),
            ("secondary", p.text_secondary),
            ("muted", p.text_muted),
        ] {
            for (surface_name, bg) in [
                ("page", p.bg_app),
                ("card", p.bg_card),
                ("raised", p.bg_raised),
            ] {
                let ratio = contrast_ratio(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "Fluent {name} #{fg:06x} on {surface_name} #{bg:06x} contrast {ratio:.2} < 4.5"
                );
            }
        }
    }

    /// `corner()` / `font_base()` 曾是硬编码常量（直角 + 16px），改为 palette
    /// 驱动后必须锁住取值：圆角保留 Fluent 的 Win11 8px 卡片与其余皮肤的直角；
    /// 字号是全局 rem 基准，五个皮肤统一 16px —— Fluent 曾用 WinUI 的 14px，
    /// 结果整站文字被缩小 12.5%，与其它皮肤观感不一致。新增皮肤也不得单独
    /// 调整，否则同一份 rem 字号档位会在主题间产生不同的实际像素值。
    #[test]
    fn corner_and_font_base_tokens_follow_the_palette() {
        for pref in ALL {
            let p = ThemePalette::for_preference(pref);
            assert_eq!(
                p.font_base, 16.,
                "{pref:?}: 基础字号必须是统一的 16px rem 基准"
            );
            match pref {
                ThemePreference::Fluent => {
                    assert_eq!(p.corner_card, 8., "Fluent 卡片圆角必须是 Win11 标准的 8px")
                }
                _ => assert_eq!(
                    p.corner_card, 0.,
                    "{pref:?}: 其余皮肤必须保持直角卡片（0px）零回归"
                ),
            }
        }
    }

    /// 危险按钮分两档：实心档（弹窗确认 / 页面级破坏性 CTA）用 `danger_fill`
    /// 铺白字，行级档用 `red` 写字。锁定三件事：五套皮肤的实心红都能托住白字
    /// （≥ 4.5:1，所以实心档不能用写字那个更亮的红）；实心档比行级档更深；
    /// `build_gpui_palette` 真的把危险色写进了 gpui-kit 的按钮 token，而不是
    /// 回落到它默认的淡粉渐变。
    #[test]
    fn danger_fill_carries_white_text() {
        for pref in ALL {
            let p = ThemePalette::for_preference(pref);
            let ratio = contrast_ratio(p.danger_fill, 0xffffff);
            assert!(
                ratio >= 4.5,
                "{pref:?}: 实心危险色 #{:06x} 上的白字对比度 {ratio:.2} < 4.5",
                p.danger_fill
            );
            assert!(
                wcag_luminance(p.danger_fill) <= wcag_luminance(p.red),
                "{pref:?}: 实心档不能比 danger 文字色更浅，否则白字过不了 AA"
            );
        }
        let tokens = ThemeTokens::from(&build_gpui_palette(ThemePalette::fluent()));
        let fl = ThemePalette::fluent();
        assert_eq!(
            tokens.button_danger,
            hex(fl.danger_fill).into(),
            "Fluent 的实心危险底必须是 danger_fill"
        );
        assert_eq!(
            tokens.button_danger_foreground,
            hex(0xffffff).into(),
            "实心危险档的白字不能回落成 gpui-kit 默认前景"
        );
    }

    fn wcag_luminance(rgb: u32) -> f32 {
        fn channel(c: u32) -> f32 {
            let s = c as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel((rgb >> 16) & 0xff)
            + 0.7152 * channel((rgb >> 8) & 0xff)
            + 0.0722 * channel(rgb & 0xff)
    }

    fn contrast_ratio(a: u32, b: u32) -> f32 {
        let (la, lb) = (wcag_luminance(a), wcag_luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn hue_degrees(rgb: u32) -> f32 {
        let r = ((rgb >> 16) & 0xff) as f32 / 255.0;
        let g = ((rgb >> 8) & 0xff) as f32 / 255.0;
        let b = (rgb & 0xff) as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        if delta == 0.0 {
            return 0.0;
        }
        let h = if max == r {
            ((g - b) / delta) % 6.0
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        (h * 60.0 + 360.0) % 360.0
    }

    fn hue_distance(a: f32, b: f32) -> f32 {
        let d = (a - b).abs() % 360.0;
        d.min(360.0 - d)
    }

    /// Solid primary buttons draw `on_accent` on `button_primary`. Every skin
    /// paints white there (including the lighter accents) so primary actions
    /// read consistently as white-on-accent; Fluent's blue also clears AA.
    #[test]
    fn primary_foreground_is_white_on_every_accent() {
        for pref in ALL {
            let p = ThemePalette::for_preference(pref);
            assert_eq!(
                p.on_accent, 0xffffff,
                "{pref:?}: 主按钮文字必须统一为白色"
            );
            let tokens = ThemeTokens::from(&build_gpui_palette(p));
            assert_eq!(
                tokens.button_primary_foreground,
                hex(0xffffff).into(),
                "{pref:?}: button_primary_foreground 必须跟随白色主按钮文字"
            );
        }
        let fluent = ThemePalette::fluent();
        let ratio = contrast_ratio(fluent.on_accent, fluent.accent);
        assert!(
            ratio >= 4.5,
            "Fluent: on_accent #{:06x} on accent #{:06x} contrast {ratio:.2} < 4.5",
            fluent.on_accent,
            fluent.accent
        );
    }

    /// Solid danger / success buttons draw `danger_foreground` /
    /// `success_foreground` on their fill. Neither white nor black works for
    /// both families across the five palettes (white is 3.7:1 on #ef4444,
    /// black is 3.7:1 on Fluent's #c42b1c), so each palette carries the answer.
    #[test]
    fn danger_and_success_foregrounds_are_readable() {
        for pref in ALL {
            let p = ThemePalette::for_preference(pref);
            for (name, fg, fill) in [
                ("danger", p.on_danger, p.red),
                ("success", p.on_success, p.safe_green),
            ] {
                let ratio = contrast_ratio(fg, fill);
                assert!(
                    ratio >= 4.5,
                    "{pref:?}: {name} foreground #{fg:06x} on #{fill:06x} contrast {ratio:.2} < 4.5"
                );
            }
            // Hover keeps the same danger fill; success moves to `green`. The
            // pressed state is `shade(fill, 0.82)` in `build_gpui_palette` —
            // never `red_bg`, which is near-white on the light palettes.
            for (name, fg, fill) in [
                ("danger hover", p.on_danger, p.red),
                ("success hover", p.on_success, p.green),
                ("danger active", p.on_danger, shade_rgb(p.red, 0.82)),
                ("success active", p.on_success, shade_rgb(p.green, 0.82)),
            ] {
                let ratio = contrast_ratio(fg, fill);
                assert!(
                    ratio >= 3.0,
                    "{pref:?}: {name} foreground #{fg:06x} on #{fill:06x} contrast {ratio:.2} < 3.0"
                );
            }
        }
    }

    /// Accent used as small text (links, active nav label, numbers) must clear
    /// 4.5:1 on the card surface, not just look "accenty".
    #[test]
    fn accent_text_is_readable_on_card_surfaces() {
        for pref in ALL {
            let p = ThemePalette::for_preference(pref);
            let ratio = contrast_ratio(p.accent_text, p.bg_card);
            assert!(
                ratio >= 4.5,
                "{pref:?}: accent_text #{:06x} on card #{:06x} contrast {ratio:.2} < 4.5",
                p.accent_text,
                p.bg_card
            );
            // And on the app background the same text often sits on.
            let ratio = contrast_ratio(p.accent_text, p.bg_app);
            assert!(
                ratio >= 4.5,
                "{pref:?}: accent_text #{:06x} on app bg #{:06x} contrast {ratio:.2} < 4.5",
                p.accent_text,
                p.bg_app
            );
        }
    }

    /// List rows render risk as coloured text (green / amber / red) instead of
    /// filled badges. Every skin must keep all three readable on the card
    /// surface and distinct by hue — not merely by lightness.
    #[test]
    fn risk_text_tones_are_readable_and_hue_distinct_across_palettes() {
        for pref in ALL {
            let p = ThemePalette::for_preference(pref);
            for (name, rgb) in [
                ("safe", p.green),
                ("caution", p.risk_caution_fg),
                ("protected", p.red),
            ] {
                let ratio = contrast_ratio(rgb, p.bg_card);
                assert!(
                    ratio >= 3.0,
                    "{pref:?}: {name} #{rgb:06x} on card #{:06x} contrast {ratio:.2} < 3.0",
                    p.bg_card
                );
            }
            let safe_h = hue_degrees(p.green);
            let caution_h = hue_degrees(p.risk_caution_fg);
            let protected_h = hue_degrees(p.red);
            assert!(
                hue_distance(safe_h, caution_h) >= 60.0,
                "{pref:?}: safe and caution hues too close ({safe_h:.1}° vs {caution_h:.1}°)"
            );
            assert!(
                hue_distance(safe_h, protected_h) >= 60.0,
                "{pref:?}: safe and protected hues too close ({safe_h:.1}° vs {protected_h:.1}°)"
            );
            assert!(
                hue_distance(caution_h, protected_h) >= 20.0,
                "{pref:?}: caution and protected hues too close ({caution_h:.1}° vs {protected_h:.1}°)"
            );
        }
    }
}
