//! The Share button at the right end of the tab row (ADR 0050), and its
//! popover: which link to share, then Generate link; once made, the link
//! with Copy beside it, how the uploads go, and Stop sharing. The popover's
//! content is looked up in the models each frame, as an open dropdown's is.
//!
//! The access choices open in place, under their row, rather than in a
//! popover of their own: a second popover's press would land outside the
//! first and close it.

use std::cell::Cell;

use gpui_kit::prelude::FluentBuilder as _;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, px,
};
use specular_interact::{DropdownSection, Icon, ShareButton};

use super::controls::element_id;
use super::glyphs::{glyph, ink};
use super::named::mark;
use super::run;
use crate::{canvas, theme};

const RADIUS: f32 = 8.0;
/// The popover's width, Paper's.
const WIDTH: f32 = 300.0;
const ROW: f32 = 34.0;

thread_local! {
    /// Whether the access choices are open under their row.
    static CHOOSING: Cell<bool> = const { Cell::new(false) };
    /// Whether Copy was pressed since the popover opened or the access last
    /// changed: it reads "Copied" then.
    static COPIED: Cell<bool> = const { Cell::new(false) };
}

fn text(label: String) -> impl gpui_kit::IntoElement {
    div().text_sm().child(SharedString::from(label))
}

/// The popover's rows for `model`.
fn content(model: &ShareButton) -> AnyElement {
    let access = &model.access;
    let trigger = Button::new(element_id(&access.id.child("trigger")))
        .outline()
        .w_full()
        .h(px(ROW))
        .rounded(crate::theme::corner(RADIUS))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(text(
                    (access.summary.text.as_ref()).map_or_default(ToString::to_string),
                ))
                .child(glyph(
                    Icon::ChevronDown,
                    ink(theme::text_muted()),
                    None,
                    false,
                    12.0,
                )),
        )
        .child(mark(&access.id))
        .on_click(|_, window, _| {
            CHOOSING.set(!CHOOSING.get());
            window.refresh();
        });
    let choices = CHOOSING.get().then(|| {
        let options = access.content.iter().flat_map(|section| match section {
            DropdownSection::Options { options, .. } => options.as_slice(),
            DropdownSection::Controls(_) => &[],
        });
        v_flex().children(options.map(|option| {
            let action = option.action.clone();
            Button::new(element_id(&option.id))
                .ghost()
                .w_full()
                .h(px(ROW - 4.0))
                .rounded(crate::theme::corner(RADIUS - 2.0))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(text(option.label.to_string()))
                        .children(option.selected.then(|| {
                            glyph(Icon::Check, ink(theme::text_muted()), None, false, 12.0)
                        })),
                )
                .child(mark(&option.id))
                .on_click(move |_, window, cx| {
                    CHOOSING.set(false);
                    COPIED.set(false);
                    run(&action, window, cx);
                })
        }))
    });
    v_flex()
        .w(px(WIDTH))
        .p(crate::theme::space(1.0))
        .gap(crate::theme::space(2.0))
        .child(trigger)
        .children(choices)
        .children(model.generate.as_ref().map(generate_button))
        .children(link_row(model))
        .children(model.note.as_ref().map(|note| {
            h_flex()
                .gap_1p5()
                .items_center()
                .when(model.busy, |row| {
                    row.child(
                        gpui_kit::component::spinner::Spinner::new()
                            .xsmall()
                            .color(theme::tinted(theme::text_muted())),
                    )
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::tinted(theme::text_muted()))
                        .child(SharedString::from(note.to_string())),
                )
        }))
        .children(model.stop.as_ref().map(stop_button))
        .into_any_element()
}

/// Generate link, the popover's first step.
fn generate_button(button: &specular_interact::Button) -> Button {
    let action = button.action.clone();
    Button::new(element_id(&button.id))
        .primary()
        .w_full()
        .h(px(ROW))
        .rounded(crate::theme::corner(RADIUS))
        .disabled(!button.enabled)
        .loading(!button.enabled)
        .child(text(button.label.to_string()))
        .child(mark(&button.id))
        .on_click(move |_, window, cx| run(&action, window, cx))
}

/// The link in a box, cut short at its end, with Copy beside it.
fn link_row(model: &ShareButton) -> Option<gpui_kit::Div> {
    let (link, copy) = (model.link.as_ref()?, model.copy.as_ref()?);
    let field = div()
        .flex_1()
        .min_w_0()
        .h(px(ROW))
        .px(crate::theme::space(2.5))
        .flex()
        .items_center()
        .rounded(crate::theme::corner(RADIUS))
        .border_1()
        .border_color(theme::tinted(theme::chrome_border()))
        .text_xs()
        .text_color(theme::tinted(theme::text_muted()))
        .child(div().truncate().child(SharedString::from(link.to_string())));
    Some(
        h_flex()
            .w_full()
            .gap(crate::theme::space(1.5))
            .child(field)
            .child(copy_button(copy)),
    )
}

/// Copy, which reads "Copied" once it has.
fn copy_button(copy: &specular_interact::Button) -> Button {
    let action = copy.action.clone();
    let copied = COPIED.get();
    let label = if copied {
        "Copied".to_owned()
    } else {
        copy.label.to_string()
    };
    Button::new(element_id(&copy.id))
        .primary()
        .h(px(ROW))
        .px(crate::theme::space(3.0))
        .rounded(crate::theme::corner(RADIUS))
        .child(
            h_flex()
                .gap_1()
                .items_center()
                .children(copied.then(|| {
                    glyph(
                        Icon::Check,
                        ink(theme::primary_foreground()),
                        None,
                        false,
                        14.0,
                    )
                }))
                .child(text(label)),
        )
        .child(mark(&copy.id))
        .on_click(move |_, window, cx| {
            COPIED.set(true);
            run(&action, window, cx);
        })
}

/// Stop sharing, quiet under the rest.
fn stop_button(stop: &specular_interact::Button) -> Button {
    let action = stop.action.clone();
    Button::new(element_id(&stop.id))
        .ghost()
        .small()
        .child(
            div()
                .text_xs()
                .text_color(theme::tinted(theme::text_muted()))
                .child(SharedString::from(stop.label.to_string())),
        )
        .child(mark(&stop.id))
        .on_click(move |_, window, cx| {
            COPIED.set(false);
            run(&action, window, cx);
        })
}

/// What the Share slot holds this frame, for a tab row mod's `Share`: a
/// share mod, or the app's own button.
pub(crate) fn share_slot() -> AnyElement {
    crate::mods::share_slot().unwrap_or_else(|| {
        canvas::tool_models().map_or_else(
            || div().into_any_element(),
            |(toolbar, _)| share(&toolbar.share),
        )
    })
}

pub(super) fn share(model: &ShareButton) -> AnyElement {
    let trigger = Button::new(element_id(&model.id.child("trigger")))
        .primary()
        .small()
        .rounded(crate::theme::corner(RADIUS))
        .child(div().text_xs().child("Share"))
        .child(mark(&model.id));
    Popover::new(element_id(&model.id))
        .p(crate::theme::space(2.0))
        .trigger(trigger)
        .on_open_change(|_, _, _| {
            CHOOSING.set(false);
            COPIED.set(false);
        })
        .content(move |_, _, _| {
            canvas::models().map_or_else(
                || div().into_any_element(),
                |models| content(&models.toolbar.share),
            )
        })
        .into_any_element()
}
