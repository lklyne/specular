//! Tooltips at the size of panel text. The Kit's own are a step larger and
//! a Kit button builds its tooltip itself, so a button carries [`over`] as a
//! child and leaves the Kit's off.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::h_flex;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyView, App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
};

/// Builds the tooltip reading `text`, for an element's `.tooltip(..)`.
pub(crate) fn view(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    with_keys(text.into(), None)
}

/// Builds the tooltip reading `text`, with `keys` (`⌘B`) in a chip at its
/// right when the action has a key.
fn with_keys(
    text: SharedString,
    keys: Option<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| match keys.clone() {
        None => Tooltip::new(text.clone()).text_xs().build(window, cx),
        Some(keys) => {
            let text = text.clone();
            Tooltip::element(move |_, cx| {
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(text.clone())
                    .child(chip(keys.clone(), cx))
            })
            .text_xs()
            .build(window, cx)
        }
    }
}

/// The keys in a small outlined box, muted beside the name.
fn chip(keys: SharedString, cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .px_1()
        .rounded_sm()
        .border_1()
        .border_color(cx.theme().border)
        .text_color(cx.theme().muted_foreground)
        .child(keys.into_element())
}

/// A child that covers its parent and shows `text` on hover. `id` is the
/// parent's own, so two tooltips never share one.
pub(crate) fn over(id: &str, text: impl Into<SharedString>) -> Stateful<Div> {
    over_with_keys(id, text, None)
}

/// [`over`], with `keys` in a chip beside the text.
pub(crate) fn over_with_keys(
    id: &str,
    text: impl Into<SharedString>,
    keys: Option<SharedString>,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("tip-{id}")))
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .tooltip(with_keys(text.into(), keys))
}
