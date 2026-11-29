//! Rounded corners in a layout's tree (ADR 0059): a node's own `radius`,
//! a radius concentric with the window's, and the corners a rounded row,
//! column or stack gives what it holds.
//!
//! ```json
//! { "id": "card", "type": "column", "radius": "concentric", "children": [..] }
//! ```
//!
//! A row, column or stack with a `radius` clips what it holds to its
//! rounded box: a child whose corner is one of its corners is rounded
//! there, and the canvas, when it lies inside, is cut to the same curve.
//! `"concentric"` is the radius macOS gives the window's corners less the
//! node's distance from the window's nearest edge, so a box inset on the
//! window keeps an even margin round its corners.

use serde::{Deserialize, Serialize};

use super::node::{Node, NodeKind};
use super::solve::{Frame, Placed};

/// A node's corner radius: points, or concentric with the window's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Radius {
    /// This many points.
    Px(f32),
    /// The window's corner radius less the node's least distance from the
    /// window's edges.
    Concentric,
}

impl Radius {
    /// The radius in points of a node at `frame` in `window`, whose corners
    /// macOS rounds to `window_radius`.
    pub fn resolve(self, frame: Frame, window: Frame, window_radius: f32) -> f32 {
        match self {
            Self::Px(px) => px.max(0.0),
            Self::Concentric => {
                let inset = (frame.x - window.x)
                    .min(frame.y - window.y)
                    .min(window.right() - frame.right())
                    .min(window.bottom() - frame.bottom())
                    .max(0.0);
                (window_radius - inset).max(0.0)
            }
        }
    }
}

impl Serialize for Radius {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Px(px) => serializer.serialize_f32(*px),
            Self::Concentric => serializer.serialize_str("concentric"),
        }
    }
}

impl<'de> Deserialize<'de> for Radius {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Text {
            Px(f32),
            Word(String),
        }
        match Text::deserialize(deserializer)? {
            Text::Px(px) => Ok(Self::Px(px)),
            Text::Word(word) if word == "concentric" => Ok(Self::Concentric),
            Text::Word(word) => Err(D::Error::custom(format!(
                "radius `{word}` is not a number or \"concentric\""
            ))),
        }
    }
}

/// The radius of each corner of a box, in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Corners {
    /// Its top-left corner's.
    pub top_left: f32,
    /// Its top-right corner's.
    pub top_right: f32,
    /// Its bottom-right corner's.
    pub bottom_right: f32,
    /// Its bottom-left corner's.
    pub bottom_left: f32,
}

impl Corners {
    /// Every corner `radius`.
    pub const fn all(radius: f32) -> Self {
        Self {
            top_left: radius,
            top_right: radius,
            bottom_right: radius,
            bottom_left: radius,
        }
    }

    /// Whether every corner is square.
    pub fn is_square(self) -> bool {
        self == Self::default()
    }

    /// `radius` on each corner of `frame` that is a corner of `clip`, over
    /// what it has.
    fn rounded_where(mut self, frame: Frame, clip: Frame, radius: f32) -> Self {
        let near = |a: f32, b: f32| (a - b).abs() < 0.5;
        let (left, top) = (near(frame.x, clip.x), near(frame.y, clip.y));
        let (right, bottom) = (
            near(frame.right(), clip.right()),
            near(frame.bottom(), clip.bottom()),
        );
        let round = |corner: &mut f32, on: bool| {
            if on {
                *corner = corner.max(radius);
            }
        };
        round(&mut self.top_left, top && left);
        round(&mut self.top_right, top && right);
        round(&mut self.bottom_right, bottom && right);
        round(&mut self.bottom_left, bottom && left);
        self
    }
}

/// Whether `node` clips what it holds: a row, column or stack with a radius.
fn clips(node: &Node) -> bool {
    node.kind != NodeKind::Block && node.radius.is_some()
}

/// The index of each placed node's parent among `placed`, which lists
/// parents before children.
fn parents(placed: &[Placed<'_>]) -> Vec<Option<usize>> {
    (0..placed.len())
        .map(|at| {
            (0..at).rev().find(|&parent| {
                (placed[parent].node.children.iter())
                    .any(|child| std::ptr::eq(child, placed[at].node))
            })
        })
        .collect()
}

/// The nearest node above `at` that clips what it holds.
fn clip_of(placed: &[Placed<'_>], parents: &[Option<usize>], at: usize) -> Option<usize> {
    let mut up = parents[at];
    while let Some(parent) = up {
        if clips(placed[parent].node) {
            return Some(parent);
        }
        up = parents[parent];
    }
    None
}

/// The corners of each of `placed` (as [`super::place`] lists them) in
/// `window`, whose corners macOS rounds to `window_radius`: its own
/// `radius`, and its clip's where its corners are the clip's.
pub fn corners(placed: &[Placed<'_>], window: Frame, window_radius: f32) -> Vec<Corners> {
    let parents = parents(placed);
    let radius = |at: usize| {
        let Placed { node, frame } = placed[at];
        node.radius
            .map_or(0.0, |radius| radius.resolve(frame, window, window_radius))
    };
    (0..placed.len())
        .map(|at| {
            let own = Corners::all(radius(at));
            match clip_of(placed, &parents, at) {
                Some(clip) => own.rounded_where(placed[at].frame, placed[clip].frame, radius(clip)),
                None => own,
            }
        })
        .collect()
}

/// Where the canvas is cut to, when a node that clips holds it: the box
/// from that node's top-left corner to the canvas block's bottom-right one
/// (blocks above and left of the canvas lie over it there), rounded where
/// its corners are the node's. `None` leaves the canvas the whole window.
pub fn canvas_clip(
    placed: &[Placed<'_>],
    window: Frame,
    window_radius: f32,
) -> Option<(Frame, Corners)> {
    let canvas = (placed.iter()).position(|placed| {
        placed
            .node
            .content
            .as_ref()
            .is_some_and(|content| *content == super::Content::Canvas)
    })?;
    let clip = clip_of(placed, &parents(placed), canvas)?;
    let (outer, inner) = (placed[clip].frame, placed[canvas].frame);
    let cut = Frame {
        x: outer.x,
        y: outer.y,
        width: (inner.right() - outer.x).max(0.0),
        height: (inner.bottom() - outer.y).max(0.0),
    };
    let radius = (placed[clip].node.radius)
        .map_or(0.0, |radius| radius.resolve(outer, window, window_radius));
    Some((cut, Corners::default().rounded_where(cut, outer, radius)))
}
