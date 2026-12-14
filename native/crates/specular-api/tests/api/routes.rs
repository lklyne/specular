//! Every route the router answers is classified in `routes.txt` by who
//! calls it, what replaces it and when it can go, so a route cannot land
//! unclassified and a deleted one takes its block with it.
//!
//! The router is a `match`, so its arms are read from the source: every arm
//! of `Api::route`'s match and of each `match (..)` in `unported.rs`. An arm
//! this reader cannot take for a route pattern fails the test instead of
//! being skipped, so a new spelling gets a look rather than slipping by.

const LIB: &str = include_str!("../../src/lib.rs");
const UNPORTED: &str = include_str!("../../src/unported.rs");
const TABLE: &str = include_str!("routes.txt");

const FIELDS: [&str; 5] = ["origin", "product", "tests", "replacement", "retire"];

/// How a route arm's pattern opens: the method, as the router names it.
const METHODS: [&str; 7] = [
    "(Get, ",
    "(Post, ",
    "(Delete, ",
    "(_, ",
    "(Method::Get, ",
    "(Method::Post, ",
    "(Method::Delete, ",
];

/// A block of the table: the arm, then its fields as key and value.
type Block = (String, Vec<(String, String)>);

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The route patterns of the `match` that opens on the first line of
/// `source`. Each line at the arms' indentation starts an arm, and its
/// pattern must be on that line; the `_` fallthrough is not a route.
fn match_arms(source: &str) -> Result<Vec<String>, String> {
    let mut lines = (source.lines().skip(1)).filter(|line| !line.trim().is_empty());
    let first = lines.next().ok_or("a match with no arms")?;
    let depth = indent(first);
    let mut arms = Vec::new();
    for line in std::iter::once(first).chain(lines) {
        if indent(line) < depth {
            break;
        }
        let line = if indent(line) == depth {
            line.trim()
        } else {
            continue;
        };
        // A comment, or the close of the arm above's block or tuple.
        if line.starts_with("//") || line.starts_with(['}', ')']) {
            continue;
        }
        let unread = || format!("an arm the reader cannot take: {line}");
        let pattern = line.split_once(" =>").ok_or_else(unread)?.0.trim();
        if pattern == "_" {
            continue;
        }
        if !(METHODS.iter().any(|open| pattern.starts_with(open)) && pattern.ends_with(')')) {
            return Err(unread());
        }
        arms.push(pattern.to_owned());
    }
    Ok(arms)
}

/// The arms of the router's matches as their patterns are written: those
/// of `fn route`, then those of `unported.rs`.
fn arms() -> Result<(Vec<String>, Vec<String>), String> {
    let route = (LIB.split_once("fn route("))
        .and_then(|(_, body)| body.find("match (").map(|at| &body[at..]))
        .ok_or("lib.rs has no `fn route` with a `match (..)`")?;
    let route = match_arms(route)?;
    let mut unported = Vec::new();
    for (at, _) in UNPORTED.match_indices("match (") {
        unported.extend(match_arms(&UNPORTED[at..])?);
    }
    Ok((route, unported))
}

/// The table's blocks: the arm and its fields.
fn table() -> Result<Vec<Block>, String> {
    let body: Vec<&str> = TABLE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let body = body.join("\n");
    (body.split("\n\n"))
        .map(str::trim)
        .filter(|block| !block.is_empty())
        .map(|block| {
            let mut lines = block.lines();
            let arm = lines.next().unwrap_or_default().to_owned();
            let fields = lines
                .map(|line| match line.split_once(": ") {
                    Some((key, value)) => Ok((key.to_owned(), value.trim().to_owned())),
                    None => Err(format!("{arm}: `{line}` is not `key: value`")),
                })
                .collect::<Result<_, _>>()?;
            Ok((arm, fields))
        })
        .collect()
}

/// The names that appear more than once, once each time they repeat.
fn repeated<'a>(names: &[&'a str]) -> Vec<&'a str> {
    (names.iter().enumerate())
        .filter(|(at, name)| names[..*at].contains(name))
        .map(|(_, name)| *name)
        .collect()
}

/// The command names `replacement` quotes: the first word of each
/// backticked span that reads as one (`area.verb`).
fn commands_named(replacement: &str) -> Vec<&str> {
    (replacement.split('`').skip(1).step_by(2))
        .filter_map(|span| span.split_whitespace().next())
        .filter(|word| {
            word.contains('.')
                && (word.chars()).all(|c| c.is_ascii_lowercase() || c == '.' || c == '-')
        })
        .collect()
}

#[test]
fn every_route_says_who_calls_it_and_when_it_can_go() {
    let (route, unported) = arms().unwrap_or_else(|error| panic!("{error}"));
    let table = table().unwrap_or_else(|error| panic!("{error}"));
    assert!(
        !route.is_empty() && !unported.is_empty(),
        "arms read: {} from `fn route`, {} from unported.rs",
        route.len(),
        unported.len()
    );
    let arms: Vec<&str> = route.iter().chain(&unported).map(String::as_str).collect();
    let classified: Vec<&str> = table.iter().map(|(arm, _)| arm.as_str()).collect();
    assert!(
        repeated(&arms).is_empty(),
        "arms written twice: {:#?}",
        repeated(&arms)
    );
    assert!(
        repeated(&classified).is_empty(),
        "blocks in routes.txt written twice: {:#?}",
        repeated(&classified)
    );

    let missing: Vec<&&str> = arms
        .iter()
        .filter(|arm| !classified.contains(arm))
        .collect();
    assert!(
        missing.is_empty(),
        "routes with no block in routes.txt: {missing:#?}"
    );
    let stale: Vec<&&str> = classified
        .iter()
        .filter(|arm| !arms.contains(arm))
        .collect();
    assert!(
        stale.is_empty(),
        "blocks in routes.txt naming no route: {stale:#?}"
    );

    for (arm, fields) in &table {
        let keys: Vec<&str> = fields.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, FIELDS, "{arm}: fields");
        assert!(
            fields.iter().all(|(_, value)| !value.is_empty()),
            "{arm}: an empty field"
        );
        assert!(
            ["electron", "native"].contains(&fields[0].1.as_str()),
            "{arm}: origin is electron or native"
        );
        assert!(
            ["none", "equivalent: "]
                .iter()
                .any(|open| fields[3].1.starts_with(open)),
            "{arm}: replacement is `none..`, `equivalent: ..` or `none equivalent: ..`"
        );
        for name in commands_named(&fields[3].1) {
            assert!(
                specular_interact::command(name).is_some(),
                "{arm}: the replacement names `{name}`, which is no command"
            );
        }
    }
}
