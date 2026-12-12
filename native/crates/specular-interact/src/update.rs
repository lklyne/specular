//! [`update`]: the one function that changes an [`App`].

mod document;
mod page_event;

use self::document::step_history;
pub(crate) use self::document::{document_step, drop_dangling, open_document};
use self::page_event::on_page_event;

use glam::DVec2;
use specular_core::{InputEvent, Modifiers, PageNav, PointerEventKind};

use crate::focus::{leave_unless_selected, set_focus};
use crate::panel::activate_control;
use crate::stack_order::Move;
use crate::{
    Action, App, Effect, Event, Focus, ToolDefaultPatch, api, attach, bindings, camera, chat,
    comment, cursor, edit, gesture, groups, inspect, page_state, pages, pointer, property, reveal,
    space, sync, verbs,
};
use crate::{arrange, clipboard, drop, images, notes, select_all, theme, zoom};

/// A scroll goes to the Document under the pointer, else it moves the
/// camera.
fn on_wheel(app: &mut App, input: &crate::WheelInput, effects: &mut Vec<Effect>) {
    crate::flick::halt(app);
    if !notes::on_wheel(app, input) {
        camera::on_wheel(app, input, effects);
    }
}

/// Applies `event` to `app` and returns what the shell must now do, in
/// order. No I/O happens here.
#[expect(
    clippy::too_many_lines,
    reason = "one arm per event, and the settling after"
)]
pub fn update(app: &mut App, event: Event) -> Vec<Effect> {
    let mut effects = Vec::new();
    let revision = app.history.revision();
    let switches = app.space.switches();
    let camera = app.session.camera;
    let dragging = app.session.gesture.is_some();
    // The clock moves nothing the cursor depends on.
    let ticks = matches!(event, Event::Tick { .. });
    let tool = app.session.tool;
    let leaving = app.session.motion.leave_id();
    let caret = edit::caret_state(app);
    // A pointer event has already put the drag and the hover where it is,
    // unless it ended the drag: the hover is not kept up during one.
    let pointing = matches!(event, Event::Pointer(_));
    let opened = attach::opens(&event);
    let by_person = crate::presence::follow::by_person(&event);
    let layouts = pages::layouts(app);
    match event {
        Event::Pointer(input) => {
            if matches!(input.kind, PointerEventKind::Down { .. }) {
                crate::overlays::close_hover(app);
            }
            pointer::on_pointer(app, &input, &mut effects);
        }
        Event::Wheel(input) => on_wheel(app, &input, &mut effects),
        Event::Pinch { delta } => camera::on_pinch(app, delta),
        Event::Key(input) => bindings::on_key(app, &input, &mut effects),
        Event::Ime(ime) => match &app.session.focus {
            Focus::Page(page) => effects.push(Effect::ForwardInput {
                page: page.clone(),
                event: InputEvent::Ime(ime),
            }),
            Focus::Canvas => edit::on_ime(app, &ime, &mut effects),
        },
        Event::Page { page, notice } => on_page_event(app, &page, &notice, &mut effects),
        Event::Image { image, notice } => images::on_notice(app, image, notice, &mut effects),
        Event::Note { file, notice } => notes::on_notice(app, &file, notice, &mut effects),
        Event::NoteCreated { file, rect } => edit::note::created(app, file, rect, &mut effects),
        Event::NoteLayouts(layouts) => notes::on_layouts(app, layouts),
        Event::Tick { unix_ms } => on_tick(app, unix_ms, &mut effects),
        Event::ViewportResized(size) => app.session.viewport = size,
        Event::DocumentOpened(document) => open_document(app, *document, &mut effects),
        Event::DocumentFolder(folder) => {
            let before = pages::snapshot(app);
            app.document_folder = Some(folder);
            pages::reconcile(&before, app, &mut effects);
        }
        Event::SpaceOpened(opened) => space::open(app, *opened, &mut effects),
        Event::ProjectOpened(opened) => space::add_project(app, *opened, &mut effects),
        Event::ProjectClosed(id) => space::remove_project(app, &id, &mut effects),
        Event::CanvasFileChanged { canvas, document } => {
            space::file_changed(app, &canvas, *document, &mut effects);
        }
        Event::Clipboard(content) => clipboard::on_read(app, content, &mut effects),
        Event::FilesDropped { files, screen } => {
            if app.caps.files {
                drop::on_drop(app, &files, screen, &mut effects);
            }
        }
        Event::ElementAt {
            page,
            point,
            element,
        } => comment::on_element(app, &page, point, element, &mut effects),
        Event::RegionGrab { region, grabs } => {
            comment::on_region_grab(app, region, &grabs, &mut effects);
        }
        Event::ToolDefaultsLoaded(defaults) => app.tool_defaults = *defaults,
        Event::ThemeLoaded(theme) => theme::choose(app, theme, false, &mut effects),
        Event::SystemAppearance(system) => theme::system_changed(app, system, &mut effects),
        Event::Action(action) => run_action(app, action, &mut effects),
        Event::Control(id, keys) => crate::panel::activate_control(app, &id, keys, &mut effects),
        Event::ContextMenu(screen) => crate::panel::open_menu_at(app, screen),
        Event::ShellChrome => app.session.panel = crate::PanelUi::drawn_by_shell(),
        Event::FloatingChrome => app.session.panel = crate::PanelUi::floating(),
        Event::ShellCaps(caps) => app.caps = caps,
        Event::ChromeLayout => app.session.panel.chrome_covers = true,
        Event::LayoutsLoaded(read) => app.chrome.load(*read),
        Event::KeymapLoaded(keymap) => app.keymap = keymap,
        Event::ModCatalog(catalog) => crate::mods::on_catalog(app, catalog, &mut effects),
        Event::ModsSetAside(moved) => crate::mods::on_set_aside(app, moved),
        Event::MenuClosed => app.session.panel.menu = None,
        Event::FieldClosed(id) => edit::field_closed(app, &id, &mut effects),
        Event::ChatPanel(available) => app.session.chat.set_available(available),
        Event::Motion(on) => app.session.motion.enable(on),
        Event::ReduceMotion(on) => app.session.motion.reduce(on),
        Event::ThreadsLoaded { threads, index } => chat::on_loaded(app, threads, &index),
        Event::ThreadsAdded { threads, index } => app.threads.add(threads, &index),
        Event::Agent { thread, notice } => chat::on_agent(app, &thread, notice, &mut effects),
        Event::ReposLoaded(repos) => app.repos = *repos,
        Event::Models(news) => app.models.hear(news),
        Event::SettingsLoaded(settings) => crate::settings::load(app, settings, &mut effects),
        Event::About(rows) => app.about = rows,
        Event::SpaceNeeded(ask) => app.space_ask = Some(ask),
        Event::AgentAct(act) => crate::presence::on_act(app, act, &mut effects),
        Event::Api(call) => api::run(app, call, &mut effects),
        Event::Share(event) => crate::shared::on_event(app, event, &mut effects),
        Event::GuestComments(comments) => crate::guest_comments::show(app, comments),
    }
    // The person moving the camera takes it back from a follow.
    if by_person && app.session.camera != camera {
        crate::presence::follow::stop(app);
    }
    crate::showing::motion::interrupt(app, leaving, camera, app.space.switches() != switches);
    crate::showing::settle(app);
    pages::follow_layouts(&layouts, app, &mut effects);
    // Another canvas has another history: its revision says nothing about
    // whether this event made a step.
    let switched = app.space.switches() != switches;
    let stepped = !switched && app.history.revision() != revision;
    let moved = switched || stepped || app.session.camera != camera;
    let drag_ended = dragging && app.session.gesture.is_none();
    if (moved && !pointing) || drag_ended {
        pointer::settle(app);
    }
    // Whatever made a step has selected what it meant to by now.
    if app.history.is_open() {
        app.history.settle(app.session.selection.clone());
    }
    leave_unless_selected(app, &mut effects);
    sync::interaction::refresh_capture(app, &mut effects);
    comment::settle(app);
    comment::settle_preview(app);
    settle_tool(app, tool);
    inspect::settle(app, switched);
    groups::keep_entered_valid(app);
    crate::panel::tidy(app);
    edit::relayout(app);
    if edit::restart_blink(app, &caret) {
        notes::reveal_caret(app);
    }
    // Every undoable change, undo and redo moves the history's revision, so
    // this is the one place a save is asked for, and the place to ask for
    // the images and markdown files of file entities that just appeared.
    if stepped {
        images::request_new(app, &mut effects);
        notes::request_new(app, &mut effects);
        effects.push(Effect::Save);
    }
    attach::settle(app, stepped, switched || opened, &mut effects);
    let zoom = app.session.camera.zoom;
    app.session.zoom_settle.observe(zoom, app.session.now_ms);
    if !ticks {
        cursor::refresh(app, &mut effects);
    }
    crate::shared_assets::settle(app, &mut effects);
    crate::shared::flush(app, &mut effects);
    crate::peers::settle(app, &mut effects);
    effects
}

