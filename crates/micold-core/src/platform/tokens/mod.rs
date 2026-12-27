//! The design system: the single source of every color, type size, spacing step, and
//! corner radius the UI draws from (FR-002, FR-003, SC-007).
//!
//! Pure data with no GUI dependency, so the values — notably the AA contrast invariant
//! (SC-001) — are testable without a renderer. The web client's tokens (`tokens::ts`) are
//! generated from them. Values are the durable contract in
//! `specs/018-material3-visual-system/contracts/design-tokens.md`.
//!
//! # Roles are palette-and-tone pairs
//!
//! Feature 018 retired hand-picked hex values. Every role in [`LIGHT`] and [`DARK`] now names a
//! ramp in [`palette`] and a tone on it (contract §1.2), so contrast follows from the tone delta
//! rather than from someone having checked. Both schemes read the *same* ramps at different tones,
//! which is what keeps light and dark structurally locked together: a role added once is correct in
//! both.

use crate::platform::theme::ColorScheme;
use crate::workspaces::naming::ConventionalType;

/// The tokens as a CSS custom-property sheet, for the published documentation site (feature 028).
pub mod css;
pub mod elevation;
pub mod motion;
pub mod palette;
pub mod shape;
pub mod state;
pub mod tables;
pub mod ts;
pub mod typography;

/// A plain 8-bit-per-channel sRGB color. A renderer maps this to its own color type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    /// Construct a color from a `0xRRGGBB` hex literal (compile-time friendly).
    pub const fn hex(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xFF) as u8,
            g: ((value >> 8) & 0xFF) as u8,
            b: (value & 0xFF) as u8,
        }
    }
}

