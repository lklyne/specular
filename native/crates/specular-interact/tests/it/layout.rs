//! The layout files (ADR 0055, ADR 0059): what they read and write, a file
//! in the old five-region shape read as the tree it means, where the tree
//! puts the canvas, a bad save that leaves the last good layout in force, and
//! the sidebar holding the title bar while it reaches the window's top.

use std::collections::BTreeMap;

use serde_json::json;
use specular_interact::{
    Appearance, Content, Frame, HiddenWord, LIGHTS_INSET, Layout, LayoutFile, Material, NodeKind,
    Overlay, Region, SHIPPED_THEMES, Shown, ThemeFile, Toggles, TrafficLights, place,
    traffic_lights_at,
};

#[test]
fn every_shipped_layout_reads_back_as_written() {
    for theme in SHIPPED_THEMES {
        let name = theme.name;
        let layout = Layout::parse(theme.layout).unwrap_or_else(|error| panic!("{name}: {error}"));
        if let Some(colors) = theme.colors {
            serde_json::from_str::<ThemeFile>(colors)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
        }
        assert_eq!(
            Layout::parse(&layout.to_text()),
            Ok(layout.clone()),
            "{name}"
        );
    }
    let toggles =
        Toggles::parse(r#"{ "hidden": { "dock": true, "tool.page": false } }"#).expect("toggles");
    assert_eq!(Toggles::parse(&toggles.to_text()), Ok(toggles));
}

#[test]
fn a_root_moves_or_hides_the_window_buttons_borders_the_window_and_rounds_the_controls() {
    let canvas = r#""children": [{ "id": "canvas", "type": "block", "content": "canvas" }]"#;
    let read = |root: &str| {
        Layout::parse(&format!(r#"{{ "type": "column", {root} {canvas} }}"#)).expect("a layout")
    };
    let hidden = read(r#""traffic_lights": "hidden", "radius": 0,"#);
    assert_eq!(
        hidden.look.traffic_lights,
        TrafficLights::Hidden(HiddenWord::Hidden)
    );
    assert_eq!(hidden.look.radius, Some(0.0));
    let moved = read(
        r##""traffic_lights": { "x": 10, "y": 6 }, "padding": [0, 6],
            "window_border": { "width": 1, "color": "#000" },"##,
    );
    let border = moved.look.window_border.as_ref().expect("a window border");
    assert_eq!((border.width, border.color.as_str()), (1.0, "#000"));
    let canvas = (place(
        &moved,
        &Toggles::default(),
        shown(),
        Frame::sized(800.0, 600.0),
    ))
    .into_iter()
    .find(|placed| placed.node.content == Some(Content::Canvas))
    .map(|placed| placed.frame);
    assert_eq!(
        canvas.map(|frame| (frame.x, frame.width)),
        Some((6.0, 788.0)),
        "the root's padding insets the chrome from the window's sides"
    );
    assert_eq!(
        moved.look.traffic_lights,
        TrafficLights::At { x: 10.0, y: 6.0 }
    );
    let native = read("");
    assert!(native.look.traffic_lights.is_native());
    for layout in [hidden, moved, native] {
        assert_eq!(Layout::parse(&layout.to_text()), Ok(layout.clone()));
    }
}

#[test]
fn a_theme_sets_the_radius_spacing_lines_and_fonts_once_and_a_layout_goes_over_it() {
    let retro: ThemeFile = serde_json::from_str(
        r##"{ "appearance": "light", "radius": 0, "font": "Geneva", "font_size": 12,
              "spacing": 3, "border_width": 2,
              "colors": { "hover": "#000", "hoverText": "#fff" } }"##,
    )
    .expect("a theme");
    let themes = BTreeMap::from([("retro".to_owned(), retro)]);
    let root = |keys: &str| {
        Layout::parse(&format!(
            r#"{{ "type": "column", "theme": "retro", {keys}
                "children": [{{ "id": "canvas", "type": "block", "content": "canvas" }}] }}"#
        ))
        .expect("a layout")
    };
    let themed = root("").look.resolve(Appearance::Dark, &themes);
    assert_eq!(
        (themed.radius, themed.font.as_deref(), themed.font_size),
        (Some(0.0), Some("Geneva"), Some(12.0))
    );
    assert_eq!(
        (themed.spacing, themed.border_width),
        (Some(3.0), Some(2.0))
    );
    assert_eq!(themed.appearance, Some(Appearance::Light));
    assert_eq!(
        themed.colors.get("hoverText").map(String::as_str),
        Some("#fff")
    );
    let over = root(r#""font": "Monaco", "radius": 2, "border_width": 1,"#)
        .look
        .resolve(Appearance::Light, &themes);
    assert_eq!(
        (over.radius, over.font.as_deref(), over.font_size),
        (Some(2.0), Some("Monaco"), Some(12.0))
    );
    assert_eq!((over.spacing, over.border_width), (Some(3.0), Some(1.0)));
}

#[test]
fn a_block_is_glass_blur_or_sidebar_and_keeps_it_through_a_save() {
    let layout = Layout::parse(
        r##"{ "type": "row", "children": [
            { "id": "side", "type": "block", "material": "sidebar" },
            { "id": "chat", "type": "block", "content": { "panel": "chat" },
              "material": "glass", "background": "#ffffff14" },
            { "id": "canvas", "type": "block", "content": "canvas" },
            { "id": "card", "type": "block", "material": "blur" } ] }"##,
    )
    .expect("a layout");
    let material = |id: &str| layout.root.find(id).and_then(|node| node.material);
    assert_eq!(
        (material("chat"), material("card"), material("canvas")),
        (Some(Material::Glass), Some(Material::Blur), None)
    );
    assert_eq!(material("side"), Some(Material::Sidebar));
    assert_eq!(Layout::parse(&layout.to_text()), Ok(layout.clone()));
}

