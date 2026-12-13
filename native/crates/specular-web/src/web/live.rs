//! The live room's half of [`WebViewer`]: its updates and presence in,
//! this viewer's out (see the viewer's `live` module).

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;

use super::WebViewer;

#[wasm_bindgen]
impl WebViewer {
    /// The live room's whole state: the first frame of a connection.
    pub fn live_state(&mut self, state: &Uint8Array) {
        self.viewer.live_state(state.to_vec());
    }

    /// One update from the live room.
    pub fn live_update(&mut self, update: &Uint8Array) {
        self.viewer.live_update(update.to_vec());
    }

    /// What this viewer changed since the last call, for the page to send
    /// to the live room as update frames, oldest first.
    pub fn take_live_updates(&mut self) -> js_sys::Array {
        (self.viewer.take_live_updates().iter())
            .map(|update| JsValue::from(Uint8Array::from(update.as_slice())))
            .collect()
    }

    /// Where the pointer is, as the JSON payload of a presence frame, when
    /// the room has yet to hear it; `undefined` otherwise.
    pub fn take_presence(&mut self) -> Option<String> {
        self.viewer.take_presence()
    }

    /// A presence frame's payload from the live room.
    pub fn live_presence(&mut self, payload: &Uint8Array) {
        self.viewer.live_presence(&payload.to_vec());
    }

    /// The live room's socket closed.
    pub fn live_dropped(&mut self) {
        self.viewer.live_dropped();
    }

    /// The name this viewer's pointer goes by in the live room.
    pub fn set_presence_name(&mut self, name: &str) {
        self.viewer.set_presence_name(name);
    }

    /// The room will not have this link again: the viewer only looks.
    pub fn link_ended(&mut self) {
        self.viewer.link_ended();
    }

    /// Whether the canvas shown is the live one.
    pub fn is_live(&self) -> bool {
        self.viewer.is_live()
    }
}
