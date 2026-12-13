//! Every route the router answers is classified in `routes.txt` by who
//! calls it, what replaces it and when it can go, so a route cannot land
//! unclassified and a deleted one takes its block with it.
//!
//! The router is a `match`, so its arms are read from the source: each line
//! of `Api::route` and of `unported.rs` that opens with a method pattern.

const LIB: &str = include_str!("../../src/lib.rs");
const UNPORTED: &str = include_str!("../../src/unported.rs");
const TABLE: &str = include_str!("routes.txt");

const FIELDS: [&str; 4] = ["origin", "consumers", "replacement", "retire"];

/// A block of the table: the arm, then its fields as key and value.
type Block = (String, Vec<(String, String)>);

/// The arms of the router's matches, as their patterns are written.
fn arms() -> Result<Vec<String>, String> {
    let (route, _) = LIB
        .split_once("fn route(")
        .and_then(|(_, body)| body.split_once("_ => unported::answer"))
        .ok_or("lib.rs has no `fn route` ending in `unported::answer`")?;
    let opens = ["(Get", "(Post", "(Delete", "(_,", "(Method::"];
    (route.lines().chain(UNPORTED.lines()))
        .map(str::trim)
        .filter(|line| opens.iter().any(|open| line.starts_with(open)))
        .map(|line| match line.split_once("]) =>") {
            Some((pattern, _)) => Ok(format!("{pattern}])")),
            None => Err(format!("an arm on more than one line: {line}")),
        })
        .collect()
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

#[test]
fn every_route_says_who_calls_it_and_when_it_can_go() {
    let arms = arms().unwrap_or_else(|error| panic!("{error}"));
    let table = table().unwrap_or_else(|error| panic!("{error}"));
    assert!(arms.len() > 50, "found only {} arms", arms.len());

    let classified: Vec<&str> = table.iter().map(|(arm, _)| arm.as_str()).collect();
    let missing: Vec<&String> = (arms.iter())
        .filter(|arm| !classified.contains(&arm.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "routes with no block in routes.txt: {missing:#?}"
    );
    let stale: Vec<&&str> = (classified.iter())
        .filter(|arm| !arms.iter().any(|known| known == *arm))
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
    }
}
