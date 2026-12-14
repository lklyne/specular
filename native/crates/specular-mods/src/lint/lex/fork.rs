//! A `/` the token before cannot say the meaning of: a division, or the
//! start of a regular expression. The lexer reads on both ways until the
//! two readings meet, and keeps both, marked.

use super::{BEFORE_REGEX, Lexer, Mark, Token};

/// What a `/` that opens no comment is, by the token before it.
pub(super) enum Slash {
    Division,
    Regex,
    /// After `)`, `}`, `++` or `--`: a division, or a regular expression
    /// after `if (…)`, a block or a statement.
    Either,
}

impl Lexer<'_> {
    /// What a `/` here is, by the token before.
    pub(super) fn slash(&self) -> Slash {
        let before = self
            .out
            .len()
            .checked_sub(2)
            .and_then(|at| self.out.get(at));
        match self.out.last() {
            Some(Token::Punct(')' | '}')) => Slash::Either,
            Some(Token::Punct(c @ ('+' | '-'))) if before == Some(&Token::Punct(*c)) => {
                Slash::Either
            }
            Some(Token::Punct(']')) => Slash::Division,
            None | Some(Token::Punct(_)) => Slash::Regex,
            Some(Token::Name(name)) if BEFORE_REGEX.contains(&name.as_str()) => Slash::Regex,
            Some(Token::Name(_) | Token::Text(_) | Token::Template(_) | Token::Other) => {
                Slash::Division
            }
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
            breaks: self.out.last().map(|_| false).into_iter().collect(),
            newline: self.newline,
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
        let division_breaks = division.breaks.into_iter().skip(1);
        for (token, line) in division.out.into_iter().skip(1).zip(division_breaks) {
            self.out.push(token);
            self.marks.push(Mark::Division);
            self.breaks.push(line);
        }
        self.out.push(Token::Punct(';'));
        self.marks.push(Mark::Regex);
        self.breaks.push(false);
        let regex_breaks = regex.breaks.into_iter().skip(1);
        for (token, line) in regex.out.into_iter().skip(1).zip(regex_breaks) {
            self.out.push(token);
            self.marks.push(Mark::Regex);
            self.breaks.push(line);
        }
        self.newline = division.newline;
        self.at = division.at;
        self.depth = division.depth;
        // Readings that never meet leave nothing open: what they read is
        // marked, and the rest is theirs.
        self.holes = if met { division.holes } else { Vec::new() };
    }
}
