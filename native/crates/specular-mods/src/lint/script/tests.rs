//! The reading of a script's imports and calls.

use super::super::lex::lex;
use super::{Call, read};

fn calls(source: &str) -> Vec<Call> {
    read(&lex(source)).calls
}

#[test]
fn aliases_namespaces_and_spacing_are_followed() {
    let source = "import { run as go, state } from 'specular';\n\
                  import * as s from \"specular\";\n\
                  go (\"chat.send\", { thread, text: \"hi\", ...rest });\n\
                  s.state(`chat/thread/${id}`); s.corner(4);\n\
                  run(\"not.ours\"); x.state(\"not.ours\");";
    let reading = read(&lex(source));
    assert_eq!(
        reading.imports.keys().collect::<Vec<_>>(),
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
    let reading = read(&lex(source));
    assert_eq!(
        reading.relative,
        ["./list.js", "../lib/x.mjs", "./more.js", "./late.js"]
    );
    assert_eq!(reading.unfollowed, 1);
    assert!(reading.imports.contains_key("corner"));
}

#[test]
fn an_object_is_the_arguments_only_when_it_is_the_whole_second() {
    let source = "import { run } from \"specular\";\n\
                  run(\"a\", { id: 1 }); run(\"b\", { id: 1 } || o); run(\"c\", { id() {} });";
    let seen: Vec<(String, usize, bool)> = (calls(source).into_iter())
        .map(|call| (call.name, call.args.len(), call.whole))
        .collect();
    assert_eq!(
        seen,
        [
            ("a".to_owned(), 1, true),
            ("b".to_owned(), 0, false),
            ("c".to_owned(), 1, true)
        ]
    );
}
