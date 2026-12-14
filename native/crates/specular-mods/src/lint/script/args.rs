//! The second argument of a `run` call, when it is an object literal.

use specular_interact::mods::ArgKeys;

use super::super::lex::Token;
use super::Reader;

impl Reader<'_> {
    /// The keys of an object literal from just past its `{`, each with
    /// its value when that is a string literal, and whether those are all
    /// its keys.
    pub(super) fn object(&self, mut at: usize) -> (ArgKeys, bool) {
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
