//! The mods the app ships, and the guide and declarations beside them.
//!
//! They are compiled in and written into the app's mods folder on every
//! start, replacing what was there, so a release that changes one reaches
//! everyone. A folder whose `mod.json` says `cloned_from` is a person's own
//! copy and is never touched. A mod a release stops shipping is removed when
//! its folder still holds just what the app wrote (`retired`).

use std::io;
use std::path::{Path, PathBuf};

/// One file of a shipped mod.
#[derive(Debug, Clone, Copy)]
pub struct File {
    /// Its name inside the mod's folder.
    pub name: &'static str,
    /// What it holds.
    pub text: &'static str,
}

/// A mod the app ships.
#[derive(Debug, Clone, Copy)]
pub struct Shipped {
    /// Its folder's name, which is its id.
    pub name: &'static str,
    /// Its files.
    pub files: &'static [File],
}

/// A shipped mod of `mod.json` and `main.js`, and any other files named,
/// compiled in from `mods/<name>/`.
macro_rules! shipped {
    ($name:literal $(, $file:literal)*) => {
        Shipped {
            name: $name,
            files: &[
                File {
                    name: "mod.json",
                    text: include_str!(concat!("../mods/", $name, "/mod.json")),
                },
                File {
                    name: "main.js",
                    text: include_str!(concat!("../mods/", $name, "/main.js")),
                },
                $(File {
                    name: $file,
                    text: include_str!(concat!("../mods/", $name, "/", $file)),
                },)*
            ],
        }
    };
}

/// Every mod the app ships.
pub const MODS: &[Shipped] = &[
    shipped!("toolbar"),
    shipped!("tabs"),
    shipped!("menu"),
    shipped!("share"),
    shipped!("toast"),
    shipped!("welcome"),
    shipped!("palette"),
    shipped!("confirm"),
    shipped!("prompt"),
    shipped!("project"),
    shipped!("sidebar"),
    shipped!("notes"),
    shipped!("pages"),
    shipped!("dock", "list.js"),
    shipped!("chat"),
    shipped!("status"),
    shipped!("feed"),
    shipped!("watercolor"),
    shipped!("star"),
    shipped!("thread", "item.html"),
];

/// The folder beside the mods that holds what any mod's web page can load,
/// `mods/lib/`: a page in a mod's folder names it as `../lib/<file>`. It
/// has no `mod.json`, so it is no mod.
pub const LIBRARY_FOLDER: &str = "lib";

/// The shared files of [`LIBRARY_FOLDER`].
pub const LIBRARY: &[File] = &[
    File {
        name: "chat.js",
        text: include_str!("../mods/lib/chat.js"),
    },
    File {
        name: "chat.css",
        text: include_str!("../mods/lib/chat.css"),
    },
];

/// The `specular` module's declarations, `mods/specular.d.ts`.
pub const DECLARATIONS: &str = include_str!("../specular.d.ts");

/// The guide, `mods/README.md`.
pub const GUIDE: &str = include_str!("../mods/README.md");

/// The shipped mod `name`.
pub fn named(name: &str) -> Option<&'static Shipped> {
    MODS.iter().find(|shipped| shipped.name == name)
}

/// Whether the folder `dir` holds a person's own copy: its `mod.json` says
/// what it was cloned from.
pub fn is_clone(dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(dir.join(crate::MANIFEST_FILE)) else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|manifest| {
        manifest
            .get("cloned_from")
            .is_some_and(|from| !from.is_null())
    })
}

/// Writes `text` to `path` whole: a watcher never reads half of it.
fn write(path: &Path, text: &str) -> io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    let staged = path.with_extension("writing");
    std::fs::write(&staged, text)?;
    std::fs::rename(&staged, path)
}

/// What a start did to the mods folder besides writing the shipped mods.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Installed {
    /// The shipped mods left alone because their folder is a clone.
    pub kept: Vec<&'static str>,
    /// The shipped mods whose folder was edited in place, each with the
    /// folder name its edited copy was moved to.
    pub set_aside: Vec<(&'static str, String)>,
}

