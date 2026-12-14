//! The crates' edges, as `cargo metadata` reads the manifests, against the
//! layer rules (CLAUDE.md "Layer rules", native/README.md "Dependency
//! direction"). The tables below are the rules.
//!
//! Production edges are normal and build dependencies on every target.
//! Dev dependencies are tests' and checked apart. Whether a crate does I/O
//! through `std` is not something a manifest shows; that is reviewed by hand.

use std::process::Command;

use serde_json::Value;

/// Which targets an edge in [`LOCAL`] may be built for.
#[derive(Clone, Copy)]
enum Only {
    /// Any target.
    Any,
    /// macOS alone: the edge's `cfg(..)` requires `target_os = "macos"`.
    MacOs,
    /// wasm32 alone: the edge's `cfg(..)` requires `target_arch = "wasm32"`.
    Wasm32,
}

const INTERACT_DOC_CORE: &[(&str, Only)] = &[
    ("specular-core", Only::Any),
    ("specular-doc", Only::Any),
    ("specular-interact", Only::Any),
];

/// Every workspace crate and the workspace crates it may depend on in
/// production, as the README's diagram has them.
const LOCAL: &[(&str, &[(&str, Only)])] = &[
    ("specular-core", &[]),
    ("specular-doc", &[]),
    ("specular-agent", &[]),
    ("specular-prism", &[]),
    ("specular-cef-helper", &[]),
    ("specular-sync", &[("specular-doc", Only::Any)]),
    (
        "specular-interact",
        &[
            ("specular-agent", Only::Any),
            ("specular-core", Only::Any),
            ("specular-doc", Only::Any),
            ("specular-sync", Only::Any),
        ],
    ),
    ("specular-scene", INTERACT_DOC_CORE),
    ("specular-api", INTERACT_DOC_CORE),
    (
        "specular-compositor",
        &[("specular-core", Only::Any), ("specular-scene", Only::Any)],
    ),
    ("specular-cli", &[("specular-api", Only::Any)]),
    (
        "specular-mods",
        &[
            ("specular-doc", Only::Any),
            ("specular-interact", Only::Any),
            ("specular-scene", Only::Any),
        ],
    ),
    ("specular-mod-check", &[("specular-mods", Only::Any)]),
    ("specular-cef", &[("specular-core", Only::Any)]),
    ("specular-bench", &[("specular-core", Only::Any)]),
    (
        "specular-web",
        &[
            ("specular-core", Only::Any),
            ("specular-doc", Only::Any),
            ("specular-interact", Only::Any),
            ("specular-scene", Only::Wasm32),
            ("specular-compositor", Only::Wasm32),
        ],
    ),
    (
        "specular-testkit",
        &[
            ("specular-core", Only::Any),
            ("specular-doc", Only::Any),
            ("specular-interact", Only::Any),
            ("specular-scene", Only::Any),
        ],
    ),
    (
        "specular-shell",
        &[
            ("specular-agent", Only::Any),
            ("specular-api", Only::Any),
            ("specular-bench", Only::Any),
            ("specular-cef", Only::Any),
            ("specular-compositor", Only::Any),
            ("specular-core", Only::Any),
            ("specular-doc", Only::Any),
            ("specular-interact", Only::Any),
            ("specular-prism", Only::Any),
            ("specular-scene", Only::Any),
            ("specular-mods", Only::MacOs),
        ],
    ),
];

/// The pure crates and every outside crate each may depend on in
/// production. They do no GPU, window, CEF or file I/O. A manifest cannot
/// show what a crate does, so a new outside crate here needs a look and a
/// line, rather than this test keeping a list of crates known to do I/O.
const PURE: &[(&str, &[&str])] = &[
    (
        "specular-core",
        &["glam", "serde", "serde_json", "thiserror", "web-time"],
    ),
    ("specular-doc", &["serde", "serde_json", "thiserror"]),
    ("specular-agent", &["serde", "serde_json", "sha2"]),
    (
        "specular-sync",
        &["serde", "serde_json", "thiserror", "tracing", "yrs"],
    ),
    (
        "specular-interact",
        &[
            "base64",
            "glam",
            "pulldown-cmark",
            "serde",
            "serde_json",
            "thiserror",
            "tracing",
            "unicode-segmentation",
        ],
    ),
    ("specular-scene", &["glam", "pulldown-cmark"]),
    ("specular-api", &["glam", "serde", "serde_json"]),
];

