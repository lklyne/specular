//! Where a script's own names hide an import: a function's parameters, and
//! what a block declares with `let`, `const`, `function`, `class` or a
//! destructuring pattern, each over the block or function it belongs to,
//! and an expression-bodied arrow's parameter up to where its body ends
//! (at a line end where a statement surely ends, too). A use of the
//! import's name there is no use of the import. What the reading cannot
//! place for sure (a `var`, a declarator after a comma whose statement
//! may start after a block, brackets that do not pair) only makes a use
//! doubtful.

use std::collections::BTreeSet;

use super::lex::{BEFORE_REGEX, Lexed, Mark, Token};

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

/// Keywords that start or go on with a statement that is no declaration.
const STATEMENTS: [&str; 15] = [
    "if", "else", "while", "do", "for", "switch", "case", "default", "try", "catch", "finally",
    "with", "return", "throw", "break",
];

/// The tokens of a script that are its code, as the structure reads them.
struct Code<'t> {
    tokens: &'t [Token],
    /// The index in `tokens` of each code token.
    at: Vec<usize>,
    /// For each code token that opens a bracket, the one that closes it.
    close: Vec<Option<usize>>,
    /// For each code token, the brackets open around it, outermost first.
    open: Vec<Vec<usize>>,
    /// For each code token, whether a line ends just before it.
    breaks: Vec<bool>,
    /// Whether every bracket closed the one it should.
    paired: bool,
}

impl<'t> Code<'t> {
    fn new(lexed: &'t Lexed) -> Self {
        let tokens = &lexed.tokens;
        let at: Vec<usize> = (0..tokens.len())
            .filter(|&index| lexed.marks.get(index) != Some(&Mark::Regex))
            .collect();
        let breaks = (at.iter())
            .map(|&index| lexed.breaks.get(index).copied().unwrap_or(false))
            .collect();
        let mut code = Self {
            tokens,
            breaks,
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

    /// Whether the token at `k` can end an expression.
    fn ends_expression(&self, k: usize) -> bool {
        match self.token(k) {
            Some(Token::Name(name)) => {
                !(BEFORE_REGEX.contains(&name.as_str())
                    || matches!(name.as_str(), "function" | "class" | "extends"))
            }
            Some(Token::Text(_) | Token::Other) => true,
            Some(Token::Punct(c)) => matches!(c, ')' | ']' | '}'),
            Some(Token::Template(_)) | None => false,
        }
    }

    /// Whether a statement surely ends just before `k` with no `;`: a line
    /// ends there, after a token that can end an expression, and the token
    /// at `k` cannot go on with it.
    fn line_ends_statement(&self, k: usize) -> bool {
        let goes_on = match self.token(k) {
            Some(Token::Name(name)) => matches!(name.as_str(), "in" | "instanceof"),

            Some(Token::Punct(c @ ('+' | '-'))) => self.punct(k + 1) != Some(*c),
            Some(Token::Punct('!')) => self.punct(k + 1) == Some('='),
            Some(Token::Text(_) | Token::Other | Token::Punct('{' | '~')) => false,
            Some(Token::Punct(_) | Token::Template(_)) | None => true,
        };
        self.breaks.get(k) == Some(&true)
            && before(k).is_some_and(|b| self.ends_expression(b))
            && !goes_on
    }

    /// The last token of an arrow function's body starting at `k`.
    fn arrow_end(&self, k: usize) -> usize {
        if self.punct(k) == Some('{') {
            return self.close[k].unwrap_or(self.at.len().saturating_sub(1));
        }
        let mut depth = 0usize;
        for at in k..self.at.len() {
            if at > k && depth == 0 && self.line_ends_statement(at) {
                return at - 1;
            }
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

    /// Whether the `{` at `k` is a function's body: after `=>`, or after
    /// the parameters of a `function` or `function*`.
    fn function_body(&self, k: usize) -> bool {
        let Some(close) = before(k) else {
            return false;
        };
        if self.punct(close) == Some('>') {
            return before(close).is_some_and(|b| self.arrow(b));
        }
        if self.punct(close) != Some(')') {
            return false;
        }
        let mut at = self.open[close].last().and_then(|&o| before(o));
        if at
            .and_then(|k| self.name(k))
            .is_some_and(|n| n != "function")
        {
            at = at.and_then(before);
        }
        if at.and_then(|k| self.punct(k)) == Some('*') {
            at = at.and_then(before);
        }
        at.and_then(|k| self.name(k)) == Some("function")
    }

    /// The `let`, `const` or `var` whose declarator list the `,` at
    /// `comma` separates, and whether that is sure: unsure when the
    /// statement may start after a block that is no function's body.
    fn declarator(&self, comma: usize) -> Option<(&str, bool)> {
        let depth = self.open[comma].len();
        let mut sure = true;
        let mut k = comma;
        while let Some(b) = before(k) {
            if self.open[b].len() < depth {
                return None;
            }
            if self.open[b].len() == depth && self.line_ends_statement(k) {
                return None;
            }
            k = b;
            if self.open[k].len() > depth {
                continue;
            }
            match (self.token(k), self.punct(k)) {
                (Some(Token::Name(name)), _)
                    if matches!(name.as_str(), "let" | "const" | "var") =>
                {
                    return Some((name, sure));
                }
                (Some(Token::Name(name)), _) if STATEMENTS.contains(&name.as_str()) => return None,
                (_, Some(';')) => return None,
                (_, Some('{')) if self.block(k) && !self.function_body(k) => sure = false,
                _ => {}
            }
        }
        None
    }

    /// Whether the name at `k` follows a `,` as a declarator's would: an
    /// `=`, a `,`, a `;`, a `}` or a line end comes after it.
    fn listed(&self, k: usize) -> bool {
        before(k).and_then(|b| self.punct(b)) == Some(',')
            && (self.assign(k + 1)
                || matches!(self.punct(k + 1), Some(',' | ';' | '}'))
                || self.breaks.get(k + 1).is_none_or(|line| *line))
    }

    /// The `let`, `const` or `var` that declares what starts at `k`, a
    /// name or a pattern's bracket, when it starts a declarator.
    fn declares(&self, k: usize) -> Option<(&str, bool)> {
        let b = before(k)?;
        match (self.name(b), self.punct(b)) {
            (Some(keyword @ ("let" | "const" | "var")), _) => Some((keyword, true)),
            (_, Some(',')) => self.declarator(b),
            _ => None,
        }
    }

    /// The `let`, `const` or `var` whose declarator `k` is or whose
    /// pattern it is in, and whether that is sure.
    fn pattern_of(&self, k: usize) -> Option<(&str, bool)> {
        if self.listed(k)
            && let Some(found) = self.declares(k)
        {
            return Some(found);
        }
        for &o in self.open[k].iter().rev() {
            match self.punct(o) {
                Some('[') => {}
                Some('{') if !self.block(o) => {}
                _ => return None,
            }
            if let Some(found) = self.declares(o) {
                return Some(found);
            }
        }
        None
    }
}

impl Shadows {
    /// The script's own declarations of `names` in `tokens`.
    pub(crate) fn of(lexed: &Lexed, names: &BTreeSet<&str>) -> Self {
        let code = Code::new(lexed);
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
                _ if code.binds(k) || code.listed(k) => {
                    match (code.parameters(k), code.pattern_of(k)) {
                        (Some(function), _) => Some((function, true)),
                        (None, Some(("var", _))) => Some(((0, last), false)),
                        (None, Some((_, sure))) => Some((code.around(k), sure)),
                        (None, None) => None,
                    }
                }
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
