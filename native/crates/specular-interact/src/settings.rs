//! The settings dialog: the space folder, what is shown at launch, the
//! repos, the keyboard shortcuts and what the app is built from.
//!
//! [`settings`] is the dialog's whole model, read from the [`App`] like the
//! toolbar's and the sidebar's. The shortcuts are the rows of
//! [`BINDINGS`], so the table cannot name a key the keyboard does not have.

pub(crate) mod themes;

use std::borrow::Cow;
use std::collections::BTreeSet;

use crate::first_run::SpaceAction;
use crate::menu::{MenuEntry, menus};
use crate::{Action, App, BINDINGS, Context, Effect, Format, SidebarAction, ToolDefaultPatch};

pub use self::themes::{ThemeTile, ThemesPane, TileBlock, TilePreview};

/// Where the setting puts the tools' ribbon. Where it is drawn now is
/// [`App::tools_place`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolsSetting {
    /// Down the canvas's left edge, taking that room from it.
    Docked,
    /// Over the top of the canvas.
    FloatTop,
    /// Over the bottom of the canvas.
    #[default]
    FloatBottom,
}

/// A place is written by its name.
impl serde::Serialize for ToolsSetting {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl ToolsSetting {
    /// Every place, in the order the setting lists them.
    pub(crate) const ALL: [Self; 3] = [Self::Docked, Self::FloatTop, Self::FloatBottom];

    /// The name the place is saved and chosen by.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Docked => "docked",
            Self::FloatTop => "top",
            Self::FloatBottom => "bottom",
        }
    }

    /// The place named `name`.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.name() == name)
    }

    /// The control that chooses it in Settings and in a script.
    pub(crate) const fn control(self) -> &'static str {
        match self {
            Self::Docked => "settings.tools.docked",
            Self::FloatTop => "settings.tools.top",
            Self::FloatBottom => "settings.tools.bottom",
        }
    }

    /// What the setting calls it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Docked => "Docked on the left",
            Self::FloatTop => "Floating at the top",
            Self::FloatBottom => "Floating at the bottom",
        }
    }
}

/// What the app keeps between launches that is not in any canvas or tool.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppSettings {
    /// Whether the left sidebar is shown when the app opens.
    pub show_sidebar: bool,
    /// Whether the right panel is shown when the app opens.
    pub show_chat: bool,
    /// Where the tools' ribbon is.
    pub tools: ToolsSetting,
    /// Which cursors go undrawn.
    pub hidden_cursors: HiddenCursors,
    /// The installed mods turned off, by folder name: they do not run, and
    /// a layout that places one draws the app's own panel there.
    pub mods_off: BTreeSet<String>,
    /// The installed mods that start off (`starts_off` in `mod.json`) and
    /// were turned on, by folder name.
    pub mods_on: BTreeSet<String>,
}

impl AppSettings {
    /// Whether `installed` runs: turned on, or not turned off when it
    /// starts on.
    pub fn mod_on(&self, installed: &crate::mods::InstalledMod) -> bool {
        if installed.manifest.starts_off {
            self.mods_on.contains(&installed.name)
        } else {
            !self.mods_off.contains(&installed.name)
        }
    }
}

/// The cursors the user has chosen not to see. Hiding one only stops
/// drawing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HiddenCursors {
    /// Agent cursors. The agents act all the same.
    pub agent: bool,
    /// The cursor mirrored onto the other pages of a sync set. The pages
    /// follow all the same.
    pub synced: bool,
}

/// A change to the [`AppSettings`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingAction {
    /// Show the left sidebar at launch, or do not.
    ShowSidebar(bool),
    /// Show the right panel at launch, or do not.
    ShowChat(bool),
    /// Put the tools' ribbon somewhere else.
    Tools(ToolsSetting),
    /// Draw agent cursors, or do not.
    ShowAgentCursors(bool),
    /// Draw the synced cursor, or do not.
    ShowSyncedCursors(bool),
    /// Turn the installed mod of this folder name on, or off.
    Mod(String, bool),
}

/// One part the app is built from, for the About pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutRow {
    /// What it is.
    pub name: String,
    /// Its version.
    pub version: String,
}

/// The open space, for the General pane.
#[derive(Debug, Clone, PartialEq)]
pub struct SpaceRow {
    /// The folder's own name.
    pub name: String,
    /// The folder's path.
    pub path: String,
    /// Shows it in the file manager.
    pub reveal: Action,
}

