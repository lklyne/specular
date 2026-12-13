//! The browser's pointer, wheel, touch and keys, as the link allows: to
//! view or comment they are filtered here, and to edit they go on to
//! `edit.rs`.

use glam::Vec2;
use specular_core::{Camera, Modifiers, PointerButton, PointerEventKind};
use specular_interact::{Action, Event, KeyInput, PointerInput, WheelInput};

use super::{Mode, Press, Viewer};
use crate::Policy;

/// How far a press may move, in logical pixels, and still be a click.
const CLICK_SLOP: f32 = 3.0;

impl Viewer {
    /// The pointer moved, pressed or released at `screen`. A press's click
    /// count is the browser's.
    pub fn pointer(&mut self, kind: PointerEventKind, screen: Vec2, modifiers: Modifiers) {
        if self.policy() == Policy::Edit {
            self.edit_pointer(kind, screen, modifiers);
            return;
        }
        let pans = |button| button == PointerButton::Middle;
        match kind {
            PointerEventKind::Down { button, .. }
                if self.mode == Mode::Pan || pans(button) || self.press.is_some() =>
            {
                self.press = Some(Press {
                    start: screen,
                    last: screen,
                    moved: false,
                });
                self.dirty = true;
            }
            PointerEventKind::Move if self.press.is_some() => self.pan_to(screen),
            PointerEventKind::Up { .. } if self.press.is_some() => {
                if let Some(press) = self.press.take()
                    && !press.moved
                    && self.mode == Mode::Pan
                {
                    let comment = self.app.comment_mark_at(screen);
                    let site = comment.is_none().then(|| self.site_at(screen)).flatten();
                    self.set_active_site(site);
                    self.act(Action::FocusComment(comment));
                }
                self.dirty = true;
            }
            // A double click in pan mode would start editing text.
            PointerEventKind::Down { button, .. } if self.mode == Mode::Comment => {
                self.input(Event::Pointer(PointerInput {
                    kind: PointerEventKind::Down {
                        button,
                        click_count: 1,
                    },
                    screen,
                    modifiers,
                }));
            }
            PointerEventKind::Up { button, .. } => {
                self.input(Event::Pointer(PointerInput {
                    kind: PointerEventKind::Up {
                        button,
                        click_count: 1,
                    },
                    screen,
                    modifiers,
                }));
            }
            PointerEventKind::Down { .. } | PointerEventKind::Move | PointerEventKind::Leave => {
                self.input(Event::Pointer(PointerInput {
                    kind,
                    screen,
                    modifiers,
                }));
            }
        }
    }

    pub(super) fn pan_to(&mut self, screen: Vec2) {
        let Some(press) = self.press.as_mut() else {
            return;
        };
        press.moved |= screen.distance(press.start) > CLICK_SLOP;
        if !press.moved {
            return;
        }
        let delta = screen - press.last;
        press.last = screen;
        let camera = self.app.session().camera;
        self.act(Action::SetCamera(Camera::new(
            camera.pan + delta,
            camera.zoom,
        )));
    }

    /// A wheel or trackpad scroll. Held Cmd or Control zooms, as it does on
    /// the desktop; a browser reports a trackpad pinch that way too.
    pub fn wheel(&mut self, delta: Vec2, modifiers: Modifiers) {
        self.input(Event::Wheel(WheelInput { delta, modifiers }));
    }

    /// Two fingers on a touch screen: their midpoint is at `centre` and moved
    /// by `moved`, and they are `spread` times as far apart as they were.
    /// The canvas follows the fingers, zooming about their midpoint.
    pub fn touch_gesture(&mut self, centre: Vec2, moved: Vec2, spread: f32) {
        self.press = None;
        self.send(Event::Pointer(PointerInput {
            kind: PointerEventKind::Move,
            screen: centre,
            modifiers: Modifiers::default(),
        }));
        self.send(Event::Pinch {
            delta: spread - 1.0,
        });
        self.send(Event::Wheel(WheelInput {
            delta: moved,
            modifiers: Modifiers::default(),
        }));
        self.dirty = true;
    }

    /// A key went down or up. Returns whether the viewer used it, so the
    /// page can keep the browser from acting on it too.
    pub fn key(&mut self, input: KeyInput) -> bool {
        use specular_interact::Key;
        if self.policy() == Policy::Edit {
            return self.edit_key(input);
        }
        let shortcut = input.modifiers.meta || input.modifiers.control;
        // Undo would step back through the canvas, which a viewer has no
        // history of.
        if shortcut && matches!(input.key, Key::Char('z' | 'y')) {
            return true;
        }
        if self.app.comment_draft().is_some() {
            self.input(Event::Key(input));
            return true;
        }
        if !input.pressed {
            return false;
        }
        if input.key == Key::Escape {
            self.set_active_site(None);
        }
        let action = match input.key {
            Key::Escape => Action::Cancel,
            Key::Char('=' | '+') if shortcut => Action::ZoomIn,
            Key::Char('-') if shortcut => Action::ZoomOut,
            Key::Char('0') if shortcut => Action::ZoomReset,
            Key::Char('1') if input.modifiers.shift => Action::ZoomToFit,
            _ => return false,
        };
        self.act(action);
        true
    }

    /// Fits the whole canvas in the view.
    pub fn zoom_to_fit(&mut self) {
        self.act(Action::ZoomToFit);
    }

    /// Zooms one step in or out about the middle of the view, as the app's
    /// zoom menu does.
    pub fn zoom_step(&mut self, closer: bool) {
        self.act(if closer {
            Action::ZoomIn
        } else {
            Action::ZoomOut
        });
    }

    /// Zooms to 100% about the middle of the view.
    pub fn zoom_reset(&mut self) {
        self.act(Action::ZoomReset);
    }
}
