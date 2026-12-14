//! Whether a mod's `api` is as high as what it can be seen to use: the
//! keys present in its `mod.json`, the commands its palette runs, and, in
//! `main.js` and each script it imports by a relative path, the names it
//! imports from `specular` and its `run` and `state` calls whose first
//! argument is a literal. The scripts are read as tokens, so a comment, a
//! string or a script nothing imports is never taken for a use. A use in a
//! script is a problem only when the reading is sure of it; one through a
//! name the script also writes anywhere but a use (`script`), in a script
//! with an escaped name, or where it may be text, is a warning, which never
//! fails the check.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;
use specular_interact::mods::{
    ADDED, ApiVersion, ArgKeys, FILE, Feature, added_in, manifest_keys, palette_runs,
};

use super::lex::{Lexed, lex};
use super::script::{Doubt, Reading, read};

/// The script a mod is loaded from.
const ENTRY: &str = "main.js";

/// What a mod uses past 1.0, each as the version that added it and what
/// it is.
#[derive(Debug, Default)]
struct Uses {
    /// Seen as code, or as a key of `mod.json`.
    sure: Vec<(ApiVersion, String)>,
    /// Seen where it may be no use, with the script and why.
    unsure: Vec<(ApiVersion, String, String, Unsure)>,
    /// What the checker could not follow, said whole.
    unread: Vec<String>,
}

/// Why a use may be none.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Unsure {
    /// The script has a comment or literal the checker could not find the
    /// end of, so it lost its place: any code in it may be text.
    Unclosed,
    /// What the script reading says ([`Doubt`]).
    Seen(Doubt),
}

impl Unsure {
    fn why(&self) -> String {
        match self {
            Self::Unclosed => "after a comment or literal the checker could not find the end of, \
                               so it may be text"
                .to_owned(),
            Self::Seen(Doubt::Slash) => {
                "where a `/` may start a regular expression, so it may be text".to_owned()
            }
            Self::Seen(Doubt::Rebound(name)) => format!(
                "through `{name}`, which also appears there where the check cannot read it as a \
                 use of the import, so it may not be the import"
            ),
            Self::Seen(Doubt::Escaped) => "where a name is written with a `\\` escape, which the \
                                           check does not read, so it may not be the import"
                .to_owned(),
        }
    }
}

/// Where a use may be none: the script, and why.
type UnsureIn<'a> = Option<(&'a str, &'a Unsure)>;

impl Uses {
    fn note(&mut self, feature: Feature<'_>, unsure_in: UnsureIn<'_>) {
        let Some(added) = added_in(feature) else {
            return;
        };
        // An argument dated whatever its value is named without the value.
        let feature = match feature {
            Feature::Arg(command, key, Some(_))
                if added_in(Feature::Arg(command, key, None)) == Some(added) =>
            {
                Feature::Arg(command, key, None)
            }
            other => other,
        };
        match unsure_in {
            None => self.sure.push((added, feature.to_string())),
            Some((file, why)) => {
                (self.unsure).push((added, feature.to_string(), file.to_owned(), why.clone()));
            }
        }
    }

    /// A command run with `args`, which are all its arguments when
    /// `whole`.
    fn run(&mut self, name: &str, args: &ArgKeys, whole: bool, unsure_in: UnsureIn<'_>) {
        self.note(Feature::Command(name), unsure_in);
        for (key, value) in args {
            self.note(Feature::Arg(name, key, value.as_deref()), unsure_in);
        }
        if !whole {
            return;
        }
        for (known, _) in ADDED {
            if let Feature::Without(command, key) = *known
                && command == name
                && !args.iter().any(|(given, _)| given == key)
            {
                self.note(*known, unsure_in);
            }
        }
    }
}

/// What `specular mod check` says of the mod in `dir`'s `api`: a
/// problem for each use it is sure of past the `declared` version, and a
/// warning for each it is not sure of and for what it could not read.
pub fn understated_api(dir: &Path, declared: ApiVersion) -> (Vec<String>, Vec<String>) {
    let uses = uses(dir);
    let mut problems: Vec<(ApiVersion, String)> = (uses.sure.into_iter())
        .filter(|(added, _)| *added > declared)
        .collect();
    problems.sort_unstable_by(|a, b| b.cmp(a));
    problems.dedup();
    let sure: BTreeSet<&str> = problems.iter().map(|(_, what)| what.as_str()).collect();
    let mut unsure: Vec<(ApiVersion, String, String, Unsure)> = (uses.unsure.into_iter())
        .filter(|(added, what, ..)| *added > declared && !sure.contains(what.as_str()))
        .collect();
    unsure.sort_unstable_by(|a, b| b.cmp(a));
    unsure.dedup_by(|a, b| a.1 == b.1);
    let warnings = (unsure.into_iter())
        .map(|(added, what, file, why)| {
            format!(
                "declares api {declared}, may use {what} from {added}: seen in `{file}` {}",
                why.why()
            )
        })
        .chain(uses.unread)
        .collect();
    let problems = (problems.into_iter())
        .map(|(added, what)| format!("declares api {declared}, uses {what} from {added}"))
        .collect();
    (problems, warnings)
}