/// A switch of the General pane.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingToggle {
    /// The control's name.
    pub name: &'static str,
    /// The setting.
    pub label: &'static str,
    /// What it changes, in a sentence.
    pub detail: &'static str,
    /// Whether it is on.
    pub on: bool,
    /// Turns it the other way.
    pub action: Action,
}

/// One choice of a [`SettingChoice`].
#[derive(Debug, Clone, PartialEq)]
pub struct SettingOption {
    /// The name it is chosen by.
    pub name: &'static str,
    /// What it is called.
    pub label: &'static str,
    /// Whether it is the one in force.
    pub on: bool,
    /// Chooses it.
    pub action: Action,
}

/// A setting with a few named values, one in force.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingChoice {
    /// The setting.
    pub label: &'static str,
    /// What it changes, in a sentence.
    pub detail: &'static str,
    /// Its values.
    pub options: Vec<SettingOption>,
}

/// The General pane.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneralPane {
    /// The open space, or `None` when no folder is open.
    pub space: Option<SpaceRow>,
    /// Asks for another folder and opens it. The folder being left is not
    /// touched.
    pub change: Action,
    /// What is shown when the app opens.
    pub toggles: Vec<SettingToggle>,
    /// Where the tools' ribbon is.
    pub tools: SettingChoice,
    /// Which cursors are drawn.
    pub cursors: Vec<SettingToggle>,
}

/// One row of the shortcuts table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutRow {
    /// The keys, as macOS writes them.
    pub keys: String,
    /// What they do.
    pub label: Cow<'static, str>,
    /// Where they do it.
    pub place: &'static str,
}

/// The settings dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsModel {
    /// The space folder and the launch defaults.
    pub general: GeneralPane,
    /// The themes and the appearance.
    pub themes: ThemesPane,
    /// Every installed mod and its switch.
    pub mods: Vec<crate::mods::ModRow>,
    /// Every key binding, in the table's order.
    pub shortcuts: Vec<ShortcutRow>,
    /// The app's version and those of what it is built from.
    pub about: Vec<AboutRow>,
}

impl App {
    /// What is kept between launches.
    pub fn settings(&self) -> AppSettings {
        self.settings.clone()
    }
}

/// The settings dialog for `app` as it is now.
pub fn settings(app: &App) -> SettingsModel {
    let space = app.space.folder().map(|path| SpaceRow {
        name: (path.rsplit('/').find(|part| !part.is_empty()))
            .unwrap_or(path)
            .to_owned(),
        path: path.to_owned(),
        reveal: Action::Space(SpaceAction::Reveal),
    });
    let (toggles, cursors) = setting_toggles(app);
    SettingsModel {
        general: GeneralPane {
            space,
            change: Action::Space(SpaceAction::Choose { create: true }),
            toggles,
            tools: tools_choice(app),
            cursors,
        },
        themes: themes::themes_pane(app),
        mods: crate::mods::mods_pane(app),
        shortcuts: shortcuts(app),
        about: app.about.clone(),
    }
}

/// Where the tools' ribbon goes, in the General pane.
pub(crate) fn tools_choice(app: &App) -> SettingChoice {
    SettingChoice {
        label: "Tools",
        detail: "Docked, the tools take a strip beside the canvas. Floating, they sit over it.",
        options: (ToolsSetting::ALL.into_iter())
            .map(|place| SettingOption {
                name: place.control(),
                label: place.label(),
                on: app.settings.tools == place,
                action: Action::Setting(SettingAction::Tools(place)),
            })
            .collect(),
    }
}

/// The General pane's switches: what is shown at launch, and which cursors
/// are drawn.
pub(crate) fn setting_toggles(app: &App) -> (Vec<SettingToggle>, Vec<SettingToggle>) {
    let toggle = |name, label, detail, on, action: fn(bool) -> SettingAction| SettingToggle {
        name,
        label,
        detail,
        on,
        action: Action::Setting(action(!on)),
    };
    let settings = &app.settings;
    let launch = vec![
        toggle(
            "settings.show-sidebar",
            "Show the sidebar at launch",
            "The list of canvases, notes and pages on the left.",
            settings.show_sidebar,
            SettingAction::ShowSidebar,
        ),
        toggle(
            "settings.show-chat",
            "Show the right panel at launch",
            "The agent threads and the composer on the right.",
            settings.show_chat,
            SettingAction::ShowChat,
        ),
    ];
    let cursors = vec![
        toggle(
            "settings.agent-cursors",
            "Agent cursors",
            "Show a cursor where an agent is working, on the canvas and inside pages.",
            !settings.hidden_cursors.agent,
            SettingAction::ShowAgentCursors,
        ),
        toggle(
            "settings.synced-cursors",
            "Synced cursors",
            "Show your cursor mirrored onto the other pages of a sync set while you browse one.",
            !settings.hidden_cursors.synced,
            SettingAction::ShowSyncedCursors,
        ),
    ];
    (launch, cursors)
}

