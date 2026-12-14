//! Where a use of an import can sit, and what the check makes of it.

use gpui::{TestAppContext, VisualTestContext};

use super::{VIEW, checked, scratch};

const PROJECTS: &str = "declares api 1.2, uses the `projects` key from 1.7";
const THREAD: &str = "declares api 1.2, uses the `chat/thread/` key from 1.3";
const CORNER: &str = "declares api 1.2, uses `corner` from 1.14";
const SLASH: &str = "declares api 1.2, may use the `projects` key from 1.7: seen in \
                     `main.js` where a `/` may start a regular expression, so it may be text";

/// The warning for a use of `what` (from `added`) through `name`, which
/// the script also writes where it may be bound or passed around.
macro_rules! rebound {
    ($what:literal, $added:literal, $name:literal) => {
        concat!(
            "declares api 1.2, may use ",
            $what,
            " from ",
            $added,
            ": seen in `main.js` through `",
            $name,
            "`, which is also bound or passed around there, so it may not be the import"
        )
    };
}

const REBOUND: &str = rebound!("the `projects` key", "1.7", "state");

/// A case's name, code beside a mod's class, code in its `render`, and the
/// problems and the warnings the check gives.
type Case<'a> = (&'a str, &'a str, &'a str, &'a [&'a str], &'a [&'a str]);

const CASES: [Case<'static>; 32] = [
    (
        "a parameter",
        "function label(state) { return state(\"projects\"); }",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "an arrow's parameter, and a destructured one",
        "const a = state => state(\"projects\");\n\
         const b = ({ state }) => state(\"projects\");",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "a block's own const, and a use outside it",
        "function f() { const state = (key) => key; return state(\"projects\"); }",
        "state(`chat/thread/${1}`);",
        &[],
        &[REBOUND, rebound!("the `chat/thread/` key", "1.3", "state")],
    ),
    (
        "a var",
        "function f() { var state = (key) => key; return state(\"projects\"); }",
        "",
        &[],
        &[REBOUND],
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
        &[REBOUND],
    ),
    (
        "a later declarator renamed, in an array, with a default, on its own line",
        "function a(o) { const n = 1, { x: state } = o; return state(\"projects\"); }\n\
         function b(o) { let n = 1, [state] = o; return state(\"projects\"); }\n\
         function c(o) { const n = () => {}, [{ state = n }] = o; return state(\"projects\"); }\n\
         function d(o) { const n = 1,\n  { y: { state } } = o\n  return state(\"projects\"); }",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "a later plain declarator, with and without a value",
        "function a(o) { let n = 1, state = o; return state(\"projects\"); }\n\
         function b(o) { let n, state; return state(\"projects\"); }",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "a later declarator of a var",
        "function a(o) { var n = 1, { state } = o; return state(\"projects\"); }",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "a comma in a statement after one a line ended",
        "function f() { let x = 1\n  x = 2, { state } = {}\n  return state(\"projects\"); }",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "a use of the import on the line after an arrow's body",
        "const format = state => state.label\nstate(\"projects\")",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "an arrow's body going on to the next line",
        "const call = state => state\n  (\"projects\");\n\
         const sum = (state) => 1 +\n  state(\"projects\");",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "a use one reading of a doubtful stretch hides in a string",
        "",
        "if (true) {} /'/.test(state(\"projects\"));",
        &[],
        &[SLASH],
    ),
    (
        "a declarator after a member named like a keyword",
        "function label(o) {\n  const n = o.default, state = o.read;\n  \
         return state?.(\"projects\");\n}",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "an arrow's parameter used across a template's `${}`s",
        "const format = state => `${state.id} ${\n  state(\"projects\")}`;",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "a use of the import after a function that takes the name",
        "function f(state) { return state; }",
        "state(\"projects\");",
        &[],
        &[REBOUND],
    ),
    (
        "a function declared by the name, and a rest parameter",
        "function f() { function state(k) { return k; } return state(\"projects\"); }\n\
         function g(...state) { return state(\"projects\"); }",
        "",
        &[],
        &[REBOUND],
    ),
    (
        "an object's key",
        "",
        "const o = { state: 1 }; state(\"projects\");",
        &[],
        &[REBOUND],
    ),
    (
        "the name passed as an argument",
        "",
        "[\"a\"].map(state); state(\"projects\");",
        &[],
        &[REBOUND],
    ),
    (
        "only calls, plain, optional and on a template",
        "",
        "state(\"projects\"); state?.(\"selection\"); state(`chat/thread/${1}`);",
        &[PROJECTS, THREAD],
        &[],
    ),
    (
        "a call inside a template's `${}`",
        "",
        "const t = `${state(\"projects\")}`;",
        &[PROJECTS],
        &[],
    ),
    (
        "a name and a parenthesis in two `${}`s",
        "",
        "const t = `${state}${(\"projects\")}`;",
        &[],
        &[],
    ),
    (
        "a spread of a call",
        "",
        "const all = [...state(\"projects\")];",
        &[PROJECTS],
        &[],
    ),
    (
        "a namespace's members",
        "import * as sp from \"specular\";",
        "sp.state(\"projects\"); sp?.corner(4);",
        &[CORNER, PROJECTS],
        &[],
    ),
    (
        "a namespace's name taken by a parameter",
        "import * as sp from \"specular\";\n\
         function f(sp) { return sp.state(\"projects\"); }",
        "sp.corner(4);",
        &[],
        &[
            rebound!("`corner`", "1.14", "sp"),
            rebound!("the `projects` key", "1.7", "sp"),
        ],
    ),
    (
        "a namespace passed whole",
        "import * as sp from \"specular\";",
        "const all = Object.keys(sp); sp.state(\"projects\");",
        &[],
        &[rebound!("the `projects` key", "1.7", "sp")],
    ),
    (
        "an alias",
        "import { state as st } from \"specular\";",
        "st(\"projects\");",
        &[PROJECTS],
        &[],
    ),
    (
        "an alias's name taken by a parameter",
        "import { state as st } from \"specular\";\nconst pick = (st) => st;",
        "st(\"projects\");",
        &[],
        &[rebound!("the `projects` key", "1.7", "st")],
    ),
    (
        "an alias called beside a rebound import of the same export",
        "import { state as st } from \"specular\";\nfunction f(state) { return state; }",
        "st(\"projects\");",
        &[PROJECTS],
        &[],
    ),
];

/// Each place a use can sit, and what the check makes of it: a problem
/// only where every other place the file writes the name it is called
/// through is a use too, a warning where the name is also written
/// anywhere else or a `/` may start a regular expression.
#[gpui::test]
fn a_use_is_a_problem_only_where_the_reading_is_sure(cx: &mut TestAppContext) {
    let mods = scratch("sure");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    for (at, (case, top, body, problems, warnings)) in CASES.into_iter().enumerate() {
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
