//! The web viewer (ADR 0049, 0065): a shared canvas drawn in a browser by
//! the same crates that draw it on the desktop, viewed, commented on or
//! edited as its link allows.
//!
//! ```text
//! browser input --> Viewer (App + update) --> Scene --> Compositor (WebGPU or WebGL2)
//!                     |  ^
//!     uploads, new    |  |  snapshots, published files,
//!     comments        v  |  the server's comments
//!                 the web page (web/)
//! ```
//!
//! [`Viewer`] is the part that decides: what input reaches the app, what a
//! published bundle answers for a page, an image or a Document, and which
//! changes a viewer may keep. It has no GPU, so it is tested natively. The
//! `web` module (wasm32 only) owns the canvas element and the compositor and
//! is what JavaScript calls.

mod access;
mod bundle;
mod keys;
mod viewer;
#[cfg(target_arch = "wasm32")]
mod web;

pub use access::{Access, Policy};
pub use bundle::{FORMAT, Manifest, Snapshot};
pub use keys::{control_as_command, key_input};
pub use viewer::{
    AssetUpload, GuestChange, MAX_UPLOAD_BYTES, Mode, SiteFrame, SvgJob, Upload, Viewer,
    ViewerError,
};
