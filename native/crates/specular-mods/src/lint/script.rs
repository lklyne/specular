//! What one mod script can be seen to use, read from its tokens: the
//! names it imports from `specular`, the modules it imports by a relative
//! path, and each `run` or `state` call whose whole first argument is a
//! literal. A use the reading is not sure of carries why.
//!
//! The reading follows no scopes. A use through an imported name is sure
//! only when every other place the script writes that name, outside its
//! `import` and `export … from` clauses and not as a member after `.`, is
//! a use too: called (`state(`, `state?.(`, the `(` on the same line) or
//! read through (`Icon.new`, `s.state`, `s?.state`; for a namespace only
//! these). Written anywhere else (a parameter, a declaration, a pattern,
//! an object's key, an argument, after `function`, `let`, `const`, `var` or
//! `class`, beside a `${}`'s edge), the name may stand for something of the
//! script's own, so each use through it is doubtful. So is every use in a
//! script that writes a `\` outside a literal: a name with an escape in it
//! may be any name.

use std::collections::{BTreeMap, BTreeSet};

use specular_interact::mods::ArgKeys;

use super::lex::{Lexed, Mark, Token};

/// Why a use the checker saw may be none.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Doubt {
    /// It lies where a `/` may start a regular expression, so it may be
    /// text.
    Slash,
    /// It is through this local name, which the script also writes where
    /// the reading cannot take it for a use of the import.
    Rebound(String),
    /// The script writes a name with a `\` escape, which the reading does
    /// not decode, so the name may be any name.
    Escaped,
}

/// A `run` or `state` call whose first argument is written out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    /// `run` or `state`, by the name `specular` exports it under.
    pub function: &'static str,
    /// The literal, the whole argument: a whole name, or a template's text
    /// before its `${}`.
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
    /// Its `run` and `state` calls whose first argument is computed, by
    /// the function's name: what they name is known only at run time.
    pub computed: Vec<&'static str>,
}

const MODULE: &str = "specular";

fn is_relative(spec: &str) -> bool {
    spec.starts_with("./") || spec.starts_with("../")
}

struct Reader<'t> {
    tokens: &'t [Token],
    marks: &'t [Mark],
    /// Whether a line break lies before each token.
    breaks: &'t [bool],
    /// Whether the script writes a `\` outside a literal.
    escaped: bool,
    /// Local name to the name `specular` exports, and why the import may
    /// be none.
    bound: BTreeMap<String, (String, Option<Doubt>)>,
    /// Local names of `import * as … from "specular"`.
    namespaces: BTreeMap<String, Option<Doubt>>,
    /// The first and last token of each `import` or `export … from`
    /// clause: the names in one bind nothing that hides an import.
    clauses: Vec<(usize, usize)>,
    /// The local names of imports written somewhere other than a use.
    rebound: BTreeSet<String>,
    out: Reading,
}

/// Adds `name` to `imports`, keeping the surer of two sightings.
fn import_into(imports: &mut BTreeMap<String, Option<Doubt>>, name: String, doubt: Option<Doubt>) {
    let sure = doubt.is_none();
    let seen = imports.entry(name).or_insert(doubt);
    if sure {
        *seen = None;
    }
}