fn shortcuts(app: &App) -> Vec<ShortcutRow> {
    let menus = menus(app);
    let in_menu = |action: &Action| {
        menus
            .iter()
            .flat_map(|menu| &menu.entries)
            .find_map(|entry| match entry {
                MenuEntry::Item(item) if item.action == *action => Some(item.label.clone()),
                MenuEntry::Item(_) | MenuEntry::Separator => None,
            })
    };
    (BINDINGS.iter())
        .map(|binding| ShortcutRow {
            keys: binding.chord.text(),
            label: in_menu(&binding.action).unwrap_or_else(|| unlisted(&binding.action)),
            place: match binding.context {
                Context::Always => "Everywhere",
                Context::Canvas => "Canvas",
                Context::CanvasOrEditing => "Canvas and text",
                Context::Editing => "Text",
                Context::EnteredPage => "Inside a page",
                Context::PageTarget => "Page",
                Context::FrameTarget => "Page or image",
            },
        })
        .collect()
}

/// The name of a bound action no menu lists. One with no name here is
/// shown as the action is written, so a new binding is never left out.
fn unlisted(action: &Action) -> Cow<'static, str> {
    let format = |format: &Format| match format {
        Format::Bold => "Bold".into(),
        Format::Italic => "Italic".into(),
        Format::Code => "Code".into(),
        Format::Strike => "Strikethrough".into(),
        Format::Heading(0) => "Body text".into(),
        Format::Heading(level) => format!("Heading {level}").into(),
        Format::BulletList => "Bulleted list".into(),
        Format::NumberedList => "Numbered list".into(),
        Format::TaskList => "Task list".into(),
    };
    match action {
        Action::SetToolVariant(ToolDefaultPatch::ShapeKind(kind)) => {
            format!("{kind:?} shape").into()
        }
        Action::SetToolVariant(ToolDefaultPatch::Brush(brush)) => format!("{brush:?} brush").into(),
        Action::Nudge { dx, dy } => {
            let direction = match (dx.total_cmp(&0.0), dy.total_cmp(&0.0)) {
                (std::cmp::Ordering::Less, _) => "left",
                (std::cmp::Ordering::Greater, _) => "right",
                (_, std::cmp::Ordering::Less) => "up",
                _ => "down",
            };
            format!("Nudge {direction} by {}", dx.abs().max(dy.abs())).into()
        }
        Action::Format(kind) => format(kind),
        Action::Cancel => "Cancel".into(),
        other => format!("{other:?}").into(),
    }
}

/// The settings a launch read from the preferences file: kept, and applied
/// to what is shown.
pub(crate) fn load(app: &mut App, settings: AppSettings, effects: &mut Vec<Effect>) {
    let (sidebar, chat) = (settings.show_sidebar, settings.show_chat);
    app.settings = settings;
    if app.session.sidebar.shown() != sidebar {
        app.session.sidebar.apply(SidebarAction::Toggle);
    }
    if chat {
        app.session.chat.show();
    }
    crate::mods::turn(app, effects);
}

/// Runs `action`. A setting is the default for the next launch: what is on
/// screen now is left as the user has it.
pub(crate) fn run(app: &mut App, action: SettingAction, effects: &mut Vec<Effect>) {
    let before = app.settings.clone();
    match action {
        SettingAction::ShowSidebar(on) => app.settings.show_sidebar = on,
        SettingAction::ShowChat(on) => app.settings.show_chat = on,
        SettingAction::Tools(place) => app.settings.tools = place,
        SettingAction::ShowAgentCursors(on) => app.settings.hidden_cursors.agent = !on,
        SettingAction::ShowSyncedCursors(on) => app.settings.hidden_cursors.synced = !on,
        SettingAction::Mod(name, on) => {
            if on {
                app.settings.mods_off.remove(&name);
                app.settings.mods_on.insert(name);
            } else {
                app.settings.mods_on.remove(&name);
                app.settings.mods_off.insert(name);
            }
        }
    }
    if (&app.settings.mods_off, &app.settings.mods_on) != (&before.mods_off, &before.mods_on) {
        crate::mods::turn(app, effects);
    }
    if app.settings != before {
        effects.push(Effect::SaveSettings(app.settings.clone()));
    }
}
