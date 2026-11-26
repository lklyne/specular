//! The pictures of a canvas's link pages that a share carries, which the
//! web viewer draws in the pages' place.
//!
//! ```text
//! Share -> wake each page at full scale -> Page.captureScreenshot on its devtools channel
//!       <- each answer, or the wait running out -> put the pages back -> publish thread
//! ```
//!
//! Each page renders afresh at its own viewport and the window's scale, so
//! a page the level-of-detail policy has shrunk or stopped is pictured
//! whole. An HTML file is a page too, but the viewer runs it live, so it
//! gets no picture. With no devtools channel (a headless run) the pages are
//! drawn from the frames the compositor holds instead.

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};
use specular_doc::{EntityId, Kind};
use specular_interact::{App, CanvasId, PagePlacement};

use super::runtime::{Runtime, ShellWindow};
use crate::cdp::{CallAnswer, Unanswered};
use crate::share::publish::{self, PageSnapshot, Publish};

/// How long the publish waits for the pages' pictures before going without
/// the ones that have not come.
const CAPTURE_WAIT: Duration = Duration::from_secs(8);

/// A publish waiting for its pages' pictures.
#[derive(Debug)]
pub(crate) struct Capturing {
    canvas: CanvasId,
    publish: Publish,
    /// The pages woken or grown for the pictures, to put back after.
    touched: Vec<EntityId>,
    asked: usize,
    answered: usize,
    answers: Receiver<(EntityId, Result<PageSnapshot, String>)>,
    until: Instant,
}

impl<W: ShellWindow> Runtime<W> {
    /// Starts picturing `publish`'s canvas's link pages. The publish starts
    /// from [`take_captures`](Self::take_captures) once they are in.
    pub(super) fn capture_pages(&mut self, canvas: CanvasId, mut publish: Publish) -> Capturing {
        let (send, answers) = mpsc::channel();
        let open = canvas == self.app.space().active().id;
        let capturing = move |publish| Capturing {
            canvas,
            publish,
            touched: Vec::new(),
            asked: 0,
            answered: 0,
            answers,
            until: Instant::now() + CAPTURE_WAIT,
        };
        if !open {
            tracing::warn!("the canvas is not open, so its pages are shared with no pictures");
            return capturing(publish);
        }
        let pages = link_pages(&self.app);
        let Some(cdp) = self.cdp.as_ref() else {
            publish.pages = self.held_frames(&pages);
            return capturing(publish);
        };
        let mut capturing = capturing(publish);
        let window_scale = self.gpu.as_ref().map_or(1.0, W::scale_factor);
        let mut hosted = Vec::new();
        for (entity, _) in pages {
            let Some(host) = self.hosts.get(&entity) else {
                tracing::warn!("page {entity} is not hosted, so it is shared with no picture");
                continue;
            };
            if !host.lod.painting() || host.lod.texture().factor() < 1.0 {
                let woke = [
                    self.source.set_texture_scale(host.page, window_scale),
                    self.source.set_painting(host.page, true),
                ];
                for error in woke.into_iter().filter_map(Result::err) {
                    tracing::warn!("{error}");
                }
                capturing.touched.push(entity.clone());
            }
            hosted.push((entity, host.page));
        }
        // The pages take their full scale before they are asked.
        self.source.flush_geometry();
        for (entity, page) in hosted {
            let send = send.clone();
            let id = entity.clone();
            let answer: CallAnswer = Box::new(move |answer| {
                let snapshot = snapshot_of(&id, answer);
                let _ = send.send((id, snapshot));
            });
            cdp.call(self.source.as_mut(), (&entity, page), screenshot, answer);
            capturing.asked += 1;
        }
        // A backend with no loop of its own answers when pumped.
        self.source.pump();
        capturing
    }

    /// The publishes whose pictures are all in, or have waited long
    /// enough: their pages are put back and they start.
    pub(super) fn take_captures(&mut self) {
        let now = Instant::now();
        for mut capturing in std::mem::take(&mut self.shares.capturing) {
            capturing.take_answers();
            let missing = capturing.asked - capturing.answered;
            if missing > 0 && now < capturing.until {
                self.shares.capturing.push(capturing);
                continue;
            }
            if missing > 0 {
                tracing::warn!(
                    "{missing} pages did not answer in time and are shared with no picture"
                );
            }
            self.put_back(&capturing.touched);
            let answer = publish::start(capturing.publish);
            self.shares.publishing.push((capturing.canvas, answer));
        }
    }

