//! A `/` the token before cannot say the meaning of: a division, or the
//! start of a regular expression. The lexer reads on both ways until the
//! two readings meet, and keeps both, marked.

use super::{BEFORE_REGEX, Lexer, Mark, Token};

/// What a `/` that opens no comment is, by the token before it.
pub(super) enum Slash {
    Division,
    Regex,
    /// After `)`, `}`, `++` or `--`: a division, or a regular expression
    /// after `if (…)`, a block or a statement. After `of`: a regular
    /// expression in `for (… of`, else a division. After a seam: a division
    /// when the template ended there, else a `${}`'s first token.
    Either,
}

impl Lexer<'_> {
    /// What a `/` here is, by the token before.
    pub(super) fn slash(&self) -> Slash {
        let back = |n: usize| {
            self.out
                .len()
                .checked_sub(n)
                .and_then(|at| self.out.get(at))
        };
        let before = back(2);
        let dot = Some(&Token::Punct('.'));
        let member = before == dot && back(3) != dot;
        match self.out.last() {
            Some(Token::Punct(')' | '}') | Token::Seam { .. }) => Slash::Either,
            Some(Token::Punct(c @ ('+' | '-'))) if before == Some(&Token::Punct(*c)) => {
                Slash::Either
            }
            Some(Token::Punct(']')) => Slash::Division,
            // A template's head goes on with its first `${}`'s code.
            None | Some(Token::Punct(_) | Token::Template(_)) => Slash::Regex,
            Some(Token::Name(_)) if member => Slash::Division,
            Some(Token::Name(name)) if BEFORE_REGEX.contains(&name.as_str()) => Slash::Regex,
            // `for (x of /re/)`, or a variable named `of`.
            Some(Token::Name(name)) if name == "of" => Slash::Either,
            Some(Token::Name(_) | Token::Text(_) | Token::Other) => Slash::Division,
        }
    }

    /// A reading of the rest from here that reads an ambiguous `/` one way
    /// only, knowing the token before.
    fn reading(&self) -> Self {
        Lexer {
            chars: self.chars,
            at: self.at,
            out: self.out.last().cloned().into_iter().collect(),
            marks: Vec::new(),
            breaks: self.breaks.last().copied().into_iter().collect(),
            broken: self.broken,
            holes: self.holes.clone(),
            depth: self.depth,
            whole: true,
            forks: false,
        }
    }

    /// A `/` that may be a division or start a regular expression: read
    /// both ways until the readings meet, at the same place in the same
    /// template, and both kept, marked; or to the end, when they never do.
    /// A regular expression that would not close on its line is no
    /// regular expression, so the `/` is a division.
    pub(super) fn fork(&mut self) {
        let mut division = self.reading();
        division.punct('/');
        let mut regex = self.reading();
        regex.regex();
        if regex.out.last() == Some(&Token::Punct('/')) {
            self.punct('/');
            return;
        }
        let met = loop {
            division.skip_space();
            regex.skip_space();
            if division.at == regex.at
                && division.depth == regex.depth
                && division.holes == regex.holes
            {
                break true;
            }
            let behind = if division.at <= regex.at {
                &mut division
            } else {
                &mut regex
            };
            if behind.peek(0).is_none() {
                break false;
            }
            behind.step();
        };
        for (token, broken) in division.out.into_iter().zip(division.breaks).skip(1) {
            self.out.push(token);
            self.marks.push(Mark::Division);
            self.breaks.push(broken);
        }
        self.out.push(Token::Punct(';'));
        self.marks.push(Mark::Regex);
        self.breaks.push(false);
        for (token, broken) in regex.out.into_iter().zip(regex.breaks).skip(1) {
            self.out.push(token);
            self.marks.push(Mark::Regex);
            self.breaks.push(broken);
        }
        self.at = division.at;
        self.depth = division.depth;
        self.broken = division.broken;
        // Readings that never meet leave nothing open: what they read is
        // marked, and the rest is theirs.
        self.holes = if met { division.holes } else { Vec::new() };
    }
}
