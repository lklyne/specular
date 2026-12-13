//! The page snapshots a publish carries, which the web viewer draws in the
//! pages' place.
//!
//! ```text
//! Share -> wake each shrunk or stopped page at full scale
//!       -> one page a turn: once it has painted again (or the wait ran out),
//!          draw it from the compositor's frame, put it back, hand it over
//! ```
//!
//! The level-of-detail policy shrinks small pages and stops pages out of
//! view, so their held frames are low-resolution or stale. Each such page is
//! woken at the window's scale and drawn after its next frame. HTML files
//! are pages too, but the viewer runs them live as sites, so they get none.

use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use specular_core::PageId;
use specular_doc::{EntityId, Kind};
use specular_interact::App;

use super::runtime::{Runtime, ShellWindow};
use crate::share::publish::PageShot;

/// How long a woken page has to paint before it is drawn from what the
/// compositor holds.
const WAKE_WAIT: Duration = Duration::from_secs(2);

/// The pages still to draw for one publish.
#[derive(Debug)]
pub(crate) struct Snapshots {
    pages: VecDeque<EntityId>,
    send: Sender<Option<PageShot>>,
    /// The pages woken or grown for their snapshot, not yet put back.
    woken: Vec<EntityId>,
    /// The woken pages that have not painted since.
    owed: HashSet<PageId>,
    until: Instant,
}

impl<W: ShellWindow> Runtime<W> {
    /// Queues `pages` to be drawn for a publish, waking the ones the
    /// level-of-detail policy has shrunk or stopped.
    pub(super) fn start_snapshots(&mut self, pages: Vec<EntityId>, send: Sender<Option<PageShot>>) {
        let window_scale = self.gpu.as_ref().map_or(1.0, W::scale_factor);
        let mut woken = Vec::new();
        let mut owed = HashSet::new();
        for entity in &pages {
            let Some(host) = self.hosts.get(entity) else {
                continue;
            };
            if host.lod.painting() && host.lod.texture().factor() >= 1.0 {
                continue;
            }
            let results = [
                self.source.set_texture_scale(host.page, window_scale),
                self.source.set_painting(host.page, true),
            ];
            for error in results.into_iter().filter_map(Result::err) {
                tracing::warn!("{error}");
            }
            owed.insert(host.page);
            woken.push(entity.clone());
        }
        self.shares.snapshots.push(Snapshots {
            pages: pages.into(),
            send,
            woken,
            owed,
            until: Instant::now() + WAKE_WAIT,
        });
    }

    /// `page` painted: a snapshot waiting on it may be drawn.
    pub(super) fn snapshot_page_painted(&mut self, page: PageId) {
        for snapshots in &mut self.shares.snapshots {
            snapshots.owed.remove(&page);
        }
    }

    /// Draws the next page snapshot a publish waits for, one a turn.
    pub(super) fn snapshot_one(&mut self) {
        let Some(snapshots) = self.shares.snapshots.first() else {
            return;
        };
        let Some(page) = snapshots.pages.front().cloned() else {
            self.end_snapshots();
            return;
        };
        let owed = (self.hosts.get(&page)).is_some_and(|host| snapshots.owed.contains(&host.page));
        if owed && Instant::now() < snapshots.until {
            return;
        }
        let shot = self.page_snapshot(&page);
        let Some(snapshots) = self.shares.snapshots.first_mut() else {
            return;
        };
        snapshots.pages.pop_front();
        let woken = (snapshots.woken.iter()).position(|woken| *woken == page);
        if let Some(woken) = woken {
            snapshots.woken.swap_remove(woken);
        }
        // A publish that has ended needs no more.
        let ended = snapshots.send.send(shot).is_err() || snapshots.pages.is_empty();
        if woken.is_some() {
            self.put_back(std::slice::from_ref(&page));
        }
        if ended {
            self.end_snapshots();
        }
    }

    /// Drops the first publish's queue, putting back any page still woken.
    fn end_snapshots(&mut self) {
        if !self.shares.snapshots.is_empty() {
            let snapshots = self.shares.snapshots.remove(0);
            self.put_back(&snapshots.woken);
        }
    }

    /// Puts pages woken for their snapshot back at what the level-of-detail
    /// policy has them at.
    fn put_back(&mut self, pages: &[EntityId]) {
        let window_scale = self.gpu.as_ref().map_or(1.0, W::scale_factor);
        for entity in pages {
            let Some(host) = self.hosts.get(entity) else {
                continue;
            };
            let scale = window_scale * host.lod.texture().factor();
            let results = [
                self.source.set_texture_scale(host.page, scale),
                self.source.set_painting(host.page, host.lod.painting()),
            ];
            for error in results.into_iter().filter_map(Result::err) {
                tracing::warn!("{error}");
            }
        }
    }
}

/// Whether a publish snapshots the node `id`: link pages do; HTML files are
/// left to the viewer, which runs them.
pub(super) fn is_link_page(app: &App, id: &EntityId) -> bool {
    (app.document().entity(id)).is_some_and(|entity| matches!(entity.kind, Kind::Page(_)))
}

#[cfg(test)]
mod tests {
    use specular_doc::{Entity, EntityId, FileRef, Kind, Rect};
    use specular_testkit::{TestApp, page};

    use super::is_link_page;

    #[test]
    fn a_share_snapshots_link_pages_and_leaves_html_files_live() {
        let html = FileRef {
            file: "h1.html".to_owned(),
            ..FileRef::default()
        };
        let test = TestApp::with_entities([
            page("p1", Rect::new(0.0, 0.0, 400.0, 300.0)),
            Entity::new("h1", Rect::new(500.0, 0.0, 400.0, 300.0), Kind::File(html)),
        ]);
        let snapshotted: Vec<EntityId> = (test.app().pages())
            .map(|(id, _)| id.clone())
            .filter(|id| is_link_page(test.app(), id))
            .collect();
        assert_eq!(snapshotted, [EntityId::new("p1")]);
    }
}
