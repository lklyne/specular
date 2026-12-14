//! Blocks whose mod could not load the first time, drawn with a shipped mod
//! in its place: the sidebar block shows the shipped sidebar, so a broken
//! or missing sidebar mod still leaves the person their canvases. The
//! window loads both; the `notices` key names the broken mod and the file
//! that says why, until it loads or the notice is dismissed.

use crate::{App, AppNotice};

/// A block drawn with a shipped mod because its own did not load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandIn {
    /// The block's id, which the copy goes by.
    pub block: String,
    /// The mod the layout names there, which did not load.
    pub name: String,
    /// The shipped mod drawn in its place.
    pub shown: String,
    /// The file that says why, `mods/<name>.error`.
    pub error_file: String,
}

/// The id prefix of a stand-in's notice; the block's id follows.
const PREFIX: &str = "mods.stand-in.";

/// The window now draws `stand_ins` in place of their blocks' mods.
pub(crate) fn on_stand_ins(app: &mut App, stand_ins: Vec<StandIn>) {
    app.mods.stand_ins = stand_ins;
}

/// One notice for each block drawn with a stand-in, in block order.
pub(crate) fn notices(app: &App) -> impl Iterator<Item = AppNotice> + '_ {
    app.mods.stand_ins.iter().map(|stand_in| AppNotice {
        id: format!("{PREFIX}{}", stand_in.block),
        level: "warning",
        text: format!(
            "The mod `{}` did not load, so the shipped {} is shown. See {} for why.",
            stand_in.name, stand_in.shown, stand_in.error_file
        ),
        action: None,
        dismiss: true,
        about: None,
    })
}

/// Takes the stand-in notice `id` away. Returns whether it was one.
pub(crate) fn dismiss(app: &mut App, id: &str) -> bool {
    let Some(block) = id.strip_prefix(PREFIX) else {
        return false;
    };
    let before = app.mods.stand_ins.len();
    app.mods
        .stand_ins
        .retain(|stand_in| stand_in.block != block);
    app.mods.stand_ins.len() != before
}
