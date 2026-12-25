//! Shared control sizing — Windows-like click targets.
//!
//! The numbers themselves live in `theme::control` (one button set, one input,
//! one row height). This module only applies them to gpui-kit widgets.

use crate::prelude::*;
use crate::theme::{control, radius, space};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;

/// Standard button height (≈ Windows default control).
pub const BTN_H: f32 = 38.;
/// Compact in-row action height (ghost / text buttons).
pub const BTN_H_SM: f32 = 30.;
/// Primary / CTA button height.
pub const BTN_H_LG: f32 = 42.;
/// Standard single-line text field height — same box as [`BTN_H`].
pub const INPUT_H: f32 = BTN_H;

/// Force a single-line input to the standard control height
/// ([`theme::control::input_height`]).
///
/// gpui-kit sizes a single-line `Input` from its `Size` (`sizing.rs::input_h`):
/// the default `Size::Medium` resolves to `h_8()` ≈ 32px, which is 6px shorter
/// than [`std_button`]'s 38px. Placed in an `items_center` row next to buttons
/// the field reads as misaligned / squat.
///
/// `Input::render` applies `refine_style(&self.style)` **after** its internal
/// `input_h(self.size)`, so this `Styled` override wins.
pub fn std_input(input: Input) -> Input {
    let h = control::input_height();
    input.h(h).min_h(h)
}

/// Apply standard button dimensions + pointer cursor.
///
/// No `min_w`: only the primary CTA carries a minimum width ([`lg_button`]).
/// Text and ghost actions size to their label so a row of inline actions stops
/// reading as a wall of identical 96px boxes.
pub fn std_button(btn: Button) -> Button {
    let h = control::height();
    btn.h(h)
        .min_h(h)
        .px(space::x4())
        .py(space::x2())
        .rounded(radius::control())
        .cursor_pointer()
}

/// Compact in-row action (ghost / text) — content width, one step shorter than
/// [`std_button`].
pub fn sm_button(btn: Button) -> Button {
    let h = control::height_sm();
    btn.h(h)
        .min_h(h)
        .px(space::x2())
        .py(space::x1())
        .rounded(radius::control())
        .cursor_pointer()
}

/// Apply large primary button dimensions + pointer cursor.
pub fn lg_button(btn: Button) -> Button {
    let h = control::height_lg();
    btn.h(h)
        .min_h(h)
        .min_w(px(128.))
        .px(space::x6())
        .py(space::x3())
        .rounded(radius::control())
        .cursor_pointer()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The const heights and the token heights must not drift apart — the
    /// consts stay because call sites still do arithmetic with them
    /// (`BTN_H - 8.`), but their source of truth is `theme::control`.
    #[test]
    fn button_consts_follow_the_control_tokens() {
        assert_eq!(BTN_H, f32::from(control::height()));
        assert_eq!(BTN_H_SM, f32::from(control::height_sm()));
        assert_eq!(BTN_H_LG, f32::from(control::height_lg()));
        assert_eq!(INPUT_H, f32::from(control::input_height()));
    }
}
