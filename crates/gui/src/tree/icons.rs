//! The small pictures of the tree, drawn from boxes in the theme's colours
//! so they follow the light and the dark theme alike: one per kind of node,
//! the lifter's dot and the pipeline's badge.

use super::{LiftMark, NodeKind};
use gpui_kit::component::{ActiveTheme as _, h_flex, tooltip::Tooltip};
use gpui_kit::*;
use sclbench_cli::report::pipeline::Badge;

const SIZE: f32 = 14.;

/// A box at `(x, y)` of size `w` × `h` inside an icon.
fn part(x: f32, y: f32, w: f32, h: f32) -> Div {
    div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h))
}

fn frame() -> Div {
    div().relative().flex_none().size(px(SIZE))
}

/// The picture of a node of `kind`.
pub fn node(kind: NodeKind, cx: &App) -> Div {
    let theme = cx.theme();
    match kind {
        NodeKind::Project => project(theme.primary),
        NodeKind::Station => station(theme.muted_foreground),
        NodeKind::Cpu => cpu(theme.muted_foreground),
        NodeKind::Program => program(theme.primary, theme.primary_foreground),
        NodeKind::Sources | NodeKind::Blocks | NodeKind::Group(_) => folder(theme.warning),
        NodeKind::Block(_) => block(theme.info),
        NodeKind::Source(_) => page(theme.muted_foreground),
        NodeKind::Symbols(_) => table(theme.success),
    }
}

/// A box with a smaller one in its corner: the project holds everything.
fn project(color: Hsla) -> Div {
    frame()
        .child(
            part(1., 1., 12., 12.)
                .border_1()
                .border_color(color)
                .rounded_sm(),
        )
        .child(part(4., 4., 6., 6.).bg(color).rounded_sm())
}

/// A rack with three modules.
fn station(color: Hsla) -> Div {
    let module = |x| part(x, 5., 2., 6.).bg(color);
    frame()
        .child(part(1., 3., 12., 10.).border_1().border_color(color))
        .child(module(3.5))
        .child(module(6.))
        .child(module(8.5))
}

/// A chip with pins on two sides.
fn cpu(color: Hsla) -> Div {
    let mut icon = frame().child(part(3., 3., 8., 8.).border_1().border_color(color));
    for y in [4.5, 7.5] {
        icon = icon
            .child(part(1., y, 2., 1.).bg(color))
            .child(part(11., y, 2., 1.).bg(color));
    }
    icon
}

/// The S7 program: a filled box with a light stripe.
fn program(color: Hsla, stripe: Hsla) -> Div {
    frame()
        .child(part(1., 2., 12., 10.).bg(color).rounded_sm())
        .child(part(3., 6., 8., 1.5).bg(stripe))
}

fn folder(color: Hsla) -> Div {
    frame()
        .child(part(1., 2., 6., 3.).bg(color).rounded_t(px(1.)))
        .child(part(1., 4., 12., 8.).bg(color).rounded_sm())
}

/// A block: a box with its interface above its code.
fn block(color: Hsla) -> Div {
    frame()
        .child(
            part(2., 2., 10., 10.)
                .border_1()
                .border_color(color)
                .rounded_sm(),
        )
        .child(part(2., 5., 10., 1.).bg(color))
}

/// A page with lines of text.
fn page(color: Hsla) -> Div {
    let line = |y, w| part(4.5, y, w, 1.).bg(color);
    frame()
        .child(part(2.5, 1., 9., 12.).border_1().border_color(color))
        .child(line(4., 5.))
        .child(line(6.5, 4.))
        .child(line(9., 5.))
}

/// A table of rows and a column.
fn table(color: Hsla) -> Div {
    let line = |y| part(1., y, 12., 1.).bg(color);
    frame()
        .child(part(1., 2., 12., 10.).border_1().border_color(color))
        .child(line(5.))
        .child(line(8.))
        .child(part(5., 2., 1., 10.).bg(color))
}

/// The colour of a badge, `None` for a block without an item in that run.
pub fn badge_color(badge: Badge, cx: &App) -> Option<Hsla> {
    let theme = cx.theme();
    match badge {
        Badge::None => None,
        Badge::Good => Some(theme.success),
        Badge::Warn => Some(theme.warning),
        Badge::Bad => Some(theme.danger),
    }
}

/// The dot of each status, in the tree and the legend. Unsupported is a
/// warning, not an error: the STL of the block is still there.
#[derive(Clone, Copy)]
pub struct StatusColors {
    pub lifted: Hsla,
    pub unsupported: Hsla,
    pub native: Hsla,
}

impl StatusColors {
    pub fn of_theme(cx: &App) -> Self {
        let theme = cx.theme();
        StatusColors {
            lifted: theme.success,
            unsupported: theme.warning,
            native: theme.muted_foreground,
        }
    }

    /// A block still waiting for the lifter has a hollow dot.
    pub fn dot(&self, mark: LiftMark) -> Dot {
        match mark {
            LiftMark::Waiting => Dot::waiting(self.native),
            LiftMark::Lifted => Dot::full(self.lifted),
            LiftMark::Unsupported => Dot::full(self.unsupported),
            LiftMark::Native => Dot::full(self.native),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Dot {
    color: Hsla,
    hollow: bool,
}

impl Dot {
    pub fn full(color: Hsla) -> Self {
        Dot {
            color,
            hollow: false,
        }
    }

    pub fn waiting(color: Hsla) -> Self {
        Dot {
            color,
            hollow: true,
        }
    }

    pub fn render(self) -> Div {
        let dot = div().flex_none().size(px(8.)).rounded_full();
        if self.hollow {
            dot.border_1().border_color(self.color)
        } else {
            dot.bg(self.color)
        }
    }
}

/// One status of the legend in the top bar: its dot, what it means, how many. In a narrow bar
/// the words end in an ellipsis (the tooltip holds them) and the dot and the count stay: cut at
/// the bar's edge they read as `lifted to :`.
pub fn legend(dot: Dot, label: &str, count: usize) -> impl IntoElement {
    let whole = SharedString::from(format!("{label} {count}"));
    h_flex()
        .id(SharedString::from(format!("legend-{label}")))
        .min_w_0()
        .gap_1()
        .child(dot.render())
        .child(div().min_w_0().truncate().child(label.to_string()))
        .child(div().flex_none().child(count.to_string()))
        .tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
}