/// Drops what belonged to `before` when another tool has been taken up.
fn settle_tool(app: &mut App, before: crate::Tool) {
    if app.session.tool != before {
        comment::on_tool_change(app);
        inspect::on_tool_change(app);
        crate::mods::cancel_stroke(app);
    }
}

/// Takes `tool` in hand, ending a text edit. A gesture in flight keeps its tool.
pub(crate) fn set_tool(app: &mut App, tool: crate::Tool, effects: &mut Vec<Effect>) {
    if app.session.gesture.is_none() {
        edit::end(app, effects);
        app.session.tool = tool;
    }
}

/// Takes the variant's tool in hand with the variant as its default. A
/// gesture in flight keeps its tool.
fn set_tool_variant(app: &mut App, patch: ToolDefaultPatch, effects: &mut Vec<Effect>) {
    if app.session.gesture.is_none() {
        edit::end(app, effects);
        app.session.tool = patch.tool();
        set_tool_default(app, patch, effects);
    }
}

#[expect(clippy::too_many_lines, reason = "one arm per action")]
pub(crate) fn run_action(app: &mut App, action: Action, effects: &mut Vec<Effect>) {
    if !app.caps.allows(&action) {
        return;
    }
    match action {
        // Escape puts a field's old value back before it does anything else,
        // and closes an open dropdown before it backs out of anything.
        Action::Cancel if edit::cancel_field(app, effects) => {}
        Action::Cancel if crate::panel::cancel(app) => {}
        Action::Cancel => cancel(app, effects),
        Action::SetTool(tool) => set_tool(app, tool, effects),
        Action::SetTheme(theme) => theme::choose(app, theme, true, effects),
        Action::SetToolDefault(patch) => set_tool_default(app, patch, effects),
        Action::SetToolVariant(patch) => set_tool_variant(app, patch, effects),
        Action::PageEdit(edit) => crate::page_input::edit(app, edit, effects),
        // While text is edited, undo and redo are the editor's own.
        Action::Undo | Action::Redo if app.session.editing.is_some() => {
            if app.session.gesture.is_none() {
                edit::step_history(app, action == Action::Undo);
            }
        }
        Action::Undo => step_history(app, effects, |app| app.history.undo(&mut app.document)),
        Action::Redo => step_history(app, effects, |app| app.history.redo(&mut app.document)),
        Action::Select(items) => {
            app.session.selection.set(items);
            drop_dangling(app, effects);
        }
        Action::Reveal { select, focus } => reveal::items(app, select, &focus, effects),
        Action::RevealComment(id) => reveal::comment(app, &id, effects),
        Action::Sidebar(action) => app.session.sidebar.apply(action),
        Action::SetCamera(camera) => app.session.camera = camera,
        Action::Follow(agent) => crate::presence::follow::set(app, agent),
        // The focus and the selection are never both set, so Delete has one
        // thing to remove.
        Action::Delete if app.session.focused_comment.is_some() => {
            verb(app, effects, |app, fx| comment::delete(app, None, fx));
        }
        Action::Delete => verb(app, effects, verbs::delete),
        Action::Duplicate => verb(app, effects, verbs::duplicate),
        Action::Nudge { dx, dy } => verb(app, effects, |app, effects| {
            verbs::nudge(app, DVec2::new(dx, dy), effects);
        }),
        Action::AddItem(item) => verb(app, effects, |app, fx| crate::add_item::add(app, item, fx)),
        Action::SetProperty(property) => property::set(app, &property, effects),
        Action::StepPage(step) => property::set(app, &step.next(app), effects),
        Action::Format(format) if app.session.gesture.is_none() => edit::format(app, format),
        Action::Format(_) => {}
        Action::BringForward => stack(app, Move::Forward, effects),
        Action::SendBackward => stack(app, Move::Backward, effects),
        Action::BringToFront => stack(app, Move::ToFront, effects),
        Action::SendToBack => stack(app, Move::ToBack, effects),
        Action::AnnotateSelection => verb(app, effects, comment::annotate_selection),
        Action::Arrange(mode) => verb(app, effects, |app, fx| arrange::run(app, mode, fx)),
        Action::Show(showing) => crate::showing::show(app, showing, effects),
        Action::OpenTab(item) => crate::showing::open(app, &item, effects),
        Action::PrepareShow(item) => crate::showing::prepare(app, item),
        Action::ShowNext => crate::showing::step(app, true, effects),
        Action::ShowPrevious => crate::showing::step(app, false, effects),
        Action::CloseTab(item) => crate::showing::close_tab(app, item, effects),
        Action::NewPageTab => crate::showing::new_tab(app, effects),
        Action::SetLens(lens) => crate::showing::set_lens(app, lens, effects),
        Action::ShowOthers(shown) => crate::showing::set_others(app, shown, effects),
        Action::EditPageUrl => page_state::edit_url(app, effects),
        Action::FocusComment(id) => verb(app, effects, |app, effects| {
            comment::focus(app, id.as_ref(), effects);
        }),
        Action::ResolveComment(id) => verb(app, effects, |app, effects| {
            comment::resolve(app, id.as_ref(), effects);
        }),
        Action::DeleteComment(id) => verb(app, effects, |app, effects| {
            comment::delete(app, id.as_ref(), effects);
        }),
        Action::AutoLayout => verb(app, effects, crate::layout::act::make),
        Action::GroupLayout(axis) => verb(app, effects, |app, fx| {
            crate::layout::act::set_axis(app, axis, fx);
        }),
        Action::GroupGap(gap) => verb(app, effects, |app, fx| {
            crate::layout::act::set_gap(app, gap, fx);
        }),
        Action::Group => verb(app, effects, groups::group),
        Action::Ungroup => verb(app, effects, groups::ungroup),
        Action::Copy => clipboard::copy(app, effects),
        Action::Cut => verb(app, effects, clipboard::cut),
        Action::Paste => clipboard::request(app, effects),
        Action::SelectAll => verb(app, effects, |app, _| select_all::run(app)),
        Action::ZoomIn => zoom::zoom_in(app),
        Action::ZoomOut => zoom::zoom_out(app),
        Action::ZoomReset => zoom::reset(app),
        Action::ZoomTo(percent) => zoom::to(app, percent),
        Action::ZoomToFit => zoom::to_fit(app),
        Action::PageBack => page_state::navigate(app, PageNav::Back, effects),
        Action::PageForward => page_state::navigate(app, PageNav::Forward, effects),
        Action::PageReload => page_state::navigate(app, PageNav::Reload, effects),
        Action::PageStop => page_state::navigate(app, PageNav::Stop, effects),
        Action::PageNavigate(url) => page_state::navigate(app, PageNav::To(url), effects),
        Action::ToggleSync => sync::toggle(app, effects),
        Action::Canvas(action) => space::act(app, action, effects),
        Action::Project(action) => space::project_act(app, action, effects),
        Action::Chat(action) => chat::run(app, action, effects),
        Action::Repo(action) => crate::repos::run(app, action, effects),
        Action::Space(action) => crate::first_run::run(action, effects),
        Action::Setting(action) => crate::settings::run(app, action, effects),
        Action::Share(action) => crate::share_button::run(app, action, effects),
        Action::PressControl(id) => activate_control(app, &id, Modifiers::default(), effects),
        Action::Layout(action) => crate::chrome::run_layout_action(app, action, effects),
        Action::Overlay(action) => crate::overlays::run(app, action),
        Action::OpenMenu(menu) => crate::panel::open_menu_for(app, menu),
        Action::DismissNotice(id) => dismiss_notice(app, &id),
        Action::Mod(action) => crate::mods::run(app, *action, effects),
    }
}

