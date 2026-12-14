//! The lexer's tokens.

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
    let source = "// run(\"x\")\n/* state(\"y\") */ a('run(\"z\")'); b = /run\\(\"w\"/g; c / d / e";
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
    let seams = lex("`${a}${(b)}`").tokens;
    assert_eq!(seams[2], Token::Seam { last: false }, "{seams:?}");
    assert_eq!(seams.last(), Some(&Token::Seam { last: true }), "{seams:?}");
    assert_eq!(lex("`plain`").tokens, [Token::Text("plain".to_owned())]);
}

#[test]
fn a_slash_after_a_keyword_is_a_regex_and_after_a_member_a_division() {
    let source = "export default /state(\"a\")/; o.in / 2; s = '/'; t = \"state('b')\";";
    assert_eq!(names(source), ["export", "default", "o", "in", "s", "t"]);
    assert!(lex(source).whole);
}

#[test]
fn an_unclosed_literal_makes_the_reading_partial() {
    assert!(!lex("a = \"open").whole);
    assert!(!lex("/* open").whole);
    assert!(!lex("`open ${").whole);
}
