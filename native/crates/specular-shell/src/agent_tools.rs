//! What an agent drives the app with, put where an agent finds it: the
//! `specular` command on the `PATH` and the skills in Claude Code's skills
//! folder: `specular`, and beside it `specular-mods`.
//!
//! They come from the app bundle and are installed when the user says so,
//! in the setup dialog. After that each skill follows the bundle on its own
//! for as long as nobody edits the installed copy.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use crate::prefs;

/// The CLI, beside the executable in `Contents/MacOS`. The link on the
/// `PATH` is named `specular`; the binary is not, so it never collides
/// with the Kit shell's own `specular` in a build folder.
const WRAPPER: &str = "specular-cli";
/// The skills' folder, from the executable in `Contents/MacOS`.
const SKILLS: &str = "../Resources/skills";
const SKILL_FILE: &str = "SKILL.md";
const COMMAND: &str = "specular";
/// The skill the setup dialog names, which has the command's name.
const MAIN_SKILL: &str = COMMAND;
/// The skills installed with it. A bundle without one installs the rest.
const COMPANION_SKILLS: [&str; 1] = ["specular-mods"];

/// Where one of the two is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// This app's, in place. For the command, the link's path.
    Installed(Option<String>),
    /// Not there.
    Missing,
    /// There, and not this app's: a command that runs something else, or a
    /// skill that differs from the bundled one. Installing replaces it.
    Differs(String),
}

impl Status {
    /// Whether there is nothing to install.
    pub fn installed(&self) -> bool {
        matches!(self, Self::Installed(_))
    }
}

/// What the setup dialog shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    /// The `specular` command.
    pub command: Status,
    /// The `specular` skill.
    pub skill: Status,
    /// Whether there is a `~/.claude` for the skill to be read from.
    pub claude: bool,
}

/// The folders an install reads and writes.
struct Places {
    wrapper: PathBuf,
    /// The bundle's skills, a folder for each.
    skills: PathBuf,
    /// Where the command is linked, in the order tried.
    links: [PathBuf; 2],
    claude: PathBuf,
    preferences: PathBuf,
}

impl Places {
    /// The places for the bundle this executable is in. `Err` says why
    /// nothing can be installed from here.
    fn find() -> Result<Self, &'static str> {
        const NO_BUNDLE: &str = "This build has no command or skill to install.";
        if std::env::var_os(prefs::CONFIG_DIR_VARIABLE).is_some_and(|folder| !folder.is_empty()) {
            return Err("This run has a data folder of its own and installs nothing.");
        }
        let exe = std::env::current_exe().map_err(|_| NO_BUNDLE)?;
        let macos = exe.parent().ok_or(NO_BUNDLE)?;
        // A link to either would stop working when it goes.
        if macos.starts_with("/Volumes") || macos.iter().any(|part| part == "AppTranslocation") {
            return Err("Move Specular to the Applications folder first, then open it from there.");
        }
        let wrapper = macos.join(WRAPPER).canonicalize().map_err(|_| NO_BUNDLE)?;
        let skills = macos.join(SKILLS);
        if !skills.join(MAIN_SKILL).join(SKILL_FILE).is_file() {
            return Err(NO_BUNDLE);
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or(NO_BUNDLE)?;
        Ok(Self {
            wrapper,
            skills,
            links: [
                PathBuf::from("/usr/local/bin").join(COMMAND),
                home.join(".local/bin").join(COMMAND),
            ],
            claude: home.join(".claude"),
            preferences: prefs::file().ok_or(NO_BUNDLE)?,
        })
    }

    fn bundled_skill(&self, skill: &str) -> PathBuf {
        self.skills.join(skill)
    }

    fn installed_skill(&self, skill: &str) -> PathBuf {
        self.claude.join("skills").join(skill)
    }

    /// The hash of `skill`'s file in a folder of skills, when it is there.
    fn skill_hash(folder: &Path) -> Option<String> {
        hash(&folder.join(SKILL_FILE)).ok()
    }

    /// Copies `skill` from the bundle and records it as this app's.
    fn install_skill(&self, skill: &str) -> io::Result<()> {
        let bundled = self.bundled_skill(skill);
        copy_folder(&bundled, &self.installed_skill(skill))?;
        let written = hash(&bundled.join(SKILL_FILE))?;
        prefs::save_skill_hash(&self.preferences, skill, &written)
    }