/// One dependency edge out of a workspace crate.
struct Edge {
    from: String,
    to: String,
    /// `None` for a normal dependency, else `dev` or `build`.
    kind: Option<String>,
    /// The `cfg(..)` it is limited to, if any.
    target: Option<String>,
}

impl Edge {
    fn production(&self) -> bool {
        self.kind.as_deref() != Some("dev")
    }
}

/// Whether `target` limits an edge to builds where `what` holds: it names
/// `what` and no `any(..)` or `not(..)` that could let another target in.
fn requires(target: Option<&str>, what: &str) -> bool {
    target.is_some_and(|cfg| cfg.contains(what) && !cfg.contains("any(") && !cfg.contains("not("))
}

/// Every edge out of every workspace crate, and the workspace's crate names.
/// A field missing where `cargo metadata` has always put one is an error,
/// so a change of its format cannot pass with no edges.
fn edges() -> Result<(Vec<Edge>, Vec<String>), String> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .map_err(|error| format!("running cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let name = |value: &Value| (value["name"].as_str().map(str::to_owned)).ok_or("no name");
    let optional = |value: &Value| value.as_str().map(str::to_owned);
    let packages = metadata["packages"].as_array().ok_or("no packages")?;
    let mut names = Vec::new();
    let mut edges = Vec::new();
    for package in packages {
        let from = name(package)?;
        let dependencies = (package["dependencies"].as_array())
            .ok_or_else(|| format!("{from}: no dependencies list"))?;
        for dependency in dependencies {
            edges.push(Edge {
                from: from.clone(),
                to: name(dependency)?,
                kind: optional(&dependency["kind"]),
                target: optional(&dependency["target"]),
            });
        }
        names.push(from);
    }
    Ok((edges, names))
}

/// Every edge that breaks a rule, as a line saying which.
fn broken(edges: &[Edge], workspace: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    for edge in edges {
        let (from, to) = (edge.from.as_str(), edge.to.as_str());
        let target = edge.target.as_deref();
        let local = workspace.iter().any(|name| name == to);
        let pure = PURE.iter().find(|(name, _)| *name == from);
        if edge.production() && local {
            let row = LOCAL.iter().find(|(name, _)| *name == from);
            let allowed = row.and_then(|(_, row)| row.iter().find(|(name, _)| *name == to));
            match allowed.map(|(_, only)| only) {
                None => broken.push(format!("{from} -> {to}: not in {from}'s row of LOCAL")),
                Some(Only::Any) => {}
                Some(Only::MacOs) if requires(target, r#"target_os = "macos""#) => {}
                Some(Only::Wasm32) if requires(target, r#"target_arch = "wasm32""#) => {}
                Some(Only::MacOs | Only::Wasm32) => broken.push(format!(
                    "{from} -> {to}: allowed on one target only, which {target:?} does \
                     not require (a new spelling of the cfg needs a look here)"
                )),
            }
        }
        if let Some((_, outside)) = pure
            && edge.production()
            && !local
            && !outside.contains(&to)
        {
            broken.push(format!("{from} -> {to}: not in {from}'s row of PURE"));
        }
        if pure.is_some() && !edge.production() && local && to != "specular-testkit" {
            broken.push(format!("{from} -> {to} (dev): only the testkit"));
        }
        if from == "specular-cef-helper" && to != "cef" {
            broken.push(format!("{from} -> {to}: the helper depends on cef alone"));
        }
        if to == "specular-testkit" && edge.production() {
            broken.push(format!("{from} -> {to}: the testkit is dev only"));
        }
    }
    broken
}

#[test]
fn the_manifests_keep_the_layer_rules() {
    let (edges, workspace) = edges().unwrap_or_else(|error| panic!("{error}"));
    let listed: Vec<&str> = LOCAL.iter().map(|(name, _)| *name).collect();
    let unlisted: Vec<&String> = (workspace.iter())
        .filter(|name| !listed.contains(&name.as_str()))
        .collect();
    assert!(
        unlisted.is_empty(),
        "crates with no row in LOCAL: {unlisted:?}"
    );
    let gone: Vec<&&str> = (listed.iter())
        .chain(PURE.iter().map(|(name, _)| name))
        .filter(|name| !workspace.iter().any(|n| n == *name))
        .collect();
    assert!(gone.is_empty(), "rows naming no workspace crate: {gone:?}");
    assert!(
        (edges.iter())
            .any(|e| e.from == "specular-interact" && e.to == "specular-doc" && e.production()),
        "the manifests as read have no interact -> doc edge, so the reading is wrong: \
         {} crates, {} edges",
        workspace.len(),
        edges.len()
    );

    let broken = broken(&edges, &workspace);
    assert!(
        broken.is_empty(),
        "edges that break the layer rules:\n{}",
        broken.join("\n")
    );
}

#[test]
fn a_forbidden_edge_is_reported_and_an_allowed_one_is_not() {
    let workspace: Vec<String> = LOCAL.iter().map(|(name, _)| (*name).to_owned()).collect();
    let edge = |from: &str, to: &str, dev: bool, target: Option<&str>| Edge {
        from: from.to_owned(),
        to: to.to_owned(),
        kind: dev.then(|| "dev".to_owned()),
        target: target.map(str::to_owned),
    };
    let macos = r#"cfg(target_os = "macos")"#;
    let macos_arm = r#"cfg(all(target_os = "macos", target_arch = "aarch64"))"#;
    let not_macos = r#"cfg(not(target_os = "macos"))"#;
    let linux = r#"cfg(target_os = "linux")"#;
    let wasm = r#"cfg(target_arch = "wasm32")"#;
    let (interact, shell, web) = ("specular-interact", "specular-shell", "specular-web");
    let (mods, scene, doc) = ("specular-mods", "specular-scene", "specular-doc");
    let (compositor, testkit) = ("specular-compositor", "specular-testkit");
    let rows = [
        (
            "pure to an I/O crate",
            edge(interact, "trash", false, None),
            true,
        ),
        (
            "pure to one on its right",
            edge(interact, scene, false, None),
            true,
        ),
        (
            "production to the testkit",
            edge(shell, testkit, false, None),
            true,
        ),
        (
            "cef-helper on a second crate",
            edge("specular-cef-helper", "serde", false, None),
            true,
        ),
        (
            "web to compositor everywhere",
            edge(web, compositor, false, None),
            true,
        ),
        (
            "shell to mods on linux",
            edge(shell, mods, false, Some(linux)),
            true,
        ),
        (
            "shell to mods off macOS",
            edge(shell, mods, false, Some(not_macos)),
            true,
        ),
        (
            "compositor to doc in production",
            edge(compositor, doc, false, None),
            true,
        ),
        (
            "cli to interact",
            edge("specular-cli", interact, false, None),
            true,
        ),
        ("mods to shell", edge(mods, shell, false, None), true),
        (
            "pure dev edge past the testkit",
            edge(scene, compositor, true, None),
            true,
        ),
        (
            "compositor to doc in its tests",
            edge(compositor, doc, true, None),
            false,
        ),
        (
            "pure to the testkit in its tests",
            edge(scene, testkit, true, None),
            false,
        ),
        (
            "shell to mods on macOS",
            edge(shell, mods, false, Some(macos)),
            false,
        ),
        (
            "shell to mods on arm64 macOS",
            edge(shell, mods, false, Some(macos_arm)),
            false,
        ),
        (
            "web to compositor on wasm32",
            edge(web, compositor, false, Some(wasm)),
            false,
        ),
    ];
    for (case, edge, forbidden) in rows {
        let found = broken(std::slice::from_ref(&edge), &workspace);
        assert_eq!(!found.is_empty(), forbidden, "{case}: {found:?}");
    }
}
