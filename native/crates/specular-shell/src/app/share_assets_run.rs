//! The shared canvases' file effects (ADR 0065): an image the canvas shows
//! goes up to the share server, and a file a peer named comes down into the
//! space folder. The work runs on the share files thread; what it found is
//! told to the app as share events.

use specular_interact::{Effect, ShareEvent};

use super::runtime::{Runtime, ShellWindow};
use crate::share::assets::{Answer, Job, Work};

impl<W: ShellWindow> Runtime<W> {
    /// Runs [`Effect::ShareUploadAsset`] and [`Effect::ShareFetchAsset`].
    pub(super) fn share_asset(&mut self, effect: Effect) {
        let (canvas, file, work) = match effect {
            Effect::ShareUploadAsset { canvas, file } => (canvas, file, Work::Upload),
            Effect::ShareFetchAsset { canvas, file, hash } => (canvas, file, Work::Fetch(hash)),
            other => {
                tracing::error!("not a shared file's effect: {other:?}");
                return;
            }
        };
        let Some(link) = self.shares.links.get(&canvas).cloned() else {
            tracing::debug!(file, "{canvas} has no live room; its file is not shared");
            return;
        };
        // Only the active canvas asks, so its folder is the one open.
        let Some(space) = self.space.clone() else {
            tracing::warn!(file, "no space folder; the shared file is not moved");
            return;
        };
        self.shares.assets.send(Job {
            canvas,
            link,
            space,
            file,
            work,
        });
    }

    /// What the share files thread finished since the last turn.
    pub(super) fn take_asset_answers(&mut self) -> Vec<ShareEvent> {
        let mut events = Vec::new();
        while let Some((job, answer)) = self.shares.assets.take() {
            let Job { canvas, file, .. } = job;
            events.push(match answer {
                Answer::Shared(hash) => ShareEvent::AssetShared { canvas, file, hash },
                Answer::Written(hash) => ShareEvent::AssetWritten { canvas, file, hash },
                Answer::Conflict { theirs, ours } => ShareEvent::AssetConflict {
                    canvas,
                    file,
                    theirs,
                    ours,
                },
                Answer::Failed(_) => continue,
            });
        }
        events
    }
}
