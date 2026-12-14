//! `mod clone <name> [new-name] [--use]`: a copy of a mod in the app's mods
//! folder that the person owns. A theme's own mod is named `<theme>/<mod>`
//! and copied out of `themes/<theme>/mods/`. Its `mod.json` says `cloned_from`, so the
//! app never writes over it on start. With `--use` the layout file names
//! the copy wherever it named the original.
//!
//! The copy is plain file work in the app's home folder, so it needs no
//! running app; which folder that is, and when there is none it can be
//! sure of, is `mod_home`'s.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::args::Args;
use crate::mod_home::Binding;
use crate::{mod_home, output, refuse, usage};

const USAGE: &str = "specular mod clone <name> [new-name] [--use]";
/// The person's own layout, which the app never writes over.
const CUSTOM: &str = "custom";

/// Files a mod's runtime writes into its folder on load, which a copy
/// gets again when it loads.
const WRITTEN_ON_LOAD: [&str; 2] = ["jsconfig.json", "gpui-kit.d.ts"];

/// Whether `args` is `mod clone`, which needs no running app.
pub(crate) fn is_clone(args: &Args) -> bool {
    args.verb == "mod" && args.nth(0) == Some("clone")
}

/// What a clone made.
#[derive(Debug)]
struct Cloned {
    /// The new mod's folder.
    dir: PathBuf,
    /// The layout file, when `--use` pointed it at the copy, and the
    /// blocks and overlays the app reads it as naming the copy in.
    layout: Option<(PathBuf, Vec<Binding>)>,
}

/// Whether `name` can be a mod's folder name.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Copies the folder `from` into `to`, which must not exist, leaving out
/// what the runtime writes on load.
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir(to).map_err(|error| format!("creating {}: {error}", to.display()))?;
    let entries =
        std::fs::read_dir(from).map_err(|error| format!("reading {}: {error}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        if WRITTEN_ON_LOAD.iter().any(|written| name == *written) {
            continue;
        }
        let (source, target) = (entry.path(), to.join(&name));
        if source.is_dir() {
            copy_folder(&source, &target)?;
        } else {
            std::fs::copy(&source, &target)
                .map_err(|error| format!("copying {}: {error}", source.display()))?;
        }
    }
    Ok(())
}

/// Reads a JSON object from `path`.
fn read_object(path: &Path) -> Result<Map<String, Value>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("reading {}: {error}", path.display()))?;
    match serde_json::from_str(&text) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err(format!("{} is not a JSON object", path.display())),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// Writes `object` to `path` whole, as the app writes its files.
fn write_object(path: &Path, object: Map<String, Value>) -> Result<(), String> {
    let mut text =
        serde_json::to_string_pretty(&Value::Object(object)).map_err(|error| error.to_string())?;
    text.push('\n');
    let staged = path.with_extension("writing");
    std::fs::write(&staged, text)
        .and_then(|()| std::fs::rename(&staged, path))
        .map_err(|error| format!("writing {}: {error}", path.display()))
}

