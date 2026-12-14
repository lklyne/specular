//! What one mod script can be seen to use, read from its tokens: the
//! names it imports from `specular`, the modules it imports by a relative
//! path, and each `run` or `state` call whose first argument is a literal.
//! A use where the script's own name hides the import is none; one the
//! reading is not sure of carries why.

use std::collections::{BTreeMap, BTreeSet};

use specular_interact::mods::ArgKeys;

use super::lex::{Lexed, Mark, Token};
use super::scope::{Hidden, Shadows};

/// Why a use the checker saw may be none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Doubt {
    /// It lies where a `/` may start a regular expression, so it may be
    /// text.
    Slash,
    /// A name of the script's own may hide the import there.
    Scope,
}

/// A `run` or `state` call whose first argument is written out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    /// `run` or `state`, by the name `specular` exports it under.
    pub function: &'static str,
    /// The literal: a whole name, or a template's text before its `${}`.
    pub name: String,
    /// Whether `name` is only the start of a template.
    pub prefix: bool,
    /// The keys of an object literal written as the second argument, each
    /// with its value when that is a string literal.
    pub args: ArgKeys,
    /// Whether `args` is every argument: there is no second argument, or
    /// it is an object literal with no `...` and no computed key.
    pub whole: bool,
    /// Why it may be no call, if it may.
    pub doubt: Option<Doubt>,
}

/// What a script uses.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    /// The names it imports (or re-exports, or reads off a namespace) from
    /// `specular`, as `specular` exports them, each with why it may not,
    /// if it may not.
    pub imports: BTreeMap<String, Option<Doubt>>,
    /// The paths of `import`, `export … from` and `import("…")` that
    /// start with `./` or `../`.
    pub relative: Vec<String>,
    /// Module specifiers it could not follow: an `import(…)` of a
    /// computed path.
    pub unfollowed: usize,
    /// Its `run` and `state` calls with a literal first argument.
    pub calls: Vec<Call>,
}

const MODULE: &str = "specular";

fn is_relative(spec: &str) -> bool {
    spec.starts_with("./") || spec.starts_with("../")
}

struct Reader<'t> {
    tokens: &'t [Token],
    marks: &'t [Mark],
    /// Local name to the name `specular` exports, and why the import may
    /// be none.
    bound: BTreeMap<String, (String, Option<Doubt>)>,
    /// Local names of `import * as … from "specular"`.
    namespaces: BTreeMap<String, Option<Doubt>>,
    shadows: Shadows,
    out: Reading,
}

/// Adds `name` to `imports`, keeping the surer of two sightings.
fn import_into(imports: &mut BTreeMap<String, Option<Doubt>>, name: String, doubt: Option<Doubt>) {
    let seen = imports.entry(name).or_insert(doubt);
    if doubt.is_none() {
        *seen = None;
    }
}

/// What `lexed` uses.
pub(crate) fn read(lexed: &Lexed) -> Reading {
    let tokens = &lexed.tokens;
    let mut reader = Reader {
        tokens,
        marks: &lexed.marks,
        bound: BTreeMap::new(),
        namespaces: BTreeMap::new(),
        shadows: Shadows::default(),
        out: Reading::default(),
    };
    for (at, token) in tokens.iter().enumerate() {
        if reader.after_dot(at) {
            continue;
        }
        match token {
            Token::Name(word) if word == "import" => reader.import(at + 1),
            Token::Name(word) if word == "export" => reader.export(at + 1),
            _ => {}
        }
    }
    let locals: BTreeSet<&str> = (reader.bound.keys())
        .chain(reader.namespaces.keys())
        .map(String::as_str)
        .collect();
    reader.shadows = Shadows::of(tokens, &lexed.marks, &locals);
    for at in 0..tokens.len() {
        reader.use_at(at);
    }
    reader.out
}

