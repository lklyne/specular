//! A key typed into a frame of another origin. The page's view script
//! cannot look into such a frame, and agent-browser sends the key on the
//! page's own session, so the proxy asks every frame session it knows for
//! its focused element and where it sits, and takes the frame that starts
//! where the page's focused frame does.

use glam::DVec2;
use serde_json::Value;

use super::hold::{Answer, HoldId};
use super::look::{self, Asked};
use super::{ClientId, Out, PageProxy};

/// The distance in CSS pixels under which a frame starts where the page's
/// focused frame does.
const SAME_PLACE_PX: f64 = 1.5;

/// The frames asked about one held key.
#[derive(Debug)]
pub(super) struct Inner {
    /// Where the focused frame's content starts, in the page's viewport.
    at: DVec2,
    /// The focused frame's centre, for when no frame answers.
    fallback: Option<DVec2>,
    probes: Vec<Probe>,
}

/// What one frame said.
#[derive(Debug)]
struct Probe {
    /// Its focused element's centre, in the frame's viewport.
    focus: Answer<Option<DVec2>>,
    /// Where its content starts, in the page's viewport.
    origin: Answer<DVec2>,
}

impl Probe {
    const fn done(&self) -> bool {
        !self.focus.waiting() && !self.origin.waiting()
    }
}

impl Inner {
    /// The focused element's centre in the page's viewport: in the frame
    /// that starts at `at`, or the frame's centre.
    fn point(&self) -> Option<DVec2> {
        (self.probes.iter())
            .filter_map(|probe| Some((probe.origin.got()?, probe.focus.got()??)))
            .find(|(origin, _)| (*origin - self.at).length() <= SAME_PLACE_PX)
            .map(|(origin, focus)| origin + focus)
            .or(self.fallback)
    }
}

impl PageProxy {
    /// Asks every frame session for its focused element and its place, for
    /// `client`'s held key `hold`, whose focus is in the frame that starts
    /// at `at`.
    pub(super) fn probe_frames(
        &mut self,
        client: ClientId,
        hold: HoldId,
        at: DVec2,
        fallback: Option<DVec2>,
        out: &mut Vec<Out>,
    ) {
        let frames: Vec<(String, String)> = (self.frames.iter())
            .map(|(session, frame)| (session.clone(), frame.target.clone()))
            .collect();
        if frames.is_empty() {
            return;
        }
        let probes = (frames.iter())
            .map(|_| Probe {
                focus: Answer::Waiting,
                origin: Answer::Waiting,
            })
            .collect();
        let inner = Inner {
            at,
            fallback,
            probes,
        };
        if let Some(held) = self.held_mut(client, hold) {
            held.inner = Some(inner);
        }
        for (n, (session, target)) in frames.iter().enumerate() {
            let view = |id| look::view(id, Some(session), true);
            self.ask(client, hold, Asked::InnerView(n), view, out);
            let owner = |id| look::owner(id, target);
            self.ask(client, hold, Asked::InnerOwner(n), owner, out);
        }
    }

    /// Takes a frame's answer about `client`'s held key `hold`.
    pub(super) fn probed(
        &mut self,
        client: ClientId,
        hold: HoldId,
        asked: Asked,
        answer: Option<&Value>,
        out: &mut Vec<Out>,
    ) {
        if let Asked::InnerOwner(n) = asked
            && let Some(node) = answer.and_then(look::read_owner)
        {
            let model = |id| look::frame_box(id, node);
            self.ask(client, hold, Asked::InnerBox(n), model, out);
            return;
        }
        let Some(held) = self.held_mut(client, hold) else {
            return;
        };
        let Some(inner) = held.inner.as_mut() else {
            return;
        };
        match asked {
            Asked::InnerView(n) => {
                if let Some(probe) = inner.probes.get_mut(n) {
                    let view = answer.and_then(look::read_view);
                    probe.focus = view.map_or(Answer::Failed, |view| Answer::Got(view.focus));
                }
            }
            Asked::InnerOwner(n) | Asked::InnerBox(n) => {
                if let Some(probe) = inner.probes.get_mut(n) {
                    let origin = answer.and_then(look::read_frame_box);
                    probe.origin = origin.map_or(Answer::Failed, Answer::Got);
                }
            }
            Asked::View { .. }
            | Asked::Owner
            | Asked::FrameBox
            | Asked::Focused
            | Asked::Refocus => {}
        }
        if inner.probes.iter().all(Probe::done) {
            held.focus = Some(Answer::Got(inner.point()));
            held.inner = None;
        }
    }

    fn held_mut(&mut self, client: ClientId, hold: HoldId) -> Option<&mut super::hold::Hold> {
        (self.clients.get_mut(&client))
            .and_then(|state| state.input.held.as_mut())
            .filter(|held| held.id == hold)
    }
}
