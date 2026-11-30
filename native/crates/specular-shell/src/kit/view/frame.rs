//! The layout's tree in the window (ADR 0059): each node it shows, in the
//! box `specular_interact::place` gives it, painted as the layout says and
//! holding its block's content.
//!
//! The canvas is seen through a slot from the window's top-left corner to
//! the canvas block's bottom-right one; every other block lies over that
//! slot or beside it, and takes the clicks it gets. A block with a
//! `material` holds the system's glass or blur under its paint
//! (`material.rs`), and the canvas under it shows through. The root's
//! material lies behind the canvas instead (`canvas_clip.rs`).
//!
//! GPUI clips to rectangles only, so a rounded row, column or stack does
//! not cut what it holds: each block whose corner is one of its corners
//! paints its `background` rounded there (`specular_interact::corners`),
//! and a mod in a block with a `background` leaves its own fill off.

mod shadow;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Window, div, px,
};
use specular_interact::{Content, Corners, Frame, Node, Region, Shown, place};

use super::{ShellView, material, tabs, toolbar};
use crate::canvas::Models;
use crate::paint::{hsla, paint};
use crate::theme;

/// The tree laid out in the window.
pub(super) struct Boxes {
    /// Every node shown, parents first, with its box and its corners.
    pub(super) shown: Vec<(Node, Frame, Corners)>,
    /// What the canvas is cut to, when a rounded node holds it.
    pub(super) cut: Option<(Frame, Corners)>,
    /// The first window button's corner, or none while they are hidden.
    pub(super) lights: Option<(f32, f32)>,
    /// Where the tab row comes to rest, while the sidebar slides.
    pub(super) tabs_at_rest: Option<Frame>,
}

/// Every node shown in a window `size` points across, and where, with the
/// window's corners rounded to `radius`.
fn boxes(models: &Models, size: (f32, f32), radius: f32) -> Boxes {
    let window = Frame::sized(size.0, size.1);
    let placed = place(&models.layout, &models.toggles, models.shown, window);
    let corners = specular_interact::corners(&placed, window, radius);
    let tabs_at_rest = models.shown.sidebar_slide.and_then(|_| {
        let at_rest = Shown {
            sidebar_slide: None,
            ..models.shown
        };
        (place(&models.layout, &models.toggles, at_rest, window).into_iter())
            .find(|placed| placed.node.is(Region::Tabs.name()))
            .map(|placed| placed.frame)
    });
    Boxes {
        tabs_at_rest,
        cut: specular_interact::canvas_clip(&placed, window, radius),
        lights: specular_interact::traffic_lights_at(models.layout.look.traffic_lights),
        shown: (placed.iter().zip(corners))
            .map(|(placed, corners)| (placed.node.clone(), placed.frame, corners))
            .collect(),
    }
}

/// [`boxes`], with the canvas view cut to the box the layout rounds round
/// it and the root's material put behind it.
pub(super) fn laid_out(models: &Models, size: (f32, f32), radius: f32) -> Boxes {
    let boxes = boxes(models, size, radius);
    shape_canvas(models, &boxes);
    boxes
}

fn shape_canvas(models: &Models, boxes: &Boxes) {
    let material = models.layout.root.material;
    crate::canvas::with(|canvas| {
        if let Some(surface) = canvas.runtime.window() {
            crate::canvas_clip::cut(surface.native(), boxes.cut);
            crate::canvas_clip::backdrop(surface.native(), material);
        }
    });
}

/// The canvas block's box among `boxes`.
pub(super) fn canvas_frame(boxes: &Boxes) -> Frame {
    (boxes.shown.iter())
        .find(|(node, ..)| node.content == Some(Content::Canvas))
        .map_or_else(Frame::default, |(_, frame, _)| *frame)
}

/// The right edge of the right panel's block, else of a window `width`
/// across.
pub(super) fn chat_right(boxes: Option<&Boxes>, width: f32) -> f32 {
    (boxes.into_iter().flat_map(|boxes| boxes.shown.iter()))
        .find(|(node, ..)| node.is(Region::Chat.name()))
        .map_or(width, |(_, frame, _)| frame.right())
}

