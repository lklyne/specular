//! What a share link lets the viewer do, and what input may do now.

/// What the share link a viewer opened lets it do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Look only.
    View,
    /// Look and comment.
    Comment,
    /// Edit the canvas, once it is the live one (ADR 0065).
    Edit,
}

impl Access {
    /// The access a link's scope names: `view`, `comment` or `edit`. Any
    /// other is view.
    pub fn from_scope(scope: &str) -> Self {
        match scope {
            "edit" => Self::Edit,
            "comment" => Self::Comment,
            _ => Self::View,
        }
    }

    /// Whether the link may comment.
    pub fn can_comment(self) -> bool {
        match self {
            Self::View => false,
            Self::Comment | Self::Edit => true,
        }
    }
}

/// What input may do to the canvas now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// Look: any change is put back.
    View,
    /// Look and comment: a new comment goes to the server, any other change
    /// is put back.
    Comment,
    /// Anything the app does: input reaches it as on the desktop, and its
    /// changes go to the live room.
    Edit,
}

impl Policy {
    /// The policy for `access` while the canvas is or is not the live one.
    /// An edit link only comments until the room has given it the canvas:
    /// an edit to the published version would not reach the room, and the
    /// browser never seeds a room with it.
    pub fn of(access: Access, live: bool) -> Self {
        match access {
            Access::View => Self::View,
            Access::Edit if live => Self::Edit,
            Access::Comment | Access::Edit => Self::Comment,
        }
    }
}
