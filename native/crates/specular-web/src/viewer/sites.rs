//! Live HTML pages: which page entities frame their published site, where
//! each frame sits over the canvas, and which one takes the pointer.

use glam::Vec2;
use specular_core::{CssSize, Rect};
use specular_doc::{EntityId, Kind};
use specular_interact::{Event, PageNotice};

use super::Viewer;
use crate::Policy;

/// Where the page frames a live HTML page over the canvas: an element laid
/// out at `viewport` CSS pixels, scaled by `scale` about its top-left
/// corner, which sits at `origin`.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteFrame {
    /// The page entity.
    pub page: EntityId,
    /// Its HTML file, by the path the site serves it at.
    pub file: String,
    /// The top-left corner, in logical pixels from the canvas element's.
    pub origin: Vec2,
    /// The CSS size the page is laid out at.
    pub viewport: CssSize,
    /// Logical pixels on screen to one of the page's CSS pixels.
    pub scale: f32,
    /// Whether any of it is in view.
    pub visible: bool,
    /// Whether it takes the pointer: it was clicked, and nothing else since.
    pub active: bool,
}

impl Viewer {
    /// The files published as live sites, by their paths. An HTML file
    /// among them is framed live rather than drawn.
    pub fn set_sites(&mut self, paths: impl IntoIterator<Item = String>) {
        self.sites = paths.into_iter().collect();
        let live: Vec<EntityId> = (self.hosts.keys())
            .filter(|page| self.site_file(page).is_some())
            .cloned()
            .collect();
        for page in live {
            self.site_loaded(page);
        }
    }

    /// Where each live HTML page is framed, back to front.
    pub fn site_frames(&self) -> Vec<SiteFrame> {
        let camera = self.app.session().camera;
        // To edit, a page entered as on the desktop takes the pointer.
        let entered = (self.policy() == Policy::Edit)
            .then(|| self.app.session().focus.page())
            .flatten();
        (self.app.document().entities())
            .filter_map(|entity| {
                let file = self.site_file(&entity.id)?;
                let placement = self.app.page_placement(&entity.id)?;
                let rect = Rect::new(
                    placement.rect.x as f32,
                    placement.rect.y as f32,
                    placement.rect.width as f32,
                    placement.rect.height as f32,
                );
                let viewport = placement.viewport;
                Some(SiteFrame {
                    page: entity.id.clone(),
                    file: file.to_owned(),
                    origin: camera.world_to_screen(Vec2::new(rect.x, rect.y)),
                    viewport,
                    scale: rect.width * camera.zoom / viewport.width.max(1) as f32,
                    visible: self
                        .viewport
                        .is_some_and(|view| camera.is_visible(rect, view)),
                    active: self.active_site.as_ref() == Some(&entity.id)
                        || entered.is_some_and(|page| *page == entity.id),
                })
            })
            .collect()
    }

    /// The site file the page entity `page` frames, when it is one.
    pub(super) fn site_file(&self, page: &EntityId) -> Option<&str> {
        match &self.app.document().entity(page)?.kind {
            Kind::File(file) if file.is_html() && self.sites.contains(&file.file) => {
                Some(file.file.as_str())
            }
            _ => None,
        }
    }

    /// The live site under `screen`, frontmost first.
    pub(super) fn site_at(&self, screen: Vec2) -> Option<EntityId> {
        (self.site_frames().into_iter().rev())
            .find(|frame| {
                let size = Vec2::new(frame.viewport.width as f32, frame.viewport.height as f32);
                let inside = (screen - frame.origin) / frame.scale;
                inside.cmpge(Vec2::ZERO).all() && inside.cmplt(size).all()
            })
            .map(|frame| frame.page)
    }

    pub(super) fn set_active_site(&mut self, site: Option<EntityId>) {
        if self.active_site != site {
            self.active_site = site;
            self.dirty = true;
        }
    }

    /// A live site needs no snapshot: the app is told it has loaded, so it
    /// draws the page as one with nothing to wait for.
    pub(super) fn site_loaded(&mut self, page: EntityId) {
        self.send(Event::Page {
            page,
            notice: PageNotice::Loaded { http_status: 200 },
        });
    }
}
