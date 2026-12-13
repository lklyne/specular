//! The files the canvas shows in the browser (ADR 0065): the ones it was
//! published with, the ones dropped or pasted here, and the ones the live
//! canvas names a share server hash for, which the page fetches.
//!
//! A file the live canvas names a hash for is the bytes of that hash, even
//! when a published file of the same name is older. A file dropped here is
//! shown at once and handed to the page to upload; its hash then goes into
//! the live canvas, and the desktop writes the file into its space folder.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::sync::Arc;

use glam::Vec2;
use specular_core::PixelSize;
use specular_interact::{
    DroppedFile, Event, ImageKey, ImageNotice, NoteNotice, ShareEvent, dropped_size,
};

use super::{SvgJob, Upload, Viewer};
use crate::Policy;

/// The largest file the share server takes (`server/src/assets.ts`).
pub const MAX_UPLOAD_BYTES: usize = 25 * 1024 * 1024;

/// A file for the page to put on the share server, then answer with
/// [`Viewer::asset_uploaded`].
#[derive(Debug, Clone)]
pub struct AssetUpload {
    /// The path the canvas names it with.
    pub file: String,
    /// What it is served as.
    pub content_type: &'static str,
    /// Its bytes.
    pub bytes: Arc<[u8]>,
}

/// What the browser knows of files beyond the published ones.
#[derive(Debug, Default)]
pub(super) struct Transfers {
    /// Dropped files waiting for the app to name them, by the path the drop
    /// gave them.
    dropped: HashMap<String, Arc<[u8]>>,
    drops: u64,
    uploads: Vec<AssetUpload>,
    /// Hashes for the page to fetch, with the file each is for.
    fetches: Vec<(String, String)>,
    /// The files being fetched.
    fetching: HashSet<String>,
    /// The hash of the bytes held for each file that came by hash.
    held: HashMap<String, String>,
}

/// Where a file's bytes are.
enum Found {
    Here(Arc<[u8]>),
    Coming,
    Missing,
}

impl Viewer {
    /// Files dropped or pasted on the canvas at `screen`, or where a paste
    /// lands without one, by name. They land as on the desktop: images and
    /// markdown files become file entities, and their bytes go up to the
    /// share server. Returns the names of the files left out: of another
    /// kind, or larger than the server takes. Only an edit link on the live
    /// canvas takes any.
    pub fn drop_files(
        &mut self,
        files: Vec<(String, Vec<u8>)>,
        screen: Option<Vec2>,
    ) -> Vec<String> {
        if self.policy() != Policy::Edit {
            return files.into_iter().map(|(name, _)| name).collect();
        }
        let mut refused = Vec::new();
        let mut dropped = Vec::new();
        for (name, bytes) in files {
            self.transfers.drops += 1;
            let path = format!("drop-{}/{name}", self.transfers.drops);
            let file = DroppedFile {
                image_size: image_size(&bytes),
                path: path.clone(),
                space_path: None,
            };
            if bytes.len() > MAX_UPLOAD_BYTES || dropped_size(&file).is_none() {
                refused.push(name);
                continue;
            }
            self.transfers.dropped.insert(path, bytes.into());
            dropped.push(file);
        }
        if !dropped.is_empty() {
            self.input(Event::FilesDropped {
                files: dropped,
                screen,
            });
        }
        self.transfers.dropped.clear();
        refused
    }

    /// The app named the dropped file `from` as `file`: it is shown from
    /// here and goes up to the share server.
    pub(super) fn copy_asset(&mut self, from: &str, file: String) {
        if let Some(bytes) = self.transfers.dropped.get(from).cloned() {
            self.write_asset(file, bytes);
        }
    }

    /// The app wrote `bytes` as `file`.
    pub(super) fn write_asset(&mut self, file: String, bytes: Arc<[u8]>) {
        self.files.insert(file.clone(), Arc::clone(&bytes));
        self.transfers.uploads.push(AssetUpload {
            content_type: content_type(&file),
            file,
            bytes,
        });
    }

    /// The files to put on the share server since the last call.
    pub fn take_asset_uploads(&mut self) -> Vec<AssetUpload> {
        std::mem::take(&mut self.transfers.uploads)
    }

    /// The share server holds `file` under `hash`: the live canvas names
    /// it, so the desktop writes the file and other browsers load it.
    pub fn asset_uploaded(&mut self, file: String, hash: String) {
        self.transfers.held.insert(file.clone(), hash.clone());
        if self.policy() != Policy::Edit {
            return;
        }
        let canvas = self.app.space().active().id.clone();
        self.input(Event::Share(ShareEvent::AssetShared { canvas, file, hash }));
    }