/// One channel of an sRGB colour, linearised — WCAG 2.1 §"relative luminance".
fn linearize(channel: u8) -> f64 {
    let c = channel as f64 / 255.0;
    if c <= 0.039_28 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance.
pub fn luminance(color: Rgb) -> f64 {
    0.2126 * linearize(color.r) + 0.7152 * linearize(color.g) + 0.0722 * linearize(color.b)
}

/// The WCAG contrast ratio between two colours, from 1.0 (identical luminance) to 21.0.
///
/// Here rather than copied into each gate that needs it. Four test files had written out the same
/// twelve lines, which is the shape FR-029a forbids for a *number* and this feature's BUG-009 found
/// again in colour: a restated definition is correct only until the original moves. It is `pub`
/// from the token module because contrast is a property **of** the token set — §1.3's obligation
/// table is a claim about these ratios, and the thresholds it imposes (4.5:1 for text, 3:1 for
/// non-text) are read by gates in both crates.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// One channel of `layer` composited over `base` at `alpha`, all three in the same units.
///
/// The alpha blend, written once. The client draws a state layer as a semi-transparent quad and has
/// to composite it in two places — `style::over`, for the fill a checkbox has nowhere to put a quad
/// over — and the gates have to composite it to measure what is behind a label. That is three call
/// sites for `l*a + b*(1-a)`, and a second transcription of a blend does not fail when it drifts: it
/// quietly measures a colour the renderer never draws. Same argument as [`contrast`]'s, one layer
/// down (FR-029a).
pub fn blend_channel(layer: f64, base: f64, alpha: f64) -> f64 {
    layer * alpha + base * (1.0 - alpha)
}

/// `layer` composited over `base` at `alpha` — what is actually behind a label once a state layer
/// is drawn (FR-004b, contract §5).
///
/// A state layer is the *content* colour over the container, so this always moves `base` toward the
/// foreground and always lowers the ratio [`contrast`] then reports. It is the reason §1.3 and §5
/// are one measurement rather than two: a pair proved at rest is not proved (BUG-010).
pub fn over(layer: Rgb, alpha: f64, base: Rgb) -> Rgb {
    let ch = |l: u8, b: u8| {
        blend_channel(l as f64, b as f64, alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgb {
        r: ch(layer.r, base.r),
        g: ch(layer.g, base.g),
        b: ch(layer.b, base.b),
    }
}

/// WCAG AA for normal text.
pub const AA_TEXT: f64 = 4.5;
/// WCAG AA for non-text — what a divider, a focus ring or an outlined control's border must clear.
pub const AA_NON_TEXT: f64 = 3.0;

/// The Material 3 semantic color roles for one scheme (contract §1.2).
///
/// Every field is produced by reading a [`palette`] ramp at a stated tone — see [`LIGHT`] and
/// [`DARK`], which are the normative role→tone map in executable form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Roles {
    // --- accent ---
    pub primary: Rgb,
    pub on_primary: Rgb,
    pub primary_container: Rgb,
    pub on_primary_container: Rgb,
    pub secondary: Rgb,
    pub on_secondary: Rgb,
    pub secondary_container: Rgb,
    pub on_secondary_container: Rgb,
    pub tertiary: Rgb,
    pub on_tertiary: Rgb,
    pub tertiary_container: Rgb,
    pub on_tertiary_container: Rgb,
    pub error: Rgb,
    pub on_error: Rgb,
    pub error_container: Rgb,
    pub on_error_container: Rgb,

    // --- surfaces ---
    /// Window background.
    pub background: Rgb,
    pub on_background: Rgb,
    pub surface: Rgb,
    pub on_surface: Rgb,
    pub surface_dim: Rgb,
    pub surface_bright: Rgb,
    /// The five container levels elevation reads (contract §4).
    pub surface_container_lowest: Rgb,
    pub surface_container_low: Rgb,
    pub surface_container: Rgb,
    pub surface_container_high: Rgb,
    pub surface_container_highest: Rgb,
    pub surface_variant: Rgb,
    /// Secondary text (paths, captions, badges).
    pub on_surface_variant: Rgb,

    // --- lines and inverses ---
    /// Outlined-control borders and focus rings.
    pub outline: Rgb,
    /// Dividers.
    pub outline_variant: Rgb,
    pub inverse_surface: Rgb,
    pub inverse_on_surface: Rgb,
    pub inverse_primary: Rgb,
    /// Drawn under modal surfaces at the alpha §4 states, never at full strength.
    pub scrim: Rgb,
    /// Drop shadows, likewise drawn at an alpha rather than at full strength.
    pub shadow: Rgb,

    // --- diff rows (feature 482) ---
    /// The fill of an added diff line; `on_surface` text is read on it (US1 s8).
    pub diff_added: Rgb,
    /// The fill of a removed diff line; `on_surface` text is read on it (US1 s8).
    pub diff_removed: Rgb,

    // --- warning and success (feature 813, research R11) ---
    /// An amber accent: the Overview's Needs attention state.
    pub warning: Rgb,
    /// Text and icons on `warning`.
    pub on_warning: Rgb,
    /// A quieter amber fill: a Needs attention card.
    pub warning_container: Rgb,
    /// Text and icons on `warning_container`.
    pub on_warning_container: Rgb,
    /// A green accent: the Overview's Done state.
    pub success: Rgb,
    /// Text and icons on `success`.
    pub on_success: Rgb,
    /// A quieter green fill: a Done card.
    pub success_container: Rgb,
    /// Text and icons on `success_container`.
    pub on_success_container: Rgb,

    /// Which scheme this role set is, so tag tones can follow it without a second lookup.
    scheme: ColorScheme,
}

impl Roles {
    /// Which scheme this role set is.
    ///
    /// Needed because a few values depend on the scheme without being a colour role — notably the
    /// elevation shadow's alpha, which is stronger in dark so the shadow is not lost entirely
    /// against a dark background (contract §4).
    pub fn scheme(&self) -> ColorScheme {
        self.scheme
    }

    /// The surface tone for an elevation level (contract §4).
    ///
    /// Lives here rather than in the styling layer because it is a statement about the token
    /// system — which role a level names — not about rendering.
    pub fn elevation_surface(&self, level: u8) -> Rgb {
        match elevation::LEVELS[level as usize].surface {
            elevation::SurfaceRole::Surface => self.surface,
            elevation::SurfaceRole::SurfaceContainerLow => self.surface_container_low,
            elevation::SurfaceRole::SurfaceContainer => self.surface_container,
            elevation::SurfaceRole::SurfaceContainerHigh => self.surface_container_high,
            elevation::SurfaceRole::SurfaceContainerHighest => self.surface_container_highest,
        }
    }

    /// `(fill, text)` for a worktree type tag chip (contract §1.4).
    ///
    /// Unlike feature 003, the text color is **per tag** rather than one shared `on_tag`: each tag
    /// reads its own hue at the text tone, which is what makes AA structural instead of
    /// hand-verified.
    pub fn type_tag(&self, t: ConventionalType) -> (Rgb, Rgb) {
        self.tag(t)
    }

    /// `(fill, text)` for a worktree type tag chip. The name `type_tag` is kept as the call-site
    /// spelling; this is the same thing under the name the contract uses.
    pub fn tag(&self, t: ConventionalType) -> (Rgb, Rgb) {
        let ramp = match t {
            ConventionalType::Feat => palette::TAG_FEAT,
            ConventionalType::Fix => palette::TAG_FIX,
            ConventionalType::Chore => palette::TAG_CHORE,
            ConventionalType::Docs => palette::TAG_DOCS,
            ConventionalType::Refactor => palette::TAG_REFACTOR,
            ConventionalType::Test => palette::TAG_TEST,
            ConventionalType::Build => palette::TAG_BUILD,
            ConventionalType::Ci => palette::TAG_CI,
            ConventionalType::Perf => palette::TAG_PERF,
            ConventionalType::Style => palette::TAG_STYLE,
        };
        self.read_tag(ramp)
    }

    /// `(fill, text)` for the Jira/issue tag chip — the neutral hue (FR-006a).
    pub fn issue_tag(&self) -> (Rgb, Rgb) {
        self.read_tag(palette::TAG_ISSUE)
    }

    /// The tag tone recipe: fill 40 / text 100 in light, fill 80 / text 20 in dark (contract §1.4).
    /// One place, so every tag in both schemes uses the same tone delta and therefore clears AA by
    /// construction.
    fn read_tag(&self, ramp: palette::TagRamp) -> (Rgb, Rgb) {
        match self.scheme {
            ColorScheme::Light => (ramp.at(40), ramp.at(100)),
            ColorScheme::Dark => (ramp.at(80), ramp.at(20)),
        }
    }

    /// The fill of a worktree type tag, without its text color.
    pub fn tag_fill(&self, t: ConventionalType) -> Rgb {
        self.tag(t).0
    }
}

/// The light scheme — the normative role→tone map of contract §1.2, read from [`palette`].
pub const LIGHT: Roles = Roles {
    primary: Rgb::hex(0x456459),
    on_primary: Rgb::hex(0xFFFFFF),
    primary_container: Rgb::hex(0xD5E5DD),
    on_primary_container: Rgb::hex(0x1F3A31),
    secondary: Rgb::hex(0x5C574F),
    on_secondary: Rgb::hex(0xFFFFFF),
    secondary_container: Rgb::hex(0xF2F0EA),
    on_secondary_container: Rgb::hex(0x2B2925),
    tertiary: Rgb::hex(0x6B5C42),
    on_tertiary: Rgb::hex(0xFFFFFF),
    tertiary_container: Rgb::hex(0xEFE8DA),
    on_tertiary_container: Rgb::hex(0x3A3022),
    error: Rgb::hex(0xB0433A),
    on_error: Rgb::hex(0xFFFFFF),
    error_container: Rgb::hex(0xF8E7E4),
    on_error_container: Rgb::hex(0x5C1F1A),

    background: Rgb::hex(0xFAF9F6),
    on_background: Rgb::hex(0x2B2925),
    surface: Rgb::hex(0xFAF9F6),
    on_surface: Rgb::hex(0x2B2925),
    surface_dim: Rgb::hex(0xECE9E2),
    surface_bright: Rgb::hex(0xFAF9F6),
    surface_container_lowest: Rgb::hex(0xFFFFFF),
    surface_container_low: Rgb::hex(0xFFFFFF),
    surface_container: Rgb::hex(0xF2F0EA),
    surface_container_high: Rgb::hex(0xECE9E1),
    surface_container_highest: Rgb::hex(0xE7E4DC),
    surface_variant: Rgb::hex(0xF2F0EA),
    on_surface_variant: Rgb::hex(0x5C574F),

    outline: Rgb::hex(0x7D786E),
    outline_variant: Rgb::hex(0xE7E4DC),
    inverse_surface: Rgb::hex(0x2B2925),
    inverse_on_surface: Rgb::hex(0xFAF9F6),
    inverse_primary: Rgb::hex(0x8FB8A8),
    scrim: Rgb::hex(0x1E1C18),
    shadow: Rgb::hex(0x000000),

    diff_added: Rgb::hex(0xE6F2E8),
    diff_removed: Rgb::hex(0xF8E6E3),

    warning: Rgb::hex(0xA8741A),
    on_warning: Rgb::hex(0xFFFFFF),
    warning_container: Rgb::hex(0xF6EAD2),
    on_warning_container: Rgb::hex(0x4A3208),
    success: Rgb::hex(0x4A8A58),
    on_success: Rgb::hex(0xFFFFFF),
    success_container: Rgb::hex(0xE6F2E8),
    on_success_container: Rgb::hex(0x1D3D25),

    scheme: ColorScheme::Light,
};

/// The dark scheme — the same ramps as [`LIGHT`], read at the dark tones of contract §1.2.
pub const DARK: Roles = Roles {
    primary: Rgb::hex(0x8FB8A8),
    on_primary: Rgb::hex(0x14211C),
    primary_container: Rgb::hex(0x2A3A34),
    on_primary_container: Rgb::hex(0xCFE4DA),
    secondary: Rgb::hex(0xC4BFB4),
    on_secondary: Rgb::hex(0x1D1C1A),
    secondary_container: Rgb::hex(0x2D2C28),
    on_secondary_container: Rgb::hex(0xECE9E2),
    tertiary: Rgb::hex(0xC4B08A),
    on_tertiary: Rgb::hex(0x2A2216),
    tertiary_container: Rgb::hex(0x3A3224),
    on_tertiary_container: Rgb::hex(0xEFE2C8),
    error: Rgb::hex(0xE0796F),
    on_error: Rgb::hex(0x3B1210),
    error_container: Rgb::hex(0x3B2724),
    on_error_container: Rgb::hex(0xF8D6D2),

    background: Rgb::hex(0x1D1C1A),
    on_background: Rgb::hex(0xECE9E2),
    surface: Rgb::hex(0x1D1C1A),
    on_surface: Rgb::hex(0xECE9E2),
    surface_dim: Rgb::hex(0x181715),
    surface_bright: Rgb::hex(0x33312D),
    surface_container_lowest: Rgb::hex(0x181715),
    surface_container_low: Rgb::hex(0x252421),
    surface_container: Rgb::hex(0x2D2C28),
    surface_container_high: Rgb::hex(0x34332E),
    surface_container_highest: Rgb::hex(0x3A3833),
    surface_variant: Rgb::hex(0x2D2C28),
    on_surface_variant: Rgb::hex(0xC4BFB4),

    outline: Rgb::hex(0x9A958A),
    outline_variant: Rgb::hex(0x3A3833),
    inverse_surface: Rgb::hex(0xECE9E2),
    inverse_on_surface: Rgb::hex(0x1D1C1A),
    inverse_primary: Rgb::hex(0x456459),
    scrim: Rgb::hex(0x000000),
    shadow: Rgb::hex(0x000000),

    diff_added: Rgb::hex(0x243528),
    diff_removed: Rgb::hex(0x3A2622),

    warning: Rgb::hex(0xD4A24E),
    on_warning: Rgb::hex(0x2A1D05),
    warning_container: Rgb::hex(0x3A2E18),
    on_warning_container: Rgb::hex(0xF2DBA8),
    success: Rgb::hex(0x7AB887),
    on_success: Rgb::hex(0x0F2615),
    success_container: Rgb::hex(0x243528),
    on_success_container: Rgb::hex(0xCFE9D4),

    scheme: ColorScheme::Dark,
};

/// Select the palette for a resolved scheme.
pub fn roles(scheme: ColorScheme) -> Roles {
    match scheme {
        ColorScheme::Light => LIGHT,
        ColorScheme::Dark => DARK,
    }
}

/// The colours a terminal paints where output names none (`006` FR-003, FR-003a, BUG-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalDefaults {
    /// Default text colour; also the cursor block's.
    pub foreground: Rgb,
    /// Default fill behind text.
    pub background: Rgb,
}

/// The terminal's default colours under `scheme`: text on the page's surface.
///
/// One definition for both sides of the wire. The client paints the pane from it, and the daemon
/// answers a program's `OSC 10`/`11`/`12` query from it, so what a program is told is what it is
/// drawn on (`006` FR-003a).
pub fn terminal_defaults(scheme: ColorScheme) -> TerminalDefaults {
    let r = roles(scheme);
    TerminalDefaults {
        foreground: r.on_surface,
        background: r.surface,
    }
}

/// Spacing scale, in logical pixels: multiples of the 5 px unit of theme A (#2381). All padding/gaps use these steps (SC-007).
pub mod spacing {
    pub const XS: f32 = 5.0;
    pub const SM: f32 = 10.0;
    pub const MD: f32 = 15.0;
    pub const LG: f32 = 20.0;
    pub const XL: f32 = 30.0;
}
