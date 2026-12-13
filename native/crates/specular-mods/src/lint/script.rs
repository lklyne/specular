//! What one mod script can be seen to use, read from its tokens: the
//! names it imports from `specular`, the modules it imports by a relative
//! path, and each `run` or `state` call whose first argument is a literal.

use std::collections::{BTreeMap, BTreeSet};

use specular_interact::mods::ArgKeys;

use super::lex::Token;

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
}

/// What a script uses.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    /// The names it imports (or re-exports, or reads off a namespace) from
    /// `specular`, as `specular` exports them.
    pub imports: BTreeSet<String>,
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
    /// Local name to the name `specular` exports.
    bound: BTreeMap<String, String>,
    /// Local names of `import * as … from "specular"`.
    namespaces: BTreeSet<String>,
    out: Reading,
}

/// What `tokens` use.
pub(crate) fn read(tokens: &[Token]) -> Reading {
    let mut reader = Reader {
        tokens,
        bound: BTreeMap::new(),
        namespaces: BTreeSet::new(),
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

    /// `import …` from just past the keyword.
    fn import(&mut self, at: usize) {
        match self.get(at) {
            Some(Token::Text(spec)) => self.module(spec.clone(), &[]),
            Some(Token::Punct('(')) => match (self.get(at + 1), self.get(at + 2)) {
                (Some(Token::Text(spec)), Some(Token::Punct(')' | ','))) => {
                    self.module(spec.clone(), &[]);
                }
                _ => self.out.unfollowed += 1,
            },
            _ => {
                let Some((clause, spec)) = self.clause(at) else {
                    return;
                };
                if spec == MODULE {
                    for (imported, local) in clause.named {
                        self.out.imports.insert(imported.clone());
                        self.bound.insert(local, imported);
                    }
                    self.namespaces.extend(clause.namespace);
                } else {
                    self.module(spec, &[]);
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
        if let Some((clause, spec)) = self.clause(at) {
            let names: Vec<String> = clause.named.into_iter().map(|(name, _)| name).collect();
            self.module(spec, &names);
        }
    }

    /// A module named by `spec`, with the names taken from it.
    fn module(&mut self, spec: String, names: &[String]) {
        if spec == MODULE {
            self.out.imports.extend(names.iter().cloned());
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

    /// The `specular` export the token at `at` names, as a bound import
    /// or a namespace's member, and the token after the name.
    fn export_at(&self, at: usize) -> Option<(&str, usize)> {
        let name = self.name(at)?;
        if self.after_dot(at) {
            return None;
        }
        if self.namespaces.contains(name) && self.punct(at + 1, '.') {
            return Some((self.name(at + 2)?, at + 3));
        }
        let export = self.bound.get(name)?;
        Some((export.as_str(), at + 1))
    }

    /// A use of `specular` at `at`: a namespace's member, or a call of
    /// `run` or `state` with a literal first argument.
    fn use_at(&mut self, at: usize) {
        let Some((export, next)) = self.export_at(at) else {
            return;
        };
        let export = export.to_owned();
        if self
            .name(at)
            .is_some_and(|name| self.namespaces.contains(name))
        {
            self.out.imports.insert(export.clone());
        }
        let function = match export.as_str() {
            "run" => "run",
            "state" => "state",
            _ => return,
        };
        if !self.punct(next, '(') {
            return;
        }
        let (name, prefix) = match self.get(next + 1) {
            Some(Token::Text(name)) => (name.clone(), false),
            Some(Token::Template(head)) => (head.clone(), true),
            _ => return,
        };
        let (args, whole) = if self.punct(next + 2, ',') && self.punct(next + 3, '{') {
            self.object(next + 4)
        } else {
            (Vec::new(), self.punct(next + 2, ')'))
        };
        self.out.calls.push(Call {
            function,
            name,
            prefix,
            args,
            whole,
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
mod tests {
    use super::super::lex::lex;
    use super::{Call, read};

    fn calls(source: &str) -> Vec<Call> {
        read(&lex(source).tokens).calls
    }

    #[test]
    fn aliases_namespaces_and_spacing_are_followed() {
        let source = "import { run as go, state } from 'specular';\n\
                      import * as s from \"specular\";\n\
                      go (\"chat.send\", { thread, text: \"hi\", ...rest });\n\
                      s.state(`chat/thread/${id}`); s.corner(4);\n\
                      run(\"not.ours\"); x.state(\"not.ours\");";
        let reading = read(&lex(source).tokens);
        assert_eq!(
            reading.imports.iter().collect::<Vec<_>>(),
            ["corner", "run", "state"]
        );
        let seen: Vec<(&str, &str, bool)> = (reading.calls.iter())
            .map(|call| (call.function, call.name.as_str(), call.prefix))
            .collect();
        assert_eq!(
            seen,
            [("run", "chat.send", false), ("state", "chat/thread/", true)]
        );
        assert_eq!(
            reading.calls[0].args,
            [
                ("thread".to_owned(), None),
                ("text".to_owned(), Some("hi".to_owned()))
            ]
        );
        assert!(!reading.calls[0].whole, "a spread may hold any key");
    }

    #[test]
    fn a_name_in_a_comment_or_string_is_no_call() {
        let source = "import { run } from \"specular\";\n// run(\"project.open\")\n\
                      const help = 'run(\"project.open\")';";
        assert_eq!(calls(source), []);
        let bare = calls("import { run } from \"specular\"; run(\"item.add\");");
        assert!(
            bare[0].whole,
            "no second argument is every argument left out"
        );
    }

    #[test]
    fn relative_modules_are_listed() {
        let source = "import { a } from \"./list.js\"; import \"../lib/x.mjs\";\n\
                      export * from \"./more.js\"; export { corner } from \"specular\";\n\
                      import(\"./late.js\"); import(name); import { View } from \"gpui-kit\";";
        let reading = read(&lex(source).tokens);
        assert_eq!(
            reading.relative,
            ["./list.js", "../lib/x.mjs", "./more.js", "./late.js"]
        );
        assert_eq!(reading.unfollowed, 1);
        assert!(reading.imports.contains("corner"));
    }
}