    /// The hashes to fetch since the last call, each with its file. Each is
    /// answered with [`Viewer::asset_fetched`] or
    /// [`Viewer::asset_fetch_failed`].
    pub fn take_asset_fetches(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.transfers.fetches)
    }

    /// The bytes of `hash`, fetched for `file`.
    pub fn asset_fetched(&mut self, file: String, hash: String, bytes: Vec<u8>) {
        self.transfers.fetching.remove(&file);
        self.files.insert(file.clone(), bytes.into());
        self.transfers.held.insert(file, hash);
        self.answer_waiting();
    }

    /// `hash` could not be fetched for `file`: the published file is
    /// shown, if there is one.
    pub fn asset_fetch_failed(&mut self, file: String, hash: String) {
        self.transfers.fetching.remove(&file);
        self.transfers.held.insert(file, hash);
        self.answer_waiting();
    }

    /// Where `file`'s bytes are: fetched for the hash the live canvas names
    /// for it, else published or made here.
    fn find(&mut self, file: &str) -> Found {
        if let Some(hash) = self.app.document().asset(file)
            && self.transfers.held.get(file).map(String::as_str) != Some(hash)
        {
            if self.transfers.fetching.insert(file.to_owned()) {
                let fetch = (file.to_owned(), hash.to_owned());
                self.transfers.fetches.push(fetch);
            }
            return Found::Coming;
        }
        match self.files.get(file) {
            Some(bytes) => Found::Here(Arc::clone(bytes)),
            None if self.files_complete => Found::Missing,
            None => Found::Coming,
        }
    }

    /// What the browser answers a read of `file` with: the text the live
    /// canvas holds, which is newer than any file, then the file. `None`
    /// while the file may still arrive.
    pub(super) fn note_text(&mut self, file: &str) -> Option<NoteNotice> {
        if let Some(text) = self.app.document().note(file) {
            return Some(NoteNotice::Text(text.to_owned()));
        }
        match self.find(file) {
            Found::Here(bytes) => Some(NoteNotice::Text(
                String::from_utf8_lossy(&bytes).into_owned(),
            )),
            Found::Missing => Some(NoteNotice::Missing),
            Found::Coming => None,
        }
    }

    /// Answers `image` once its file arrives, an svg drawn at `size`
    /// logical pixels when the app asks for one. A browser draws svgs, with
    /// its own fonts, so they are handed to the page.
    pub(super) fn ask_image(&mut self, image: ImageKey, file: String, size: Option<PixelSize>) {
        let device = |logical: u32| ((logical as f32 * self.scale).ceil() as u32).max(1);
        let want = size.map(|size| PixelSize::new(device(size.width), device(size.height)));
        self.images_waiting
            .retain(|(waiting, ..)| *waiting != image);
        self.images_waiting.push((image, file, want));
        self.answer_waiting();
    }

    /// Answers the images and Documents asked for whose files have arrived,
    /// and, once every file has, the ones that are not there.
    pub(super) fn answer_waiting(&mut self) {
        let mut events: Vec<Event> = Vec::new();
        for file in std::mem::take(&mut self.notes_waiting) {
            match self.note_text(&file) {
                Some(notice) => events.push(Event::Note { file, notice }),
                None => self.notes_waiting.push(file),
            }
        }
        for (image, file, want) in std::mem::take(&mut self.images_waiting) {
            let notice = match self.find(&file) {
                Found::Here(_) if is_svg(&file) => {
                    self.svg_jobs.retain(|job| job.image != image);
                    self.svg_jobs.push(SvgJob { image, file, want });
                    self.svgs_drawing.insert(image);
                    continue;
                }
                Found::Here(bytes) => match decode(&bytes) {
                    Some((size, rgba)) => {
                        self.uploads.push(Upload::Image {
                            key: image,
                            size,
                            rgba,
                        });
                        ImageNotice::Ready {
                            width: size.width,
                            height: size.height,
                        }
                    }
                    None => ImageNotice::Failed,
                },
                Found::Missing => ImageNotice::Missing,
                Found::Coming => {
                    self.images_waiting.push((image, file, want));
                    continue;
                }
            };
            events.push(Event::Image { image, notice });
        }
        for event in events {
            self.send(event);
        }
    }

    /// The bytes of the file the page fetched or made for `file`, for an
    /// svg it draws.
    pub fn file_bytes(&self, file: &str) -> Option<&[u8]> {
        self.files.get(file).map(|bytes| &bytes[..])
    }
}

/// An image's width and height from its header, when it is one this build
/// decodes.
fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format();
    reader.ok()?.into_dimensions().ok()
}

/// What the share server serves `file` as (`server/src/assets.ts`).
fn content_type(file: &str) -> &'static str {
    let extension = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "md" => "text/markdown",
        _ => "application/octet-stream",
    }
}

/// Whether the file at `path` is an svg.
fn is_svg(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("svg"))
}

/// An image file's first frame as straight-alpha RGBA.
pub(super) fn decode(bytes: &[u8]) -> Option<(PixelSize, Vec<u8>)> {
    let decoded = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = PixelSize::new(decoded.width(), decoded.height());
    Some((size, decoded.into_raw()))
}
