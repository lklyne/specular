//! A click `control.press` delivers lands on the mark its press was taken
//! against, or on nothing.

mod queue;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, TestAppContext, Window, WindowHandle,
    base::Root, div, px,
};
use specular_interact::{ControlId, MarkClick};

use super::{TOLD, click, pressing, publish};
use crate::mods::owner::owned;
use crate::view::{begin_marks, deliver_next, mod_mark, pointer_held};

thread_local! {
    /// The buttons clicked, by label, in order.
    static CLICKED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    /// Each hover change of the hover box: whether it is hovered, and
    /// whether a delivered click was being handled then.
    static HOVERS: RefCell<Vec<(bool, bool)>> = const { RefCell::new(Vec::new()) };
}

/// No button clicked.
pub(super) const NOTHING: [&str; 0] = [];

type Draw = Rc<dyn Fn() -> AnyElement>;

/// The clicks waiting for the window, as `control.press` leaves them.
type Queue = Rc<RefCell<VecDeque<MarkClick>>>;

/// A window drawing whatever `draw` holds now, delivering a click from
/// `queue` after each frame as the root view does.
struct Host {
    draw: Rc<RefCell<Draw>>,
    queue: Queue,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        begin_marks();
        let held = |cx: &gpui_kit::App| pointer_held(false, false, false, cx);
        deliver_next(&self.queue, held, window, cx);
        let draw = self.draw.borrow().clone();
        div().size_full().relative().child(draw())
    }
}

/// A 40-point button at `x`, marked `mark`, noting its clicks as `label`.
pub(super) fn button(label: &'static str, mark: &str, x: f32) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(label)
        .absolute()
        .left(px(x))
        .top_0()
        .size(px(40.0))
        .on_click(move |_, _, _| CLICKED.with_borrow_mut(|clicked| clicked.push(label)))
        .child(mod_mark(&ControlId::from(mark.to_owned())))
}

pub(super) struct Opened {
    pub(super) window: WindowHandle<Root>,
    draw: Rc<RefCell<Draw>>,
    /// The window's clicks waiting to be delivered.
    pub(super) queue: Queue,
}

pub(super) fn open(cx: &mut TestAppContext, draw: impl Fn() -> AnyElement + 'static) -> Opened {
    cx.update(gpui_kit::init);
    let draw: Rc<RefCell<Draw>> = Rc::new(RefCell::new(Rc::new(draw)));
    let queue = Queue::default();
    let (held, waiting) = (Rc::clone(&draw), Rc::clone(&queue));
    let window = cx.update(|cx| {
        let (window, _) = gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Host {
                draw: held,
                queue: waiting,
            })
        })
        .expect("a test window");
        window.downcast::<Root>().expect("the Kit's root")
    });
    let opened = Opened {
        window,
        draw,
        queue,
    };
    opened.frame(cx);
    opened
}

impl Opened {
    /// Draws a frame of what the window holds now.
    pub(super) fn frame(&self, cx: &mut TestAppContext) {
        cx.update_window(self.window.into(), |_, window, cx| {
            window.refresh();
            window.render_frame(cx);
        })
        .expect("the window");
    }

    /// Draws `draw` from now on, and a frame of it.
    pub(super) fn redraw(&self, cx: &mut TestAppContext, draw: impl Fn() -> AnyElement + 'static) {
        *self.draw.borrow_mut() = Rc::new(draw);
        self.frame(cx);
    }

    /// Tells the app of the marks drawn, and their generation now.
    pub(super) fn publish(&self, cx: &mut TestAppContext) -> (u64, Vec<String>) {
        cx.update_window(self.window.into(), |_, window, _| publish(window))
            .expect("the window");
        TOLD.with_borrow(|told| {
            let names = told.marks.iter().map(|mark| mark.id.to_string()).collect();
            (told.generation, names)
        })
    }

