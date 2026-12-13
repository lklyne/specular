//! Pages' half of [`WebViewer`]: snapshots, the live sites framed over
//! the canvas, and the svgs the page draws for the viewer.

use js_sys::Uint8Array;
use specular_core::PixelSize;
use specular_interact::ImageKey;
use wasm_bindgen::prelude::*;

use super::WebViewer;

#[wasm_bindgen]
impl WebViewer {
    /// A page's snapshot PNG.
    pub fn add_snapshot(&mut self, page: &str, png: &Uint8Array) {
        self.viewer.add_snapshot(page, png.to_vec());
    }

    /// The paths of the files published as live sites: the manifest's
    /// `sites`.
    pub fn set_sites(&mut self, paths: Vec<String>) {
        self.viewer.set_sites(paths);
    }

    /// Where to frame each live HTML page, back to front, as `{ page, file,
    /// x, y, width, height, scale, visible, active }`: an element `width`
    /// by `height` CSS pixels, scaled by `scale` about its top-left corner,
    /// which sits at (`x`, `y`) in the canvas element. See
    /// [`SiteFrame`](crate::SiteFrame).
    pub fn site_frames(&self) -> js_sys::Array {
        (self.viewer.site_frames().into_iter())
            .map(|frame| {
                let object = js_sys::Object::new();
                let set = |key: &str, value: JsValue| {
                    let _ = js_sys::Reflect::set(&object, &key.into(), &value);
                };
                set("page", frame.page.as_str().into());
                set("file", frame.file.into());
                set("x", frame.origin.x.into());
                set("y", frame.origin.y.into());
                set("width", frame.viewport.width.into());
                set("height", frame.viewport.height.into());
                set("scale", frame.scale.into());
                set("visible", frame.visible.into());
                set("active", frame.active.into());
                object
            })
            .collect()
    }

    /// The svgs to draw since the last call, as `{ image, file, width,
    /// height }`: `image` is answered to [`WebViewer::svg_drawn`], and the
    /// width and height in device pixels are absent for the svg's own size.
    pub fn take_svg_jobs(&mut self) -> js_sys::Array {
        (self.viewer.take_svg_jobs().into_iter())
            .map(|job| {
                let object = js_sys::Object::new();
                let set = |key: &str, value: JsValue| {
                    let _ = js_sys::Reflect::set(&object, &key.into(), &value);
                };
                set("image", JsValue::from(job.image.0));
                set("file", job.file.into());
                if let Some(want) = job.want {
                    set("width", want.width.into());
                    set("height", want.height.into());
                }
                object
            })
            .collect()
    }

    /// The svg `image` drawn into `width` by `height` pixels of RGBA, at
    /// its own size `intrinsic_width` by `intrinsic_height`.
    pub fn svg_drawn(
        &mut self,
        image: u64,
        intrinsic_width: u32,
        intrinsic_height: u32,
        width: u32,
        height: u32,
        rgba: &Uint8Array,
    ) {
        self.viewer.svg_drawn(
            ImageKey(image),
            PixelSize::new(intrinsic_width, intrinsic_height),
            PixelSize::new(width, height),
            rgba.to_vec(),
        );
    }

    /// The svg `image` could not be drawn.
    pub fn svg_failed(&mut self, image: u64) {
        self.viewer.svg_failed(ImageKey(image));
    }
}