#[test]
fn a_region_shaped_file_reads_as_the_tree_it_means() {
    let text = r#"{
        "toolbar": { "mod": "my-tools", "props": { "hidden": ["tool.inspect"], "size": [1, "x"] } },
        "sidebar": { "hidden": true },
        "toast": { "mod": "toast" }
    }"#;
    let layout = Layout::parse(text).expect("a layout");
    assert_eq!(layout.fill(Region::Toolbar), Some("my-tools"));
    let toolbar = layout.node("toolbar").and_then(|node| node.mod_content());
    assert_eq!(
        toolbar.map(|(_, props)| props["size"].clone()),
        Some(json!([1, "x"]))
    );
    assert!(layout.hides("sidebar") && layout.hides("tool.inspect"));
    assert!(!layout.hides("tabs") && !layout.hides("tool.select"));
    assert_eq!(
        layout.fill(Region::Tabs),
        None,
        "a region left out is the app's own"
    );
    assert_eq!(
        layout.overlay(Overlay::Toast).fill.as_deref(),
        Some("toast")
    );
    assert_eq!(Layout::parse(&layout.to_text()), Ok(layout));
}

/// The window's own chrome, the sidebar open, the tools docked, the right
/// panel 300 wide.
fn shown() -> Shown {
    Shown {
        covers: true,
        sidebar: true,
        tools_docked: true,
        item_dock: false,
        chat: Some(300.0),
        sidebar_width: None,
        sidebar_slide: None,
    }
}

#[test]
fn the_canvas_is_where_the_tree_puts_it() {
    let classic = Layout::classic();
    let right_sidebar = r#"{ "type": "column", "children": [
        { "id": "tabs", "type": "block", "size": { "px": 38 }, "content": { "panel": "tabs" } },
        { "type": "row", "gap": 4, "padding": 8, "children": [
            { "type": "block", "size": { "weight": 2 }, "content": "canvas" },
            { "id": "sidebar", "type": "block", "size": { "px": 392 }, "content": { "mod": "sidebar" } } ] },
        { "id": "status", "type": "block", "size": { "px": 24 }, "content": { "mod": "status" } } ] }"#;
    let right_sidebar = Layout::parse(right_sidebar).expect("a layout");
    let hidden_tabs = Toggles::parse(r#"{ "hidden": { "tabs": true } }"#).expect("toggles");
    let closed = Shown {
        sidebar: false,
        tools_docked: false,
        chat: None,
        ..shown()
    };
    let window = Frame::sized(1200.0, 800.0);
    for (layout, toggles, shown, want) in [
        (
            &classic,
            Toggles::default(),
            shown(),
            Frame {
                x: 292.0,
                y: 38.0,
                width: 608.0,
                height: 762.0,
            },
        ),
        (
            &classic,
            Toggles::default(),
            closed,
            Frame {
                x: 0.0,
                y: 38.0,
                width: 1200.0,
                height: 762.0,
            },
        ),
        (
            &classic,
            hidden_tabs.clone(),
            shown(),
            Frame {
                x: 292.0,
                y: 0.0,
                width: 608.0,
                height: 800.0,
            },
        ),
        (
            &right_sidebar,
            Toggles::default(),
            shown(),
            Frame {
                x: 8.0,
                y: 46.0,
                width: 788.0,
                height: 722.0,
            },
        ),
        (
            &right_sidebar,
            Toggles::default(),
            closed,
            Frame {
                x: 8.0,
                y: 46.0,
                width: 1184.0,
                height: 722.0,
            },
        ),
    ] {
        let canvas = (place(layout, &toggles, shown, window).into_iter())
            .find(|placed| placed.node.content == Some(Content::Canvas))
            .map(|placed| placed.frame);
        assert_eq!(canvas, Some(want), "{shown:?} {toggles:?}");
    }
}