impl Reader<'_> {
    fn get(&self, at: usize) -> Option<&Token> {
        self.tokens.get(at)
    }

    fn punct(&self, at: usize, c: char) -> bool {
        self.get(at) == Some(&Token::Punct(c))
    }

    fn name(&self, at: usize) -> Option<&str> {
        match self.get(at) {
            Some(Token::Name(name)) => Some(name),
            _ => None,
        }
    }

    fn after_dot(&self, at: usize) -> bool {
        at > 0 && self.punct(at - 1, '.')
    }

    /// Why the tokens `from..=to` may not be code as read, if they may not.
    fn doubt(&self, from: usize, to: usize) -> Option<Doubt> {
        (self.marks.get(from..=to).unwrap_or_default().iter())
            .any(|mark| *mark != Mark::Sure)
            .then_some(Doubt::Slash)
    }

    /// `import …` from just past the keyword.
    fn import(&mut self, at: usize) {
        let doubt = self.doubt(at.saturating_sub(1), at);
        match self.get(at) {
            Some(Token::Text(spec)) => self.module(spec.clone(), &[], doubt),
            Some(Token::Punct('(')) => match (self.get(at + 1), self.get(at + 2)) {
                (Some(Token::Text(spec)), Some(Token::Punct(')' | ','))) => {
                    self.module(spec.clone(), &[], doubt);
                }
                _ => self.out.unfollowed += 1,
            },
            _ => {
                let Some((clause, spec)) = self.clause(at) else {
                    return;
                };
                if spec == MODULE {
                    for (imported, local) in clause.named {
                        import_into(&mut self.out.imports, imported.clone(), doubt);
                        self.bound.insert(local, (imported, doubt));
                    }
                    if let Some(namespace) = clause.namespace {
                        self.namespaces.insert(namespace, doubt);
                    }
                } else {
                    self.module(spec, &[], doubt);
                }
            }
        }
    }

    /// `export … from "…"` from just past the keyword; any other export
    /// names nothing outside the script.
    fn export(&mut self, at: usize) {
        if !(self.punct(at, '{') || self.punct(at, '*')) {
            return;
        }
        let doubt = self.doubt(at.saturating_sub(1), at);
        if let Some((clause, spec)) = self.clause(at) {
            let names: Vec<String> = clause.named.into_iter().map(|(name, _)| name).collect();
            self.module(spec, &names, doubt);
        }
    }

    /// A module named by `spec`, with the names taken from it.
    fn module(&mut self, spec: String, names: &[String], doubt: Option<Doubt>) {
        if spec == MODULE {
            for name in names {
                import_into(&mut self.out.imports, name.clone(), doubt);
            }
        } else if is_relative(&spec) {
            self.out.relative.push(spec);
        }
    }

    /// An import or export clause from `at` to its `from "…"`: its names
    /// and namespace, and the module.
    fn clause(&self, mut at: usize) -> Option<(Clause, String)> {
        let mut clause = Clause::default();
        let mut braces = false;
        loop {
            match self.get(at)? {
                Token::Punct('{') => braces = true,
                Token::Punct('}') => braces = false,
                Token::Punct('*') if !braces => {
                    if self.name(at + 1) == Some("as") {
                        clause.namespace = Some(self.name(at + 2)?.to_owned());
                        at += 2;
                    }
                }
                Token::Name(word) if word == "from" && !braces => {
                    let Some(Token::Text(spec)) = self.get(at + 1) else {
                        return None;
                    };
                    return Some((clause, spec.clone()));
                }
                Token::Name(name) | Token::Text(name) if braces => {
                    let local = if self.name(at + 1) == Some("as") {
                        at += 2;
                        match self.get(at)? {
                            Token::Name(local) | Token::Text(local) => local.clone(),
                            _ => return None,
                        }
                    } else {
                        name.clone()
                    };
                    clause.named.push((name.clone(), local));
                }
                Token::Punct(',') | Token::Name(_) => {}
                _ => return None,
            }
            at += 1;
        }
    }

    /// Past `.` or `?.` at `at`: the token after it.
    fn past_dot(&self, at: usize) -> Option<usize> {
        if self.punct(at, '.') {
            return Some(at + 1);
        }
        (self.punct(at, '?') && self.punct(at + 1, '.')).then_some(at + 2)
    }

    /// The `(` of a call at `at`, `(` or `?.(`.
    fn call_open(&self, at: usize) -> Option<usize> {
        if self.punct(at, '(') {
            return Some(at);
        }
        let open = self.past_dot(at).filter(|_| self.punct(at, '?'))?;
        self.punct(open, '(').then_some(open)
    }

    /// The `specular` export the token at `at` names, as a bound import
    /// or a namespace's member, the token after the name, whether through
    /// a namespace, and why the import may be none.
    fn export_at(&self, at: usize) -> Option<(&str, usize, bool, Option<Doubt>)> {
        let name = self.name(at)?;
        if self.after_dot(at) {
            return None;
        }
        if let Some(doubt) = self.namespaces.get(name)
            && let Some(member) = self.past_dot(at + 1)
        {
            return Some((self.name(member)?, member + 1, true, *doubt));
        }
        let (export, doubt) = self.bound.get(name)?;
        Some((export.as_str(), at + 1, false, *doubt))
    }

    /// A use of `specular` at `at`: a namespace's member, or a call of
    /// `run` or `state` with a literal first argument. A name of the
    /// script's own there is no use.
    fn use_at(&mut self, at: usize) {
        let Some((export, next, through_namespace, imported)) = self.export_at(at) else {
            return;
        };
        let export = export.to_owned();
        let local = self.name(at).unwrap_or_default();
        let scope = match self.shadows.at(local, at) {
            Hidden::Yes => return,
            Hidden::Maybe => Some(Doubt::Scope),
            Hidden::No => None,
        };
        let doubt = imported.or(self.doubt(at, next)).or(scope);
        if through_namespace {
            import_into(&mut self.out.imports, export.clone(), doubt);
        }
        let function = match export.as_str() {
            "run" => "run",
            "state" => "state",
            _ => return,
        };
        let Some(open) = self.call_open(next) else {
            return;
        };
        let (name, prefix) = match self.get(open + 1) {
            Some(Token::Text(name)) => (name.clone(), false),
            Some(Token::Template(head)) => (head.clone(), true),
            _ => return,
        };
        let doubt = doubt.or(self.doubt(next, open + 1));
        let (args, whole) = if self.punct(open + 2, ',') && self.punct(open + 3, '{') {
            self.object(open + 4)
        } else {
            (Vec::new(), self.punct(open + 2, ')'))
        };
        self.out.calls.push(Call {
            function,
            name,
            prefix,
            args,
            whole,
            doubt,
        });
    }

    /// The keys of an object literal from just past its `{`, each with
    /// its value when that is a string literal, and whether those are all
    /// its keys.
    fn object(&self, mut at: usize) -> (ArgKeys, bool) {
        let mut keys = Vec::new();
        let mut whole = true;
        loop {
            let key = match self.get(at) {
                None => return (keys, false),
                Some(Token::Punct('}')) => return (keys, whole),
                Some(Token::Name(key) | Token::Text(key)) => Some(key.clone()),
                Some(_) => {
                    whole = false;
                    None
                }
            };
            if let Some(key) = key {
                if self.punct(at + 1, ':') {
                    let value = match (self.get(at + 2), self.get(at + 3)) {
                        (Some(Token::Text(value)), Some(Token::Punct(',' | '}'))) => {
                            Some(value.clone())
                        }
                        _ => None,
                    };
                    keys.push((key, value));
                } else if self.punct(at + 1, ',') || self.punct(at + 1, '}') {
                    keys.push((key, None));
                } else if !self.punct(at + 1, '(') {
                    whole = false;
                }
            }
            at = self.past_value(at);
        }
    }

    /// Just past the `,` that ends the entry at `at`, or at the `}` that
    /// ends the object.
    fn past_value(&self, mut at: usize) -> usize {
        let mut depth = 0usize;
        while let Some(token) = self.get(at) {
            match token {
                Token::Punct('(' | '[' | '{') => depth += 1,
                Token::Punct('}') if depth == 0 => return at,
                Token::Punct(')' | ']' | '}') => depth = depth.saturating_sub(1),
                Token::Punct(',') if depth == 0 => return at + 1,
                _ => {}
            }
            at += 1;
        }
        at
    }
}

#[derive(Debug, Default)]
struct Clause {
    /// Each name taken, as the module exports it and as the script calls
    /// it.
    named: Vec<(String, String)>,
    namespace: Option<String>,
}

#[cfg(test)]
mod tests;
