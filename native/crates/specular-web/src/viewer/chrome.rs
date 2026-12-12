//! The tool palette the page draws (ADR 0065): the app's own toolbar, tool
//! options, dock and context menu, as the models give them, cut to what
//! the link may do. The page presses their controls back by name, runs a
//! few commands by name, and sends what is typed in their fields.
//!
//! An edit link on the live canvas gets every tool, the options of the one
//! in hand, the selection's dock and the context menu. Any other link gets
//! the select tool, and the comment tool where it may comment, and pressing
//! them switches what a press on the canvas does ([`Mode`]).

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use serde_json::{Value, json};
use specular_interact::{
    ControlId, Event, Run, ToolbarSection, context_menu, dock, field_action, run_named,
    tool_options, toolbar,
};

use super::{Mode, Viewer};
use crate::Policy;

/// The commands the page may run on a link that edits.
const EDITING: [&str; 18] = [
    "edit.undo",
    "edit.select",
    "edit.redo",
    "edit.delete",
    "edit.duplicate",
    "edit.select-all",
    "arrange.bring-forward",
    "arrange.send-backward",
    "arrange.bring-to-front",
    "arrange.send-to-back",
    "arrange.group",
    "arrange.ungroup",
    "comment.resolve",
    "comment.delete",
    "tool.set",
    "edit.cancel",
    "comment.focus",
    "comment.reveal",
];

/// The commands the page may run on any link: they move the view.
const LOOKING: [&str; 5] = [
    "view.zoom-in",
    "view.zoom-out",
    "view.zoom-reset",
    "view.zoom-to-fit",
    "view.zoom",
];