/// Takes a notice away. Dismissing the "Install mods" ask declines it.
fn dismiss_notice(app: &mut App, id: &str) {
    if !crate::mods::decline(app, id) && !crate::mods::dismiss_set_aside(app, id) {
        crate::notices::dismiss(app, id);
    }
}

/// Escape past the dropdown and the field: a comment draft or a focused
/// comment, then whatever is in flight, then the selection, one stage a press.
fn cancel(app: &mut App, effects: &mut Vec<Effect>) {
    // A comment draft or a focused comment is all one Escape takes.
    if comment::cancel(app, effects) {
        return;
    }
    if inspect::cancel(app) {
        return;
    }
    // Escape is staged: it first backs out of whatever is in flight
    // (a drag, an armed tool, a text edit, an entered page) and
    // leaves the selection alone. Then it steps out of an entered
    // group, selecting it. With nothing to back out of it
    // deselects. A text edit is kept, not thrown away.
    let session = &app.session;
    let idle = session.gesture.is_none()
        && session.tool == crate::Tool::Select
        && session.editing.is_none()
        && session.focus == Focus::Canvas;
    gesture::cancel(app, effects);
    app.session.tool = crate::Tool::Select;
    let stepped_out = idle && groups::step_out(app);
    // A title edit is abandoned by Escape; other text keeps what
    // was typed.
    if edit::is_editing_title(app) {
        edit::discard(app, effects);
    }
    edit::end(app, effects);
    set_focus(app, None, effects);
    if idle && !stepped_out {
        app.session.selection.set([]);
    }
}