/// The box `frame`, painted as `node` says, with `corners`.
fn painted(node: &Node, frame: Frame, corners: Corners) -> gpui_kit::Div {
    let mut element = div()
        .absolute()
        .left(px(frame.x))
        .top(px(frame.y))
        .w(px(frame.width))
        .h(px(frame.height));
    element = paint(
        element,
        node.background.as_ref(),
        (frame.width, frame.height),
    );
    // A node with children under it gets its border from `rim`, over them.
    if node.content.is_some() {
        element = bordered(element, node);
    }
    if corners.is_square() {
        element
    } else {
        rounded(element, corners).overflow_hidden()
    }
}

fn bordered(element: gpui_kit::Div, node: &Node) -> gpui_kit::Div {
    match &node.border {
        Some(border) => match hsla(&border.color) {
            Some(color) => element.border(px(border.width)).border_color(color),
            None => element,
        },
        None => element,
    }
}

fn rounded(element: gpui_kit::Div, corners: Corners) -> gpui_kit::Div {
    if corners.is_square() {
        return element;
    }
    element
        .rounded_tl(px(corners.top_left))
        .rounded_tr(px(corners.top_right))
        .rounded_br(px(corners.bottom_right))
        .rounded_bl(px(corners.bottom_left))
}

/// The border of a node that holds other nodes, drawn over them so their
/// fills and the canvas do not cover it.
fn rim(node: &Node, frame: Frame, corners: Corners) -> Option<gpui_kit::Div> {
    (node.content.is_none() && node.border.is_some()).then(|| {
        let line = div()
            .absolute()
            .left(px(frame.x))
            .top(px(frame.y))
            .w(px(frame.width))
            .h(px(frame.height));
        rounded(bordered(line, node), corners)
    })
}

/// The layout's line round the whole window, over every block, rounded to
/// `radius` so it follows the edge macOS cuts the window's corners on.
pub(super) fn window_border(models: &Models, radius: f32) -> Option<AnyElement> {
    let border = models.layout.look.window_border.as_ref()?;
    let color = hsla(&border.color)?;
    Some(
        div()
            .absolute()
            .inset_0()
            .rounded(px(radius))
            .border(px(border.width))
            .border_color(color)
            .into_any_element(),
    )
}

/// The window's background where the canvas is not: the four bands of
/// `window` round `canvas`, painted with the layout's `background`.
pub(super) fn backdrop(models: &Models, window: Frame, canvas: Frame) -> Vec<AnyElement> {
    let Some(fill) = models.layout.look.background.as_ref() else {
        return Vec::new();
    };
    let bands = [
        Frame::sized(window.width, canvas.y),
        Frame {
            x: 0.0,
            y: canvas.bottom(),
            width: window.width,
            height: window.height - canvas.bottom(),
        },
        Frame {
            x: 0.0,
            y: canvas.y,
            width: canvas.x,
            height: canvas.height,
        },
        Frame {
            x: canvas.right(),
            y: canvas.y,
            width: window.width - canvas.right(),
            height: canvas.height,
        },
    ];
    (bands.into_iter())
        .filter(|band| band.width > 0.0 && band.height > 0.0)
        .map(|band| {
            paint(
                div()
                    .absolute()
                    .left(px(band.x))
                    .top(px(band.y))
                    .w(px(band.width))
                    .h(px(band.height)),
                Some(fill),
                (band.width, band.height),
            )
            .into_any_element()
        })
        .collect()
}

