//! The two color schemes a terminal answers colour queries for.

use serde::{Deserialize, Serialize};

/// A color scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorScheme {
    /// Dark text on a light background.
    Light,
    /// Light text on a dark background.
    Dark,
}
