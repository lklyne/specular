//! The layouts' and themes' trip from disk (ADR 0055, ADR 0059):
//! `<app home>/layouts/` and `<app home>/themes/`, and `keys.json` beside
//! them (`keys_run.rs`), read and watched with them.
//!
//! - `themes/<name>/` is a theme: a layout, its colours and its own mods
//!   (`theme_files.rs`, ADR 0063). The shipped ones are written again on
//!   every start, so a release that changes one reaches everyone.
//! - `layouts/<name>.json` is one whole window, a theme with nothing
//!   beside it, and `themes/<name>.json` a colour set a layout names. The
//!   app never writes either; they are the person's. An edit applies when
//!   it is saved.
//! - A save that is not a layout (or a theme) leaves the last good one in
//!   force and writes the reason to `<name>.error` beside it, which the next
//!   good save takes away.
//! - What a person hid and showed at run time is `layouts/.state/<name>.json`
//!   for each layout, and the layout shown last is `.state/active`, apart
//!   from the files they edit, so a click never rewrites one. Before a
//!   choice is kept, the person's own `mine.json` is shown when it is there.
//! - A layout or theme file no longer shipped is removed on start while it
//!   still holds a text the app wrote (`retired_layouts.rs`); an edited one
//!   is the person's and stays. A kept choice of one gone falls back to
//!   `default`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use specular_interact::{Effect, Event, Layout, LayoutFile, LayoutsRead, ThemeFile, Toggles};

use super::runtime::{Runtime, ShellWindow};
use crate::persist::write_atomic;
use crate::watch;

/// What a folder held when it was last read: each JSON file's name, size
/// and time of change.
pub(super) type Listing = Vec<(String, u64, Option<SystemTime>)>;

/// The layouts and themes folders and what was last read from them.
#[derive(Debug)]
pub(crate) struct LayoutFiles {
    home: PathBuf,
    folder: PathBuf,
    themes: PathBuf,
    files: BTreeMap<String, LayoutFile>,
    seen: (Listing, Listing, Listing),
    checked_at: Option<Instant>,
    keys: super::keys_run::KeysFile,
}

/// The JSON files in `folder`, by name without the extension.
fn listing(folder: &Path) -> Listing {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut out: Listing = (entries.flatten())
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_owned();
            let meta = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((name, meta.len(), meta.modified().ok()))
        })
        .collect();
    out.sort();
    out
}