/// The least `api` the mod in `dir` can declare for all the checker is
/// sure it uses: 1.0 when it uses nothing added since.
pub fn least_api(dir: &Path) -> ApiVersion {
    let first = ApiVersion {
        generation: 1,
        revision: 0,
    };
    (uses(dir).sure.into_iter())
        .map(|(added, _)| added)
        .fold(first, ApiVersion::max)
}

fn uses(dir: &Path) -> Uses {
    let mut uses = Uses::default();
    let manifest = std::fs::read_to_string(dir.join(FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or(Value::Null);
    for key in manifest_keys(&manifest) {
        uses.note(Feature::Manifest(&key), None);
    }
    for (run, args) in palette_runs(&manifest) {
        uses.run(&run, &args, true, None);
    }
    for (file, lexed, reading) in scripts(dir, &mut uses.unread) {
        script_uses(&mut uses, &reading, &file, lexed.whole);
    }
    uses
}

/// What the script `file` uses, as `reading` says; none of it sure when
/// the script was not read `whole`.
fn script_uses(uses: &mut Uses, reading: &Reading, file: &str, whole: bool) {
    let unsure = |doubt: &Option<Doubt>| match (whole, doubt) {
        (false, _) => Some(Unsure::Unclosed),
        (true, Some(doubt)) => Some(Unsure::Seen(doubt.clone())),
        (true, None) => None,
    };
    for (name, doubt) in &reading.imports {
        let why = unsure(doubt);
        uses.note(Feature::Import(name), why.as_ref().map(|why| (file, why)));
    }
    for call in &reading.calls {
        let why = unsure(&call.doubt);
        let unsure_in = why.as_ref().map(|why| (file, why));
        // A template's text before its `${}` is the start of a name: only
        // the part up to its last separator is sure.
        let sep = if call.function == "run" { '.' } else { '/' };
        let name = if call.prefix {
            match call.name.rfind(sep) {
                Some(end) => &call.name[..=end],
                None => continue,
            }
        } else {
            call.name.as_str()
        };
        if call.function == "run" {
            uses.run(name, &call.args, call.whole, unsure_in);
        } else {
            uses.note(Feature::Key(name), unsure_in);
        }
    }
}

/// `main.js` and each script it reaches by relative imports, as the path
/// from `dir`, its tokens and what it uses. What cannot be followed is
/// said in `unread`.
pub(super) fn scripts(dir: &Path, unread: &mut Vec<String>) -> Vec<(String, Lexed, Reading)> {
    let Ok(root) = dir.canonicalize() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut queue = vec![root.join(ENTRY)];
    while let Some(path) = queue.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let shown = shown(&root, &path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let lexed = lex(&text);
        let reading = read(&lexed);
        if reading.unfollowed > 0 {
            unread.push(format!(
                "`{shown}` imports a module by a computed path: what that module uses is not checked"
            ));
        }
        let base = path.parent().unwrap_or(&root).to_path_buf();
        for spec in &reading.relative {
            match resolve(&base, spec) {
                Some(next) if next.starts_with(&root) => queue.push(next),
                Some(_) => unread.push(format!(
                    "`{shown}` imports `{spec}` from outside the mod's folder: what it uses is not checked"
                )),
                None => {}
            }
        }
        out.push((shown, lexed, reading));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The script `spec` names from a script in `base`: the file itself, or
/// with `.js` or `.mjs` added. `None` for a file that is no script.
fn resolve(base: &Path, spec: &str) -> Option<PathBuf> {
    let named = base.join(spec);
    let found = [
        named.clone(),
        with_ext(&named, "js"),
        with_ext(&named, "mjs"),
    ]
    .into_iter()
    .find(|path| path.is_file())?
    .canonicalize()
    .ok()?;
    (found.extension())
        .is_some_and(|ext| ext == "js" || ext == "mjs")
        .then_some(found)
}

fn with_ext(path: &Path, ext: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(ext);
    PathBuf::from(name)
}

fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}
