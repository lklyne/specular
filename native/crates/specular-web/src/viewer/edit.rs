//! Input from an edit link on the live canvas: it reaches the app as on the
//! desktop, apart from the middle button, which pans, the right button,
//! whose menu the page does not draw yet, and the keys the browser keeps.

use glam::Vec2;
use specular_core::{Modifiers, PointerButton, PointerEventKind};
use specular_interact::{Event, Key, KeyInput, PointerInput};

use super::{Press, Viewer};

impl Viewer {
    pub(super) fn edit_pointer(
        &mut self,
        kind: PointerEventKind,
        screen: Vec2,
        modifiers: Modifiers,
    ) {
        match kind {
            PointerEventKind::Down {
                button: PointerButton::Middle,
                ..
            } => {
                self.press = Some(Press {
                    start: screen,
                    last: screen,
                    moved: false,
                });
                self.dirty = true;
            }
            PointerEventKind::Move if self.press.is_some() => self.pan_to(screen),
            PointerEventKind::Up { .. } if self.press.is_some() => {
                self.press = None;
                self.dirty = true;
            }
            // The context menu a right press opens is not drawn here yet.
            PointerEventKind::Down {
                button: PointerButton::Right,
                ..
            }
            | PointerEventKind::Up {
                button: PointerButton::Right,
                ..
            } => {}
            PointerEventKind::Down { .. }
            | PointerEventKind::Up { .. }
            | PointerEventKind::Move
            | PointerEventKind::Leave => {
                if matches!(kind, PointerEventKind::Down { .. }) {
                    self.set_active_site(None);
                }
                self.send(Event::Pointer(PointerInput {
                    kind: at_least_one_click(kind),
                    screen,
                    modifiers,
                }));
            }
        }
    }

    /// Sends the key to the app's bindings. Returns whether the page should
    /// keep the browser from acting on it too.
    pub(super) fn edit_key(&mut self, input: KeyInput) -> bool {
        if browser_keeps(&input) {
            return false;
        }
        if input.pressed && input.key == Key::Escape {
            self.set_active_site(None);
        }
        self.send(Event::Key(input));
        true
    }
}

/// A shortcut the browser keeps: reloading, the address bar, tabs and
/// windows. Copy, cut and paste stay the browser's too until the viewer has
/// a clipboard, so a cut never takes something it cannot put back.
fn browser_keeps(input: &KeyInput) -> bool {
    let shortcut = input.modifiers.meta || input.modifiers.control;
    shortcut
        && matches!(
            input.key,
            Key::Char('r' | 'l' | 't' | 'w' | 'n' | 'q' | 'c' | 'x' | 'v')
        )
}

/// A touch press reports no click count; it is one click.
fn at_least_one_click(kind: PointerEventKind) -> PointerEventKind {
    match kind {
        PointerEventKind::Down {
            button,
            click_count,
        } => PointerEventKind::Down {
            button,
            click_count: click_count.max(1),
        },
        PointerEventKind::Up {
            button,
            click_count,
        } => PointerEventKind::Up {
            button,
            click_count: click_count.max(1),
        },
        PointerEventKind::Move | PointerEventKind::Leave => kind,
    }
}
