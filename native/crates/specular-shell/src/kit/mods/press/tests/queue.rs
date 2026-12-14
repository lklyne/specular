//! When a click `control.press` accepted is delivered: in the order the
//! presses were taken, one a frame, and never while the pointer is held.

use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, PlatformInput, Render,
    StatefulInteractiveElement as _, Styled as _, TestAppContext, Window, div, point, px,
};
use specular_interact::{ControlId, MarkClick};

use super::{NOTHING, Opened, button, open};

fn two_buttons(cx: &mut TestAppContext) -> Opened {
    open(cx, || {
        div()
            .size_full()
            .child(button("go", "a.go", 0.0))
            .child(button("stop", "a.stop", 60.0))
            .into_any_element()
    })
}

/// Two presses on different marks, taken before the window draws, go
/// through the window's queue in the order they were taken, the first
/// asking for the frame that delivers the second.
#[gpui_kit::test]
fn waiting_clicks_are_delivered_in_the_order_they_were_taken(cx: &mut TestAppContext) {
    let opened = two_buttons(cx);
    let (generation, _) = opened.publish(cx);
    let asked = |id: &str, ticket| MarkClick {
        id: ControlId::from(id.to_owned()),
        generation,
        ticket,
    };
    (opened.queue.borrow_mut()).extend([asked("a.stop", 2), asked("a.go", 3)]);
    super::CLICKED.with_borrow_mut(Vec::clear);
    opened.frame(cx);
    cx.run_until_parked();
    assert_eq!(Opened::clicked(), ["stop", "go"], "in the order taken");
    assert!(opened.queue.borrow().is_empty());
}

/// A mouse button down (as the system says it, here given) keeps the
/// click from being delivered, and with none down it is.
#[gpui_kit::test]
fn no_click_is_delivered_while_a_button_is_down(cx: &mut TestAppContext) {
    let opened = two_buttons(cx);
    let (generation, _) = opened.publish(cx);
    assert_eq!(opened.click_held(cx, "a.go", generation, true), NOTHING);
    assert_eq!(opened.click_held(cx, "a.go", generation, false), ["go"]);
}

/// What a drag shows under the pointer.
struct Ghost;

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

/// A drag held in the window, begun after the press was taken, keeps the
/// click from being delivered: its move would carry the drag along and its
/// release would end it.
#[gpui_kit::test]
fn no_click_is_delivered_while_a_drag_is_held(cx: &mut TestAppContext) {
    let opened = open(cx, || {
        div()
            .size_full()
            .child(button("go", "a.go", 0.0))
            .child(
                div()
                    .id("handle")
                    .absolute()
                    .left(px(100.0))
                    .top(px(100.0))
                    .size(px(40.0))
                    .on_drag(1_u32, |_, _, _, cx| cx.new(|_| Ghost)),
            )
            .into_any_element()
    });
    let (generation, _) = opened.publish(cx);
    let (from, to) = (point(px(110.0), px(110.0)), point(px(130.0), px(130.0)));
    cx.update_window(opened.window.into(), |_, window, cx| {
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::default(),
            }),
            cx,
        );
    })
    .expect("the window");
    assert!(cx.update(|cx| cx.has_active_drag()), "the drag began");
    assert_eq!(opened.click(cx, "a.go", generation), NOTHING);
}