#[test]
fn a_rounded_node_rounds_the_corners_it_shares_and_cuts_the_canvas() {
    // The shipped layout's card: 4 points in on the window, its radius
    // concentric with the window's 16.
    let layout = Layout::shipped();
    let window = Frame::sized(1200.0, 800.0);
    let closed = Shown {
        sidebar: false,
        tools_docked: false,
        chat: None,
        ..shown()
    };
    let corners = |tl, tr, br, bl| specular_interact::Corners {
        top_left: tl,
        top_right: tr,
        bottom_right: br,
        bottom_left: bl,
    };
    let (round, square) = (12.0, 0.0);
    for (shown, cut, rounded) in [
        (
            shown(),
            Frame {
                x: 262.0,
                y: 4.0,
                width: 634.0,
                height: 792.0,
            },
            vec![
                ("card", corners(round, round, round, round)),
                ("tabs", corners(round, round, square, square)),
                ("toolbar", corners(square, square, square, round)),
                ("chat", corners(square, square, round, square)),
                ("sidebar", corners(square, square, square, square)),
            ],
        ),
        (
            closed,
            Frame {
                x: 4.0,
                y: 4.0,
                width: 1192.0,
                height: 792.0,
            },
            vec![("tabs", corners(round, round, square, square))],
        ),
    ] {
        let placed = place(&layout, &Toggles::default(), shown, window);
        let all = specular_interact::corners(&placed, window, 16.0);
        for (id, want) in rounded {
            let at = (placed.iter()).position(|placed| placed.node.is(id));
            assert_eq!(at.map(|at| all[at]), Some(want), "{id} {shown:?}");
        }
        let (frame, cut_corners) = specular_interact::canvas_clip(&placed, window, 16.0)
            .expect("the card cuts the canvas");
        assert_eq!(frame, cut, "{shown:?}");
        let right = if shown.chat.is_some() { square } else { round };
        assert_eq!(
            cut_corners,
            corners(round, right, right, round),
            "{shown:?}"
        );
    }
    // A layout with no rounded node leaves the canvas the whole window.
    let classic = Layout::classic();
    let placed = place(&classic, &Toggles::default(), shown(), window);
    assert_eq!(specular_interact::canvas_clip(&placed, window, 16.0), None);
}

