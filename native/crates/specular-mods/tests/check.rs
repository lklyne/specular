//! `specular mod check`'s diagnostics beyond a render: an icon with no
//! glyph, and an `api` lower than what the mod is seen to use. A use is
//! seen in code, not in a comment, a string or a script nothing imports,
//! nor where a name of the script's own hides the import, and a use the
//! checker is not sure of is a warning, not a problem.
#![expect(clippy::expect_used, reason = "a test fails by panicking")]

use std::path::{Path, PathBuf};

use gpui::{TestAppContext, VisualTestContext};
use specular_mods::{CheckReport, check, fresh_state};

const VIEW: &str = "import { View, div } from \"gpui-kit\";\n";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("specular-check-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A mod in `dir` with `manifest` and the scripts `files`, checked.
fn checked(
    vcx: &mut VisualTestContext,
    dir: &Path,
    manifest: &str,
    files: &[(&str, &str)],
) -> CheckReport {
    std::fs::create_dir_all(dir).expect("mod folder");
    std::fs::write(dir.join("mod.json"), manifest).expect("manifest");
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, text).expect("script");
    }
    let data = dir.with_extension("data");
    let fixture = fresh_state();
    vcx.update(|window, cx| check(dir, &data, &fixture, window, cx))
        .expect("it renders")
}

#[gpui::test]
fn an_understated_api_is_a_problem_for_each_use(cx: &mut TestAppContext) {
    let mods = scratch("understated");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let main = format!(
        "{VIEW}import {{ corner, state, Icon }} from \"specular\";\n\
         export default class U extends View {{ render() {{ state(\"projects\"); \
         return div().rounded(corner(4)).child(Icon.new(\"u.glyph\", {{ name: \"x\" }}))\
         .child(Icon.new(\"u.blob\", {{ name: {{ shape: \"blob\" }} }}))\
         .child(Icon.new(\"u.x\", {{ name: \"x\" }})); }} }}\n"
    );
    let report = checked(
        &mut vcx,
        &mods.join("understated"),
        r#"{ "api": "1.2", "title": "Understated", "commands": [{ "name": "c", "title": "C", "icon": "x" }] }"#,
        &[("main.js", &main)],
    );
    assert_eq!(
        report.problems,
        [
            "no icon named `x`: did you mean `close`?",
            "no icon `{\"shape\":\"blob\"}`: an icon is a name such as `close`, or \
             `{\"shape\": …}` with one of the shape tool's shapes",
            "declares api 1.2, uses `corner` from 1.14",
            "declares api 1.2, uses the `projects` key from 1.7",
        ],
        "{report:?}"
    );
    let _ = std::fs::remove_dir_all(&mods);
}

#[gpui::test]
fn only_code_main_js_reaches_counts(cx: &mut TestAppContext) {
    let mods = scratch("reach");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    // Valid 1.2 code that names later features only in comments, strings
    // and a script nothing imports.
    let main = format!(
        "{VIEW}import {{ run as go, state }} from \"specular\";\n\
         import {{ label }} from \"./parts/label.mjs\";\n\
         // run(\"project.open\") and state(\"projects\") came later\n\
         /* import {{ corner }} from \"specular\"; */\n\
         const help = 'state(\"agents\")';\n\
         export default class R extends View {{ render() {{\n\
           state(\"selection\");\n\
           if (false) go (\"chat.new-thread\");\n\
           return div().child(label(help)); }} }}\n"
    );
    let label = "import * as s from \"specular\";\n\
                 export function label(text) { s.state(`chat/thread/${text}`); return text; }\n";
    let unused = "import { corner } from \"specular\"; corner(4);\n";
    let report = checked(
        &mut vcx,
        &mods.join("reach"),
        r#"{ "api": "1.2", "title": "Reach" }"#,
        &[
            ("main.js", &main),
            ("parts/label.mjs", label),
            ("unused.js", unused),
        ],
    );
    assert_eq!(
        report.problems,
        ["declares api 1.2, uses the `chat/thread/` key from 1.3"],
        "{report:?}"
    );
    assert!(report.warnings.is_empty(), "{report:?}");
    assert_eq!(
        specular_mods::least_api(&mods.join("reach")).to_string(),
        "1.3"
    );
    let _ = std::fs::remove_dir_all(&mods);
}

#[gpui::test]
fn a_manifest_key_counts_however_empty_and_arguments_by_their_keys(cx: &mut TestAppContext) {
    let mods = scratch("keys");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let main = format!(
        "{VIEW}import {{ run }} from \"specular\";\n\
         export default class K extends View {{ render() {{\n\
           run(\"item.add\", {{ kind: \"sticky\", x: 0, y: 0 }});\n\
           run(\"chat.new-thread\", {{ id: \"t\", open: false }});\n\
           return div(); }} }}\n"
    );
    let report = checked(
        &mut vcx,
        &mods.join("keys"),
        r#"{ "api": "1.2", "title": "Keys", "starts_off": false, "shapes": [] }"#,
        &[("main.js", &main)],
    );
    assert_eq!(
        report.problems,
        [
            "declares api 1.2, uses `starts_off` in mod.json from 1.8",
            "declares api 1.2, uses `shapes` in mod.json from 1.4",
            "declares api 1.2, uses `chat.new-thread` with `open` from 1.3",
            "declares api 1.2, uses `chat.new-thread` with `id` from 1.3",
        ],
        "{report:?}"
    );
    let _ = std::fs::remove_dir_all(&mods);
}