    /// Delivers a click on `id` taken against `generation`; the labels it
    /// reached.
    pub(super) fn click(
        &self,
        cx: &mut TestAppContext,
        id: &str,
        generation: u64,
    ) -> Vec<&'static str> {
        self.click_held(cx, id, generation, false)
    }

    /// [`click`](Self::click) with a mouse button down or not, as the
    /// system would say.
    pub(super) fn click_held(
        &self,
        cx: &mut TestAppContext,
        id: &str,
        generation: u64,
        buttons: bool,
    ) -> Vec<&'static str> {
        CLICKED.with_borrow_mut(Vec::clear);
        let asked = MarkClick {
            id: ControlId::from(id.to_owned()),
            generation,
            ticket: 1,
        };
        cx.update_window(self.window.into(), |_, window, cx| {
            let held = pointer_held(buttons, false, false, cx);
            click(&asked, held, window, cx);
        })
        .expect("the window");
        cx.run_until_parked();
        CLICKED.with_borrow(Clone::clone)
    }

    /// The labels clicked since [`click`](Self::click) last cleared them.
    pub(super) fn clicked() -> Vec<&'static str> {
        CLICKED.with_borrow(Clone::clone)
    }
}

#[gpui_kit::test]
fn a_click_lands_on_the_mark_its_press_was_taken_against_or_on_nothing(cx: &mut TestAppContext) {
    let opened = open(cx, || {
        owned(
            "one",
            1,
            div()
                .size_full()
                .child(button("go", "a.go", 0.0))
                .child(button("stop", "a.stop", 60.0))
                .into_any_element(),
        )
    });
    let (first, names) = opened.publish(cx);
    assert_eq!(names, ["a.go", "a.stop"]);
    assert_eq!(opened.click(cx, "a.go", first), ["go"]);

    // The same names, in the same places, now drawn by another copy: the
    // press taken before is not delivered to it.
    opened.redraw(cx, || {
        owned(
            "two",
            1,
            div()
                .size_full()
                .child(button("other go", "a.go", 0.0))
                .child(button("other stop", "a.stop", 60.0))
                .into_any_element(),
        )
    });
    assert_eq!(opened.click(cx, "a.go", first), NOTHING);
    let (second, _) = opened.publish(cx);
    assert_ne!(second, first);
    assert_eq!(opened.click(cx, "a.go", second), ["other go"]);
    // A name the window no longer draws is not clicked.
    opened.redraw(cx, || button("other go", "a.go", 0.0).into_any_element());
    let (third, _) = opened.publish(cx);
    assert_eq!(opened.click(cx, "a.stop", third), NOTHING);
}

/// The same copy loaded again (its script saved, or its block switched to
/// a clone) draws the same names in the same places from a new view: a
/// press taken against the view before is not delivered to the new one.
#[gpui_kit::test]
fn a_click_taken_before_a_reload_does_not_reach_the_reloaded_view(cx: &mut TestAppContext) {
    let opened = open(cx, || {
        owned("one", 1, button("go", "a.go", 0.0).into_any_element())
    });
    let (before, _) = opened.publish(cx);
    opened.redraw(cx, || {
        owned(
            "one",
            2,
            button("reloaded go", "a.go", 0.0).into_any_element(),
        )
    });
    assert_eq!(opened.click(cx, "a.go", before), NOTHING);
    let (after, _) = opened.publish(cx);
    assert_ne!(after, before);
    assert_eq!(opened.click(cx, "a.go", after), ["reloaded go"]);
}

/// A mod's view that draws its button through `deferred`.
struct Deferring;

impl Render for Deferring {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(gpui_kit::deferred(button("go", "a.go", 0.0)))
    }
}

/// A mark a mod draws through `deferred` is laid out outside its view's
/// wrapper, and still belongs to the instance whose view built it.
#[gpui_kit::test]
fn a_deferred_mark_belongs_to_the_view_that_built_it(cx: &mut TestAppContext) {
    let view: gpui_kit::AnyView = cx.update(|cx| cx.new(|_| Deferring)).into();
    let first = view.clone();
    let opened = open(cx, move || {
        owned("one", 1, first.clone().into_any_element())
    });
    let (before, names) = opened.publish(cx);
    assert_eq!(names, ["a.go"]);
    opened.redraw(cx, move || owned("one", 2, view.clone().into_any_element()));
    assert_eq!(opened.click(cx, "a.go", before), NOTHING);
}

