//! The Share button's popover (ADR 0050): which link it shows, then
//! Generate link; once the links are made, the link with Copy beside it, how
//! the uploads go, and Stop sharing.

use super::model::{Button, Dropdown, DropdownOption, DropdownSection, Face, OptionLayout};
use super::{ControlId, ShareButton};
use crate::share_button::{Status, link};
use crate::{Action, App, LinkScope, ShareAction};

/// The links to choose from, in the list's order.
const ACCESS: [(LinkScope, &str, &str); 3] = [
    (LinkScope::View, "view", "Anyone with the link can view"),
    (
        LinkScope::Comment,
        "comment",
        "Anyone with the link can comment",
    ),
    (LinkScope::Edit, "edit", "Anyone with the link can edit"),
];

pub(super) fn button(app: &App) -> ShareButton {
    let id = ControlId::new("share");
    let canvas = &app.space.active().id;
    let status = app.shares.of(canvas);
    let chosen = app.shares.access(canvas);
    let access_id = id.child("access");
    let options = (ACCESS.iter())
        .map(|&(scope, name, label)| DropdownOption {
            id: access_id.child(name),
            label: label.into(),
            face: Face::text(label),
            trailing: None,
            fields: Vec::new(),
            chord: None,
            selected: scope == chosen,
            enabled: true,
            action: Action::Share(ShareAction::SetAccess(Some(scope))),
        })
        .collect();
    let summary = (ACCESS.iter())
        .find(|(scope, ..)| *scope == chosen)
        .map_or("", |(_, _, label)| label);
    let shown = link(status, chosen);
    let shared = shown.is_some() || app.is_shared();
    let action = |id: ControlId, label: &'static str, enabled: bool, action: ShareAction| Button {
        id,
        label: label.into(),
        face: Face::text(label),
        enabled,
        chord: None,
        action: Action::Share(action),
    };
    let making = matches!(status, Some(Status::Publishing { links: None, .. }));
    ShareButton {
        access: Dropdown {
            id: access_id,
            label: "Who can open the link".into(),
            summary: Face::text(summary),
            content: vec![DropdownSection::Options {
                layout: OptionLayout::List,
                options,
            }],
        },
        generate: (!shared).then(|| {
            let label = if making {
                "Generating link…"
            } else {
                "Generate link"
            };
            action(id.child("generate"), label, !making, ShareAction::Generate)
        }),
        link: shown.map(|link| link.to_owned().into()),
        copy: shown.map(|_| action(id.child("copy"), "Copy", true, ShareAction::CopyLink)),
        note: note(status).map(Into::into),
        busy: matches!(status, Some(Status::Publishing { .. })),
        stop: shared.then(|| action(id.child("stop"), "Stop sharing", true, ShareAction::Stop)),
        id,
    }
}

/// How the publish goes, or why the last one failed.
fn note(status: Option<&Status>) -> Option<String> {
    match status? {
        Status::Publishing {
            links: Some(_),
            sent,
            total,
            ..
        } if *total > 0 => Some(format!("Uploading {} of {total}…", (sent + 1).min(*total))),
        Status::Publishing { links: Some(_), .. } => Some("Uploading…".to_owned()),
        Status::Published(_) => Some("Up to date".to_owned()),
        Status::Failed(reason) => Some(reason.clone()),
        Status::Publishing { links: None, .. } | Status::Joined(_) => None,
    }
}