/// What `lexed` uses.
pub(crate) fn read(lexed: &Lexed) -> Reading {
    let tokens = &lexed.tokens;
    let mut reader = Reader {
        tokens,
        marks: &lexed.marks,
        breaks: &lexed.breaks,
        escaped: tokens.contains(&Token::Punct('\\')),
        bound: BTreeMap::new(),
        namespaces: BTreeMap::new(),
        clauses: Vec::new(),
        rebound: BTreeSet::new(),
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
    reader.rebound = (0..tokens.len())
        .filter(|&at| reader.rebinds(at))
        .filter_map(|at| reader.name(at).map(str::to_owned))
        .collect();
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

    /// Whether the name at `at` is a member's, after `.` or `?.` but not
    /// after `...`.
    fn member(&self, at: usize) -> bool {
        self.after_dot(at) && !(at > 1 && self.punct(at - 2, '.'))
    }

    /// Whether the token at `at` is an import's local name written where
    /// it may not be the import: anywhere but a use of it, a member's name
    /// and an `import` or `export … from` clause. A `(` on a later line
    /// makes no call: a line break may end a declaration before it.
    fn rebinds(&self, at: usize) -> bool {
        let Some(name) = self.name(at) else {
            return false;
        };
        let namespace = self.namespaces.contains_key(name);
        if !(namespace || self.bound.contains_key(name))
            || self.member(at)
            || (self.clauses.iter()).any(|&(from, to)| (from..=to).contains(&at))
        {
            return false;
        }
        let before = at.checked_sub(1).and_then(|b| self.name(b));
        let named = matches!(before, Some("function" | "let" | "const" | "var" | "class"))
            || (at > 1 && self.punct(at - 1, '*') && self.name(at - 2) == Some("function"));
        let through = self.past_dot(at + 1).is_some();
        let broken = self.punct(at + 1, '(') && self.breaks.get(at + 1) == Some(&true);
        let called = !namespace && !broken && self.call_open(at + 1).is_some();
        named || !(through || called)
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
            Some(Token::Text(spec)) => self.module(spec.clone(), &[], doubt.as_ref()),
            Some(Token::Punct('(')) => match (self.get(at + 1), self.get(at + 2)) {
                (Some(Token::Text(spec)), Some(Token::Punct(')' | ','))) => {
                    self.module(spec.clone(), &[], doubt.as_ref());
                }
                _ => self.out.unfollowed += 1,
            },
            _ => {
                let Some((clause, spec, end)) = self.clause(at) else {
                    return;
                };
                self.clauses.push((at - 1, end));
                if spec == MODULE {
                    for (imported, local) in clause.named {
                        import_into(&mut self.out.imports, imported.clone(), doubt.clone());
                        self.bound.insert(local, (imported, doubt.clone()));
                    }
                    if let Some(namespace) = clause.namespace {
                        self.namespaces.insert(namespace, doubt);
                    }
                } else {
                    self.module(spec, &[], doubt.as_ref());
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
        if let Some((clause, spec, end)) = self.clause(at) {
            self.clauses.push((at - 1, end));
            let names: Vec<String> = clause.named.into_iter().map(|(name, _)| name).collect();
            self.module(spec, &names, doubt.as_ref());
        }
    }

    /// A module named by `spec`, with the names taken from it.
    fn module(&mut self, spec: String, names: &[String], doubt: Option<&Doubt>) {
        if spec == MODULE {
            for name in names {
                import_into(&mut self.out.imports, name.clone(), doubt.cloned());
            }
        } else if is_relative(&spec) {
            self.out.relative.push(spec);
        }
    }

    /// An import or export clause from `at` to its `from "…"`: its names
    /// and namespace, the module, and the module's token.
    fn clause(&self, mut at: usize) -> Option<(Clause, String, usize)> {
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
                    return Some((clause, spec.clone(), at + 1));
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
        if self.member(at) {
            return None;
        }
        if let Some(doubt) = self.namespaces.get(name)
            && let Some(member) = self.past_dot(at + 1)
        {
            return Some((self.name(member)?, member + 1, true, doubt.clone()));
        }
        let (export, doubt) = self.bound.get(name)?;
        Some((export.as_str(), at + 1, false, doubt.clone()))
    }

    /// A use of `specular` at `at`: a namespace's member, or a call of
    /// `run` or `state` whose whole first argument is a literal. A literal
    /// followed by anything but `)` or `,` is part of a computed argument.
    fn use_at(&mut self, at: usize) {
        let Some((export, next, through_namespace, imported)) = self.export_at(at) else {
            return;
        };
        let export = export.to_owned();
        let local = self.name(at).unwrap_or_default();
        let rebound = (self.rebound.contains(local)).then(|| Doubt::Rebound(local.to_owned()));
        let escaped = self.escaped.then_some(Doubt::Escaped);
        let doubt = (imported.or_else(|| self.doubt(at, next)))
            .or(rebound)
            .or(escaped);
        if through_namespace {
            import_into(&mut self.out.imports, export.clone(), doubt.clone());
        }
        let function = match export.as_str() {
            "run" => "run",
            "state" => "state",
            _ => return,
        };
        let Some(open) = self.call_open(next) else {
            return;
        };
        let literal = match self.get(open + 1) {
            Some(Token::Text(name)) => Some((name.clone(), false, open + 1)),
            Some(Token::Template(head)) => {
                (self.template_end(open + 1)).map(|end| (head.clone(), true, end))
            }
            _ => None,
        };
        let Some((name, prefix, end)) = literal.filter(|(.., end)| self.ends_argument(end + 1))
        else {
            self.out.computed.push(function);
            return;
        };
        let doubt = doubt.or(self.doubt(next, open + 1));
        let (args, whole) = self.second(end + 1);
        self.out.calls.push(Call {
            function,
            name,
            prefix,
            args,
            whole,
            doubt,
        });
    }
}

#[derive(Debug, Default)]
struct Clause {
    /// Each name taken, as the module exports it and as the script calls
    /// it.
    named: Vec<(String, String)>,
    namespace: Option<String>,
}

mod args;

#[cfg(test)]
mod tests;
