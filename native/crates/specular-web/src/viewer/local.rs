//! What the browser keeps for an edit link: the clipboard, and the tool
//! defaults the viewer's tools stamp on what they make.
//!
//! Copy and cut hand the page the text to write ([`Viewer::take_clipboard_writes`]),
//! the app's own clipboard format, so a copy on the desktop pastes in the
//! browser and back. A paste is the text the browser gives the page in a
//! `paste` event ([`Viewer::paste_text`]); the menu's Paste asks for it
//! ([`Viewer::take_clipboard_read`]) and is offered only where the page can
//! read the clipboard outside one. View and comment links neither copy nor
//! paste.

use serde_json::Value;
use specular_interact::{ClipboardContent, Event, ToolDefaults};

use super::Viewer;
use crate::Policy;

/// The clipboard as the page and the app pass it between them.
#[derive(Debug, Default)]
pub(super) struct Clipboard {
    /// Text the app copied, yet to be written.
    writes: Vec<String>,
    /// Whether the app asked for the clipboard since the page last looked.
    read_asked: bool,
    /// Whether the page can read the clipboard outside a `paste` event.
    readable: bool,
}

impl Viewer {
    /// The app copied `text`. Only an edit link writes the clipboard.
    pub(super) fn copied(&mut self, text: String) {
        if self.policy() == Policy::Edit {
            self.clipboard.writes.push(text);
        }
    }

    /// The app asked for the clipboard: the menu's Paste.
    pub(super) fn clipboard_asked(&mut self) {
        if self.policy() == Policy::Edit && self.clipboard.readable {
            self.clipboard.read_asked = true;
        }
    }

    /// The text copied since the last call, oldest first, for the page to
    /// write to the clipboard.
    pub fn take_clipboard_writes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.clipboard.writes)
    }

    /// Whether the app asked for the clipboard since the last call. The
    /// page reads it and answers with [`Viewer::paste_text`].
    pub fn take_clipboard_read(&mut self) -> bool {
        std::mem::take(&mut self.clipboard.read_asked)
    }

    /// Whether the page can read the clipboard outside a `paste` event,
    /// so the context menu can offer Paste.
    pub fn set_clipboard_readable(&mut self, readable: bool) {
        self.clipboard.readable = readable;
    }

    pub(super) fn clipboard_readable(&self) -> bool {
        self.clipboard.readable
    }

    /// The browser pasted `text`: it lands as it does on the desktop, the
    /// app's own copied entities as themselves. Only an edit link pastes.
    pub fn paste_text(&mut self, text: String) {
        if self.policy() != Policy::Edit {
            return;
        }
        self.input(Event::Clipboard(ClipboardContent {
            text: Some(text),
            image: None,
        }));
    }

    /// The tool defaults this browser saved, as JSON. A field it does not
    /// know keeps the app's default.
    pub fn set_tool_defaults(&mut self, json: &str) {
        let Ok(value) = serde_json::from_str::<Value>(json) else {
            return;
        };
        let defaults = ToolDefaults::from_json(&value);
        self.send(Event::ToolDefaultsLoaded(Box::new(defaults)));
    }

    pub(super) fn tool_defaults_changed(&mut self, defaults: &ToolDefaults) {
        self.tool_defaults_out = Some(defaults.to_json().to_string());
    }

    /// The tool defaults as JSON, when they changed since the last call,
    /// for the page to keep.
    pub fn take_tool_defaults(&mut self) -> Option<String> {
        self.tool_defaults_out.take()
    }
}