    /// Whether the installed `skill` is the one this app wrote last.
    fn ours(&self, skill: &str) -> bool {
        let installed = Self::skill_hash(&self.installed_skill(skill));
        installed.is_some() && installed == prefs::load_skill_hash(&self.preferences, skill)
    }

    fn setup(&self) -> Setup {
        Setup {
            command: command_status(&self.wrapper, &self.links),
            skill: skill_status(
                &self.bundled_skill(MAIN_SKILL),
                &self.installed_skill(MAIN_SKILL),
            ),
            claude: self.claude.is_dir(),
        }
    }
}

/// Where the command and the skill are now, or why this build installs
/// neither.
pub fn setup() -> Result<Setup, &'static str> {
    Ok(Places::find()?.setup())
}

/// Whether to show the setup dialog without being asked: a bundle that can
/// install, something to install, and a user who has not been through it.
pub fn wants_setup() -> bool {
    let Ok(places) = Places::find() else {
        return false;
    };
    if prefs::load_setup_done(&places.preferences) {
        return false;
    }
    let setup = places.setup();
    !(setup.command.installed() && setup.skill.installed())
}

/// Records that the user has been through setup, installing or not.
pub fn finish_setup() {
    let Ok(places) = Places::find() else {
        return;
    };
    if let Err(error) = prefs::save_setup_done(&places.preferences) {
        tracing::warn!("setup was not recorded as done: {error}");
    }
}

/// Installs what is asked for, replacing a command or a skill that is not
/// this app's. Returns what went wrong, in words for the dialog.
pub fn install(command: bool, skill: bool) -> Result<(), String> {
    let places = Places::find().map_err(str::to_owned)?;
    if command {
        link_command(&places.wrapper, &places.links)
            .map_err(|error| format!("The command was not installed: {error}"))?;
    }
    if skill {
        for skill in COMPANION_SKILLS.into_iter().chain([MAIN_SKILL]) {
            if !places.bundled_skill(skill).join(SKILL_FILE).is_file() {
                continue;
            }
            places
                .install_skill(skill)
                .map_err(|error| format!("The skill was not installed: {error}"))?;
        }
    }
    Ok(())
}

/// Brings the installed skills up to the bundled ones. A skill is replaced
/// when the installed copy is the one this app wrote last, so one that was
/// edited since is left as it is. A companion skill that was never
/// installed is added beside a main skill that is still this app's: an
/// install from before the companion shipped gets it. Nothing is written
/// for a user who never installed the skill.
pub fn update_skill() {
    if let Ok(places) = Places::find() {
        update_skills(&places);
    }
}

fn update_skills(places: &Places) {
    let follows = places.ours(MAIN_SKILL);
    for skill in COMPANION_SKILLS.into_iter().chain([MAIN_SKILL]) {
        let Some(bundled) = Places::skill_hash(&places.bundled_skill(skill)) else {
            continue;
        };
        let installed = Places::skill_hash(&places.installed_skill(skill));
        let recorded = prefs::load_skill_hash(&places.preferences, skill);
        let stale = installed.is_some() && installed == recorded && installed != Some(bundled);
        let new = installed.is_none() && recorded.is_none() && follows && skill != MAIN_SKILL;
        if !(stale || new) {
            continue;
        }
        match places.install_skill(skill) {
            Ok(()) => tracing::info!("the {skill} skill was brought up to date"),
            Err(error) => tracing::warn!("the {skill} skill was not updated: {error}"),
        }
    }
}

fn command_status(wrapper: &Path, links: &[PathBuf]) -> Status {
    let mut other = None;
    for link in links {
        match std::fs::read_link(link) {
            Ok(target) if target == wrapper => {
                return Status::Installed(Some(link.display().to_string()));
            }
            Ok(target) if link.exists() => {
                other.get_or_insert(format!("{} runs {}", link.display(), target.display()));
            }
            Err(_) if link.symlink_metadata().is_ok() => {
                other.get_or_insert(format!("{} is another program", link.display()));
            }
            // Nothing there, or a link to a file that is gone, which runs
            // nothing.
            Ok(_) | Err(_) => {}
        }
    }
    other.map_or(Status::Missing, Status::Differs)
}

