//! The mod surface as one rerunnable inventory, held to the checked-in
//! `tests/inventory.txt`: every name a mod can use with the revision that
//! added it and where it is registered; every shipped mod's manifest, the
//! names its scripts are seen to use, and what it read and ran when it
//! rendered over a fresh app; every shipped theme's layout, which mod each
//! block and overlay binds, and what the app draws there with that mod
//! turned off. A name built at run time is listed as `unknown`, never
//! guessed. A drift fails here until the file is written again with
//! `UPDATE_INVENTORY=1`, so a name that goes (a break within a generation,
//! see the manual's "Breaking changes and retirement") or a mod that starts
//! reading a new key is seen in review. `INVENTORY_OUT=<file>` also writes
//! the inventory there (`native/scripts/mod-audit.sh` does).
#![expect(clippy::expect_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use gpui::{TestAppContext, VisualTestContext};
use specular_interact::mods::{Feature, added_in};
use specular_interact::{Content, Layout, Overlay, SHIPPED_THEMES, STATE_KEYS, commands};
use specular_mods::{HOST_COMPONENTS, check, fresh_state, names_used, read_manifest, shipped};

const SNAPSHOT: &str = "tests/inventory.txt";

/// The revision that added `feature`, 1.0 when none did.
fn revision(feature: Feature<'_>) -> String {
    added_in(feature).map_or_else(|| "1.0".to_owned(), |version| version.to_string())
}