/// Writes the shipped mods, the shared library, the guide and the
/// declarations into `mods`, creating it. A file already holding what
/// would be written is left alone, so a mod's watcher is not woken for
/// nothing. A shipped mod's folder someone edited is moved to
/// `<name>-edited` first, as their clone. Removes the folders of mods no
/// longer shipped that the person never changed.
pub fn install(mods: &Path) -> io::Result<Installed> {
    std::fs::create_dir_all(mods)?;
    write(&mods.join("README.md"), GUIDE)?;
    write(&mods.join("specular.d.ts"), DECLARATIONS)?;
    let library = mods.join(LIBRARY_FOLDER);
    std::fs::create_dir_all(&library)?;
    for file in LIBRARY {
        write(&library.join(file.name), file.text)?;
    }
    let mut installed = Installed::default();
    for shipped in MODS {
        install_one(mods, shipped.name, shipped.files, &mut installed)?;
    }
    let names: Vec<&str> = MODS.iter().map(|shipped| shipped.name).collect();
    crate::retired::sweep(mods, &names)?;
    Ok(installed)
}

/// Writes a shipped theme's own mods into its `mods` folder (`themes/<theme>/mods`),
/// as [`install`] writes the app's: a folder edited in place is moved to
/// `<name>-edited` first, a clone is left alone, and a mod the theme no
/// longer ships is removed while its folder is untouched.
pub fn install_theme_mods(
    mods: &Path,
    shipped: &[(&'static str, Vec<File>)],
) -> io::Result<Installed> {
    let mut installed = Installed::default();
    if shipped.is_empty() && !mods.is_dir() {
        return Ok(installed);
    }
    std::fs::create_dir_all(mods)?;
    for (name, files) in shipped {
        install_one(mods, name, files, &mut installed)?;
    }
    let names: Vec<&str> = shipped.iter().map(|(name, _)| *name).collect();
    crate::retired::sweep(mods, &names)?;
    Ok(installed)
}

/// Writes the shipped mod `name` into `mods/<name>`, unless that folder is
/// a clone, setting aside an edited one first.
fn install_one(
    mods: &Path,
    name: &'static str,
    files: &[File],
    installed: &mut Installed,
) -> io::Result<()> {
    let dir = mods.join(name);
    if is_clone(&dir) {
        installed.kept.push(name);
        return Ok(());
    }
    if crate::retired::edited(&dir, files) {
        let to = set_aside(mods, name)?;
        installed.set_aside.push((name, to));
    }
    std::fs::create_dir_all(&dir)?;
    for file in files {
        write(&dir.join(file.name), file.text)?;
    }
    crate::retired::mark(&dir, files)
}

/// Moves the edited folder of the shipped mod `name` to the first free
/// `<name>-edited`, `<name>-edited-2`, ..., and marks it a clone of `name`
/// so no later start writes over it. Returns its new folder name.
fn set_aside(mods: &Path, name: &str) -> io::Result<String> {
    let to = (1..u32::MAX)
        .map(|n| match n {
            1 => format!("{name}-edited"),
            n => format!("{name}-edited-{n}"),
        })
        .find(|to| !mods.join(to).exists())
        .ok_or_else(|| io::Error::other(format!("no free folder for `{name}`")))?;
    let dir = mods.join(&to);
    std::fs::rename(mods.join(name), &dir)?;
    let _ = std::fs::remove_file(dir.join(crate::retired::MARKER));
    let manifest = dir.join(crate::MANIFEST_FILE);
    let parsed = std::fs::read_to_string(&manifest)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    if let Some(serde_json::Value::Object(mut fields)) = parsed {
        fields.insert("cloned_from".to_owned(), name.into());
        let text = serde_json::to_string_pretty(&fields).map_err(io::Error::other)?;
        std::fs::write(&manifest, text + "\n")?;
    }
    Ok(to)
}

/// The folder under `mods` that holds the shipped mods as this build has
/// them, for a stand-in to load when the copy in the mods folder is broken.
/// A dot folder: no catalog lists it and no watcher looks in it.
const PRISTINE_FOLDER: &str = ".pristine";

/// Writes the shipped mod `name` as this build has it into
/// `mods/.pristine/<name>` and returns that folder, whatever was done to
/// `mods/<name>`. `None` when no mod by that name is shipped.
///
/// The folder is removed and written from scratch each time, and read back
/// before it is handed out: a file left in it (a `gpui-shell.json` the
/// loader would prefer to `main.js`), an edit, or the files of an older
/// build would make the known-good copy something else. A link at `mods`,
/// `.pristine` or `<name>` is refused rather than followed, so the writes
/// stay in the app's own folder.
pub fn write_pristine(mods: &Path, name: &str) -> Option<io::Result<PathBuf>> {
    let shipped = named(name)?;
    Some(pristine(mods, shipped))
}

fn pristine(mods: &Path, shipped: &Shipped) -> io::Result<PathBuf> {
    let top = mods.join(PRISTINE_FOLDER);
    let dir = top.join(shipped.name);
    if !real_folder(mods)? {
        return Err(io::Error::other(format!("{} is no folder", mods.display())));
    }
    if !real_folder(&top)? {
        std::fs::create_dir(&top)?;
    }
    if real_folder(&dir)? {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir(&dir)?;
    for file in shipped.files {
        let mut out =
            (std::fs::OpenOptions::new().write(true).create_new(true)).open(dir.join(file.name))?;
        io::Write::write_all(&mut out, file.text.as_bytes())?;
    }
    if holds_only(mods, &dir, shipped)? {
        Ok(dir)
    } else {
        Err(io::Error::other(format!(
            "{} did not hold what was written",
            dir.display()
        )))
    }
}

/// Whether `path` is a folder, not a link to one. `false` when nothing is
/// there; a link or a file there is an error.
fn real_folder(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::other(format!(
            "{} is a link; the app's own copy is not written through one",
            path.display()
        ))),
        Ok(_) => Err(io::Error::other(format!("{} is no folder", path.display()))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether `dir` is `mods/.pristine/<name>` itself, with no link on the
/// way, and holds `shipped`'s files, each as written, and nothing else.
fn holds_only(mods: &Path, dir: &Path, shipped: &Shipped) -> io::Result<bool> {
    let expected = mods
        .canonicalize()?
        .join(PRISTINE_FOLDER)
        .join(shipped.name);
    if dir.canonicalize()? != expected {
        return Ok(false);
    }
    let mut seen = 0;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(file) = (shipped.files.iter()).find(|file| name.to_str() == Some(file.name))
        else {
            return Ok(false);
        };
        if !entry.file_type()?.is_file() || std::fs::read_to_string(entry.path())? != file.text {
            return Ok(false);
        }
        seen += 1;
    }
    Ok(seen == shipped.files.len())
}

/// Where the reason the mod in `dir` did not load is written: beside its
/// folder, `mods/<name>.error`.
pub fn error_file(dir: &Path) -> PathBuf {
    let name = dir.file_name().map_or_else(
        || "mod".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    dir.with_file_name(format!("{name}.error"))
}

/// Writes why the mod in `dir` did not load, into a file made new for it:
/// what was there first (an older reason, a link, a second name of another
/// file) is taken away, never written through.
pub fn write_error(dir: &Path, message: &str) -> io::Result<()> {
    let path = error_file(dir);
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_dir() => {
            return Err(io::Error::other(format!("{} is a folder", path.display())));
        }
        Ok(_) => std::fs::remove_file(&path)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut out = (std::fs::OpenOptions::new().write(true).create_new(true)).open(&path)?;
    io::Write::write_all(&mut out, format!("{message}\n").as_bytes())
}

/// Takes away a reason written earlier, after a good load.
pub fn clear_error(dir: &Path) -> io::Result<()> {
    match std::fs::remove_file(error_file(dir)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}
