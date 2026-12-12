//! Documents in the browser (ADR 0065). There is no space folder: a
//! Document's text is the published file until the live canvas holds one,
//! and the canvas's text after that. An edit link makes Documents of its
//! own, under a name the desktop writes into its space folder when the
//! text reaches it through the room.

use std::sync::Arc;

use specular_doc::{EntityId, Kind, Rect};
use specular_interact::{Event, NoteLayout, NoteNotice};

use super::Viewer;

/// The name a new Document's file takes, before a tag and `.md`: the
/// desktop's.
const NEW_NOTE_NAME: &str = "Untitled Note";

impl Viewer {
    /// The app asked for a new markdown file. The browser cannot see the
    /// space folder, so the name carries a random tag rather than the
    /// desktop's next number, which a file there may already have.
    pub(super) fn create_note(&mut self, rect: Rect, queue: &mut Vec<Event>) {
        let file = loop {
            let file = format!("{NEW_NOTE_NAME} {}.md", self.next_note_tag());
            let named = (self.app.document().entities())
                .any(|entity| matches!(&entity.kind, Kind::File(shown) if shown.file == file));
            if !named && !self.files.contains_key(&file) {
                break file;
            }
        };
        self.files.insert(file.clone(), Arc::from(&b""[..]));
        queue.push(Event::NoteCreated { file, rect });
    }

    /// The app wrote `text` to `file`: later reads of it find the text.
    pub(super) fn write_note(&mut self, file: String, text: &str) {
        self.files.insert(file, Arc::from(text.as_bytes()));
    }

    /// What the browser answers a read of `file` with: the text the live
    /// canvas holds, which is newer than any published file, then the
    /// published file. `None` while the file may still arrive.
    pub(super) fn note_text(&self, file: &str) -> Option<NoteNotice> {
        if let Some(text) = self.app.document().note(file) {
            return Some(NoteNotice::Text(text.to_owned()));
        }
        match self.files.get(file) {
            Some(bytes) => Some(NoteNotice::Text(
                String::from_utf8_lossy(bytes).into_owned(),
            )),
            None if self.files_complete => Some(NoteNotice::Missing),
            None => None,
        }
    }

    /// The renderer laid out the rows of the Documents it drew: how tall
    /// they came out and where their tick boxes are.
    pub fn note_layouts(&mut self, layouts: Vec<(EntityId, NoteLayout)>) {
        if !layouts.is_empty() {
            self.send(Event::NoteLayouts(layouts));
        }
    }

    /// Six hex digits, different for each new Document and each viewer.
    fn next_note_tag(&mut self) -> String {
        self.note_tags = self.note_tags.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.note_tags;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        format!("{:06x}", (z ^ (z >> 31)) & 0x00ff_ffff)
    }
}