/// Points `layout` at `to` wherever it names `from`: a block of its tree
/// whose content is the mod, or an overlay at its top level. When it names
/// `from` nowhere, the block or overlay `place` gets `to`. `layout` is
/// where the file lives, for the reason it cannot.
fn point_layout(
    file: &mut Map<String, Value>,
    layout: &Path,
    from: &str,
    to: &str,
    place: Option<&str>,
) -> Result<(), String> {
    let mut named = Vec::new();
    for (key, node) in &mut *file {
        if let Some(overlay) = node.as_object_mut()
            && names_mod(overlay, from)
        {
            overlay.insert("mod".to_owned(), Value::String(to.to_owned()));
            named.push(Binding::Overlay(key.clone()));
        }
    }
    rename_in_tree(file, from, to, &mut Vec::new(), &mut named);
    if named.is_empty() {
        let Some(place) = place else {
            return Err(format!(
                "The layout does not name `{from}` and its mod.json has no `place`. Set a block's \"content\" to {{\"mod\": \"{to}\"}} in {}.",
                layout.display()
            ));
        };
        if fill_block(file, place, to) {
            named.push(Binding::Block(place.to_owned()));
        } else {
            match file.get_mut(place).and_then(Value::as_object_mut) {
                Some(overlay) => {
                    overlay.insert("mod".to_owned(), Value::String(to.to_owned()));
                    named.push(Binding::Overlay(place.to_owned()));
                }
                None => {
                    return Err(format!(
                        "The layout has no block or overlay `{place}` for `{to}`. Set a block's \"content\" to {{\"mod\": \"{to}\"}} in {}.",
                        layout.display()
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The regions a layout in the five-region shape names that the app reads
/// as the classic tree's block of that id (`specular-interact`'s
/// `chrome/legacy.rs`); its fifth region, `dock`, stays an overlay.
const REGION_BLOCKS: [&str; 4] = ["tabs", "toolbar", "sidebar", "chat"];

/// Where the layout `file` shows the mod `to` once the app reads it. A
/// file with no `type` is in the five-region shape, which the app reads
/// as the classic tree, so a region there is a block of the tree it
/// publishes. A file that names `to` nowhere binds nothing.
fn as_the_app_reads(
    file: &Map<String, Value>,
    path: &Path,
    to: &str,
) -> Result<Vec<Binding>, String> {
    let legacy = !file.contains_key("type");
    let named: Vec<Binding> = (mod_home::bindings_of(&Value::Object(file.clone()), to).into_iter())
        .map(|binding| match binding {
            Binding::Overlay(name) if legacy && REGION_BLOCKS.contains(&name.as_str()) => {
                Binding::Block(name)
            }
            other => other,
        })
        .collect();
    if named.is_empty() {
        return Err(format!(
            "{} would name `{to}` nowhere. Set a block's \"content\" to {{\"mod\": \"{to}\"}} there.",
            path.display()
        ));
    }
    Ok(named)
}

/// Whether `object` (a block's content or an overlay) is the mod `name`.
fn names_mod(object: &Map<String, Value>, name: &str) -> bool {
    object.get("mod").and_then(Value::as_str) == Some(name)
}

/// The children of a tree node, if it has any, with their places.
fn children(
    node: &mut Map<String, Value>,
) -> impl Iterator<Item = (usize, &mut Map<String, Value>)> {
    (node.get_mut("children").and_then(Value::as_array_mut))
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(at, child)| Some((at, child.as_object_mut()?)))
}

/// Names `to` in every block under `node`, which is at `path`, whose
/// content is `from`, and adds each block to `named`.
fn rename_in_tree(
    node: &mut Map<String, Value>,
    from: &str,
    to: &str,
    path: &mut Vec<usize>,
    named: &mut Vec<Binding>,
) {
    let id = node.get("id").and_then(Value::as_str).map(str::to_owned);
    if let Some(content) = node.get_mut("content").and_then(Value::as_object_mut)
        && names_mod(content, from)
    {
        content.insert("mod".to_owned(), Value::String(to.to_owned()));
        named.push(id.map_or_else(|| Binding::Unnamed(path.clone()), Binding::Block));
    }
    for (at, child) in children(node) {
        path.push(at);
        rename_in_tree(child, from, to, path, named);
        path.pop();
    }
}

/// Makes the block `id` under `node` show the mod `to`, keeping its props.
/// Returns whether there is such a block.
fn fill_block(node: &mut Map<String, Value>, id: &str, to: &str) -> bool {
    if node.get("id").and_then(Value::as_str) == Some(id)
        && node.get("type").and_then(Value::as_str) == Some("block")
    {
        let props = (node.get("content").and_then(Value::as_object))
            .and_then(|content| content.get("props"))
            .cloned();
        let mut content = Map::new();
        content.insert("mod".to_owned(), Value::String(to.to_owned()));
        if let Some(props) = props {
            content.insert("props".to_owned(), props);
        }
        node.insert("content".to_owned(), Value::Object(content));
        return true;
    }
    children(node).any(|(_, child)| fill_block(child, id, to))
}

/// Refuses a folder a clone writes into that is a link: what it writes
/// would land wherever the link leads, out of the home.
fn not_a_link(folder: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(folder) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!(
            "{} is a link. Nothing was written: a clone goes only into the home's own folders.",
            folder.display()
        )),
        Ok(_) | Err(_) => Ok(()),
    }
}

/// Copies the mod `from` in `home`'s mods folder to `to`, marks the copy
/// as cloned from `from`, and with `use_it` points the layout at it.
fn clone_mod(home: &Path, from: &str, to: &str, use_it: bool) -> Result<Cloned, String> {
    if !plain_name(to) {
        return Err(format!(
            "`{to}` is not a mod name. Use letters, digits, - and _."
        ));
    }
    let mods = home.join("mods");
    not_a_link(&mods)?;
    if use_it {
        not_a_link(&home.join("layouts"))?;
    }
    let (source, plain) = match from.split_once('/') {
        Some((theme, name)) => (
            home.join("themes").join(theme).join("mods").join(name),
            plain_name(theme) && plain_name(name),
        ),
        None => (mods.join(from), plain_name(from)),
    };
    if !plain || !source.join("mod.json").is_file() {
        return Err(format!(
            "No mod `{from}` in {}. Start Specular once to write the shipped mods.",
            mods.display()
        ));
    }
    let dir = mods.join(to);
    if dir.exists() {
        return Err(format!("{} is there already.", dir.display()));
    }
    let mut manifest = read_object(&source.join("mod.json"))?;
    // The layout is worked out before anything is written, so a layout
    // that cannot name the copy leaves no copy behind.
    let layout = if use_it {
        let (path, mut file) = own_layout(home)?;
        let place = manifest.get("place").and_then(Value::as_str);
        point_layout(&mut file, &path, from, to, place)?;
        let named = as_the_app_reads(&file, &path, to)?;
        Some((path, file, named))
    } else {
        None
    };
    copy_folder(&source, &dir)?;
    manifest.insert("cloned_from".to_owned(), Value::String(from.to_owned()));
    write_object(&dir.join("mod.json"), manifest)?;
    let layout = match layout {
        Some((path, file, named)) => {
            write_object(&path, file)?;
            Some((path, named))
        }
        None => None,
    };
    Ok(Cloned { dir, layout })
}

/// The person's own layout, `layouts/custom.json`, started from the shipped
/// one under the title "Custom" when there is none yet, and what it holds.
/// The app rewrites `themes/default/` on every start and never touches
/// `custom.json`, so a layout pointed at a clone has to be this one.
fn own_layout(home: &Path) -> Result<(PathBuf, Map<String, Value>), String> {
    let custom = home.join("layouts").join(format!("{CUSTOM}.json"));
    if custom.exists() {
        return Ok((custom.clone(), read_object(&custom)?));
    }
    let shipped = home.join("themes").join("default").join("layout.json");
    let mut file = read_object(&shipped).map_err(|error| {
        format!(
            "{} was not started from the shipped layout: {error}",
            custom.display()
        )
    })?;
    if file.get("title").and_then(Value::as_str) == Some("Specular") {
        file.insert("title".to_owned(), Value::String("Custom".to_owned()));
    }
    Ok((custom, file))
}

/// `mod clone <name> [new-name] [--use]`.
pub(crate) fn clone(args: &Args) -> anyhow::Result<i32> {
    let Some(from) = args.nth(1) else {
        return usage(USAGE);
    };
    let own = from.rsplit('/').next().unwrap_or(from);
    let to = args
        .nth(2)
        .map_or_else(|| format!("my-{own}"), str::to_owned);
    let home = match mod_home::find() {
        Ok(home) => home,
        Err(reason) => return refuse(&reason),
    };
    let cloned = match clone_mod(&home.folder, from, &to, args.switch("use")) {
        Ok(cloned) => cloned,
        Err(reason) => return refuse(&reason),
    };
    output::text_line(&format!("{}", cloned.dir.display()));
    let Some((layout, bindings)) = cloned.layout else {
        return Ok(0);
    };
    let regions: Vec<String> = bindings.iter().map(ToString::to_string).collect();
    output::text_line(&format!(
        "{} now names `{to}` for {}.",
        layout.display(),
        regions.join(", ")
    ));
    let how = format!("`specular run layout.switch '{{\"name\":\"{CUSTOM}\"}}'` shows it.");
    let Some(app) = &home.app else {
        output::text_line(&format!("The app is not running. Once it is, {how}"));
        return Ok(0);
    };
    match mod_home::switch_layout(app, CUSTOM, &to, &bindings) {
        Ok(()) => {
            output::text_line(&format!(
                "The app now shows the `{CUSTOM}` layout with `{to}` in it."
            ));
            Ok(0)
        }
        Err(reason) => refuse(&format!(
            "The app did not show `{to}` in the `{CUSTOM}` layout. {reason} Once it can, {how}"
        )),
    }
}
