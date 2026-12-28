//! Native code widget plus game-specific gutter and indentation policy.
mod python;
use crate::{GREEN, RED, sim::Combat};
use bevy_egui::egui::{
    self, Key, Modifiers,
    text::{CCursor, CCursorRange},
};
use egui_code_editor::{CodeEditor, ColorTheme, Syntax};

pub fn source_style(language: crate::controller::Language) -> CodeEditor {
    let theme = ColorTheme {
        bg: "#050c11",
        cursor: "#68ebb5",
        selection: "#1d564e",
        comments: "#698f95",
        ..ColorTheme::AYU_DARK
    };
    CodeEditor::default()
        .id_source(format!("controller_source_{}", language.extension()))
        .with_syntax(if language == crate::controller::Language::Python {
            Syntax::python()
        } else {
            Syntax::new("Scheme")
                .with_comment(";")
                .with_comment_multiline(["#|", "|#"])
                .with_quotes(['"'])
                .with_keywords([
                    "define", "lambda", "let", "let*", "letrec", "if", "cond", "begin", "set!",
                    "quote", "and", "or",
                ])
        })
        .with_fontsize(14.0)
        .with_theme(theme)
}

pub struct CodeInput {
    source: String,
    range: CCursorRange,
    id: Option<egui::Id>,
    context: Option<egui::Context>,
    pending_selection: bool,
    python: bool,
    errors: std::collections::BTreeMap<usize, python::Diagnostic>,
    widget: CodeEditor,
}
impl CodeInput {
    #[cfg(test)]
    pub fn new(source: &str) -> Self {
        Self::for_language(source, crate::controller::Language::Python)
    }
    pub fn for_language(source: &str, language: crate::controller::Language) -> Self {
        Self {
            source: source.into(),
            range: CCursorRange::one(CCursor::new(0)),
            id: None,
            context: None,
            pending_selection: false,
            python: language == crate::controller::Language::Python,
            errors: if language == crate::controller::Language::Python {
                python::diagnostics(source)
            } else {
                Default::default()
            },
            widget: source_style(language)
                .with_rows(12)
                .with_numlines(true)
                .vscroll(false),
        }
    }
    pub fn syntax_problem(&self, row: usize) -> Option<(usize, String)> {
        let (&line, error) = self
            .errors
            .get_key_value(&row)
            .or_else(|| self.errors.first_key_value())?;
        Some((
            error.offset,
            format!("Ln {line}, Col {} · {}", error.column + 1, error.message),
        ))
    }
    pub fn text(&self) -> String {
        self.source.clone()
    }
    pub fn cursor(&self) -> usize {
        self.range.primary.index
    }
    pub fn has_selection(&self) -> bool {
        !self.range.is_empty()
    }
    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        self.id.is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
    }
    pub fn focus(&self, ctx: &egui::Context) {
        if let Some(id) = self.id {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }
    pub fn trace_position(&self) -> String {
        let prefix: String = self.source.chars().take(self.cursor()).collect();
        format!(
            "row={} col={} selection={:?}",
            prefix.chars().filter(|c| *c == '\n').count() + 1,
            prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1,
            self.range
        )
    }
    pub fn select(&mut self, start: usize, end: usize) {
        self.range = CCursorRange::two(CCursor::new(start), CCursor::new(end));
        self.pending_selection = true;
        if let (Some(ctx), Some(id)) = (&self.context, self.id) {
            let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
            state.cursor.set_char_range(Some(self.range));
            state.store(ctx, id);
        }
    }
    pub fn replace(&mut self, start: usize, end: usize, text: &str) {
        self.replace_at(start, end, text, start + text.chars().count());
    }
    fn replace_at(&mut self, start: usize, end: usize, text: &str, cursor: usize) {
        let saved = if let (Some(ctx), Some(id)) = (&self.context, self.id) {
            let state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
            let mut undoer = state.undoer();
            undoer.add_undo(&(self.range, self.source.clone()));
            Some((state, undoer))
        } else {
            None
        };
        let byte = |offset| {
            self.source
                .char_indices()
                .nth(offset)
                .map_or(self.source.len(), |(i, _)| i)
        };
        self.source.replace_range(byte(start)..byte(end), text);
        if self.python {
            self.errors = python::diagnostics(&self.source);
        }
        self.select(cursor, cursor);
        if let (Some((mut state, mut undoer)), Some(ctx), Some(id)) =
            (saved, &self.context, self.id)
        {
            undoer.add_undo(&(self.range, self.source.clone()));
            state.set_undoer(undoer);
            state.cursor.set_char_range(Some(self.range));
            state.store(ctx, id);
        }
    }
    fn python_enter(&mut self) {
        let byte = |offset| {
            self.source
                .char_indices()
                .nth(offset)
                .map_or(self.source.len(), |(i, _)| i)
        };
        let range = self.range.as_sorted_char_range();
        let (span, text, caret) = python::split(&self.source, byte(range.start)..byte(range.end));
        let start = self.source[..span.start].chars().count();
        let end = start + self.source[span].chars().count();
        let cursor = start + text[..caret].chars().count();
        self.replace_at(start, end, &text, cursor);
    }
    fn newline_text(&self) -> String {
        let start = self.range.primary.index.min(self.range.secondary.index);
        let prefix: String = self.source.chars().take(start).collect();
        let line = prefix.rsplit('\n').next().unwrap_or("");
        let indent: String = line
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .collect();
        let code = line.split('#').next().unwrap_or("").trim_end();
        let extra = if code.ends_with(':') || code.ends_with('{') {
            "    "
        } else {
            ""
        };
        format!("\n{indent}{extra}")
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        height: f32,
        sim: &Combat,
        dirty: bool,
        error: Option<usize>,
    ) {
        self.context = Some(ui.ctx().clone());
        if self.pending_selection {
            self.focus(ui.ctx());
        }
        if self.has_focus(ui.ctx()) {
            if self.python && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                self.python_enter();
            }
            let newline = if self.python {
                String::new()
            } else {
                self.newline_text()
            };
            ui.input_mut(|i| {
                i.events.retain(|event| !matches!(event, egui::Event::Key {
                    key: Key::Tab, modifiers, .. } if modifiers.command || modifiers.ctrl || modifiers.alt));
                for event in &mut i.events {
                    match event {
                        egui::Event::Key {
                            key: Key::Enter,
                            pressed: true,
                            modifiers,
                            ..
                        } if *modifiers == Modifiers::NONE && !newline.is_empty() && newline != "\n" => {
                            *event = egui::Event::Paste(newline.clone())
                        }
                        egui::Event::Key {
                            key: Key::Tab,
                            pressed: true,
                            modifiers,
                            ..
                        } if *modifiers == Modifiers::NONE => {
                            *event = egui::Event::Text("    ".into())
                        }
                        _ => {}
                    }
                }
            });
        }
        egui::Frame::new().fill(egui::Color32::from_rgb(5,12,17)).show(ui,|ui| {
            egui::ScrollArea::vertical().id_salt("controller_scroll").auto_shrink([false,false]).max_height(height).min_scrolled_height(height).show(ui,|ui| {
                ui.horizontal_top(|ui| {
                    // Keep the native text area clickable down to the bottom of the pane.
                    let row_height = ui.fonts_mut(|fonts| fonts.row_height(&egui::FontId::monospace(14.0)));
                    let rows = ((height - 8.0).max(row_height) / row_height).ceil() as usize;
                    self.widget = self.widget.clone().with_rows(rows);
                    let visuals = ui.visuals_mut();
                    visuals.selection.stroke.width = 0.0;
                    visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
                    visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
                    visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
                    let (gutter,_)=ui.allocate_exact_size(egui::vec2(14.0,1.0),egui::Sense::hover());
                    let mut output=self.widget.show(ui,&mut self.source);
                    if self.python && output.response.changed() {
                        self.errors = python::diagnostics(&self.source);
                    }
                    self.id=Some(output.response.id);
                    if self.pending_selection {
                        output.state.cursor.set_char_range(Some(self.range));
                        output.state.clone().store(ui.ctx(),output.response.id);
                        output.response.request_focus();
                        ui.memory_mut(|m|m.set_focus_lock_filter(output.response.id,egui::EventFilter {tab:true,horizontal_arrows:true,vertical_arrows:true,escape:true}));
                        self.pending_selection=false;
                    } else if let Some(range)=output.cursor_range {
                        self.range=range;
                    }
                    for (row,line) in output.galley.rows.iter().enumerate() {
                        let number=row+1;
                        let position=egui::pos2(gutter.center().x,output.galley_pos.y+line.rect().center().y);
                        if let Some(issue) = self.errors.get(&number) {
                            let x = output.galley_pos.x + line.rect().left();
                            let start = x + line.x_offset(issue.column);
                            let end = (x + line.x_offset(issue.column + issue.width)).max(start + 6.0);
                            let y = output.galley_pos.y + line.rect().bottom() - 1.0;
                            ui.painter().line_segment([egui::pos2(start,y),egui::pos2(end,y)],egui::Stroke::new(1.2,RED));
                            ui.interact(egui::Rect::from_center_size(position,egui::vec2(14.0,line.rect().height())),ui.id().with(("syntax",number)),egui::Sense::hover()).on_hover_text(&issue.message);
                        }
                        if self.errors.contains_key(&number) || error==Some(number) {
                            ui.painter().text(position,egui::Align2::CENTER_CENTER,"!",egui::FontId::monospace(14.0),RED);
                        } else if !dirty && sim.pending.is_none() {
                            if let Some(activity)=sim.line_activity.get(&number) {
                                ui.painter().circle_filled(position,3.0,GREEN.gamma_multiply(activity.brightness(sim.tick)));
                                ui.interact(egui::Rect::from_center_size(position,egui::vec2(14.0,line.rect().height())),ui.id().with(("activity",number)),egui::Sense::hover()).on_hover_text(format!("{} executions since deployment\nLast executed {:.2} s ago (simulation time)",activity.executions,sim.tick.saturating_sub(activity.last_tick) as f32*crate::sim::DT));
                            }
                        }
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Harness {
        ctx: egui::Context,
        editor: CodeInput,
        sim: Combat,
        time: f64,
    }
    impl Harness {
        fn new(source: &str, cursor: usize) -> Self {
            let mut result = Self {
                ctx: Default::default(),
                editor: CodeInput::new(source),
                sim: Combat::new(crate::sim::Level::Interdiction),
                time: 0.0,
            };
            result.editor.select(cursor, cursor);
            result.frame(vec![]);
            result
        }
        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 1.0;
            let _ = self.ctx.run(
                egui::RawInput {
                    time: Some(self.time),
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        self.editor.show(ui, 400.0, &self.sim, false, None)
                    });
                },
            );
        }
        fn key(&mut self, key: Key, modifiers: Modifiers) {
            self.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }]);
        }
    }
    #[test]
    fn python_errors_follow_edits_and_undo_without_deploy() {
        let mut h = Harness::new("π = 1", 5);
        assert!(h.editor.syntax_problem(1).is_none());
        h.frame(vec![egui::Event::Text(")".into())]);
        let (offset, message) = h.editor.syntax_problem(1).unwrap();
        assert_eq!(offset, 5);
        assert!(message.starts_with("Ln 1, Col 6"));
        assert!(h.sim.pending.is_none());
        h.key(Key::Z, Modifiers::COMMAND);
        assert!(h.editor.syntax_problem(1).is_none());
        h.editor.replace(0, 5, "if x");
        assert!(h.editor.syntax_problem(1).is_some());
        h.editor.replace(0, 4, "if x:\n    pass");
        assert!(h.editor.syntax_problem(1).is_none());
        let scheme = CodeInput::for_language("(define x 42)", crate::controller::Language::Scheme);
        assert!(scheme.syntax_problem(1).is_none());
    }
    #[test]
    fn native_arrows_cross_empty_lines_and_unicode() {
        let mut h = Harness::new("πabc\n\nend", 6);
        h.key(Key::ArrowLeft, Modifiers::NONE);
        assert_eq!(h.editor.cursor(), 5);
        h.key(Key::ArrowLeft, Modifiers::NONE);
        assert_eq!(h.editor.cursor(), 4);
        h.key(Key::ArrowRight, Modifiers::NONE);
        assert_eq!(h.editor.cursor(), 5);
        h.key(Key::ArrowRight, Modifiers::NONE);
        assert_eq!(h.editor.cursor(), 6);
    }
    #[test]
    fn plain_enter_splits_lines_and_repeats_on_empty_lines() {
        let mut h = Harness::new("abcDEF", 3);
        h.key(Key::Enter, Modifiers::NONE);
        assert_eq!(h.editor.text(), "abc\nDEF");
        assert_eq!(h.editor.cursor(), 4);
        h.key(Key::Enter, Modifiers::NONE);
        assert_eq!(h.editor.text(), "abc\n\nDEF");
        h.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(h.editor.text(), "abc\nDEF");
        let mut empty = Harness::new("", 0);
        empty.key(Key::Enter, Modifiers::NONE);
        assert_eq!(empty.editor.text(), "\n");
    }
    #[test]
    fn indentation_and_undo_are_one_edit() {
        let mut h = Harness::new("    if target:", 14);
        h.key(Key::Enter, Modifiers::NONE);
        assert_eq!(h.editor.text(), "    if target:\n        ");
        h.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(h.editor.text(), "    if target:");
    }
    #[test]
    fn split_python_condition_and_undo() {
        let source =
            "        if target.distance < 780 and data.ship.capacitor.energy >= laser.shot_cost:";
        let mut h = Harness::new(source, source.find("and").unwrap());
        h.key(Key::Enter, Modifiers::NONE);
        let split = "        if (target.distance < 780\n                and data.ship.capacitor.energy >= laser.shot_cost):";
        assert_eq!(h.editor.text(), split);
        assert_eq!(h.editor.cursor(), split.find("and").unwrap());
        h.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(h.editor.text(), source);
        let mut h = Harness::new(split, split.len());
        h.key(Key::Enter, Modifiers::NONE);
        assert_eq!(h.editor.text(), format!("{split}\n            "));
        h.key(Key::Tab, Modifiers::COMMAND);
        assert_eq!(h.editor.text(), format!("{split}\n            "));
    }
    #[test]
    fn native_selection_and_paste_replace_across_lines() {
        let mut h = Harness::new("π\nword", 2);
        h.key(Key::ArrowLeft, Modifiers::SHIFT);
        assert!(h.editor.has_selection());
        h.frame(vec![egui::Event::Paste(" ".into())]);
        assert_eq!(h.editor.text(), "π word");
        h.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(h.editor.text(), "π\nword");
    }
    #[test]
    fn completion_has_native_undo_and_redo() {
        let mut h = Harness::new("ship.weapons.p)", 14);
        h.editor.replace(13, 14, "pulse_laser");
        h.frame(vec![]);
        assert_eq!(h.editor.text(), "ship.weapons.pulse_laser)");
        h.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(h.editor.text(), "ship.weapons.p)");
        h.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
        assert_eq!(h.editor.text(), "ship.weapons.pulse_laser)");
    }
}