    /// Puts the pages woken or grown for their pictures back at what the
    /// level-of-detail policy has them at.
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

    /// Each page drawn from the frame the compositor holds.
    fn held_frames(&mut self, pages: &[(EntityId, PagePlacement)]) -> Vec<PageSnapshot> {
        (pages.iter())
            .filter_map(|(entity, placement)| {
                match self.shoot_canvas(placement.rect, Some(entity)) {
                    Ok((png, width, height)) => Some(PageSnapshot {
                        page: entity.to_string(),
                        png,
                        width,
                        height,
                    }),
                    Err(reason) => {
                        tracing::warn!("page {entity} is shared with no picture: {reason}");
                        None
                    }
                }
            })
            .collect()
    }
}

impl Capturing {
    /// Keeps the pictures that have come.
    fn take_answers(&mut self) {
        while let Ok((entity, snapshot)) = self.answers.try_recv() {
            self.answered += 1;
            match snapshot {
                Ok(snapshot) => {
                    tracing::debug!(%entity, snapshot.width, snapshot.height, "page pictured");
                    self.publish.pages.push(snapshot);
                }
                Err(reason) => tracing::warn!("page {entity} is shared with no picture: {reason}"),
            }
        }
    }
}

/// The pages a share pictures: the link nodes, back to front. HTML files
/// are left to the viewer, which runs them.
pub(super) fn link_pages(app: &App) -> Vec<(EntityId, PagePlacement)> {
    (app.pages())
        .filter(|(id, _)| {
            (app.document().entity(id)).is_some_and(|entity| matches!(entity.kind, Kind::Page(_)))
        })
        .map(|(id, placement)| (id.clone(), placement))
        .collect()
}

/// The devtools message that pictures a page's viewport, with the id `id`.
fn screenshot(id: i32) -> String {
    json!({
        "id": id,
        "method": "Page.captureScreenshot",
        "params": { "format": "png" },
    })
    .to_string()
}

/// The picture in the page's answer to [`screenshot`].
fn snapshot_of(
    entity: &EntityId,
    answer: Result<Value, Unanswered>,
) -> Result<PageSnapshot, String> {
    let message = match answer {
        Ok(message) => message,
        Err(Unanswered::Refused(reason)) => return Err(reason),
        Err(Unanswered::Closed) => return Err("the page closed".to_owned()),
    };
    if let Some(error) = message.get("error") {
        return Err(error["message"]
            .as_str()
            .unwrap_or("the page refused")
            .to_owned());
    }
    let data = (message["result"]["data"].as_str()).ok_or("the page sent no picture")?;
    let png = (base64::engine::general_purpose::STANDARD.decode(data))
        .map_err(|error| format!("the picture is not base64: {error}"))?;
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(&png))
        .with_guessed_format()
        .map_err(|error| error.to_string())?
        .into_dimensions()
        .map_err(|error| format!("the picture is not a PNG: {error}"))?;
    Ok(PageSnapshot {
        page: entity.to_string(),
        png,
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use specular_doc::{Entity, EntityId, FileRef, Kind, Rect};
    use specular_testkit::{TestApp, page};

    use super::link_pages;

    #[test]
    fn a_share_pictures_link_pages_and_leaves_html_files_live() {
        let html = FileRef {
            file: "h1.html".to_owned(),
            ..FileRef::default()
        };
        let test = TestApp::with_entities([
            page("p1", Rect::new(0.0, 0.0, 400.0, 300.0)),
            Entity::new("h1", Rect::new(500.0, 0.0, 400.0, 300.0), Kind::File(html)),
        ]);
        let pictured: Vec<EntityId> = (link_pages(test.app()).into_iter())
            .map(|(id, _)| id)
            .collect();
        assert_eq!(pictured, [EntityId::new("p1")]);
    }
}