impl ShellView {
    /// Every node of the tree but the canvas, painted and filled, in paint
    /// order: parents under their children.
    pub(super) fn blocks(
        &mut self,
        models: &Models,
        boxes: &Boxes,
        zoom_in_tabs: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let mut rims = Vec::new();
        for (at, (node, frame, corners)) in boxes.shown.iter().enumerate() {
            rims.extend(rim(node, *frame, *corners).map(gpui_kit::IntoElement::into_any_element));
            out.extend(shadow::outside(node, *frame, *corners));
            // The root's material is the window's, behind the canvas.
            let material = node.material.filter(|_| at > 0);
            let content = match &node.content {
                Some(Content::Canvas) => continue,
                None if node.background.is_none()
                    && node.border.is_none()
                    && material.is_none() =>
                {
                    continue;
                }
                None => None,
                Some(Content::Mod { name, .. }) => {
                    let id = node.id.as_deref().unwrap_or(name);
                    self.mods.copy(id, cx)
                }
                Some(Content::Panel(region)) => {
                    // Clear on a material, and on a background the block paints.
                    let clear = material.is_some() || node.background.is_some();
                    material::built_on(clear, || {
                        self.panel(*region, models, zoom_in_tabs, window, cx)
                    })
                }
            };
            let sliding = models.shown.sidebar_slide.is_some();
            let content = if sliding && node.is(Region::Sidebar.name()) {
                let width = specular_interact::sidebar_width(node, models.shown);
                // Shutting, the tab row is already drawn where the sidebar's
                // title was.
                let cut = (boxes.tabs_at_rest)
                    .filter(|_| !models.shown.sidebar)
                    .map_or(0.0, |tabs| (tabs.bottom() - frame.y).max(0.0));
                content.map(|content| uncovered(content, (width, frame.height), cut))
            } else {
                content
            };
            let held = (boxes.tabs_at_rest).filter(|_| node.is(Region::Tabs.name()));
            let (content, held) = match held {
                Some(rest) => (None, content.map(|content| at_rest(content, rest))),
                None => (content, None),
            };
            let name = node.id.as_deref().unwrap_or("anonymous");
            let surface = material
                .map(|kind| material::material(format!("material-{name}"), kind, corners.top_left));
            out.push(
                painted(node, *frame, *corners)
                    .id(SharedString::from(format!("block-{name}")))
                    .when(
                        node.content.is_some() || material.is_some(),
                        gpui_kit::Stateful::<gpui_kit::Div>::occlude,
                    )
                    .children(surface)
                    .children(content)
                    .into_any_element(),
            );
            if node.is("tabs") {
                out.push(hairline(*frame).into_any_element());
            }
            out.extend(held);
        }
        out.extend(rims);
        out
    }

    /// The app's own panel for `region`, to fill its block.
    fn panel(
        &mut self,
        region: Region,
        models: &Models,
        zoom_in_tabs: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        match region {
            Region::Tabs => Some(
                div()
                    .size_full()
                    .bg(super::material::panel_fill(theme::toolbar()))
                    .child(tabs::tabs(&models.strip, &models.toolbar, zoom_in_tabs))
                    .into_any_element(),
            ),
            Region::Sidebar => models
                .sidebar
                .visible
                .then(|| Self::sidebar(&models.sidebar, window, cx).into_any_element()),
            Region::Toolbar => Some(
                toolbar::docked(&models.toolbar, models.tool_options.as_ref(), window, cx)
                    .into_any_element(),
            ),
            Region::Chat => self
                .chat_panel(&models.chat, window, cx)
                .map(gpui_kit::IntoElement::into_any_element),
            Region::Dock => None,
        }
    }
}

/// The sidebar's `content` while its block slides open or shut: at the
/// `size` it has wholly open and held to the block's left edge, so nothing
/// in it moves and the card's edge uncovers it. The top `cut` points of it
/// are left out.
fn uncovered(content: AnyElement, (width, height): (f32, f32), cut: f32) -> AnyElement {
    let whole = div()
        .absolute()
        .left_0()
        .top(px(-cut))
        .w(px(width))
        .h(px(height))
        .child(content);
    let below_cut = div()
        .absolute()
        .left_0()
        .top(px(cut))
        .w(px(width))
        .h(px((height - cut).max(0.0)))
        .overflow_hidden()
        .child(whole);
    div()
        .size_full()
        .overflow_hidden()
        .child(below_cut)
        .into_any_element()
}

/// The tab row's `content` while the sidebar slides: where it comes to
/// `rest`, so the window buttons' room and the sidebar's toggle in it hold
/// still while the card's edge moves under them.
fn at_rest(content: AnyElement, rest: Frame) -> AnyElement {
    div()
        .absolute()
        .left(px(rest.x))
        .top(px(rest.y))
        .w(px(rest.width))
        .h(px(rest.height))
        .child(content)
        .into_any_element()
}

/// The hairline under the tab row's box, drawn over what lies under it.
fn hairline(tabs: Frame) -> impl gpui_kit::IntoElement {
    div()
        .absolute()
        .top(px(tabs.bottom() - 1.0))
        .left(px(tabs.x))
        .w(px(tabs.width))
        .h(px(1.0))
        .bg(theme::solid(theme::toolbar_border()))
}
