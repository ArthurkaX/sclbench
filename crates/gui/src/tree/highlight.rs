//! Adapts [`sclbench_cli::highlight`] for the gpui editor.

use gpui_kit::component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    InputHighlighterFactory, Rope,
};
use gpui_kit::*;
pub use sclbench_cli::highlight::{Highlights, Lang, highlights};
use std::{ops::Range, rc::Rc};

/// A read-only view of code with line numbers, highlighted as `lang`.
pub fn code_editor(lang: Lang, window: &mut Window, cx: &mut App) -> Entity<EditorState> {
    cx.new(|cx| {
        let mut editor = EditorState::new(window, cx)
            .line_number(true)
            .language(lang.name());
        editor.set_highlighter_factory(factory(), cx);
        editor
    })
}

/// What the editors call for a highlighter of a language.
pub fn factory() -> InputHighlighterFactory {
    Rc::new(|name| {
        Lang::of_name(name).map(|lang| {
            Box::new(Highlighter {
                lang,
                highlights: Vec::new(),
            }) as Box<dyn InputHighlighter>
        })
    })
}

struct Highlighter {
    lang: Lang,
    highlights: Highlights,
}

impl InputHighlighter for Highlighter {
    fn language(&self) -> SharedString {
        self.lang.name().into()
    }

    fn update(
        &mut self,
        _: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        self.highlights = highlights(self.lang, &text.to_string());
    }

    /// Ordered runs covering `range`, the plain style between highlights.
    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let first = self
            .highlights
            .partition_point(|(span, _)| span.end <= range.start);
        let mut runs = Vec::new();
        let mut cursor = range.start;
        for (span, name) in &self.highlights[first..] {
            if span.start >= range.end {
                break;
            }
            let start = span.start.max(cursor);
            let end = span.end.min(range.end);
            if start >= end {
                continue;
            }
            if cursor < start {
                runs.push((cursor..start, HighlightStyle::default()));
            }
            runs.push((start..end, resolver.style(name).unwrap_or_default()));
            cursor = end;
        }
        if cursor < range.end {
            runs.push((cursor..range.end, HighlightStyle::default()));
        }
        runs
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}
