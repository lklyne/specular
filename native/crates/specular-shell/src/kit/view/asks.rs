//! What effects asked of the window since the last render: the field to
//! type in, the window's own command, a click on a mod's mark.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use gpui_kit::{App, Context, Window};
use specular_interact::MarkClick;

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
        let (chat_edge, pointer) = (self.chat.edge_held(), Rc::clone(&self.pointer));
        let held =
            move |cx: &App| held::held(held::buttons_down(), chat_edge.get(), pointer.held(), cx);
        deliver_next(&self.asks.clicks, held, window, cx);
    }
}

/// Takes the oldest click `control.press` left waiting and delivers it
/// after this frame is drawn: the marks are then the ones on screen, and
/// the click is not handled inside a render. One a frame, so each is
/// checked against what the one before did; with more waiting the window
/// is asked for another frame. `held`, read as the click is delivered
/// (a drag may have begun since), says why the pointer keeps it back.
pub(crate) fn deliver_next(
    clicks: &RefCell<VecDeque<MarkClick>>,
    held: impl FnOnce(&App) -> Option<&'static str> + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(click) = clicks.borrow_mut().pop_front() else {
        return;
    };
    let more = !clicks.borrow().is_empty();
    window.defer(cx, move |window, cx| {
        let held = held(cx);
        crate::mods::click_control(&click, held, window, cx);
        if more {
            window.refresh();
        }
    });
}
