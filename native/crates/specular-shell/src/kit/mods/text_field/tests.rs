//! A mod's field drawn out of sight never takes the keys: its `autofocus`
//! waits until the field is drawn where it can be seen.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyView, AppContext as _, Context, Focusable as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, Window, div,
};
use specular_mods::{HostValue, Revisions};

use super::{HELD, field};
use crate::mods::owner::owned;
use crate::view::FieldStyle;

/// A mod's view drawing one field that asks for the keys.
struct Fielding {
    revisions: Rc<RefCell<Revisions>>,
}

impl Render for Fielding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let props = HostValue::Object(vec![
            ("id".to_owned(), "probe".into()),
            ("autofocus".to_owned(), true.into()),
        ]);
        let style = FieldStyle::default();
        div()
            .size_full()
            .child(field(&props, style, &self.revisions, window, cx))
    }
}

/// The window: the view out of sight, as a copy on trial is drawn, or
/// owned by its copy, as one in its block is.
struct Host {
    view: AnyView,
    in_sight: Rc<Cell<bool>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let view = self.view.clone().into_any_element();
        let view = if self.in_sight.get() {
            owned("probe", 1, view)
        } else {
            view
        };
        div().size_full().child(view)
    }
}

#[gpui_kit::test]
fn a_field_drawn_out_of_sight_takes_the_keys_only_once_in_sight(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let in_sight = Rc::new(Cell::new(false));
    let shown = Rc::clone(&in_sight);
    let window = cx.update(|cx| {
        let opened = gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |_, cx| {
            let revisions = Rc::new(RefCell::new(Revisions::default()));
            let view: AnyView = cx.new(|_| Fielding { revisions }).into();
            cx.new(|_| Host {
                view,
                in_sight: shown,
            })
        });
        opened.expect("a test window").0
    });
    let focused = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.refresh();
            window.render_frame(cx);
            let input = HELD.with(|held| held.borrow().get("probe").map(|f| f.input.clone()));
            input.is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window))
        })
        .expect("the window")
    };
    assert!(!focused(cx), "out of sight, the field has no keys");
    in_sight.set(true);
    assert!(focused(cx), "in sight, its autofocus takes them");
}
