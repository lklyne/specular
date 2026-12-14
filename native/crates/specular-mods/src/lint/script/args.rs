//! The arguments of a `run` or `state` call past its first: where a
//! template ends, and the second when it is an object literal.

use specular_interact::mods::ArgKeys;

use super::super::lex::{Mark, Token};
use super::Reader;

impl Reader<'_> {
    /// Whether the token at `at` ends an argument: `)` or `,`.
    pub(super) fn ends_argument(&self, at: usize) -> bool {
        self.punct(at, ')') || self.punct(at, ',')
    }

    /// The seam that ends the template whose head is at `at`, when every
    /// token up to it is read the one way it can be.
    pub(super) fn template_end(&self, mut at: usize) -> Option<usize> {
        let mut open = 0usize;
        loop {
            if *self.marks.get(at)? != Mark::Sure {
                return None;
            }
            match self.get(at)? {
                Token::Template(_) => open += 1,
                Token::Seam { last: true } => {
                    open = open.checked_sub(1)?;
                    if open == 0 {
                        return Some(at);
                    }
                }
                _ => {}
            }
            at += 1;
        }
    }

    /// From the token past the first argument: the keys of an object
    /// literal written as the whole second argument, and whether those are
    /// every argument (there is no second, or it is that object with no
    /// `...` and no computed key).
    pub(super) fn second(&self, at: usize) -> (ArgKeys, bool) {
        if !(self.punct(at, ',') && self.punct(at + 1, '{')) {
            return (Vec::new(), self.punct(at, ')'));
        }
        match self.object(at + 2) {
            Some((keys, whole, end)) if self.ends_argument(end + 1) => (keys, whole),
            _ => (Vec::new(), false),
        }
    }

    /// The keys of an object literal from just past its `{`, each with
    /// its value when that is a string literal, whether those are all its
    /// keys, and its `}`.
    fn object(&self, mut at: usize) -> Option<(ArgKeys, bool, usize)> {
        let mut keys = Vec::new();
        let mut whole = true;
        loop {
            let key = match self.get(at)? {
                Token::Punct('}') => return Some((keys, whole, at)),
                Token::Name(key) | Token::Text(key) => Some(key.clone()),
                _ => {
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
                } else if [',', '}', '('].iter().any(|&c| self.punct(at + 1, c)) {
                    keys.push((key, None));
                } else {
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
