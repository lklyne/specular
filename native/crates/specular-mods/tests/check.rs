//! `specular mod check`'s diagnostics beyond a render: an icon with no
//! glyph, and an `api` lower than what the mod is seen to use. A use is
//! seen in code, not in a comment, a string or a script nothing imports,
//! and a use the checker is not sure of is a warning, not a problem.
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

#[gpui::test]
fn a_use_past_an_unclosed_literal_is_a_warning(cx: &mut TestAppContext) {
    let mods = scratch("unsure");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    // A regular expression after a block reads as a division and an open
    // quote, so the rest of its line is a string the checker cannot close.
    let main = format!(
        "{VIEW}import {{ state }} from \"specular\";\n\
         export default class W extends View {{ render() {{ if (true) {{}} /'/.test(\"q\");\n\
         state(\"projects\"); return div(); }} }}\n"
    );
    let report = checked(
        &mut vcx,
        &mods.join("unsure"),
        r#"{ "api": "1.2", "title": "Unsure" }"#,
        &[("main.js", &main)],
    );
    assert!(report.problems.is_empty(), "{report:?}");
    assert_eq!(
        report.warnings,
        [
            "declares api 1.2, may use the `projects` key from 1.7: seen in `main.js` after a \
          comment or literal the checker could not find the end of, so it may be text"
        ],
        "{report:?}"
    );
    let _ = std::fs::remove_dir_all(&mods);
}
