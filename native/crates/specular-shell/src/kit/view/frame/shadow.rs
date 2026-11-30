//! A layout node's shadow, drawn outside its edge only. The canvas's card
//! has no fill (the compositor draws the canvas under the window), so a
//! plain box shadow would darken the whole canvas through it. The shadow is
//! cast by a box the node's size and seen through four bands round it.

use gpui_kit::{
    AnyElement, BoxShadow, IntoElement as _, ParentElement as _, Styled as _, div, point, px,
};
use specular_interact::{Corners, Frame, Node};

use crate::paint::hsla;

/// The pieces of `node`'s shadow round `frame`, in paint order, or none
/// when it has no shadow or its colour is clear.
pub(super) fn outside(node: &Node, frame: Frame, corners: Corners) -> Vec<AnyElement> {
    let Some(shadow) = node.shadow.as_ref() else {
        return Vec::new();
    };
    let Some(color) = hsla(&shadow.color).filter(|color| color.a > 0.0) else {
        return Vec::new();
    };
    let reach = shadow.blur + shadow.y.abs() + 1.0;
    let caster = BoxShadow {
        color,
        offset: point(px(0.0), px(shadow.y)),
        blur_radius: px(shadow.blur),
        spread_radius: px(0.0),
        inset: false,
    };
    let bands = [
        Frame {
            x: frame.x - reach,
            y: frame.y - reach,
            width: frame.width + 2.0 * reach,
            height: reach,
        },
        Frame {
            x: frame.x - reach,
            y: frame.bottom(),
            width: frame.width + 2.0 * reach,
            height: reach,
        },
        Frame {
            x: frame.x - reach,
            y: frame.y,
            width: reach,
            height: frame.height,
        },
        Frame {
            x: frame.right(),
            y: frame.y,
            width: reach,
            height: frame.height,
        },
    ];
    (bands.into_iter())
        .map(|band| {
            let cast = div()
                .absolute()
                .left(px(frame.x - band.x))
                .top(px(frame.y - band.y))
                .w(px(frame.width))
                .h(px(frame.height))
                .rounded_tl(px(corners.top_left))
                .rounded_tr(px(corners.top_right))
                .rounded_br(px(corners.bottom_right))
                .rounded_bl(px(corners.bottom_left))
                .shadow(vec![caster.clone()]);
            div()
                .absolute()
                .left(px(band.x))
                .top(px(band.y))
                .w(px(band.width))
                .h(px(band.height))
                .overflow_hidden()
                .child(cast)
                .into_any_element()
        })
        .collect()
}
