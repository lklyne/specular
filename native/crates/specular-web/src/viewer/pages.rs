//! What a page entity is in a browser: its published snapshot, handed to
//! the renderer as the page's only frame, and the svgs the page draws.

use specular_core::{CpuFrame, CssSize, PageId, PixelSize};
use specular_doc::EntityId;
use specular_interact::{Event, ImageKey, ImageNotice, PageNotice};

use super::files::decode;
use super::{Upload, Viewer};

/// An svg for the page to draw: the file `file`, into `want` pixels or, when
/// there is no `want`, at its own size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgJob {
    /// The texture's key.
    pub image: ImageKey,
    /// The path the canvas writes it with.
    pub file: String,
    /// The device pixels to fill, keeping its proportions.
    pub want: Option<PixelSize>,
}

/// A page the app asked to host.
#[derive(Debug, Clone, Copy)]
pub(super) struct Host {
    pub(super) page: PageId,
    pub(super) viewport: CssSize,
}

impl Viewer {
    /// A page's snapshot arrived: the PNG it was published with.
    pub fn add_snapshot(&mut self, page: &str, png: Vec<u8>) {
        let page = EntityId::new(page);
        self.snapshots.insert(page.clone(), png.into());
        if let Some(host) = self.hosts.get(&page).copied() {
            self.show_snapshot(&page, host);
        }
    }

    /// The svgs the page has to draw since the last call. Each is answered
    /// with [`Viewer::svg_drawn`] or [`Viewer::svg_failed`].
    pub fn take_svg_jobs(&mut self) -> Vec<SvgJob> {
        std::mem::take(&mut self.svg_jobs)
    }

    /// The page drew the svg `image` into `size` pixels of straight-alpha
    /// RGBA. `intrinsic` is the size its own `width`, `height` and `viewBox`
    /// give it.
    pub fn svg_drawn(
        &mut self,
        image: ImageKey,
        intrinsic: PixelSize,
        size: PixelSize,
        rgba: Vec<u8>,
    ) {
        if !self.svgs_drawing.remove(&image) {
            return;
        }
        self.uploads.push(Upload::Image {
            key: image,
            size,
            rgba,
        });
        self.send(Event::Image {
            image,
            notice: ImageNotice::Ready {
                width: intrinsic.width,
                height: intrinsic.height,
            },
        });
    }

    /// The page could not draw the svg `image`.
    pub fn svg_failed(&mut self, image: ImageKey) {
        if self.svgs_drawing.remove(&image) {
            self.send(Event::Image {
                image,
                notice: ImageNotice::Failed,
            });
        }
    }

    /// A page entity's host: its snapshot, when there is one.
    pub(super) fn create_host(&mut self, page: EntityId, viewport: CssSize) {
        let host = Host {
            page: PageId(self.next_page),
            viewport,
        };
        self.next_page += 1;
        if self.snapshots.contains_key(&page) {
            self.show_snapshot(&page, host);
        }
        let live = self.site_file(&page).is_some();
        self.hosts.insert(page.clone(), host);
        if live {
            self.site_loaded(page);
        }
    }

    pub(super) fn resize_host(&mut self, page: &EntityId, viewport: CssSize) {
        if let Some(host) = self.hosts.get_mut(page) {
            host.viewport = viewport;
            let host = *host;
            if self.snapshots.contains_key(page) {
                self.show_snapshot(page, host);
            }
        }
    }

    /// Hands the renderer `page`'s snapshot as its frame and tells the app
    /// the page has loaded.
    pub(super) fn show_snapshot(&mut self, page: &EntityId, host: Host) {
        let Some((size, rgba)) = self.snapshots.get(page).and_then(|png| decode(png)) else {
            return;
        };
        self.uploads.push(Upload::PageFrame {
            page: host.page,
            viewport: host.viewport,
            frame: CpuFrame {
                size,
                stride: size.width * 4,
                bgra: premultiplied_bgra(&rgba),
                dirty: Vec::new(),
            },
        });
        self.send(Event::Page {
            page: page.clone(),
            notice: PageNotice::Loaded { http_status: 200 },
        });
    }

    /// Which renderer page shows each page entity.
    pub fn page_of(&self, entity: &EntityId) -> Option<PageId> {
        self.hosts.get(entity).map(|host| host.page)
    }
}

/// Straight RGBA as the premultiplied BGRA a page frame is.
fn premultiplied_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for texel in rgba.as_chunks::<4>().0 {
        let alpha = u16::from(texel[3]);
        let times = |channel: u8| ((u16::from(channel) * alpha + 127) / 255) as u8;
        out.extend_from_slice(&[times(texel[2]), times(texel[1]), times(texel[0]), texel[3]]);
    }
    out
}
