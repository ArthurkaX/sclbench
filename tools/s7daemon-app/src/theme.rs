//! The look the s7daemon windows share, cds-text-sync's (`Palette`, the metrics and fonts of its
//! `WidgetView`): the quick window and the conflict window draw with these; a window's own sizes
//! stay in its file.

use gpui_kit::{Hsla, rgb};

// cds-text-sync's Palette and WidgetView colours
pub const BACK: u32 = 0x1e2126;
pub const EDGE: u32 = 0x3a4048;
pub const RULE: u32 = 0x2c3138;
pub const HOVER: u32 = 0x2b3139;
pub const BADGE: u32 = 0x343a42;
pub const ACCENT: u32 = 0x3b82f6;
pub const WARN: u32 = 0xd29922;
pub const INK: u32 = 0xe6e8eb;
pub const MUTED: u32 = 0x96a0ac;
pub const FAINT: u32 = 0x606872;
pub const GOOD: u32 = 0x3fb950;

/// A 44 px row (the quick window's commands, the conflict window's objects).
pub const ROW: f32 = 44.;
/// The left and right margin inside a card.
pub const SIDE: f32 = 16.;
pub const RADIUS: f32 = 12.;

// cts's fonts in points at 96 dpi: Segoe UI Semibold 11.5, Segoe UI 10.5 and 8.75, Consolas 9
pub const UI: &str = "Segoe UI";
pub const MONO: &str = "Consolas";
pub const TITLE_PX: f32 = 15.33;
pub const BODY_PX: f32 = 14.;
pub const SMALL_PX: f32 = 11.67;
pub const KEY_PX: f32 = 13.33;
pub const MONO_PX: f32 = 12.;

/// A palette colour for gpui.
pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}
