//! The clipboard's and the tool defaults' half of [`WebViewer`]: what the
//! page writes, reads and keeps for an edit link (see the viewer's `local`
//! module).

use wasm_bindgen::prelude::*;

use super::WebViewer;

#[wasm_bindgen]
impl WebViewer {
    /// The text copied since the last call, oldest first, for the page to
    /// write to the clipboard.
    pub fn take_clipboard_writes(&mut self) -> Vec<String> {
        self.viewer.take_clipboard_writes()
    }

    /// Whether the app asked for the clipboard since the last call: the
    /// page reads it and answers with `paste_text`.
    pub fn take_clipboard_read(&mut self) -> bool {
        self.viewer.take_clipboard_read()
    }

    /// Whether the page can read the clipboard outside a `paste` event, so
    /// the context menu offers Paste.
    pub fn set_clipboard_readable(&mut self, readable: bool) {
        self.viewer.set_clipboard_readable(readable);
    }

    /// The browser pasted `text`.
    pub fn paste_text(&mut self, text: String) {
        self.viewer.paste_text(text);
    }

    /// The tool defaults this browser kept, as JSON.
    pub fn set_tool_defaults(&mut self, json: &str) {
        self.viewer.set_tool_defaults(json);
    }

    /// The tool defaults as JSON, when they changed since the last call.
    pub fn take_tool_defaults(&mut self) -> Option<String> {
        self.viewer.take_tool_defaults()
    }
}