impl LayoutFiles {
    /// The layouts under the app's data folder `home`.
    pub(crate) fn new(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            folder: home.join("layouts"),
            themes: home.join("themes"),
            files: BTreeMap::new(),
            seen: (Vec::new(), Vec::new(), Vec::new()),
            checked_at: None,
            keys: super::keys_run::KeysFile::new(home),
        }
    }

    fn state_folder(&self) -> PathBuf {
        self.folder.join(".state")
    }

    fn toggles_path(&self, name: &str) -> PathBuf {
        self.state_folder().join(format!("{name}.json"))
    }

    fn active_path(&self) -> PathBuf {
        self.state_folder().join("active")
    }

    /// Writes the shipped themes over their folders, and takes away the
    /// retired layout and theme files nobody edited.
    fn write_shipped(&self) -> io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        std::fs::create_dir_all(&self.themes)?;
        super::theme_files::write_shipped(&self.themes)?;
        super::retired_layouts::remove_retired(&self.folder, &self.themes);
        Ok(())
    }

    /// Every layout and colour set read again, the theme folders over the
    /// files of their names.
    fn read_all(&mut self) -> (BTreeMap<String, Layout>, BTreeMap<String, ThemeFile>) {
        let mut layouts = self.read_layouts();
        let mut themes = self.read_themes();
        super::theme_files::read(&self.themes, &mut self.files, &mut layouts, &mut themes);
        (layouts, themes)
    }

    /// Every layout file read again: the good ones by name, the errors
    /// written beside the bad ones.
    fn read_layouts(&mut self) -> BTreeMap<String, Layout> {
        let mut out = BTreeMap::new();
        for (name, _, _) in listing(&self.folder) {
            let path = self.folder.join(format!("{name}.json"));
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let file = (self.files.entry(name.clone()))
                .or_insert_with(|| LayoutFile::new(Layout::classic()));
            let error_path = path.with_extension("error");
            if let Some(error) = file.read(&text) {
                tracing::warn!(path = %error_path.display(), "layout not read: {error}");
                warn_on(write_atomic(&error_path, &format!("{error}\n")));
                continue;
            }
            remove(&error_path);
            out.insert(name, file.layout().clone());
        }
        out
    }

    /// Every theme file that reads, by name, with the errors written
    /// beside the ones that do not.
    fn read_themes(&self) -> BTreeMap<String, ThemeFile> {
        let mut out = BTreeMap::new();
        for (name, _, _) in listing(&self.themes) {
            let path = self.themes.join(format!("{name}.json"));
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let error_path = path.with_extension("error");
            match serde_json::from_str::<ThemeFile>(&text) {
                Ok(theme) => {
                    remove(&error_path);
                    out.insert(name, theme);
                }
                Err(error) => {
                    tracing::warn!(path = %error_path.display(), "theme not read: {error}");
                    warn_on(write_atomic(&error_path, &format!("{error}\n")));
                }
            }
        }
        out
    }

    /// The toggles earlier runs kept, by layout.
    fn read_toggles(&self) -> BTreeMap<String, Toggles> {
        (listing(&self.state_folder()).into_iter())
            .filter_map(|(name, _, _)| {
                let text = std::fs::read_to_string(self.toggles_path(&name)).ok()?;
                match Toggles::parse(&text) {
                    Ok(toggles) => Some((name, toggles)),
                    Err(error) => {
                        tracing::warn!("layout toggles `{name}` not read: {error}");
                        None
                    }
                }
            })
            .collect()
    }

    /// The layout shown last, or the person's own before any was kept.
    fn read_active(&self) -> Option<String> {
        let kept = std::fs::read_to_string(self.active_path()).ok();
        kept.map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .or_else(|| {
                self.folder
                    .join("mine.json")
                    .is_file()
                    .then(|| "mine".to_owned())
            })
    }

    /// Whether either folder changed since it was last read.
    fn changed(&mut self) -> bool {
        let now = (
            listing(&self.folder),
            listing(&self.themes),
            super::theme_files::listing(&self.themes),
        );
        if now == self.seen {
            return false;
        }
        self.seen = now;
        true
    }
}

pub(super) fn remove(path: &Path) {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!(path = %path.display(), "not removed: {error}");
        }
        Ok(()) | Err(_) => {}
    }
}

pub(super) fn warn_on(result: io::Result<()>) {
    if let Err(error) = result {
        tracing::warn!("layout file not written: {error}");
    }
}

impl<W: ShellWindow> Runtime<W> {
    /// The app's data folder, which holds `layouts/` and `mods/`: `None`
    /// when settings are off, as in a headless run.
    pub fn app_home(&self) -> Option<&Path> {
        self.layouts.as_ref().map(|files| files.home.as_path())
    }

    /// Writes the shipped layouts and themes, then hands the app every
    /// layout, the toggles and the choice an earlier run kept.
    pub(super) fn load_layout(&mut self) {
        let Some(files) = self.layouts.as_mut() else {
            return;
        };
        warn_on(files.write_shipped());
        files.changed();
        let (layouts, themes) = files.read_all();
        let read = LayoutsRead {
            layouts,
            toggles: files.read_toggles(),
            active: files.read_active(),
            themes,
        };
        let keys = files.keys.read_if_changed();
        self.dispatch(Event::LayoutsLoaded(Box::new(read)));
        if let Some(keys) = keys {
            self.dispatch(Event::KeymapLoaded(keys));
        }
    }