fn to_json(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

impl Viewer {
    /// The palette as JSON: `{ toolbar: { place, groups }, tool_options,
    /// dock, menu }`. `place` is where the app floats its ribbon (`top`,
    /// `bottom`, `left` or `docked`), `groups` the tool buttons with a rule
    /// between groups, `tool_options` and `dock` a set of controls or null,
    /// and `menu` `{ at: [x, y], menu }` while a context menu is open.
    pub fn chrome_model(&self) -> Value {
        let app = &self.app;
        let policy = self.policy();
        let may_comment = self.can_comment();
        let shown = |id: &str| match policy {
            Policy::Edit => true,
            Policy::Comment | Policy::View => {
                id == "tool.select" || (id == "tool.comment" && may_comment)
            }
        };
        let bar = toolbar(app);
        let groups: Vec<Value> = (bar.sections.iter())
            .filter_map(|section| match section {
                ToolbarSection::Tools(tools) => Some(tools),
                ToolbarSection::Zoom(_) => None,
            })
            .map(|tools| {
                (tools.iter())
                    .filter(|tool| shown(tool.id.as_str()))
                    .map(to_json)
                    .collect::<Vec<_>>()
            })
            .filter(|tools| !tools.is_empty())
            .map(Value::Array)
            .collect();
        let toolbar = json!({ "place": to_json(bar.tools), "groups": groups });
        if policy != Policy::Edit {
            return json!({ "toolbar": toolbar, "tool_options": null, "dock": null, "menu": null });
        }
        let options = tool_options(app);
        let docked = if options.is_some() { None } else { dock(app) };
        let menu = (app.session().panel.menu.as_ref()).and_then(|open| {
            let mut menu = to_json(context_menu(app, &open.target)?);
            without_clipboard(&mut menu);
            Some(json!({ "at": [open.at.x, open.at.y], "menu": menu }))
        });
        json!({
            "toolbar": toolbar,
            "tool_options": to_json(options),
            "dock": to_json(docked),
            "menu": menu,
        })
    }

    /// The palette as JSON text when it changed since the last call.
    pub fn chrome(&mut self) -> Option<String> {
        let text = self.chrome_model().to_string();
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        let hash = hasher.finish();
        (self.chrome_shown != Some(hash)).then(|| {
            self.chrome_shown = Some(hash);
            text
        })
    }

    /// Presses the palette's control `id`. Returns whether it is one the
    /// palette shows now; a control it leaves out does nothing.
    pub fn press(&mut self, id: &str) -> bool {
        if !control_ids(&self.chrome_model()).contains(id) {
            return false;
        }
        match self.policy() {
            Policy::Edit => self.run_named("control.press", &json!({ "id": id })),
            Policy::Comment | Policy::View if id == "tool.comment" => self.set_mode(Mode::Comment),
            Policy::Comment | Policy::View => self.set_mode(Mode::Pan),
        }
    }

    /// Runs the app's command `name` with `args`, when the link may: an
    /// edit link the editing ones, any link those that move the view.
    /// Returns whether it ran.
    pub fn run_command(&mut self, name: &str, args: &Value) -> bool {
        let editing = self.policy() == Policy::Edit && EDITING.contains(&name);
        if !(editing || LOOKING.contains(&name)) {
            return false;
        }
        self.run_named(name, args)
    }

    fn run_named(&mut self, name: &str, args: &Value) -> bool {
        match run_named(&self.app, name, args) {
            Ok(Run::Action(action)) => {
                self.act(action);
                true
            }
            Ok(Run::Shell(_) | Run::Api(_)) | Err(_) => false,
        }
    }

    /// The field `id` was left with `text` in it: Return, or a press
    /// elsewhere. What the text asks for is done, unless it is as it was.
    pub fn submit_field(&mut self, id: &str, text: &str) {
        if self.policy() != Policy::Edit {
            return;
        }
        let id = ControlId::from(id.to_owned());
        let action = field_action(&self.app, &id, text);
        // First, while the field's name still names what it was opened on.
        self.send(Event::FieldClosed(id));
        if let Some(action) = action {
            self.act(action);
        }
    }

    /// The field `id` was left with nothing to send: Escape.
    pub fn field_closed(&mut self, id: &str) {
        self.send(Event::FieldClosed(ControlId::from(id.to_owned())));
    }

    /// The context menu closed with nothing picked: a press outside it.
    pub fn menu_closed(&mut self) {
        self.send(Event::MenuClosed);
    }

    /// The field the app asked to be given the keys since the last call,
    /// with its text selected.
    pub fn take_edit_field(&mut self) -> Option<String> {
        self.edit_field.take()
    }
}

/// The menu items a viewer has no clipboard for. The browser keeps its own
/// copy, cut and paste, so a cut never takes what it cannot put back.
const CLIPBOARD: [&str; 3] = ["menu.cut", "menu.copy", "menu.paste"];

/// Takes the clipboard's items out of a context menu, and any section they
/// leave empty.
fn without_clipboard(menu: &mut Value) {
    let Some(controls) = menu.get_mut("controls").and_then(Value::as_array_mut) else {
        return;
    };
    for control in controls {
        let Some(content) = control.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        for section in content.iter_mut() {
            if let Some(options) =
                (section.pointer_mut("/options/options")).and_then(Value::as_array_mut)
            {
                options.retain(|option| {
                    !(option.get("id").and_then(Value::as_str))
                        .is_some_and(|id| CLIPBOARD.contains(&id))
                });
            }
        }
        content.retain(|section| {
            section
                .pointer("/options/options")
                .and_then(Value::as_array)
                .is_none_or(|options| !options.is_empty())
        });
    }
}

/// Every control name in a palette: each `id`, and a stepper's two buttons.
fn control_ids(model: &Value) -> HashSet<String> {
    fn walk(value: &Value, out: &mut HashSet<String>) {
        match value {
            Value::Object(fields) => {
                if let Some(Value::String(id)) = fields.get("id") {
                    if fields.get("kind").and_then(Value::as_str) == Some("stepper") {
                        out.insert(format!("{id}.dec"));
                        out.insert(format!("{id}.inc"));
                    }
                    out.insert(id.clone());
                }
                fields.values().for_each(|each| walk(each, out));
            }
            Value::Array(items) => items.iter().for_each(|each| walk(each, out)),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        }
    }
    let mut out = HashSet::new();
    walk(model, &mut out);
    out
}
