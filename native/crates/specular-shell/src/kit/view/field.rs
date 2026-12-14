//! A model [`Field`] as a Kit text field.
//!
//! The model says what the field holds and what its typed text means. The
//! Kit's input keeps the caret, the selection and the focus while a person
//! types. Return and a click elsewhere send what the text asks for, as
//! [`FieldSubmit::action`](specular_interact::FieldSubmit) has it; Escape
//! puts the old value back. Either way the keys go back to the canvas.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Entity, FocusHandle, Focusable as _, Global, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled, Subscription, Window, div, px,
};
use specular_interact::{ControlId, Event, Field, FieldWidth};

use super::focus_canvas;
use super::named::mark;
use crate::{canvas, shell, theme};

/// How tall an address is: the bar's height less a margin above and below.
const ADDRESS_HEIGHT: f32 = 28.0;

/// A field being shown: the Kit's input, and the model it was made from.
struct Held {
    input: Entity<InputState>,
    model: Field,
    _events: Subscription,
}

/// How long a field asked to be given the keys has to be drawn. One not
/// drawn by then never takes them: a request left over would take the
/// keys whenever it showed up later. A row's name field is also let go as
/// soon as the app no longer renames that row's canvas in it (see
/// [`wanted`]); this is the backstop.
const WANTED_FOR: Duration = Duration::from_secs(1);

/// The fields on screen, by name, the one opened in place of a label, and
/// the one `update` asked to be given the keys when it is next drawn, with
/// when it asked.
#[derive(Default)]
struct Fields {
    held: HashMap<ControlId, Held>,
    inline: Option<ControlId>,
    wanted: Option<(ControlId, Instant)>,
}

impl Fields {
    /// The field asked to be given the keys, while it still may be.
    fn wanted(&self) -> Option<&ControlId> {
        (self.wanted.as_ref())
            .filter(|(_, at)| at.elapsed() < WANTED_FOR)
            .map(|(id, _)| id)
    }
}

/// The field asked to be given the keys, while it still may be. A row's
/// name field may only while the app renames that row's canvas in it
/// ([`specular_interact::renaming_field`]): an edit ended before the field
/// was drawn (Escape on the canvas) or a row that now holds another
/// canvas lets the request go, and the app is told the field closed.
fn wanted(cx: &mut App) -> Option<ControlId> {
    let id = cx.default_global::<Fields>().wanted()?.clone();
    if !in_a_row(&id) {
        return Some(id);
    }
    let renaming = canvas::with(|canvas| specular_interact::renaming_field(canvas.runtime.app()));
    if renaming.flatten().as_ref() == Some(&id) {
        return Some(id);
    }
    cx.default_global::<Fields>().wanted = None;
    cx.defer(move |_| canvas::dispatch(Event::FieldClosed(id)));
    None
}

/// Whether `id` names a canvas's name field in the sidebar, which opens in
/// place of its row's label in whichever sidebar draws the row.
fn in_a_row(id: &ControlId) -> bool {
    id.as_str().starts_with("sidebar.")
}

impl Global for Fields {}

/// How a field's editing ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// Return: send the text and give the keys back.
    Enter,
    /// The focus went elsewhere: send the text and leave the focus there.
    Blur,
    /// Escape: drop the text and give the keys back.
    Cancel,
}

/// The width a field asks for, in pixels.
const fn width(width: FieldWidth) -> f32 {
    match width {
        FieldWidth::Wide => 220.0,
        FieldWidth::Medium => 120.0,
        FieldWidth::Short => 64.0,
    }
}

/// Ends the editing of the field `id`. The input is dropped, so the next
/// frame builds one from the model's value as it then is.
fn end(id: &ControlId, how: End, cx: &mut App) {
    let fields = cx.default_global::<Fields>();
    let Some(held) = fields.held.remove(id) else {
        return;
    };
    if fields.inline.as_ref() == Some(id) {
        fields.inline = None;
    }
    let text = held.input.read(cx).value().to_string();
    // First, while the field's name still names the row it was opened on:
    // a rename can move the canvas to another place.
    canvas::dispatch(Event::FieldClosed(id.clone()));
    if how != End::Cancel
        && text != held.model.value
        && let Some(action) = held.model.submit.action(&text)
    {
        canvas::dispatch(Event::Action(action));
    }
    shell::with_view(cx, move |_, window, cx| {
        if how != End::Blur {
            focus_canvas(window, cx);
        }
        cx.notify();
    });
}

/// Whether `id` is a row's name field the app no longer renames in: the
/// edit ended, or the row now holds another canvas.
fn orphaned(id: &ControlId) -> bool {
    in_a_row(id)
        && canvas::with(|canvas| specular_interact::renaming_field(canvas.runtime.app()))
            .flatten()
            .as_ref()
            != Some(id)
}

