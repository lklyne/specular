//! Where a script's own names hide an import: a function's parameters, and
//! what a block declares with `let`, `const`, `function`, `class` or a
//! destructuring pattern, each over the block or function it belongs to.
//! A use of the import's name there is no use of the import. What the
//! reading cannot place for sure (a `var`, a second declarator, brackets
//! that do not pair) only makes a use doubtful.

use std::collections::BTreeSet;

use super::lex::{Mark, Token};

/// Whether a name at a place is the script's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hidden {
    /// Nothing of the script's own goes by it there.
    No,
    /// A parameter or a declaration of the script's own goes by it there.
    Yes,
    /// One may.
    Maybe,
}

/// A declaration of one of the names looked for: the name, the first and
/// last token it holds over, and whether that is sure.
struct Declared {
    name: String,
    from: usize,
    to: usize,
    sure: bool,
}

/// The script's own declarations of some names.
#[derive(Default)]
pub(crate) struct Shadows(Vec<Declared>);

/// The token before `k`.
fn before(k: usize) -> Option<usize> {
    k.checked_sub(1)
}

/// Keywords whose `(…) {` is a condition, not a parameter list.
const CONDITIONS: [&str; 5] = ["if", "while", "for", "switch", "with"];

/// Keywords a block follows directly.
const BEFORE_BLOCK: [&str; 4] = ["else", "try", "finally", "do"];

/// The tokens of a script that are its code, as the structure reads them.
struct Code<'t> {
    tokens: &'t [Token],
    /// The index in `tokens` of each code token.
    at: Vec<usize>,
    /// For each code token that opens a bracket, the one that closes it.
    close: Vec<Option<usize>>,
    /// For each code token, the brackets open around it, outermost first.
    open: Vec<Vec<usize>>,
    /// Whether every bracket closed the one it should.
    paired: bool,
}

impl<'t> Code<'t> {
    fn new(tokens: &'t [Token], marks: &[Mark]) -> Self {
        let at: Vec<usize> = (0..tokens.len())
            .filter(|&index| marks.get(index) != Some(&Mark::Regex))
            .collect();
        let mut code = Self {
            tokens,
            close: vec![None; at.len()],
            open: Vec::with_capacity(at.len()),
            at,
            paired: true,
        };
        let mut stack: Vec<usize> = Vec::new();
        for k in 0..code.at.len() {
            code.open.push(stack.clone());
            match code.punct(k) {
                Some('(' | '[' | '{') => stack.push(k),
                Some(c @ (')' | ']' | '}')) => {
                    let opener = stack.pop();
                    let pairs = opener
                        .and_then(|o| code.punct(o))
                        .is_some_and(|o| matches!((o, c), ('(', ')') | ('[', ']') | ('{', '}')));
                    code.paired &= pairs;
                    if let (Some(opener), true) = (opener, pairs) {
                        code.close[opener] = Some(k);
                    }
                }
                _ => {}
            }
        }
        code.paired &= stack.is_empty();
        code
    }

    fn token(&self, k: usize) -> Option<&Token> {
        self.tokens.get(*self.at.get(k)?)
    }

    fn punct(&self, k: usize) -> Option<char> {
        match self.token(k) {
            Some(Token::Punct(c)) => Some(*c),
            _ => None,
        }
    }

    fn name(&self, k: usize) -> Option<&str> {
        match self.token(k) {
            Some(Token::Name(name)) => Some(name),
            _ => None,
        }
    }

    /// Whether `k` starts `=>`.
    fn arrow(&self, k: usize) -> bool {
        self.punct(k) == Some('=') && self.punct(k + 1) == Some('>')
    }

    /// Whether `k` is a lone `=`, not `==` or `=>`.
    fn assign(&self, k: usize) -> bool {
        self.punct(k) == Some('=') && !matches!(self.punct(k + 1), Some('=' | '>'))
    }

    /// Whether the name at `k` sits where a pattern binds a name.
    fn binds(&self, k: usize) -> bool {
        let before = before(k).and_then(|b| self.punct(b));
        matches!(before, Some('(' | '[' | '{' | ',' | ':' | '.'))
            && (matches!(self.punct(k + 1), Some(',' | ')' | ']' | '}')) || self.assign(k + 1))
    }

    /// Whether the `{` at `k` opens a block rather than an object.
    fn block(&self, k: usize) -> bool {
        let Some(before) = before(k) else {
            return true;
        };
        matches!(self.punct(before), Some(')' | '>' | ';' | '{' | '}'))
            || self
                .name(before)
                .is_some_and(|name| BEFORE_BLOCK.contains(&name))
    }