fn stack(app: &mut App, how: Move, effects: &mut Vec<Effect>) {
    verb(app, effects, |app, effects| {
        verbs::reorder(app, how, effects);
    });
}

/// Changes one tool default, and asks for the defaults to be saved if that
/// changed anything.
fn set_tool_default(app: &mut App, patch: ToolDefaultPatch, effects: &mut Vec<Effect>) {
    let before = app.tool_defaults.clone();
    let stored = patch.is_stored();
    app.tool_defaults.apply(patch);
    if stored && app.tool_defaults != before {
        effects.push(Effect::SaveToolDefaults(Box::new(
            app.tool_defaults.clone(),
        )));
    }
}

/// Runs a verb on the selection, unless a drag is in flight. A text edit
/// ends first, so the verb acts on its result.
pub(crate) fn verb(
    app: &mut App,
    effects: &mut Vec<Effect>,
    run: impl FnOnce(&mut App, &mut Vec<Effect>),
) {
    if app.session.gesture.is_none() {
        edit::end(app, effects);
        run(app, effects);
    }
}

/// The wall clock moved to `unix_ms`.
fn on_tick(app: &mut App, unix_ms: u64, effects: &mut Vec<Effect>) {
    let elapsed = unix_ms.saturating_sub(app.session.now_ms);
    app.session.now_ms = unix_ms;
    app.session.motion.on_tick(unix_ms);
    crate::showing::turn::on_tick(app);
    sync::on_tick(app, effects);
    crate::presence::on_tick(app, effects);
    crate::peers::on_tick(app);
    crate::presence::follow::on_tick(app, elapsed);
    crate::flick::on_tick(app, effects);
    crate::overlays::on_tick(app);
    // A camera transition has taken this tick's step, which an svg's raster
    // waits out like any other zoom.
    let zoom = app.session.camera.zoom;
    app.session.zoom_settle.observe(zoom, unix_ms);
    images::on_tick(app, effects);
    edit::note::autosave(app, effects);
    edit::autoscroll(app, elapsed);
}