/// The Kit input of `model`, made on first use and again whenever the
/// model's value changed while nobody was typing in it. A row's name
/// field being typed in whose row no longer holds the canvas renamed is
/// ended as Escape ends it, so the old name never shows on another row.
fn input_of(model: &Field, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let held = cx.default_global::<Fields>().held.get(&model.id);
    let kept = held.map(|held| (held.input.clone(), held.model == *model));
    if let Some((input, same)) = kept {
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        if same || (focused && !orphaned(&model.id)) {
            return input;
        }
        if focused {
            let id = model.id.clone();
            cx.defer(move |cx| end(&id, End::Cancel, cx));
        }
    }
    let value = SharedString::from(model.value.clone());
    let hint = (model.placeholder.as_ref()).map(|text| SharedString::from(text.to_string()));
    let input = cx.new(|cx| {
        let state = InputState::new(window, cx).default_value(value);
        match hint {
            Some(hint) => state.placeholder(hint),
            None => state,
        }
    });
    let id = model.id.clone();
    let events = cx.subscribe(&input, move |_, event: &InputEvent, cx| match event {
        InputEvent::PressEnter { .. } => end(&id, End::Enter, cx),
        InputEvent::Blur => end(&id, End::Blur, cx),
        InputEvent::Change | InputEvent::Focus => {}
    });
    let held = Held {
        input: input.clone(),
        model: model.clone(),
        _events: events,
    };
    cx.default_global::<Fields>()
        .held
        .insert(model.id.clone(), held);
    input
}

/// Asks for the field `id` to be given the keys, with its text selected,
/// when this frame draws it: what Command+L and a new tab ask of the
/// address field, and a rename of a sidebar row. One not drawn in time is
/// let go, and the app told the field closed, so the edit it began for it
/// does not take the keys unseen.
pub(super) fn want(id: ControlId, cx: &mut App) {
    let at = Instant::now();
    cx.default_global::<Fields>().wanted = Some((id.clone(), at));
    cx.spawn(async move |cx| {
        cx.background_executor().timer(WANTED_FOR).await;
        cx.update(|cx| {
            let fields = cx.default_global::<Fields>();
            if fields.wanted.as_ref() == Some(&(id.clone(), at)) {
                fields.wanted = None;
                canvas::dispatch(Event::FieldClosed(id));
            }
        });
    })
    .detach();
}

/// The input of `model` alone, as wide as what it is put in. `address` is
/// one set into the dock's bar, which it nearly fills.
pub(super) fn input(model: &Field, address: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    input_styled(model, address, FieldStyle::default(), window, cx)
}

/// How a mod draws a field over the app's own look: its corner radius, its
/// fill, its edge and its edge's colour while it has the keys. Each left out
/// keeps the app's. A field a mod styles shows its focus on its own edge:
/// the Kit's ring sits outside it, rounded, and would undo a square look.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FieldStyle {
    /// The corner radius, in points.
    pub radius: Option<f32>,
    /// The fill.
    pub background: Option<Hsla>,
    /// The edge's colour.
    pub border: Option<Hsla>,
    /// The edge's colour while the field has the keys.
    pub focus: Option<Hsla>,
}

impl FieldStyle {
    /// Whether a mod set any of it.
    pub(crate) fn is_set(self) -> bool {
        self.radius.is_some()
            || self.background.is_some()
            || self.border.is_some()
            || self.focus.is_some()
    }

    pub(crate) fn over(self, input: Input, focused: bool) -> Input {
        let focus = self
            .focus
            .unwrap_or_else(|| theme::solid(theme::focus_ring()));
        input
            .when_some(self.radius, |this, radius| {
                this.rounded(crate::theme::corner(radius))
            })
            .when_some(self.background, Styled::bg)
            .when_some(self.border, Styled::border_color)
            .when(self.is_set(), |this| this.focus_bordered(false))
            .when(self.is_set() && focused, |this| this.border_color(focus))
    }
}