    /// The last token of an arrow function's body starting at `k`.
    fn arrow_end(&self, k: usize) -> usize {
        if self.punct(k) == Some('{') {
            return self.close[k].unwrap_or(self.at.len().saturating_sub(1));
        }
        let mut depth = 0usize;
        for at in k..self.at.len() {
            match self.punct(at) {
                Some('(' | '[' | '{') => depth += 1,
                Some(',' | ';' | ')' | ']' | '}') if depth == 0 => return at.saturating_sub(1),
                Some(')' | ']' | '}') => depth -= 1,
                _ => {}
            }
        }
        self.at.len().saturating_sub(1)
    }

    /// The first and last token of the block around `k`, or the script.
    fn around(&self, k: usize) -> (usize, usize) {
        let last = self.at.len().saturating_sub(1);
        (self.open[k].iter().rev())
            .find(|&&o| self.punct(o) == Some('{') && self.block(o))
            .map_or((0, last), |&o| (o, self.close[o].unwrap_or(last)))
    }

    /// The parameter list `k` is in, as its `(` and the last token of the
    /// function, when the brackets between are a pattern's.
    fn parameters(&self, k: usize) -> Option<(usize, usize)> {
        for &o in self.open[k].iter().rev() {
            match self.punct(o) {
                Some('(') => {
                    let close = self.close[o]?;
                    let condition = (before(o).and_then(|b| self.name(b)))
                        .is_some_and(|name| CONDITIONS.contains(&name));
                    if condition {
                        return None;
                    }
                    if self.punct(close + 1) == Some('{') {
                        return Some((o, self.close[close + 1]?));
                    }
                    return self
                        .arrow(close + 1)
                        .then(|| (o, self.arrow_end(close + 3)));
                }
                Some('{') if self.block(o) => return None,
                _ => {}
            }
        }
        None
    }

    /// The `let`, `const` or `var` whose pattern `k` is in.
    fn pattern_of(&self, k: usize) -> Option<&str> {
        for &o in self.open[k].iter().rev() {
            match self.punct(o) {
                Some('[') => {}
                Some('{') if !self.block(o) => {}
                _ => return None,
            }
            let keyword = before(o).and_then(|b| self.name(b));
            if let Some(keyword @ ("let" | "const" | "var")) = keyword {
                return Some(keyword);
            }
        }
        None
    }
}

impl Shadows {
    /// The script's own declarations of `names` in `tokens`.
    pub(crate) fn of(tokens: &[Token], marks: &[Mark], names: &BTreeSet<&str>) -> Self {
        let code = Code::new(tokens, marks);
        let last = code.at.len().saturating_sub(1);
        let mut declared = Vec::new();
        for k in 0..code.at.len() {
            let Some(name) = code.name(k).filter(|name| names.contains(name)) else {
                continue;
            };
            let keyword = before(k).and_then(|b| code.name(b));
            let scope = match keyword {
                Some("let" | "const" | "function" | "class") => Some((code.around(k), true)),
                Some("var") => Some(((0, last), false)),
                _ if code.arrow(k + 1) && code.punct(k.wrapping_sub(1)) != Some('.') => {
                    Some(((k, code.arrow_end(k + 3)), true))
                }
                _ if code.binds(k) => match (code.parameters(k), code.pattern_of(k)) {
                    (Some(function), _) => Some((function, true)),
                    (None, Some("var")) => Some(((0, last), false)),
                    (None, Some(_)) => Some((code.around(k), true)),
                    (None, None)
                        if code.punct(k.wrapping_sub(1)) == Some(',') && code.assign(k + 1) =>
                    {
                        Some((code.around(k), false))
                    }
                    (None, None) => None,
                },
                _ => None,
            };
            if let Some(((from, to), sure)) = scope {
                declared.push(Declared {
                    name: name.to_owned(),
                    from: code.at[from],
                    to: code.at[to.min(last)],
                    sure: sure && code.paired,
                });
            }
        }
        Self(declared)
    }

    /// Whether the script's own `name` is in force at the token `at`.
    pub(crate) fn at(&self, name: &str, at: usize) -> Hidden {
        let mut hidden = Hidden::No;
        for declared in &self.0 {
            if declared.name == name && (declared.from..=declared.to).contains(&at) {
                if declared.sure {
                    return Hidden::Yes;
                }
                hidden = Hidden::Maybe;
            }
        }
        hidden
    }
}
