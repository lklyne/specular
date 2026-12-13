//! [`ShellCaps`]: what the shell around the app can host. A shell that
//! cannot host something never offers it: its tool is not in the toolbar,
//! its actions do nothing, its dock and menu controls are not there, and a
//! paste or a duplicate leaves out what it would make of it. A browser
//! (ADR 0065) has no page host, inspector, space folder or agent, but an
//! edit link can still make Documents and take dropped files: their text
//! and their bytes travel with the canvas.

use specular_doc::{Entity, Kind};

use crate::{Action, Tool};

/// What the shell can host. Every one is on by default, as on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a capability of its own, which a shell turns on or off by name"
)]
pub struct ShellCaps {
    /// Live web pages: the page tool, a pasted address, a page's history,
    /// address and size, and copies of pages.
    pub pages: bool,
    /// The inspect tool, which reads a live page's DOM.
    pub inspect: bool,
    /// Dropped files and pasted images. A shell with the space folder
    /// writes them into it; one without uploads them, and the folder's
    /// shell writes them from the shared canvas.
    pub files: bool,
    /// The space folder itself. On a shared canvas what it holds for a
    /// Document is the text the canvas shares, the files peers add are
    /// written into it, and the images it shows are uploaded for peers.
    pub folder: bool,
    /// New Documents. A shell without the space folder can still make one:
    /// its text reaches the folder through the canvas's peers.
    pub notes: bool,
    /// The agent threads and their panel.
    pub agents: bool,
}

impl Default for ShellCaps {
    fn default() -> Self {
        Self {
            pages: true,
            inspect: true,
            files: true,
            folder: true,
            notes: true,
            agents: true,
        }
    }
}

impl ShellCaps {
    /// A shell that hosts none of them.
    pub const NONE: Self = Self {
        pages: false,
        inspect: false,
        files: false,
        folder: false,
        notes: false,
        agents: false,
    };

    /// Whether the shell offers `tool`.
    #[must_use]
    pub const fn offers(self, tool: Tool) -> bool {
        match tool {
            Tool::AddPage => self.pages,
            Tool::Inspect => self.inspect,
            Tool::AddDocument => self.notes,
            Tool::Select
            | Tool::AddText
            | Tool::AddSticky
            | Tool::AddShape
            | Tool::Draw
            | Tool::Comment
            | Tool::Mod(_) => true,
        }
    }

    /// Whether `action` may run. One the shell cannot host does nothing.
    pub(crate) fn allows(self, action: &Action) -> bool {
        match action {
            Action::SetTool(tool) => self.offers(*tool),
            Action::SetToolVariant(patch) => self.offers(patch.tool()),
            Action::NewPageTab
            | Action::EditPageUrl
            | Action::PageBack
            | Action::PageForward
            | Action::PageReload
            | Action::PageStop
            | Action::PageNavigate(_)
            | Action::StepPage(_)
            | Action::ToggleSync => self.pages,
            Action::Chat(_) => self.agents,
            _ => true,
        }
    }

    /// Whether a new copy of `entity` can be hosted. A page at an address
    /// needs a page host; an HTML file's page shows the file the original
    /// does, which a shell that has the original can show.
    pub(crate) const fn copies(self, entity: &Entity) -> bool {
        match entity.kind {
            Kind::Page(_) => self.pages,
            Kind::File(_)
            | Kind::Text(_)
            | Kind::Group(_)
            | Kind::Drawing(_)
            | Kind::Shape(_)
            | Kind::Mod(_) => true,
        }
    }
}
