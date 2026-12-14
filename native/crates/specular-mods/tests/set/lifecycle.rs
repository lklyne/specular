//! One mod through the edits, failures, removals and interruptions a
//! person's folder sees while the app runs: at every step exactly one
//! build of it handles a command, the keys it listens to are the running
//! build's, the last good build runs on through a bad save, and what was
//! left half done is mended or says why at the next start.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use specular_interact::Layout;
use specular_mods::{Hosting, ModCopy, ModHost, ModSet, Placed, RunError, shipped};

use crate::{draw, draw_then_sync};

/// A host that keeps every line a mod shows.
#[derive(Default)]
struct Noted(RefCell<Vec<String>>);

impl ModHost for Noted {
    fn run(&self, _: &str, _: &Value) -> Result<Value, RunError> {
        Ok(Value::Null)
    }
    fn commands(&self) -> Value {
        json!([])
    }
    fn notify(&self, _: &str, text: &str) {
        self.0.borrow_mut().push(text.to_owned());
    }
}

/// A mod whose build is named in `lib/rows.js`, which `main.js` imports:
/// it listens to the key `lib/rows.js` names, and says its build and the
/// number of each `call` that comes after its first render, as a mod
/// command's handler acts once per number.
const MAIN: &str = r#"import { View, div } from "gpui-kit";
import { state, notify } from "specular";
import { BUILD, KEY } from "./lib/rows.js";

let seen = null;
export default class Mine extends View {
  render() {
    state(KEY);
    const call = state("call");
    const number = call ? call.number : 0;
    if (seen !== null && number > seen) notify(`${BUILD} ${number}`);
    seen = number;
    return div().child(BUILD);
  }
}
"#;

fn rows(build: &str, key: &str) -> String {
    format!("export const BUILD = \"{build}\";\nexport const KEY = \"{key}\";\n")
}

/// The error files in `mods`, by name.
fn error_files(mods: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(mods).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "error"))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The mod `mine` in a set, drawn in a window, and its command's count.
struct Lab {
    set: ModSet,
    host: Rc<Noted>,
    vcx: VisualTestContext,
    copies: Vec<ModCopy>,
    number: u64,
}

/// What a step saw: whether the set loaded anything, how many builds of
/// `mine` run, the lines said when its command ran once, and the keys it
/// listens to.
struct Seen {
    changed: bool,
    builds: usize,
    said: Vec<String>,
    reads: Vec<String>,
}

impl Lab {
    fn new(mods: &Path, cx: &mut TestAppContext) -> Self {
        let host = Rc::new(Noted::default());
        let window = cx.add_window(|_, _| gpui::Empty);
        Self {
            set: ModSet::new(mods.to_owned(), Hosting::new(host.clone())),
            host,
            vcx: VisualTestContext::from_window(*window, cx),
            copies: vec![ModCopy {
                id: "mine".to_owned(),
                name: "mine".to_owned(),
                props: Value::Null,
                stand_in: None,
            }],
            number: 0,
        }
    }

    /// Brings the set in step with `copies` as a watcher's look does,
    /// draws, and runs the mod's command once.
    fn step(&mut self, copies: &[ModCopy]) -> Seen {
        let Self { set, vcx, .. } = self;
        set.source_changed();
        let changed = vcx.update(|window, cx| set.sync(copies, window, cx));
        draw(set, "mine", vcx);
        self.number += 1;
        (set.hosting().revisions.borrow_mut()).publish(
            "call",
            json!({ "command": "mine/spin", "number": self.number }),
        );
        vcx.update(|_, cx| set.refresh(cx));
        draw(set, "mine", vcx);
        Seen {
            changed,
            builds: set.loaded().filter(|loaded| loaded.id() == "mine").count(),
            said: self.host.0.take(),
            reads: set.hosting().reads.borrow().read_by("mine"),
        }
    }

    /// [`step`](Self::step) with the copy named.
    fn named(&mut self) -> Seen {
        let copies = self.copies.clone();
        self.step(&copies)
    }

    /// The line the running build `build` says for the last command.
    fn said_by(&self, build: &str) -> Vec<String> {
        vec![format!("{build} {}", self.number)]
    }
}

