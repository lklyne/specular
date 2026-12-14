//! Every name a mod's scripts can be seen to use, whatever revision added
//! it: for an inventory, where [`api`](super::api) dates only what came
//! after 1.0. Read as `mod check` reads them (`main.js` and the scripts it
//! imports by a relative path, as tokens), with the calls whose name is
//! built at run time counted apart, since no reading can say what they
//! name.

use std::collections::BTreeSet;
use std::path::Path;

use super::api::scripts;

/// What a mod's scripts name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Names {
    /// The names imported from `specular`.
    pub imports: BTreeSet<String>,
    /// The commands run by a literal name; a template's text before its
    /// `${}` ends in `*`.
    pub runs: BTreeSet<String>,
    /// The state keys read by a literal name, a template's as `runs`.
    pub keys: BTreeSet<String>,
    /// `run` or `state` calls whose name is built at run time, one entry
    /// a call: `main.js state`.
    pub computed: Vec<String>,
    /// What could not be read: an import by a computed path, a module
    /// outside the mod's folder.
    pub unread: Vec<String>,
}

/// What the scripts of the mod in `dir` name.
pub fn names_used(dir: &Path) -> Names {
    let mut names = Names::default();
    for (file, _, reading) in scripts(dir, &mut names.unread) {
        names.imports.extend(reading.imports.into_keys());
        for call in reading.calls {
            let name = if call.prefix {
                format!("{}*", call.name)
            } else {
                call.name
            };
            match call.function {
                "run" => names.runs.insert(name),
                _ => names.keys.insert(name),
            };
        }
        (names.computed).extend(
            reading
                .computed
                .iter()
                .map(|function| format!("{file} {function}")),
        );
    }
    names
}