    /// Reads the layouts and themes again when either folder changed on
    /// disk, at most every [`watch::INTERVAL`].
    pub(super) fn poll_layout(&mut self, now: Instant) {
        let Some(files) = self.layouts.as_mut() else {
            return;
        };
        if (files.checked_at).is_some_and(|at| now.duration_since(at) < watch::INTERVAL) {
            return;
        }
        files.checked_at = Some(now);
        if let Some(keys) = files.keys.read_if_changed() {
            self.dispatch(Event::KeymapLoaded(keys));
        }
        let Some(files) = self.layouts.as_mut() else {
            return;
        };
        if !files.changed() {
            return;
        }
        let (layouts, themes) = files.read_all();
        let read = LayoutsRead {
            layouts,
            themes,
            ..LayoutsRead::default()
        };
        self.dispatch(Event::LayoutsLoaded(Box::new(read)));
    }

    /// Runs a layout effect: keeps the toggles or the choice, or resets.
    pub(super) fn layout(&mut self, effect: Effect) {
        let Some(files) = self.layouts.as_ref() else {
            return;
        };
        match effect {
            Effect::SaveLayoutToggles(name, toggles) => {
                warn_on(write_in(&files.toggles_path(&name), &toggles.to_text()));
            }
            Effect::SaveActiveLayout(name) => {
                warn_on(write_in(&files.active_path(), &format!("{name}\n")));
            }
            Effect::ResetLayout => {
                for (name, _, _) in listing(&files.state_folder()) {
                    remove(&files.toggles_path(&name));
                }
                warn_on(write_in(&files.active_path(), "default\n"));
                warn_on(files.write_shipped());
            }
            _ => {}
        }
    }
}

/// Writes `text` to `path`, making its folder.
fn write_in(path: &Path, text: &str) -> io::Result<()> {
    (path.parent().map_or(Ok(()), std::fs::create_dir_all)).and_then(|()| write_atomic(path, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("specular-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        home
    }

    #[test]
    fn a_retired_layout_goes_only_while_it_holds_what_the_app_wrote() {
        let home = scratch("retired");
        let files = LayoutFiles::new(&home);
        let shipped = include_str!("../../../../fixtures/layouts/retired-mods.json");
        let mods = files.folder.join("mods.json");
        for (text, kept) in [
            (shipped.to_owned(), false),
            (shipped.replace("256", "300"), true),
        ] {
            std::fs::create_dir_all(&files.folder).expect("folder");
            std::fs::write(&mods, &text).expect("written");
            files.write_shipped().expect("shipped");
            assert_eq!(mods.is_file(), kept, "{text}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_theme_folder_is_read_with_its_own_mods_over_a_layout_of_its_name() {
        let home = scratch("themes");
        let mut files = LayoutFiles::new(&home);
        files.write_shipped().expect("shipped");
        assert!(files.themes.join("default/layout.json").is_file());
        assert!(files.themes.join("studio/colors.json").is_file());

        let canvas = r#"{ "id": "canvas", "type": "block", "content": "canvas" }"#;
        let layout = |tabs: &str| {
            format!(
                r#"{{ "type": "column", "children": [
                  {{ "id": "tabs", "type": "block", "content": {{ "mod": "{tabs}" }} }}, {canvas} ] }}"#
            )
        };
        std::fs::write(files.folder.join("retro.json"), layout("old")).expect("old");
        let retro = files.themes.join("retro");
        std::fs::create_dir_all(retro.join("mods/tabs")).expect("folder");
        std::fs::write(retro.join("mods/tabs/mod.json"), "{}").expect("mod");
        std::fs::write(retro.join("layout.json"), layout("tabs")).expect("layout");
        std::fs::write(retro.join("colors.json"), r#"{ "font": "Chicago" }"#).expect("colors");

        let (layouts, themes) = files.read_all();
        let drawn = &layouts["retro"];
        assert_eq!(
            drawn.fill(specular_interact::Region::Tabs),
            Some("retro/tabs")
        );
        assert_eq!(themes["retro"].font.as_deref(), Some("Chicago"));
        assert!(layouts.contains_key("studio") && themes.contains_key("studio"));

        std::fs::write(retro.join("layout.json"), "{").expect("broken");
        let (layouts, _) = files.read_all();
        assert_eq!(
            layouts["retro"].fill(specular_interact::Region::Tabs),
            Some("retro/tabs"),
            "a bad save keeps the last good layout"
        );
        assert!(retro.join("layout.error").is_file());
        let _ = std::fs::remove_dir_all(&home);
    }
}