const PROJECTS: &str = "declares api 1.2, uses the `projects` key from 1.7";
const THREAD: &str = "declares api 1.2, uses the `chat/thread/` key from 1.3";
const SLASH: &str = "declares api 1.2, may use the `projects` key from 1.7: seen in \
                     `main.js` where a `/` may start a regular expression, so it may be text";
const SCOPE: &str = "declares api 1.2, may use the `projects` key from 1.7: seen in \
                     `main.js` where a name of the script's own may hide the import";

/// A case's name, code beside a mod's class, code in its `render`, and the
/// problems and the warnings the check gives.
type Case<'a> = (&'a str, &'a str, &'a str, &'a [&'a str], &'a [&'a str]);

/// The places a use can sit, as cases for the test below.
const SURE: [Case<'static>; 16] = [
    (
        "a parameter",
        "function label(state) { return state(\"projects\"); }",
        "",
        &[],
        &[],
    ),
    (
        "an arrow's parameter, and a destructured one",
        "const a = state => state(\"projects\");\n\
         const b = ({ state }) => state(\"projects\");",
        "",
        &[],
        &[],
    ),
    (
        "a block's own const, and a use outside it",
        "function f() { const state = (key) => key; return state(\"projects\"); }",
        "state(`chat/thread/${1}`);",
        &[THREAD],
        &[],
    ),
    (
        "a var, which the reading does not place",
        "function f() { var state = (key) => key; return state(\"projects\"); }",
        "",
        &[],
        &[SCOPE],
    ),
    (
        "a regular expression after a block",
        "",
        "if (true) {} /state(\"projects\")/.test(\"q\");",
        &[],
        &[SLASH],
    ),
    (
        "an optional call",
        "",
        "state?.(\"projects\");",
        &[PROJECTS],
        &[],
    ),
    (
        "a sure use before a doubtful stretch",
        "",
        "state(\"projects\"); if (true) {} /'/.test(\"q\");",
        &[PROJECTS],
        &[],
    ),
    (
        "a sure use on the line after a doubtful stretch",
        "",
        "if (true) {} /'/.test(\"q\");\nstate(\"projects\");",
        &[PROJECTS],
        &[],
    ),
    (
        "a later declarator's pattern, called optionally and plainly",
        "function a(o) { const n = 1, { state } = o; return state?.(\"projects\"); }\n\
         function b(o) { let n = 1, { state } = o; return state(\"projects\"); }",
        "",
        &[],
        &[],
    ),
    (
        "a later declarator renamed, in an array, with a default, on its own line",
        "function a(o) { const n = 1, { x: state } = o; return state(\"projects\"); }\n\
         function b(o) { let n = 1, [state] = o; return state(\"projects\"); }\n\
         function c(o) { const n = () => {}, [{ state = n }] = o; return state(\"projects\"); }\n\
         function d(o) { const n = 1,\n  { y: { state } } = o\n  return state(\"projects\"); }",
        "",
        &[],
        &[],
    ),
    (
        "a later plain declarator, with and without a value",
        "function a(o) { let n = 1, state = o; return state(\"projects\"); }\n\
         function b(o) { let n, state; return state(\"projects\"); }",
        "",
        &[],
        &[],
    ),
    (
        "a later declarator of a var",
        "function a(o) { var n = 1, { state } = o; return state(\"projects\"); }",
        "",
        &[],
        &[SCOPE],
    ),
    (
        "a comma in a statement after one a line ended",
        "function f() { let x = 1\n  x = 2, { state } = {}\n  return state(\"projects\"); }",
        "",
        &[PROJECTS],
        &[],
    ),
    (
        "a use on the line after an arrow's body",
        "const format = state => state.label\nstate(\"projects\")",
        "",
        &[PROJECTS],
        &[],
    ),
    (
        "an arrow's body going on to the next line",
        "const call = state => state\n  (\"projects\");\n\
         const sum = (state) => 1 +\n  state(\"projects\");",
        "",
        &[],
        &[],
    ),
    (
        "a use one reading of a doubtful stretch hides in a string",
        "",
        "if (true) {} /'/.test(state(\"projects\"));",
        &[],
        &[SLASH],
    ),
];

/// Each place a use can sit, and what the check makes of it: a problem
/// only where the reading is sure it is code that calls the import, a
/// warning where a `/` may start a regular expression or a name of the
/// script's own may hide the import, and nothing where one surely does.
#[gpui::test]
fn a_use_is_a_problem_only_where_the_reading_is_sure(cx: &mut TestAppContext) {
    let mods = scratch("sure");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    for (at, (case, top, body, problems, warnings)) in SURE.into_iter().enumerate() {
        let main = format!(
            "{VIEW}import {{ state }} from \"specular\";\n{top}\n\
             export default class S extends View {{ render() {{ {body}\nreturn div(); }} }}\n"
        );
        let report = checked(
            &mut vcx,
            &mods.join(format!("case{at}")),
            r#"{ "api": "1.2", "title": "Sure" }"#,
            &[("main.js", &main)],
        );
        assert_eq!(report.problems, problems, "{case}: {report:?}");
        assert_eq!(report.warnings, warnings, "{case}: {report:?}");
    }
    let _ = std::fs::remove_dir_all(&mods);
}
