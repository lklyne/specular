//! Layout and theme files the app wrote and no longer does. Each is removed
//! on start while it still holds a text the app wrote, known by its
//! SHA-256; an edited one is the person's and stays, read as any layout or
//! theme file of theirs is. The shipped layouts moved into theme folders
//! (ADR 0063), which win over a file of their name, so an edited copy left
//! behind changes nothing.

use std::fmt::Write as _;
use std::path::Path;

use sha2::{Digest as _, Sha256};

use super::layout_run::remove;

/// A file by name, with the SHA-256 of every text the app wrote to it.
type Wrote = (&'static str, &'static [&'static str]);

/// Layouts the app shipped in `layouts/` and no longer does.
const LAYOUTS: &[Wrote] = &[
    (
        "mods",
        &[
            "643885dc799b6305421f7f4d816599a4b7a04cf8c64d1473a2672e5330731ba4",
            "c50b376fbfaeae5e868facb295cf5a04ab9113fe367c0560d46ef9c964956384",
        ],
    ),
    (
        "chats",
        &["91d6edc1f170929d2a0fe7493c27df0530aa6129b886bd139bbcf9a60e70e993"],
    ),
    (
        "default",
        &[
            "7a625f3779946240e88231b13cf53c207d44cd4a6e701bab9c1e5ad86ada79fe",
            "a288dce67b621bc4d045965940d010af070372b6bf84f5538ec0af4e677129e7",
            "d3dce20b443205ec5d31790cf81c2de702a5a0eb9da4fbd7593eb93b85611b8d",
            "fb448d8064732943e522299879fbffd298424b34f758f798035e48d1be5d04fd",
        ],
    ),
    (
        "classic",
        &["bc19ef3cbe76549a60bdbc31799ae8969bdcff414c8f565bec00cc2f11324264"],
    ),
    (
        "studio",
        &["b3dd459d15871d882723e87af15e5ae1bb88e42b5004bf128519d06e0b1e3004"],
    ),
];

/// Theme files the app shipped in `themes/` and no longer does.
const THEMES: &[Wrote] = &[(
    "studio",
    &["0b57495310ad56ad3fdefed26b5be0b9d2b3bd92a2c9409f4841bd4bdd0aa722"],
)];

/// Theme folders the app shipped and no longer does: the name, then every
/// text the app wrote to its `layout.json` and to its `colors.json`.
const FOLDERS: &[(&str, &[&str], &[&str])] = &[(
    "studio",
    &[
        "3bac42397e56dcded78cf9c2090485e87ecda30507f02baa670ddf1c720d06e9",
        "b3dd459d15871d882723e87af15e5ae1bb88e42b5004bf128519d06e0b1e3004",
    ],
    &["0b57495310ad56ad3fdefed26b5be0b9d2b3bd92a2c9409f4841bd4bdd0aa722"],
)];

/// Removes the retired layouts in `layouts` and theme files in `themes`
/// that hold a text the app wrote. A layout goes with the toggles kept for
/// it, unless a theme of its name took them over.
pub(super) fn remove_retired(layouts: &Path, themes: &Path) {
    for (name, wrote) in LAYOUTS {
        if remove_if_wrote(&layouts.join(format!("{name}.json")), wrote)
            && !themes.join(name).is_dir()
        {
            remove(&layouts.join(".state").join(format!("{name}.json")));
        }
    }
    for (name, wrote) in THEMES {
        remove_if_wrote(&themes.join(format!("{name}.json")), wrote);
    }
    for (name, layout, colors) in FOLDERS {
        remove_folder_if_wrote(&themes.join(name), layout, colors);
    }
}

/// Removes the theme folder `folder` when its layout and its colours are
/// both texts the app wrote and it holds nothing else.
fn remove_folder_if_wrote(folder: &Path, layout: &[&str], colors: &[&str]) {
    let ours = |file: &str, wrote: &[&str]| {
        std::fs::read(folder.join(file)).is_ok_and(|bytes| wrote.contains(&digest(&bytes).as_str()))
    };
    let only_ours = std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().all(|entry| {
            matches!(
                entry.file_name().to_str(),
                Some("layout.json" | "colors.json")
            )
        })
    });
    if only_ours
        && ours("layout.json", layout)
        && ours("colors.json", colors)
        && let Err(error) = std::fs::remove_dir_all(folder)
    {
        tracing::warn!(path = %folder.display(), "not removed: {error}");
    }
}

fn digest(bytes: &[u8]) -> String {
    (Sha256::digest(bytes).iter()).fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// Removes `path` when it holds one of the texts `wrote` hashes. Returns
/// whether it did.
fn remove_if_wrote(path: &Path, wrote: &[&str]) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let digest = digest(&bytes);
    let ours = wrote.contains(&digest.as_str());
    if ours {
        remove(path);
    }
    ours
}
