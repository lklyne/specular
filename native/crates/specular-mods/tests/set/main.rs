//! The mods a layout names, as the window keeps them: loaded with their
//! props, a mod that fails shown as failed with `<name>.error` beside it,
//! and loaded once its files are fixed, with that file taken away; a save
//! that breaks a running mod keeps it running and writes the file too
//! (`load`). A sidebar block whose mod never loaded and drew shows the
//! shipped sidebar (`stand_in`). One build handles each command through
//! edits, failures, removal and interrupted writes (`lifecycle`).

mod lifecycle;
mod load;
mod stand_in;

use gpui::{AnyView, ParentElement as _, VisualTestContext, div, point, px, size};
use serde_json::{Value, json};
use specular_mods::{ModCopy, ModHost, ModSet, Placed, RunError};

struct Quiet;

impl ModHost for Quiet {
    fn run(&self, _: &str, _: &Value) -> Result<Value, RunError> {
        Ok(Value::Null)
    }
    fn commands(&self) -> Value {
        json!([])
    }
    fn notify(&self, _: &str, _: &str) {}
}

const BROKEN: &str =
    "import { View } from \"gpui-kit\";\nexport default class B extends View { render( }\n";
const FIXED: &str = "import { View, div } from \"gpui-kit\";\nexport default class B extends View { render() { return div().child(\"dock\"); } }\n";
const THROWS: &str = "import { View } from \"gpui-kit\";\nexport default class B extends View { render() { throw new Error(\"no rows\"); } }\n";

/// Draws a frame as the window does: the block `id` and, out of sight, the
/// copies on trial. Then brings the set in step with `copies`, as the next
/// frame does.
fn draw_then_sync(set: &mut ModSet, copies: &[ModCopy], id: &str, vcx: &mut VisualTestContext) {
    draw(set, id, vcx);
    vcx.update(|window, cx| set.sync(copies, window, cx));
}

/// Draws a frame as the window does: the block `id` and, out of sight, the
/// copies on trial.
fn draw(set: &ModSet, id: &str, vcx: &mut VisualTestContext) {
    let views: Vec<AnyView> = vcx.update(|_, cx| {
        let mut views = set.trials(cx);
        if let Some(Placed::View(view)) = set.placed(id, cx) {
            views.push(view);
        }
        views
    });
    vcx.draw(
        point(px(0.0), px(0.0)),
        size(px(256.0), px(600.0)),
        |_, _| div().children(views),
    );
}
