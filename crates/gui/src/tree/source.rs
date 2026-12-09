//! A source of the project's source folder, read only, highlighted as the
//! language it is written in.

use super::{SourceInfo, read::source_text, source_language};
use crate::tree::highlight::{self, Lang};
use gpui_kit::component::{
    ActiveTheme as _,
    input::{Editor, EditorState},
    v_flex,
};
use gpui_kit::*;
use sclbench_s7p::Project;
use std::sync::Arc;

pub struct SourcePane {
    /// The project's tables, none when they did not open.
    project: Option<Arc<Project>>,
    title: String,
    editor: Entity<EditorState>,
}

impl SourcePane {
    pub fn new(project: Option<Arc<Project>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .line_number(true)
                .language(Lang::Scl.name());
            editor.set_highlighter_factory(highlight::factory(), cx);
            editor
        });
        SourcePane {
            project,
            title: String::new(),
            editor,
        }
    }

    pub fn open(&mut self, source: &SourceInfo, window: &mut Window, cx: &mut Context<Self>) {
        let language = source_language(&source.extension);
        self.title = format!("{}   {language} source", source.name);
        let text = match &self.project {
            Some(project) => source_text(project, source).unwrap_or_else(|e| format!("// {e}")),
            None => "// the project's tables did not open again".to_owned(),
        };
        // a source in STL reads as STL, every other one (SCL, GRAPH texts) as SCL
        let lang = if language == "STL" {
            Lang::Stl
        } else {
            Lang::Scl
        };
        self.editor.update(cx, |editor, cx| {
            if editor.language_name() != lang.name() {
                editor.set_highlighter(lang.name(), cx);
            }
            editor.set_value(text, window, cx);
        });
        cx.notify();
    }
}

impl Render for SourcePane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Editor::new(&self.editor).readonly(true).h_full()),
            )
    }
}
