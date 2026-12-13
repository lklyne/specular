//! Comments' half of [`WebViewer`]: the server's in, the ones made here
//! out, and the focus, all as JSON.

use specular_doc::AnnotationId;
use wasm_bindgen::prelude::*;

use super::{WebViewer, error};

#[wasm_bindgen]
impl WebViewer {
    /// The server's comments, as a JSON array of `.canvas` annotations.
    pub fn set_comments(&mut self, json: &str) -> Result<(), JsValue> {
        let comments = serde_json::from_str(json).map_err(error)?;
        self.viewer.set_comments(comments);
        Ok(())
    }

    /// The comments made here since the last call, as a JSON array, for the
    /// page to send.
    pub fn take_new_comments(&mut self) -> Result<String, JsValue> {
        serde_json::to_string(&self.viewer.take_new_comments()).map_err(error)
    }

    /// Every comment on the canvas as it is drawn, as a JSON array of
    /// `.canvas` annotations: the published ones, the server's and the ones
    /// made here.
    pub fn comments(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.viewer.app().document().annotations()).map_err(error)
    }

    /// The id of the comment that has the focus.
    pub fn focused_comment(&self) -> Option<String> {
        self.viewer
            .focused_comment()
            .map(|id| id.as_str().to_owned())
    }

    /// Gives a comment the focus, or with no id takes it away.
    pub fn focus_comment(&mut self, id: Option<String>) {
        self.viewer.focus_comment(id.map(AnnotationId::new));
    }

    /// Brings a comment into view and gives it the focus.
    pub fn reveal_comment(&mut self, id: String) {
        self.viewer.reveal_comment(AnnotationId::new(id));
    }
}
