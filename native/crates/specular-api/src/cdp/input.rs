//! Reading the `Input` domain: which messages a page reacts to, where, and
//! which of them begin a gesture.

use glam::DVec2;
use serde_json::Value;
use specular_interact::AgentInput;

/// How long a client's input must stop for, in milliseconds, before its
/// next input begins a gesture wherever it points.
pub const PAUSE_MS: u64 = 250;
/// The distance in CSS pixels under which a point is where the client last
/// pointed.
const NEGLIGIBLE_PX: f64 = 2.0;

/// One `Input.*` message as the hold reads it. Points are in the CSS pixels
/// of the session it was sent on: the page's viewport, or a frame's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Input {
    /// A mouse move. `buttons` when it says a button is down through it.
    MouseMove { at: DVec2, buttons: bool },
    /// A mouse button going down.
    MousePress { at: DVec2 },
    /// A mouse button coming up.
    MouseRelease { at: DVec2 },
    /// The first finger of a touch.
    TouchStart { at: DVec2 },
    /// A finger moving.
    TouchMove { at: DVec2 },
    /// The touch ending or cancelled.
    TouchEnd,
    /// A key going down or text going in: what types into the focused
    /// element.
    Key,
    /// Any other input: a key coming up, a key's character, the wheel. It
    /// aims at nothing the cursor could show.
    Other,
}

impl Input {
    /// Whether it is mouse or touch input, which moves the page's one
    /// pointer.
    pub(super) const fn is_pointer(self) -> bool {
        match self {
            Self::MouseMove { .. }
            | Self::MousePress { .. }
            | Self::MouseRelease { .. }
            | Self::TouchStart { .. }
            | Self::TouchMove { .. }
            | Self::TouchEnd => true,
            Self::Key | Self::Other => false,
        }
    }
}

/// The input `method` with `params` makes, or `None` for a message outside
/// the `Input` domain.
pub(super) fn read(method: &str, params: &Value) -> Option<Input> {
    let domain_method = method.strip_prefix("Input.")?;
    let kind = params["type"].as_str().unwrap_or_default();
    let input = match (domain_method, kind) {
        ("dispatchMouseEvent", "mouseMoved") => point(params).map_or(Input::Other, |at| {
            let buttons = params["buttons"].as_i64().is_some_and(|held| held != 0);
            Input::MouseMove { at, buttons }
        }),
        ("dispatchMouseEvent", "mousePressed") => {
            point(params).map_or(Input::Other, |at| Input::MousePress { at })
        }
        ("dispatchMouseEvent", "mouseReleased") => {
            point(params).map_or(Input::Other, |at| Input::MouseRelease { at })
        }
        ("dispatchTouchEvent", "touchStart") => {
            first_touch(params).map_or(Input::Other, |at| Input::TouchStart { at })
        }
        ("dispatchTouchEvent", "touchMove") => {
            first_touch(params).map_or(Input::Other, |at| Input::TouchMove { at })
        }
        ("dispatchTouchEvent", "touchEnd" | "touchCancel") => Input::TouchEnd,
        ("dispatchKeyEvent", "keyDown" | "rawKeyDown")
        | ("insertText" | "imeSetComposition", _) => Input::Key,
        _ => Input::Other,
    };
    Some(input)
}

fn point(params: &Value) -> Option<DVec2> {
    Some(DVec2::new(params["x"].as_f64()?, params["y"].as_f64()?))
}

fn first_touch(params: &Value) -> Option<DVec2> {
    point(params["touchPoints"].as_array()?.first()?)
}

/// What one client's input has done lately.
#[derive(Debug, Default)]
pub(super) struct Gesture {
    /// When its last input arrived.
    last_ms: Option<u64>,
    /// Where its last pointer input went, and on which session.
    point: Option<(Option<String>, DVec2)>,
    /// Whether a mouse button or a finger is down.
    down: bool,
}

impl Gesture {
    /// Notes an input arriving at `now_ms`. Returns whether it comes after
    /// a pause.
    pub(super) fn arrive(&mut self, now_ms: u64) -> bool {
        let paused = (self.last_ms).is_none_or(|last| now_ms.saturating_sub(last) >= PAUSE_MS);
        self.last_ms = Some(now_ms);
        paused
    }

    /// When the client's last input arrived or went on.
    pub(super) const fn last_ms(&self) -> Option<u64> {
        self.last_ms
    }

    /// Notes a held input going on to the page at `now_ms`. A client waits
    /// for each answer before it sends its next input, so the time the
    /// input was held is not a pause of the client's own.
    pub(super) const fn sent(&mut self, now_ms: u64) {
        self.last_ms = Some(now_ms);
    }

    fn moved(&self, session: Option<&str>, at: DVec2) -> bool {
        self.point.as_ref().is_none_or(|(on, last)| {
            on.as_deref() != session || (*last - at).length() > NEGLIGIBLE_PX
        })
    }

    /// The gesture `input` begins, with its point for a pointer, or `None`
    /// when it carries on the one under way.
    pub(super) fn begins(
        &self,
        input: Input,
        paused: bool,
        session: Option<&str>,
    ) -> Option<(AgentInput, Option<DVec2>)> {
        let fresh = |at| !self.down && (paused || self.moved(session, at));
        match input {
            Input::MouseMove { at, buttons: false }
            | Input::MousePress { at }
            | Input::TouchStart { at }
                if fresh(at) =>
            {
                Some((AgentInput::Press, Some(at)))
            }
            Input::Key if paused => Some((AgentInput::Key, None)),
            Input::MouseMove { .. }
            | Input::MousePress { .. }
            | Input::MouseRelease { .. }
            | Input::TouchStart { .. }
            | Input::TouchMove { .. }
            | Input::TouchEnd
            | Input::Key
            | Input::Other => None,
        }
    }

    /// Notes `input` sent on to the page on `session`. Returns the point
    /// the cursor follows to, when the input moved the pointer.
    pub(super) fn forwarded(
        &mut self,
        input: Input,
        session: Option<&str>,
    ) -> Option<(AgentInput, DVec2)> {
        let dragging = |down: bool| {
            if down {
                AgentInput::Drag
            } else {
                AgentInput::Press
            }
        };
        let (at, kind) = match input {
            Input::MouseMove { at, buttons } => (at, dragging(self.down || buttons)),
            Input::MousePress { at } | Input::TouchStart { at } => {
                self.down = true;
                (at, AgentInput::Press)
            }
            Input::TouchMove { at } => (at, AgentInput::Drag),
            Input::MouseRelease { at } => {
                let kind = dragging(self.down);
                self.down = false;
                (at, kind)
            }
            Input::TouchEnd => {
                self.down = false;
                return None;
            }
            Input::Key | Input::Other => return None,
        };
        let moved = self.moved(session, at);
        self.point = Some((session.map(str::to_owned), at));
        moved.then_some((kind, at))
    }
}
