//! Enough of a JavaScript lexer to read a mod's imports and calls as code.
//! A comment is skipped, and a string, template or regular expression is
//! one token, so a name written inside one is never read as a call.

/// One token of a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// A name or a keyword.
    Name(String),
    /// A string literal's value, or a template's with no `${}` in it.
    Text(String),
    /// A template literal with a `${}`: its text before the first one. The
    /// code inside each `${}` follows as tokens of its own.
    Template(String),
    /// One character of punctuation: `...` is three `.`.
    Punct(char),
    /// A number or a regular expression.
    Other,
}

/// A script as tokens.
#[derive(Debug, Default)]
pub(crate) struct Lexed {
    /// Its tokens, in order.
    pub tokens: Vec<Token>,
    /// Whether every comment, literal and `${}` it opened was closed: when
    /// not, what follows the unclosed one may have been read wrongly.
    pub whole: bool,
}

/// Keywords after which a `/` starts a regular expression, not a division.
const BEFORE_REGEX: [&str; 13] = [
    "return",
    "typeof",
    "instanceof",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "case",
    "do",
    "else",
    "yield",
];

struct Lexer {
    chars: Vec<char>,
    at: usize,
    out: Vec<Token>,
    /// The `{` depth each open `${` was opened at.
    holes: Vec<usize>,
    depth: usize,
    whole: bool,
}

/// The tokens of `source`.
pub(crate) fn lex(source: &str) -> Lexed {
    let mut lexer = Lexer {
        chars: source.chars().collect(),
        at: 0,
        out: Vec::new(),
        holes: Vec::new(),
        depth: 0,
        whole: true,
    };
    lexer.run();
    let whole = lexer.whole && lexer.holes.is_empty();
    Lexed {
        tokens: lexer.out,
        whole,
    }
}