#[test]
fn a_bad_save_keeps_the_last_good_layout_and_says_why() {
    let mut file = LayoutFile::default();
    assert_eq!(file.read(r#"{ "dock": { "hidden": true } }"#), None);
    let good = file.layout().clone();
    assert!(good.hides("dock"));
    for (bad, why) in [
        (r#"{ "dock": { "hidden": tru"#, "line 1"),
        (r#"{ "toolbr": {} }"#, "unknown field `toolbr`"),
        (r#"{ "dock": { "hiden": true } }"#, "unknown field `hiden`"),
        (r#""toolbar""#, "a layout is a JSON object"),
        (
            r#"{ "type": "row", "children": [] }"#,
            "one block with \"content\": \"canvas\"",
        ),
        (
            r#"{ "type": "row", "children": [{ "type": "block", "content": "canvas" }, { "type": "block", "content": { "panel": "dock" } }] }"#,
            "no panel `dock`",
        ),
        (
            r#"{ "type": "row", "children": [{ "id": "a", "type": "block", "content": "canvas" }, { "id": "a", "type": "block" }] }"#,
            "two nodes have the id `a`",
        ),
        (
            r#"{ "type": "row", "children": [{ "type": "block", "content": "canvas" }, { "type": "block", "material": "frost" }] }"#,
            "unknown variant `frost`",
        ),
    ] {
        let error = file.read(bad).map_or_default(ToString::to_string);
        assert!(error.contains(why), "{bad}: {error}");
        assert_eq!(file.layout(), &good, "{bad}");
    }
    assert_eq!(file.read("{}"), None);
    assert!(!file.layout().hides("dock"), "a good save replaces it");
    assert!(file.error().is_none());
}

#[test]
fn a_sidebar_shown_up_to_the_top_holds_the_traffic_lights_and_its_toggle() {
    use specular_interact::{Action, Event, SidebarAction, state};
    let mut app = specular_testkit::TestApp::with_pages(1);
    app.send(Event::ShellChrome);
    let strip = |app: &specular_testkit::TestApp| state(app.app())["panels/strip"].clone();
    let title =
        |app: &specular_testkit::TestApp| state(app.app())["panels/sidebar"]["title"].clone();

    assert_eq!(
        strip(&app)["lights"],
        json!(true),
        "the sidebar starts hidden"
    );
    assert_eq!(strip(&app)["sidebar"]["id"], json!("sidebar.toggle"));
    assert_eq!(title(&app), json!(null));

    app.act(Action::Sidebar(SidebarAction::Toggle));
    assert!(app.app().sidebar_holds_title());
    assert_eq!(strip(&app)["lights"], json!(false));
    assert_eq!(strip(&app)["sidebar"], json!(null));
    assert_eq!(title(&app)["id"], json!("sidebar.toggle"));

    app.act(Action::Sidebar(SidebarAction::Toggle));
    assert_eq!(strip(&app)["lights"], json!(true));
    assert_eq!(title(&app), json!(null));
}

#[test]
fn the_sidebar_is_dragged_wider_within_its_limits() {
    use specular_interact::{Action, Event, SidebarAction};
    let mut app = specular_testkit::TestApp::with_pages(1);
    app.send(Event::ShellChrome);
    app.act(Action::Sidebar(SidebarAction::Toggle));
    let width =
        |app: &specular_testkit::TestApp| app.app().sidebar_frame().map(|frame| frame.width);
    assert_eq!(width(&app), Some(256.0), "the layout's width to start");
    let canvas = app.app().insets().left;

    app.act(Action::Sidebar(SidebarAction::Resize(320.0)));
    assert_eq!(width(&app), Some(320.0));
    assert_eq!(
        app.app().insets().left,
        canvas + 64.0,
        "the canvas moves over"
    );
    app.act(Action::Sidebar(SidebarAction::Resize(40.0)));
    assert_eq!(width(&app), Some(200.0), "no narrower than its least");
    app.act(Action::Sidebar(SidebarAction::Resize(4000.0)));
    assert_eq!(width(&app), Some(520.0), "no wider than its most");
}

#[test]
fn the_traffic_lights_stay_put_and_the_top_left_row_meets_them() {
    let theme = |name: &str| {
        let theme = (SHIPPED_THEMES.iter())
            .find(|theme| theme.name == name)
            .unwrap_or_else(|| panic!("no {name} theme"));
        Layout::parse(theme.layout).expect("a layout")
    };
    let closed = Shown {
        sidebar: false,
        ..shown()
    };
    let window = Frame::sized(1200.0, 800.0);
    for (name, lights) in [
        ("default", Some((18.0, 17.0))),
        ("classic", Some(LIGHTS_INSET)),
        ("retro", None),
    ] {
        let layout = theme(name);
        assert_eq!(
            traffic_lights_at(layout.look.traffic_lights),
            lights,
            "{name}"
        );
        let Some((x, y)) = lights else { continue };
        for (state, shown) in [("sidebar open", shown()), ("sidebar hidden", closed)] {
            let placed = place(&layout, &Toggles::default(), shown, window);
            let corner = (placed.iter())
                .filter(|placed| placed.node.kind == NodeKind::Block && placed.frame.width > 0.0)
                .map(|placed| (placed.frame.x, placed.frame.y))
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)))
                .expect("a block");
            assert_eq!(
                corner,
                (x - LIGHTS_INSET.0, y - LIGHTS_INSET.1),
                "{name}, {state}: the top-left row sits where the lights centre on it"
            );
        }
    }
}

#[test]
fn a_layout_chosen_is_kept_even_before_the_kept_choice_is_read() {
    use specular_interact::{Action, Effect, Event, LayoutAction, LayoutsRead};
    let mut app = specular_testkit::TestApp::with_pages(1);
    app.take_effects();
    app.act(Action::Layout(LayoutAction::Switch(Some(
        "default".to_owned(),
    ))));
    assert!(
        (app.take_effects().iter())
            .any(|effect| matches!(effect, Effect::SaveActiveLayout(name) if name == "default")),
        "the layout in force is still written as the choice"
    );
    app.send(Event::LayoutsLoaded(Box::new(LayoutsRead {
        active: Some("classic".to_owned()),
        ..LayoutsRead::default()
    })));
    assert_eq!(
        app.app().layout_name(),
        "default",
        "the choice of this run stands"
    );
}

#[test]
fn a_sliding_sidebar_takes_a_share_of_its_width() {
    let layout = Layout::classic();
    let window = Frame::sized(1200.0, 800.0);
    let left = |shown: Shown| {
        (place(&layout, &Toggles::default(), shown, window).into_iter())
            .find(|placed| placed.node.is("sidebar"))
            .map(|placed| placed.frame.width)
    };
    let closed = Shown {
        sidebar: false,
        ..shown()
    };
    assert_eq!(left(closed), None);
    for (open, shown) in [(true, shown()), (false, closed)] {
        let half = Shown {
            sidebar_slide: Some(0.5),
            ..shown
        };
        assert_eq!(left(half), Some(128.0), "sidebar open: {open}");
    }
    let dragged = Shown {
        sidebar_width: Some(400.0),
        sidebar_slide: Some(0.25),
        ..shown()
    };
    assert_eq!(left(dragged), Some(100.0));
}