/// A press at a mark's middle is tested for reaching it at the point the
/// click lands, in whole points: a blocker over the fraction the rounding
/// moves it onto keeps the mark from being listed.
#[gpui_kit::test]
fn a_mark_is_reached_where_its_click_lands(cx: &mut TestAppContext) {
    // A 3-point button at 10: its middle is 11.5, its click lands at 12,
    // which the blocker from 11.75 covers and the middle is not under.
    let opened = open(cx, || {
        div()
            .size_full()
            .child(
                div()
                    .id("narrow")
                    .absolute()
                    .left(px(10.0))
                    .top(px(10.0))
                    .w(px(3.0))
                    .h(px(3.0))
                    .on_click(|_, _, _| CLICKED.with_borrow_mut(|clicked| clicked.push("narrow")))
                    .child(mod_mark(&ControlId::from("a.narrow".to_owned()))),
            )
            .child(
                div()
                    .absolute()
                    .left(px(11.75))
                    .top_0()
                    .w(px(20.0))
                    .h(px(40.0))
                    .occlude(),
            )
            .into_any_element()
    });
    let (generation, names) = opened.publish(cx);
    assert_eq!(names, Vec::<String>::new());
    assert_eq!(opened.click(cx, "a.narrow", generation), NOTHING);
}

/// A name marked twice is its frontmost mark a press reaches, in what the
/// app is told and where the click lands.
#[gpui_kit::test]
fn a_name_drawn_twice_is_its_frontmost_reachable_mark(cx: &mut TestAppContext) {
    let opened = open(cx, || {
        div()
            .size_full()
            .child(button("back", "dup", 0.0))
            .child(button("front", "dup", 60.0))
            .into_any_element()
    });
    let (generation, names) = opened.publish(cx);
    assert_eq!(names, ["dup"]);
    assert_eq!(opened.click(cx, "dup", generation), ["front"]);

    // Covered, the front one is not reached: the one behind is.
    opened.redraw(cx, || {
        div()
            .size_full()
            .child(button("back", "dup", 0.0))
            .child(button("front", "dup", 60.0))
            .child(
                div()
                    .absolute()
                    .left(px(50.0))
                    .top_0()
                    .size(px(60.0))
                    .occlude(),
            )
            .into_any_element()
    });
    let (generation, names) = opened.publish(cx);
    assert_eq!(names, ["dup"]);
    assert_eq!(opened.click(cx, "dup", generation), ["back"]);
}

/// A mod's hover callback the delivered click sets off, moving in and
/// moving back out, runs while the window's own commands are refused.
#[gpui_kit::test]
fn the_guard_holds_through_the_hover_the_click_sets_off(cx: &mut TestAppContext) {
    let opened = open(cx, || {
        div()
            .id("hover box")
            .absolute()
            .left(px(100.0))
            .top(px(100.0))
            .size(px(40.0))
            .on_hover(|hovered, _, _| {
                HOVERS.with_borrow_mut(|hovers| hovers.push((*hovered, pressing())));
            })
            .child(button("go", "a.go", 0.0))
            .into_any_element()
    });
    let (generation, _) = opened.publish(cx);
    assert_eq!(opened.click(cx, "a.go", generation), ["go"]);
    assert_eq!(
        HOVERS.with_borrow(Clone::clone),
        [(true, true), (false, true)]
    );
    assert!(!pressing(), "the guard ends with the click");
}

/// A mark is listed only painted, in view and under nothing that blocks
/// the mouse: not in an invisible box (a head's buttons before the pointer
/// is on it), not cut off by a clip, not under a scrim.
#[gpui_kit::test]
fn a_mark_is_drawn_only_painted_in_view_and_uncovered(cx: &mut TestAppContext) {
    let opened = open(cx, || {
        div()
            .size_full()
            .child(button("shown", "a.shown", 0.0))
            .child(div().invisible().child(button("hidden", "a.hidden", 60.0)))
            .child(
                div()
                    .absolute()
                    .left(px(120.0))
                    .size(px(40.0))
                    .overflow_hidden()
                    .child(button("clipped", "a.clipped", 100.0)),
            )
            .child(button("covered", "a.covered", 200.0))
            .child(div().absolute().left(px(200.0)).size(px(40.0)).occlude())
            .into_any_element()
    });
    let (generation, names) = opened.publish(cx);
    assert_eq!(names, ["a.shown"]);
    assert_eq!(opened.click(cx, "a.hidden", generation), NOTHING);
}
