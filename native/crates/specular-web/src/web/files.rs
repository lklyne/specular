//! Dropped files and files fetched by hash, the page's half (see the
//! viewer's `files` module).

use glam::Vec2;
use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;

use super::WebViewer;

#[wasm_bindgen]
impl WebViewer {
    /// Files dropped or pasted, `names[i]` holding `contents[i]`, at (`x`,
    /// `y`) in the canvas element or, without a point, where a paste lands.
    /// Returns the names of the files left out.
    pub fn drop_files(
        &mut self,
        names: Vec<String>,
        contents: Vec<Uint8Array>,
        x: Option<f32>,
        y: Option<f32>,
    ) -> Vec<String> {
        let files = (names.into_iter())
            .zip(contents.into_iter().map(|bytes| bytes.to_vec()))
            .collect();
        let screen = x.zip(y).map(|(x, y)| Vec2::new(x, y));
        self.viewer.drop_files(files, screen)
    }

    /// The files to upload since the last call, as `{ file, type, bytes }`;
    /// each is answered with `asset_uploaded` and the hash.
    pub fn take_asset_uploads(&mut self) -> js_sys::Array {
        (self.viewer.take_asset_uploads().into_iter())
            .map(|upload| {
                let object = js_sys::Object::new();
                let set = |key: &str, value: JsValue| {
                    let _ = js_sys::Reflect::set(&object, &key.into(), &value);
                };
                set("file", upload.file.into());
                set("type", upload.content_type.into());
                set("bytes", Uint8Array::from(&upload.bytes[..]).into());
                object
            })
            .collect()
    }

    /// The share server holds `file` under `hash`.
    pub fn asset_uploaded(&mut self, file: String, hash: String) {
        self.viewer.asset_uploaded(file, hash);
    }

    /// The hashes to fetch since the last call, as `{ file, hash }`; each is
    /// answered with `asset_fetched` or `asset_fetch_failed`.
    pub fn take_asset_fetches(&mut self) -> js_sys::Array {
        (self.viewer.take_asset_fetches().into_iter())
            .map(|(file, hash)| {
                let object = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&object, &"file".into(), &file.into());
                let _ = js_sys::Reflect::set(&object, &"hash".into(), &hash.into());
                object
            })
            .collect()
    }

    /// The bytes of `hash`, fetched for `file`.
    pub fn asset_fetched(&mut self, file: String, hash: String, bytes: &Uint8Array) {
        self.viewer.asset_fetched(file, hash, bytes.to_vec());
    }

    /// `hash` could not be fetched for `file`.
    pub fn asset_fetch_failed(&mut self, file: String, hash: String) {
        self.viewer.asset_fetch_failed(file, hash);
    }

    /// The bytes the canvas shows for `file`, for an svg the page draws.
    pub fn file_bytes(&self, file: &str) -> Option<Uint8Array> {
        self.viewer.file_bytes(file).map(Uint8Array::from)
    }

    /// The largest file the share server takes, in bytes.
    #[expect(
        clippy::unused_self,
        reason = "the page asks its viewer, which is all it holds"
    )]
    pub fn max_upload_bytes(&self) -> f64 {
        crate::MAX_UPLOAD_BYTES as f64
    }
}