fn starts_name(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$' || c == '#'
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

impl Lexer {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn run(&mut self) {
        if self.peek(0) == Some('#') && self.peek(1) == Some('!') {
            self.skip_line();
        }
        while let Some(c) = self.peek(0) {
            match c {
                _ if c.is_whitespace() => self.at += 1,
                '/' if self.peek(1) == Some('/') => self.skip_line(),
                '/' if self.peek(1) == Some('*') => self.skip_block(),
                '/' if self.regex_may_start() => self.regex(),
                '"' | '\'' => {
                    self.at += 1;
                    let text = self.string(c);
                    self.out.push(Token::Text(text));
                }
                '`' => {
                    self.at += 1;
                    self.template(true);
                }
                '{' => {
                    self.depth += 1;
                    self.punct(c);
                }
                '}' if self.holes.last() == Some(&self.depth) => {
                    self.holes.pop();
                    self.at += 1;
                    self.template(false);
                }
                '}' => {
                    self.depth = self.depth.saturating_sub(1);
                    self.punct(c);
                }
                _ if c.is_ascii_digit()
                    || (c == '.' && self.peek(1).is_some_and(|d| d.is_ascii_digit())) =>
                {
                    while self.peek(0).is_some_and(|d| in_name(d) || d == '.') {
                        self.at += 1;
                    }
                    self.out.push(Token::Other);
                }
                _ if starts_name(c) => {
                    let start = self.at;
                    self.at += 1;
                    while self.peek(0).is_some_and(in_name) {
                        self.at += 1;
                    }
                    let name = self.chars[start..self.at].iter().collect();
                    self.out.push(Token::Name(name));
                }
                _ => self.punct(c),
            }
        }
    }

    fn punct(&mut self, c: char) {
        self.at += 1;
        self.out.push(Token::Punct(c));
    }

    fn skip_line(&mut self) {
        while self.peek(0).is_some_and(|c| c != '\n') {
            self.at += 1;
        }
    }

    fn skip_block(&mut self) {
        self.at += 2;
        loop {
            match self.peek(0) {
                None => {
                    self.whole = false;
                    return;
                }
                Some('*') if self.peek(1) == Some('/') => {
                    self.at += 2;
                    return;
                }
                Some(_) => self.at += 1,
            }
        }
    }

    /// Whether a `/` here starts a regular expression, by the token before.
    fn regex_may_start(&self) -> bool {
        match self.out.last() {
            None => true,
            Some(Token::Punct(c)) => !matches!(c, ')' | ']' | '}'),
            Some(Token::Name(name)) => BEFORE_REGEX.contains(&name.as_str()),
            Some(Token::Text(_) | Token::Template(_) | Token::Other) => false,
        }
    }

    /// A regular expression; a `/` with none closed on its line is a
    /// division after all.
    fn regex(&mut self) {
        let start = self.at;
        self.at += 1;
        let mut class = false;
        loop {
            match self.peek(0) {
                None | Some('\n') => {
                    self.at = start;
                    self.punct('/');
                    return;
                }
                Some('\\') => self.at += 2,
                Some('[') => {
                    class = true;
                    self.at += 1;
                }
                Some(']') => {
                    class = false;
                    self.at += 1;
                }
                Some('/') if !class => {
                    self.at += 1;
                    break;
                }
                Some(_) => self.at += 1,
            }
        }
        while self.peek(0).is_some_and(in_name) {
            self.at += 1;
        }
        self.out.push(Token::Other);
    }

    /// A string's value, from just past its opening `quote`.
    fn string(&mut self, quote: char) -> String {
        let mut text = String::new();
        loop {
            match self.peek(0) {
                None | Some('\n') => {
                    self.whole = false;
                    return text;
                }
                Some('\\') => {
                    if let Some(next) = self.peek(1) {
                        text.push(next);
                    }
                    self.at += 2;
                }
                Some(c) if c == quote => {
                    self.at += 1;
                    return text;
                }
                Some(c) => {
                    text.push(c);
                    self.at += 1;
                }
            }
        }
    }

    /// A template's text up to its end or its next `${`, from just past
    /// its opening backtick (`head`) or the `}` that closed a `${`.
    fn template(&mut self, head: bool) {
        let mut text = String::new();
        loop {
            match self.peek(0) {
                None => {
                    self.whole = false;
                    return;
                }
                Some('\\') => {
                    if let Some(next) = self.peek(1) {
                        text.push(next);
                    }
                    self.at += 2;
                }
                Some('`') => {
                    self.at += 1;
                    if head {
                        self.out.push(Token::Text(text));
                    }
                    return;
                }
                Some('$') if self.peek(1) == Some('{') => {
                    self.at += 2;
                    if head {
                        self.out.push(Token::Template(text));
                    }
                    self.holes.push(self.depth);
                    return;
                }
                Some(c) => {
                    text.push(c);
                    self.at += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Token, lex};

    fn names(source: &str) -> Vec<String> {
        (lex(source).tokens.into_iter())
            .filter_map(|token| match token {
                Token::Name(name) => Some(name),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn comments_strings_and_regexes_hide_their_names() {
        let source =
            "// run(\"x\")\n/* state(\"y\") */ a('run(\"z\")'); b = /run\\(\"w\"/g; c / d / e";
        assert_eq!(names(source), ["a", "b", "c", "d", "e"]);
        assert!(lex(source).whole);
    }

    #[test]
    fn a_template_is_its_head_and_the_code_in_its_holes() {
        let lexed = lex("state(`chat/thread/${ids.map((id) => `${id}`)[0]}`)");
        assert!(lexed.whole);
        assert_eq!(lexed.tokens[2], Token::Template("chat/thread/".to_owned()));
        assert!(lexed.tokens.contains(&Token::Name("map".to_owned())));
        assert_eq!(lexed.tokens.last(), Some(&Token::Punct(')')));
        assert_eq!(lex("`plain`").tokens, [Token::Text("plain".to_owned())]);
    }

    #[test]
    fn an_unclosed_literal_makes_the_reading_partial() {
        assert!(!lex("a = \"open").whole);
        assert!(!lex("/* open").whole);
        assert!(!lex("`open ${").whole);
    }
}
