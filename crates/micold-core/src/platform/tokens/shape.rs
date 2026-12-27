//! The shape scale (feature 018, T000i — FR-018, FR-019; contract §3).
//!
//! Theme A (#2381, M2): five sizes (6/10/16 plus none and the pill) replace the seven below; the text that follows is the history of the Material scale.
//!
//! Seven sizes, superseding feature 003's four radii. Three are new (`none`, `extra_small`,
//! `large`) and two existing assignments move: buttons go from `small` (8) to `full`, and dialogs
//! from 16 to `extra_large` (28).
//!
//! Feature 003's `SM`/`MD`/`LG` were carried alongside this scale through Phase 0 so that authoring
//! the values and retargeting the call sites stayed two reviewable changes. Phase 1 moved the last
//! call site, so they are gone.

// --- the theme A shape scale (#2381, M2) ---------------------------------------------------------

/// Full-bleed regions, the terminal grid.
pub const NONE: f32 = 0.0;
/// Chips, inputs, tooltips, small controls.
pub const SMALL: f32 = 6.0;
/// Buttons, cards, menus, popovers, list surfaces.
pub const MEDIUM: f32 = 10.0;
/// Dialogs, panels, the composer.
pub const LARGE: f32 = 16.0;
/// Avatars, badges and status dots only.
pub const FULL: f32 = 9999.0;

/// The whole scale, ascending. Asserted complete and ordered by `tests/tokens_scales.rs`.
pub const ALL: [f32; 5] = [NONE, SMALL, MEDIUM, LARGE, FULL];