/// The file under `specular-interact/src/commands/` that registers `name`.
fn registered_in(name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../specular-interact/src/commands");
    let needle = format!("name: \"{name}\",");
    let mut files: Vec<PathBuf> = (std::fs::read_dir(&folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .collect();
    files.sort();
    (files.iter())
        .find(|file| std::fs::read_to_string(file).is_ok_and(|text| text.contains(&needle)))
        .and_then(|file| file.file_name())
        .map_or_else(
            || "unknown".to_owned(),
            |file| format!("commands/{}", file.to_string_lossy()),
        )
}

/// Every name a mod can use, by kind, with its revision.
fn surface(out: &mut String) {
    out.push_str("\n## Surface (generation 1: a name gone from here is a break)\n\n");
    for spec in commands() {
        let added = revision(Feature::Command(spec.name));
        let _ = writeln!(
            out,
            "command {} {added} {}",
            spec.name,
            registered_in(spec.name)
        );
    }
    for key in STATE_KEYS {
        let _ = writeln!(out, "key {key} {} state.rs", revision(Feature::Key(key)));
    }
    let thread = revision(Feature::Key("chat/thread/"));
    let _ = writeln!(
        out,
        "key chat/thread/<id> {thread} state.rs (dynamic: one key a thread)"
    );
    let functions = (shipped::DECLARATIONS.lines())
        .filter_map(|line| line.strip_prefix("export function "))
        .filter_map(|rest| rest.split(['<', '(']).next());
    for name in functions {
        let _ = writeln!(out, "function {name} {}", revision(Feature::Import(name)));
    }
    for name in HOST_COMPONENTS {
        let _ = writeln!(out, "component {name} {}", revision(Feature::Import(name)));
    }
}

/// `key` with each run of six or more digits, an id made at run time (a
/// field's, from the clock), written `<id>`, so a read of it is listed
/// the same on every run.
fn run_time_ids(key: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in key.chars().chain(std::iter::once('/')) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        out.push_str(if digits.len() >= 6 { "<id>" } else { &digits });
        digits.clear();
        out.push(c);
    }
    out.pop();
    out
}

fn list(names: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let names: Vec<String> = names.into_iter().map(|n| n.as_ref().to_owned()).collect();
    if names.is_empty() {
        "-".to_owned()
    } else {
        names.join(" ")
    }
}

/// One shipped mod: its manifest, what its scripts name, and what it read
/// and ran in a render over a fresh app.
fn one_mod(out: &mut String, label: &str, dir: &Path, vcx: &mut VisualTestContext) {
    let manifest = read_manifest(dir).expect("a shipped manifest reads");
    let _ = writeln!(out, "\nmod {label}");
    let _ = writeln!(
        out,
        "  manifest: api {}, place {}, section {}, starts_off {}, items {}, palette {}",
        manifest.api,
        manifest.place.as_deref().unwrap_or("-"),
        manifest.section.map_or_else(
            || "-".to_owned(),
            |place| format!("{place:?}").to_lowercase()
        ),
        manifest.starts_off,
        manifest.items.as_ref().map_or("no", |_| "yes"),
        manifest.palette.len(),
    );
    let _ = writeln!(
        out,
        "  tools: {}",
        list(manifest.tools.iter().map(|t| &t.name))
    );
    let _ = writeln!(
        out,
        "  commands: {}",
        list(manifest.commands.iter().map(|c| &c.name))
    );
    let _ = writeln!(
        out,
        "  shapes: {}",
        list(manifest.shapes.iter().map(|s| &s.name))
    );
    let _ = writeln!(out, "  placed: {}", placed(label, &manifest));
    let names = names_used(dir);
    let _ = writeln!(out, "  imports: {}", list(&names.imports));
    let _ = writeln!(out, "  runs, by literal name: {}", list(&names.runs));
    let _ = writeln!(out, "  keys, by literal name: {}", list(&names.keys));
    let unknown: BTreeSet<&String> = names.computed.iter().collect();
    let unknown = unknown.into_iter().map(|call| {
        let n = names.computed.iter().filter(|each| *each == call).count();
        format!("{call} x{n}")
    });
    let _ = writeln!(
        out,
        "  built at run time (names unknown): {}",
        list(unknown)
    );
    let _ = writeln!(out, "  not read: {}", list(&names.unread));
    let data = dir.parent().expect("a mods folder").join(".data");
    let fixture = fresh_state();
    match vcx.update(|window, cx| check(dir, &data, &fixture, window, cx)) {
        Ok(report) => {
            let _ = writeln!(
                out,
                "  read rendering over a fresh app: {}",
                list(report.reads.iter().map(|key| run_time_ids(key)))
            );
            let runs = report
                .runs
                .iter()
                .map(|run| run.split(' ').next().unwrap_or(run));
            let _ = writeln!(out, "  ran rendering over a fresh app: {}", list(runs));
        }
        Err(error) => {
            let first = format!("{error:#}");
            let _ = writeln!(
                out,
                "  did not render over a fresh app: {}",
                first.lines().next().unwrap_or("")
            );
        }
    }
}

/// Where the shipped layouts place the mod `label`, else how it runs.
fn placed(label: &str, manifest: &specular_mods::ModManifest) -> String {
    let name = label.rsplit('/').next().unwrap_or(label);
    let bound: Vec<String> = (SHIPPED_THEMES.iter())
        .filter_map(|theme| {
            let layout = Layout::parse(theme.layout).ok()?;
            let ids: Vec<String> = (layout.mods().into_iter())
                .filter(|(_, mod_name, _)| *mod_name == name)
                .map(|(id, ..)| id)
                .collect();
            (!ids.is_empty()).then(|| format!("{} ({})", theme.name, ids.join(", ")))
        })
        .collect();
    if !bound.is_empty() {
        return format!("by layout: {}", bound.join("; "));
    }
    if manifest.section.is_some() {
        return "as a section of the panel it names".to_owned();
    }
    let background = manifest.items.is_some() || !manifest.tools.is_empty();
    if background || !manifest.commands.is_empty() {
        return "out of sight, for its items, tools or commands".to_owned();
    }
    "by no shipped layout: opened at run time or by a person's layout (unknown)".to_owned()
}

/// What the app draws in the place of the copy `id` of the mod `name` in
/// `layout` while that mod is turned off.
fn native_alternative(layout: &Layout, id: &str, name: &str) -> String {
    let off = layout.without_mods(&BTreeSet::from([name.to_owned()]));
    if let Some(overlay) = Overlay::ALL.iter().find(|overlay| overlay.name() == id) {
        return match off.overlay(*overlay).fill {
            None => format!("the app's own {id} overlay"),
            Some(_) => "none".to_owned(),
        };
    }
    match off.node(id).and_then(|node| node.content.as_ref()) {
        Some(Content::Panel(region)) => format!("the app's own {} panel", region.name()),
        Some(Content::Mod { .. } | Content::Canvas) | None => "none: the block is empty".to_owned(),
    }
}

/// Every shipped theme's layout: the copy each block and overlay binds and
/// the app's own alternative.
fn layouts(out: &mut String) {
    out.push_str("\n## Shipped themes (block or overlay = mod; with the mod off)\n");
    for theme in SHIPPED_THEMES {
        let layout = Layout::parse(theme.layout).expect("a shipped layout parses");
        let _ = writeln!(out, "\ntheme {}", theme.name);
        for (id, name, _) in layout.mods() {
            let alternative = native_alternative(&layout, &id, name);
            let _ = writeln!(out, "  {id} = {name}; off: {alternative}");
        }
        let panels: Vec<&str> = (specular_interact::Region::ALL.iter())
            .filter(|region| {
                (layout.node(region.name()))
                    .is_some_and(|node| node.content == Some(Content::Panel(**region)))
            })
            .map(|region| region.name())
            .collect();
        let _ = writeln!(out, "  the app's own panels placed: {}", list(panels));
    }
}

#[gpui::test]
fn the_mod_inventory_is_current(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join(format!("specular-inventory-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    shipped::install(&mods).expect("installed");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);

    let mut out = String::from(
        "# The mod inventory: `cargo test -p specular-mods --test inventory`\n\
         # (tests/inventory.rs). Rewrite it with UPDATE_INVENTORY=1 after reading\n\
         # the diff. Names a script builds at run time are listed as unknown.\n",
    );
    surface(&mut out);
    out.push_str("\n## Shipped mods\n");
    for mod_ in shipped::MODS {
        one_mod(&mut out, mod_.name, &mods.join(mod_.name), &mut vcx);
    }
    for theme in SHIPPED_THEMES {
        let own: Vec<_> = (theme.mods.iter())
            .map(|own| {
                let files = (own.files.iter()).map(|&(name, text)| shipped::File { name, text });
                (own.name, files.collect())
            })
            .collect();
        let folder = home.join("themes").join(theme.name).join("mods");
        shipped::install_theme_mods(&folder, &own).expect("theme mods");
        for own in theme.mods {
            let label = format!("{}/{}", theme.name, own.name);
            one_mod(&mut out, &label, &folder.join(own.name), &mut vcx);
        }
    }
    layouts(&mut out);
    let _ = std::fs::remove_dir_all(&home);

    if let Some(path) = std::env::var_os("INVENTORY_OUT") {
        std::fs::write(path, &out).expect("INVENTORY_OUT written");
    }
    let snapshot = Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    if std::env::var_os("UPDATE_INVENTORY").is_some() {
        std::fs::write(&snapshot, &out).expect("inventory written");
        return;
    }
    let held = std::fs::read_to_string(&snapshot).unwrap_or_default();
    if held != out {
        let first = (held.lines().zip(out.lines()))
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| held.lines().count().min(out.lines().count()));
        let was = held.lines().nth(first).unwrap_or("(end)");
        let now = out.lines().nth(first).unwrap_or("(end)");
        panic!(
            "{SNAPSHOT} drifted at line {}:\n  held: {was}\n  now:  {now}\n\
             A name gone from the surface is a break within generation 1. Otherwise read the \
             change and rerun with UPDATE_INVENTORY=1.",
            first + 1
        );
    }
}
