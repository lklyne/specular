//! The crates' edges, as `cargo metadata` reads the manifests, against the
//! layer rules (CLAUDE.md "Layer rules", native/README.md "Dependency
//! direction"). The tables below are the rules.
//!
//! Production edges are normal and build dependencies on every target.
//! Dev dependencies are tests' and checked apart. Whether a crate does I/O
//! through `std` is not something a manifest shows; that is reviewed by hand.

use std::process::Command;

use serde_json::Value;

/// The pure crates and every workspace crate each may depend on in
/// production. They do no GPU, window, CEF or file I/O.
const PURE: &[(&str, &[&str])] = &[
    ("specular-core", &[]),
    ("specular-doc", &[]),
    ("specular-agent", &[]),
    ("specular-sync", &["specular-doc"]),
    (
        "specular-interact",
        &[
            "specular-agent",
            "specular-core",
            "specular-doc",
            "specular-sync",
        ],
    ),
    (
        "specular-scene",
        &["specular-core", "specular-doc", "specular-interact"],
    ),
    (
        "specular-api",
        &["specular-core", "specular-doc", "specular-interact"],
    ),
];

/// What no pure crate depends on in production: GPU, window, CEF and
/// network crates, by name or name prefix.
const HEAVY: &[&str] = &[
    "wgpu",
    "glyphon",
    "gpui",
    "cef",
    "objc2",
    "raw-window-handle",
    "tiny_http",
    "ureq",
    "tungstenite",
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

/// Every edge out of every workspace crate, and the workspace's crate names.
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
    let packages = metadata["packages"].as_array().cloned().unwrap_or_default();
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let names = packages.iter().filter_map(|p| text(&p["name"])).collect();
    let edges = packages
        .iter()
        .flat_map(|package| {
            let from = text(&package["name"]).unwrap_or_default();
            let dependencies = package["dependencies"].as_array().cloned();
            dependencies
                .unwrap_or_default()
                .into_iter()
                .map(move |d| Edge {
                    from: from.clone(),
                    to: text(&d["name"]).unwrap_or_default(),
                    kind: text(&d["kind"]),
                    target: text(&d["target"]),
                })
        })
        .collect();
    Ok((edges, names))
}

/// Every edge that breaks a rule, as a line saying which.
fn broken(edges: &[Edge], workspace: &[String]) -> Vec<String> {
    let mut broken = Vec::new();
    for edge in edges {
        let (from, to) = (edge.from.as_str(), edge.to.as_str());
        let local = workspace.iter().any(|name| name == to);
        if let Some((_, allowed)) = PURE.iter().find(|(name, _)| *name == from) {
            if edge.production() && local && !allowed.contains(&to) {
                broken.push(format!("{from} -> {to}: not to its left"));
            }
            if edge.production() && HEAVY.iter().any(|heavy| to.starts_with(heavy)) {
                broken.push(format!("{from} -> {to}: GPU, window, CEF or network"));
            }
            if !edge.production() && local && to != "specular-testkit" {
                broken.push(format!("{from} -> {to} (dev): only the testkit"));
            }
        }
        if from == "specular-cef-helper" && to != "cef" {
            broken.push(format!("{from} -> {to}: the helper depends on cef alone"));
        }
        if to == "specular-testkit" && edge.production() {
            broken.push(format!("{from} -> {to}: the testkit is dev only"));
        }
        let macos = edge.target.as_deref() == Some(r#"cfg(target_os = "macos")"#);
        if to == "specular-mods" && from == "specular-shell" && edge.production() && !macos {
            broken.push(format!(
                "{from} -> {to}: only the macOS Kit window links mods"
            ));
        }
    }
    broken
}

#[test]
fn the_manifests_keep_the_layer_rules() {
    let (edges, workspace) = edges().unwrap_or_else(|error| panic!("{error}"));
    for (name, _) in PURE {
        assert!(
            workspace.iter().any(|n| n == name),
            "{name} is not in the workspace"
        );
    }
    let broken = broken(&edges, &workspace);
    assert!(
        broken.is_empty(),
        "edges that break the layer rules:\n{}",
        broken.join("\n")
    );
}