fn input_styled(
    model: &Field,
    address: bool,
    style: FieldStyle,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let input = input_of(model, window, cx);
    if wanted(cx).as_ref() == Some(&model.id) {
        let fields = cx.default_global::<Fields>();
        fields.wanted = None;
        if in_a_row(&model.id) {
            fields.inline = Some(model.id.clone());
        }
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
    }
    let (id, label) = (model.id.clone(), model.label.to_string());
    // A number's caption is inside its box, before the digits.
    let inside = (model.caption.as_ref())
        .filter(|_| model.width == FieldWidth::Short)
        .map(|text| SharedString::from(text.to_string()));
    let focused = input.read(cx).focus_handle(cx).is_focused(window);
    let ring = theme::solid(theme::focus_ring());
    div()
        .id(SharedString::from(model.id.as_str().to_owned()))
        .relative()
        .w_full()
        // Escape drops what was typed before the input sees the key.
        .capture_action(move |_: &Escape, _, cx| end(&id, End::Cancel, cx))
        // An address says what it is with its placeholder.
        .when(!address, |this| this.tooltip(crate::tip::view(label)))
        // An address is read and typed into more than a number is.
        .child(style.over(
            if address {
                // The Kit fills an input with the panel's colour, which is the
                // bar's own: an address is set into the bar with the input's.
                // The Kit's ring is wider than the room the bar leaves an
                // address, which shows its focus with its edge and a line
                // around that.
                // The Kit's own `Input::h` sizes a multi-line input only.
                Styled::h(Input::new(&input).small(), px(ADDRESS_HEIGHT))
                    .text_size(px(12.0))
                    .rounded(crate::theme::corner_full())
                    .px(crate::theme::space(3.0))
                    .bg(theme::solid(theme::input()))
                    .focus_bordered(false)
                    .when(focused, |this| this.border_color(ring))
            } else if model.width == FieldWidth::Wide {
                Input::new(&input).small().text_size(px(12.0))
            } else {
                // A number sits in a row of a list, which is filled when it is
                // the current one: the input's own colour sets it apart.
                Input::new(&input)
                    .xsmall()
                    .bg(theme::solid(theme::input()))
                    .when_some(inside, |this, caption| {
                        this.prefix(
                            div()
                                .text_color(theme::tinted(theme::text_muted()))
                                .child(caption),
                        )
                    })
            },
            focused,
        ))
        .when(address && focused && !style.is_set(), |this| {
            this.child(
                div()
                    .absolute()
                    .inset(px(-1.0))
                    .rounded(crate::theme::corner_full())
                    .border(crate::theme::line())
                    .border_color(ring.opacity(0.5)),
            )
        })
        .child(mark(&model.id))
        .into_any_element()
}

/// `model` as a control of a row: its caption, then its input at the width
/// it asks for. An address takes that as its least width and grows into
/// whatever room its row has left.
pub(crate) fn field(model: &Field, window: &mut Window, cx: &mut App) -> AnyElement {
    field_styled(model, FieldStyle::default(), window, cx)
}

/// The input of `model` alone, as a row's label it stands in for: no
/// caption and no least width, with a mod's `style` over the app's look.
pub(crate) fn inline_styled(
    model: &Field,
    style: FieldStyle,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    input_styled(model, false, style, window, cx)
}

/// [`field`], drawn with a mod's `style` over the app's look.
pub(crate) fn field_styled(
    model: &Field,
    style: FieldStyle,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let caption = (model.caption.as_ref())
        .filter(|_| model.width != FieldWidth::Short)
        .map(|text| SharedString::from(text.to_string()));
    let grows = model.width == FieldWidth::Wide;
    let least = px(width(model.width));
    h_flex()
        .gap(crate::theme::space(1.0))
        .items_center()
        .text_size(px(12.0))
        .when(grows, |this| this.flex_1().min_w(least))
        .children(caption)
        .child(
            div()
                .map(|this| if grows { this.flex_1() } else { this.w(least) })
                .child(input_styled(model, grows, style, window, cx)),
        )
        .into_any_element()
}

/// Whether `focused` is the focus of a field being typed in.
pub(super) fn holds_focus(focused: &FocusHandle, window: &Window, cx: &mut App) -> bool {
    let inputs: Vec<Entity<InputState>> = (cx.default_global::<Fields>().held.values())
        .map(|held| held.input.clone())
        .collect();
    (inputs.iter()).any(|input| input.read(cx).focus_handle(cx).contains(focused, window))
}

/// The field being typed in, by name, and its text as typed so far.
pub(crate) fn typed(window: &Window, cx: &mut App) -> Option<(ControlId, String)> {
    let held: Vec<(ControlId, Entity<InputState>)> = (cx.default_global::<Fields>().held.iter())
        .map(|(id, held)| (id.clone(), held.input.clone()))
        .collect();
    held.into_iter().find_map(|(id, input)| {
        let state = input.read(cx);
        (state.focus_handle(cx).is_focused(window)).then(|| (id, state.value().to_string()))
    })
}

/// Whether the field `id` is being typed in.
pub(super) fn is_focused(id: &ControlId, window: &Window, cx: &mut App) -> bool {
    let input = (cx.default_global::<Fields>().held.get(id)).map(|held| held.input.clone());
    input.is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window))
}

/// Whether `id` is the field opened in place of its label, or a row's
/// name asked to be given the keys, which opens there to take them.
pub(super) fn is_inline(id: &ControlId, cx: &mut App) -> bool {
    cx.default_global::<Fields>().inline.as_ref() == Some(id)
        || (in_a_row(id) && wanted(cx).as_ref() == Some(id))
}