fn skill_status(bundled: &Path, installed: &Path) -> Status {
    match (
        hash(&installed.join(SKILL_FILE)),
        hash(&bundled.join(SKILL_FILE)),
    ) {
        (Err(_), _) => Status::Missing,
        (Ok(installed), Ok(bundled)) if installed == bundled => Status::Installed(None),
        _ => Status::Differs("The installed skill differs from this version's".to_owned()),
    }
}

/// Makes the first of `links` that can be made point at `wrapper`. A link
/// already there is replaced, wherever it points. A file that is not a
/// link is someone's program and is not touched.
fn link_command(wrapper: &Path, links: &[PathBuf]) -> io::Result<PathBuf> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "nowhere to link it");
    for link in links {
        match std::fs::read_link(link) {
            Ok(target) if target == wrapper => return Ok(link.clone()),
            Ok(_) => {
                if let Err(error) = std::fs::remove_file(link) {
                    last = error;
                    continue;
                }
            }
            Err(_) if link.symlink_metadata().is_ok() => {
                last = io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} is another program", link.display()),
                );
                continue;
            }
            Err(_) => {}
        }
        if let Some(folder) = link.parent() {
            // Only ever makes the folder under the home: the system one
            // needs a password this does not ask for.
            let _ = std::fs::create_dir_all(folder);
        }
        match std::os::unix::fs::symlink(wrapper, link) {
            Ok(()) => return Ok(link.clone()),
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn hash(file: &Path) -> io::Result<String> {
    let digest = Sha256::digest(std::fs::read(file)?);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "specular-agent-tools-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, path: &str, text: &str) -> PathBuf {
            let file = self.0.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            file
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_program_that_is_not_a_link_is_never_replaced() {
        let dir = TempDir::new("program");
        let wrapper = dir.file("app/specular-cli.sh", "");
        let file = dir.file("bin/specular", "#!/bin/sh");
        let links = std::slice::from_ref(&file);
        assert!(matches!(
            command_status(&wrapper, links),
            Status::Differs(_)
        ));
        assert!(link_command(&wrapper, links).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "#!/bin/sh");
    }

    fn places(dir: &TempDir) -> Places {
        dir.file("bundle/specular/SKILL.md", "main v2");
        dir.file("bundle/specular-mods/SKILL.md", "mods v1");
        Places {
            wrapper: dir.0.join("specular-cli"),
            skills: dir.0.join("bundle"),
            links: [dir.0.join("a"), dir.0.join("b")],
            claude: dir.0.join("claude"),
            preferences: dir.file("prefs.json", "{}"),
        }
    }

    fn installed(dir: &TempDir, skill: &str) -> Option<String> {
        std::fs::read_to_string(dir.0.join("claude/skills").join(skill).join(SKILL_FILE)).ok()
    }

    #[test]
    fn a_launch_updates_the_skills_this_app_wrote_and_adds_the_companion() {
        // An install from before the companion shipped, untouched since.
        let dir = TempDir::new("follows");
        let places = places(&dir);
        let old = dir.file("claude/skills/specular/SKILL.md", "main v1");
        prefs::save_skill_hash(&places.preferences, MAIN_SKILL, &hash(&old).unwrap()).unwrap();
        update_skills(&places);
        assert_eq!(installed(&dir, "specular").as_deref(), Some("main v2"));
        assert_eq!(installed(&dir, "specular-mods").as_deref(), Some("mods v1"));

        // A companion the user removed stays removed.
        std::fs::remove_dir_all(dir.0.join("claude/skills/specular-mods")).unwrap();
        update_skills(&places);
        assert_eq!(installed(&dir, "specular-mods"), None);
    }

    #[test]
    fn a_launch_leaves_an_edited_skill_and_a_user_with_none_alone() {
        let dir = TempDir::new("edited");
        let places = places(&dir);
        update_skills(&places);
        assert_eq!(installed(&dir, "specular"), None);
        assert_eq!(installed(&dir, "specular-mods"), None);

        let old = dir.file("claude/skills/specular/SKILL.md", "main v1");
        prefs::save_skill_hash(&places.preferences, MAIN_SKILL, &hash(&old).unwrap()).unwrap();
        dir.file("claude/skills/specular/SKILL.md", "my own words");
        update_skills(&places);
        assert_eq!(installed(&dir, "specular").as_deref(), Some("my own words"));
        assert_eq!(installed(&dir, "specular-mods"), None);
    }
}