/// A save to `lib/rows.js` (or none), whether the set loads anything for
/// it, the build that then handles the command, the key it listens to
/// besides `call`, and whether `mine.error` is there.
struct Edit {
    what: &'static str,
    rows: Option<String>,
    loads: bool,
    build: &'static str,
    key: &'static str,
    failing: bool,
}

#[gpui::test]
fn one_build_handles_each_command_through_edits_failures_and_removal(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join(format!("specular-lifecycle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    let mine = mods.join("mine");
    std::fs::create_dir_all(mine.join("lib")).expect("mine/lib");
    std::fs::write(mine.join("mod.json"), r#"{ "api": 1, "title": "Mine" }"#).expect("mod.json");
    std::fs::write(mine.join("main.js"), MAIN).expect("main.js");
    std::fs::write(mine.join("lib/rows.js"), rows("v1", "theme")).expect("rows.js");
    let mut lab = Lab::new(&mods, cx);
    let edit = |what, rows: Option<String>, loads, build, key, failing| Edit {
        what,
        rows,
        loads,
        build,
        key,
        failing,
    };
    let edits = [
        edit("the first load", None, true, "v1", "theme", false),
        edit("an unchanged reload", None, false, "v1", "theme", false),
        edit(
            "a good edit to an imported module",
            Some(rows("v2", "layouts")),
            true,
            "v2",
            "layouts",
            false,
        ),
        edit(
            "a bad edit to it",
            Some("export const BUILD = ;\n".to_owned()),
            false,
            "v2",
            "layouts",
            true,
        ),
        edit(
            "a second bad edit",
            Some("export const BUILD = \"v3\" +;\n".to_owned()),
            false,
            "v2",
            "layouts",
            true,
        ),
        edit(
            "the edit mended",
            Some(rows("v3", "look")),
            true,
            "v3",
            "look",
            false,
        ),
    ];
    for edit in edits {
        let what = edit.what;
        if let Some(text) = &edit.rows {
            std::fs::write(mine.join("lib/rows.js"), text).expect("a save");
        }
        let seen = lab.named();
        assert_eq!(seen.changed, edit.loads, "{what}: loads");
        assert_eq!(seen.builds, 1, "{what}: one build runs");
        let said = lab.said_by(edit.build);
        assert_eq!(seen.said, said, "{what}: one handler, the running build's");
        assert_eq!(seen.reads, ["call", edit.key], "{what}: no stale key");
        let errors: &[&str] = if edit.failing { &["mine.error"] } else { &[] };
        assert_eq!(error_files(&mods), errors, "{what}: one error file at most");
    }

    // Turned off, twice: nothing runs or listens, and the second does
    // nothing at all.
    let Lab { set, vcx, .. } = &mut lab;
    assert!(vcx.update(|window, cx| set.sync(&[], window, cx)));
    assert!(!vcx.update(|window, cx| set.sync(&[], window, cx)));
    assert_eq!(set.loaded().count(), 0);
    assert_eq!(set.hosting().reads.borrow().read_by("mine"), [""; 0]);
    vcx.update(|_, cx| assert!(set.placed("mine", cx).is_none()));

    // On again it loads afresh; then its folder is taken away while it
    // runs: the build runs on, and the error file left for the gone
    // folder goes at the next start.
    let seen = lab.named();
    assert!(seen.changed && seen.builds == 1 && seen.said.len() == 1);
    let kept = home.join("kept");
    std::fs::rename(&mine, &kept).expect("moved away");
    let seen = lab.named();
    assert!(!seen.changed && seen.builds == 1, "the build runs on");
    assert_eq!(seen.said, lab.said_by("v3"));
    let Lab { set, vcx, .. } = &mut lab;
    vcx.update(|_, cx| assert!(matches!(set.placed("mine", cx), Some(Placed::View(_)))));
    assert_eq!(error_files(&mods), ["mine.error"]);
    shipped::install(&mods).expect("the next start");
    assert_eq!(error_files(&mods), [""; 0]);

    // Put back, it loads again.
    std::fs::rename(&kept, &mine).expect("put back");
    let seen = lab.named();
    assert!(seen.changed && seen.builds == 1);
    assert_eq!(seen.said, lab.said_by("v3"));
    let _ = std::fs::remove_dir_all(&home);
}

/// Cuts a start off part way through writing a shipped mod's folder.
type Cut = fn(&Path);

/// FNV-1a, as the `.shipped` marker hashes a file.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A start cut off while it upgraded a shipped mod is finished by the
/// next, with nothing set aside; a clone cut off before it was marked one
/// is swept as the untouched copy it is, and one cut off half copied stays,
/// failing with why, until the copy is finished.
#[gpui::test]
fn an_interrupted_upgrade_or_clone_is_mended_or_says_why(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join(format!("specular-interrupted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    shipped::install(&mods).expect("first start");
    let toolbar = mods.join("toolbar");
    let files = shipped::named("toolbar").expect("shipped").files;

    let upgrades: [(&str, Cut); 3] = [
        ("its marker never written", |dir| {
            std::fs::remove_file(dir.join(".shipped")).expect("unmark");
        }),
        ("a file never written", |dir| {
            std::fs::remove_file(dir.join("main.js")).expect("remove");
        }),
        ("a write staged and not moved into place", |dir| {
            let older = "// the release before\n";
            std::fs::write(dir.join("main.js"), older).expect("older");
            std::fs::write(dir.join("main.writing"), "// half").expect("staged");
            let marker = format!("main.js\t{:016x}\n", fnv(older));
            std::fs::write(dir.join(".shipped"), marker).expect("older marker");
        }),
    ];
    for (what, cut) in upgrades {
        cut(&toolbar);
        let next = shipped::install(&mods).expect("the next start");
        assert_eq!(
            next,
            shipped::Installed::default(),
            "{what}: nothing set aside"
        );
        for file in files {
            let text = std::fs::read_to_string(toolbar.join(file.name)).expect("written");
            assert_eq!(text, file.text, "{what}: {}", file.name);
        }
        assert!(toolbar.join(".shipped").is_file(), "{what}: marked");
        assert!(
            !toolbar.join("main.writing").exists(),
            "{what}: no staged file"
        );
        assert!(!mods.join("toolbar-edited").exists(), "{what}");
    }

    // A clone copied whole, the marker too, and not yet marked a clone.
    let copy = |to: &str, skip: &[&str]| {
        let dir = mods.join(to);
        std::fs::create_dir_all(&dir).expect("clone folder");
        for entry in std::fs::read_dir(mods.join("sidebar"))
            .expect("sidebar")
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !skip.contains(&name.as_str()) {
                std::fs::copy(entry.path(), dir.join(&name)).expect("copied");
            }
        }
        dir
    };
    let whole = copy("mine-whole", &[]);
    shipped::install(&mods).expect("the next start");
    assert!(!whole.exists(), "nothing of the person's was in it");

    // Half copied: kept, and a block that names it shows the shipped
    // sidebar with why, until the copy is finished.
    let half = copy("mine-half", &["main.js"]);
    shipped::install(&mods).expect("the next start");
    assert!(half.join("mod.json").is_file(), "kept");
    let layout = Layout::parse(
        r#"{ "type": "row", "children": [
            { "id": "sidebar", "type": "block", "size": { "px": 256 }, "content": { "mod": "mine-half" } },
            { "id": "canvas", "type": "block", "content": "canvas" } ] }"#,
    )
    .expect("layout");
    let copies = ModCopy::of_layout(&layout);
    let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Noted::default())));
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    assert_eq!(set.stand_ins().len(), 1, "the shipped sidebar stands in");
    assert!(
        shipped::error_file(&half).is_file(),
        "mine-half.error says why"
    );
    std::fs::copy(mods.join("sidebar/main.js"), half.join("main.js")).expect("finished");
    let manifest = std::fs::read_to_string(half.join("mod.json")).expect("mod.json");
    let mut manifest: Value = serde_json::from_str(&manifest).expect("a manifest");
    manifest["cloned_from"] = json!("sidebar");
    std::fs::write(half.join("mod.json"), manifest.to_string()).expect("marked a clone");
    set.source_changed();
    assert!(vcx.update(|window, cx| set.sync(&copies, window, cx)));
    draw_then_sync(&mut set, &copies, "sidebar", &mut vcx);
    assert_eq!(set.stand_ins(), [], "the finished copy swaps in");
    assert!(!shipped::error_file(&half).exists());
    let _ = std::fs::remove_dir_all(&home);
}
