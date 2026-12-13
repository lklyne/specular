//! What the app asks of its shell, answered from the published bundle and
//! the page: most effects have nothing to do in a browser.

use specular_interact::{Effect, Event};

use super::{Upload, Viewer};

impl Viewer {
    pub(super) fn run(&mut self, effect: Effect, queue: &mut Vec<Event>) {
        match effect {
            Effect::CreatePage { page, viewport, .. } => self.create_host(page, viewport),
            Effect::ClosePage(page) => {
                if let Some(host) = self.hosts.remove(&page) {
                    self.uploads.push(Upload::ClosePage(host.page));
                }
            }
            Effect::SetPageViewport { page, viewport } => self.resize_host(&page, viewport),
            Effect::LoadImage { image, file } => self.ask_image(image, file, None),
            Effect::RasterImage { image, file, size } => self.ask_image(image, file, Some(size)),
            Effect::DropImage(image) => {
                self.images_waiting
                    .retain(|(waiting, ..)| *waiting != image);
                self.svg_jobs.retain(|job| job.image != image);
                self.svgs_drawing.remove(&image);
                self.uploads.push(Upload::DropImage(image));
            }
            Effect::LoadNote { file } => {
                self.notes_waiting.push(file);
                self.answer_waiting();
            }
            Effect::DropNote { file } => self.notes_waiting.retain(|waiting| *waiting != file),
            Effect::CreateNote { rect } => self.create_note(rect, queue),
            Effect::WriteNote { file, text } => self.write_note(file, &text),
            // A snapshot has no elements: a comment there is on the point.
            Effect::QueryElement { page, point } => queue.push(Event::ElementAt {
                page,
                point,
                element: None,
            }),
            Effect::QueryRegionGrab { region, .. } => queue.push(Event::RegionGrab {
                region,
                grabs: Vec::new(),
            }),
            Effect::SetCursor(cursor) => self.cursor = cursor,
            Effect::ShareSend { update, .. } => self.share_out(update),
            Effect::SharePointer { pointer, .. } => self.presence_out = Some(pointer.to_json()),
            Effect::EditField(id) => self.edit_field = Some(id.as_str().to_owned()),
            Effect::WriteClipboard(text) => self.copied(text),
            Effect::ReadClipboard => self.clipboard_asked(),
            Effect::SaveToolDefaults(defaults) => self.tool_defaults_changed(&defaults),
            Effect::CopyAsset { from, file } => self.copy_asset(&from, file),
            Effect::WriteAsset { file, bytes } => self.write_asset(file, bytes.as_slice().into()),
            // There is no page to talk to, no disk and no agent.
            Effect::ApiReply { .. }
            | Effect::AgentGo { .. }
            | Effect::Navigate { .. }
            | Effect::AskScrollProgress(_)
            | Effect::AskScrollRoom { .. }
            | Effect::ScrollPage { .. }
            | Effect::CapturePage(_)
            | Effect::AskCandidates { .. }
            | Effect::ReplayPointer { .. }
            | Effect::FocusPage(_)
            | Effect::ForwardInput { .. }
            | Effect::SetImeAllowed(_)
            | Effect::SetImeCursorArea { .. }
            | Effect::Save
            | Effect::WriteCanvas(_)
            | Effect::RenameCanvasFile { .. }
            | Effect::TrashCanvasFile { .. }
            | Effect::SaveSpaceMeta
            | Effect::ShareUploadAsset { .. }
            | Effect::ShareFetchAsset { .. }
            | Effect::InspectAt { .. }
            | Effect::SaveRepos
            | Effect::ChooseSpace { .. }
            | Effect::OpenSpace(_)
            | Effect::RevealSpace
            | Effect::ChooseProject
            | Effect::OpenProject(_)
            | Effect::RevealProject(_)
            | Effect::SaveProjects
            | Effect::WriteGitChoice(_)
            | Effect::ProjectEntered
            | Effect::CloseProject(_)
            | Effect::LoadProjectThreads(_)
            | Effect::Quit
            | Effect::SaveSettings(_)
            | Effect::SaveLayoutToggles(..)
            | Effect::SaveActiveLayout(_)
            | Effect::ResetLayout
            | Effect::RunShell(_)
            | Effect::PreviewRegion { .. }
            | Effect::CaptureElement { .. }
            | Effect::TrackElements { .. }
            | Effect::SaveAgentModel(_)
            | Effect::SaveTheme(_)
            | Effect::SetPageColorScheme { .. }
            | Effect::SetPageDevice { .. }
            | Effect::ShareConnect { .. }
            | Effect::ShareDisconnect(_)
            | Effect::SharePublish { .. }
            | Effect::ShareRevoke { .. }
            | Effect::LoadThreads
            | Effect::WriteThread(_)
            | Effect::WriteThreadIndex
            | Effect::RunAgent(_)
            | Effect::CancelAgent(_)
            | Effect::InstallMods(_)
            | Effect::BundleMod(_) => {}
        }
    }
}
