//! What effects asked of the window since the last render: the field to
//! type in, the window's own command, a click on a mod's mark.

use std::rc::Rc;

use gpui_kit::{Context, Window};

use super::{ShellView, field, held};

impl ShellView {
    /// Applies what effects asked of the window since the last render.
    pub(super) fn apply_asks(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.asks.changed.set(false);
        if let Some(wanted) = self.asks.field.take() {
            field::want(wanted, cx);
        }
        if let Some(command) = self.asks.shell.take() {
            window.defer(cx, move |_, cx| crate::menus::run_shell(command, cx));
        }
        let click = self.asks.clicks.borrow_mut().pop_front();
        if let Some(click) = click {
            // After this frame is drawn: the marks are then the ones on
            // screen, and the click is not handled inside a render. One a
            // frame, so each is checked against what the one before did.
            let more = !self.asks.clicks.borrow().is_empty();
            let (chat_edge, pointer) = (self.chat.edge_held(), Rc::clone(&self.pointer));
            window.defer(cx, move |window, cx| {
                // Read as it is delivered: a drag may have begun since.
                let held = held::held(chat_edge.get(), pointer.held(), cx);
                crate::mods::click_control(&click, held, window, cx);
                if more {
                    window.refresh();
                }
            });
        }
    }
}
