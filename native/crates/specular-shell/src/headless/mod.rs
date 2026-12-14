//! Headless runs: `--snapshot` and `--script` draw a canvas into PNG files
//! on the real adapter, with no window on screen. The scenario tests also
//! run scripts on the CPU lane ([`run_scenario_cpu`]), which asks for no
//! adapter and draws nothing (`no_gpu.rs`).
//!
//! The run is a [`Runtime`] like a window's, over a [`HeadlessWindow`] (or
//! over no window, on the CPU lane), so every effect has the one runner the
//! Kit window uses. A script's input
//! goes through a [`Driver`], the scripted hands the testkit uses too.
//! Pages come from the synthetic source, or with `--source cef` from CEF,
//! pumped here until they have loaded and painted. Nothing is written but
//! the PNGs and what a `save` step names: the runtime is told not to write,
//! so autosaves, assets and preferences are dropped, and the clipboard and
//! the Documents a run makes are kept in memory.

mod bench;
mod no_gpu;
mod slot;
mod steps;
mod window;

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use specular_bench::PaintPolicy;
use specular_core::PageSource;
use specular_doc::{Document, Kind};
use specular_interact::{Driver, Event, Theme};

pub(crate) use self::bench::{BenchPlan, START_CAMERA, run as run_bench, work_of};
pub use self::no_gpu::NeedsGpu;
use self::no_gpu::NoGpu;
use self::window::{HeadlessWindow, Surface};
use crate::app::{Runtime, RuntimeOptions, ShellWindow};
use crate::cli::SourceKind;
pub(crate) use crate::script::CameraArg;
use crate::script::{self, Checks, Script, Step};

/// The clock a run starts at, so two runs of one script draw the same frame.
const START_MS: u64 = 1_700_000_000_000;

/// What the command line asked a headless run to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HeadlessArgs {
    /// The PNG written after the script, if any.
    pub(crate) snapshot: Option<PathBuf>,
    /// The viewport in logical pixels.
    pub(crate) size: (u32, u32),
    /// Device pixels per logical pixel.
    pub(crate) scale: f32,
    /// The camera the run starts at.
    pub(crate) camera: CameraArg,
    /// The script run before the snapshot, if any.
    pub(crate) script: Option<PathBuf>,
    /// The page backend. Synthetic unless the command line names another.
    pub(crate) source: SourceKind,
    /// The theme the run starts in. `None` is the system's, which a
    /// headless run reports as light.
    pub(crate) theme: Option<Theme>,
}

impl Default for HeadlessArgs {
    fn default() -> Self {
        Self {
            snapshot: None,
            size: (1600, 1000),
            scale: 1.0,
            camera: CameraArg::Fit,
            script: None,
            source: SourceKind::Synthetic,
            theme: None,
        }
    }
}

impl HeadlessArgs {
    /// Whether the run draws to files instead of opening a window.
    pub(crate) fn is_requested(&self) -> bool {
        self.snapshot.is_some() || self.script.is_some()
    }
}

/// The theme a `--theme` value names.
pub(crate) fn theme_arg(value: &str) -> anyhow::Result<Theme> {
    script::theme_named(value)
}

/// `--snapshot-camera`'s value.
pub(crate) fn camera_arg(value: &str) -> anyhow::Result<CameraArg> {
    script::camera(value)
}

/// What a script run did: the steps it ran and the ones it skipped, up to
/// the end or the step that failed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// The script's steps this run ran, a failing one included.
    pub executed: usize,
    /// The steps only a window can do, which this run skipped, as
    /// `line N: text`.
    pub skipped: Vec<String>,
    /// The steps whose pixels the CPU lane did not draw (`snapshot`), as
    /// `line N: text`. The rest of such a step ran.
    pub undrawn: Vec<String>,
    /// After each step run, its line and a hash of the state the `expect`
    /// steps read and the canvas a save would write: what two lanes
    /// compare to show they agree.
    pub states: Vec<(usize, u64)>,
}

/// A scenario run that failed, with what it did before it failed.
#[derive(Debug)]
pub struct ScenarioFailed {
    /// The steps run and skipped before the failure.
    pub report: Report,
    /// Why the run failed, naming the line when a step failed.
    pub error: anyhow::Error,
}

impl ScenarioFailed {
    /// Why the CPU lane could not go on, when that is why the run stopped:
    /// the script is unavailable on that lane, not failed.
    pub fn needs_gpu(&self) -> Option<&NeedsGpu> {
        self.error.chain().find_map(|cause| cause.downcast_ref())
    }
}

/// The canvas the script at `script` names on its first line, relative to
/// the script's folder.
pub(crate) fn script_canvas(script: &Path) -> anyhow::Result<Option<PathBuf>> {
    let folder = script.parent().unwrap_or(Path::new(""));
    Ok(Script::read(script)?
        .canvas
        .map(|canvas| folder.join(canvas)))
}

/// Runs the scenario script at `script` headless on the synthetic pages,
/// with no panels, on the canvas its first line names (an empty one when it names none),
/// and writes what it saves and draws into `out`. Fails at the first step
/// that fails or fact that does not hold.
pub fn run_scenario(script: &Path, out: &Path) -> Result<Report, ScenarioFailed> {
    run_scenario_on::<HeadlessWindow>(script, out)
}

/// [`run_scenario`] on the CPU lane: no GPU adapter is asked for and
/// nothing is drawn. A `snapshot` step runs all but its drawing and is
/// listed in [`Report::undrawn`]; a run that comes to a Document or an
/// image stops with [`NeedsGpu`] (see [`ScenarioFailed::needs_gpu`]).
pub fn run_scenario_cpu(script: &Path, out: &Path) -> Result<Report, ScenarioFailed> {
    run_scenario_on::<NoGpu>(script, out)
}

fn run_scenario_on<W: Surface>(script: &Path, out: &Path) -> Result<Report, ScenarioFailed> {
    let mut report = Report::default();
    match run_scenario_into::<W>(script, out, &mut report) {
        Ok(()) => Ok(report),
        Err(error) => Err(ScenarioFailed { report, error }),
    }
}

fn run_scenario_into<W: Surface>(
    script: &Path,
    out: &Path,
    report: &mut Report,
) -> anyhow::Result<()> {
    let canvas = script_canvas(script)?;
    let document = match &canvas {
        Some(canvas) => crate::scene::load_document(Some(canvas), 0, 0)?,
        None => Document::new(),
    };
    let source = crate::source_select::create_source(
        SourceKind::Synthetic,
        crate::source_select::Host::Headless,
        None,
    )?;
    let args = HeadlessArgs {
        script: Some(script.to_owned()),
        ..HeadlessArgs::default()
    };
    run_into::<W>(source, document, canvas.as_deref(), &args, out, report)
}

/// Opens `document` (read from `canvas`, if from a file), runs the script
/// and writes the snapshots. Paths in the script are relative to `out`.
pub(crate) fn run(
    source: Box<dyn PageSource>,
    document: Document,
    canvas: Option<&Path>,
    args: &HeadlessArgs,
    out: &Path,
) -> anyhow::Result<Report> {
    let mut report = Report::default();
    let result = run_into::<HeadlessWindow>(source, document, canvas, args, out, &mut report);
    if !report.skipped.is_empty() {
        eprintln!(
            "skipped {} window-only steps:\n  {}",
            report.skipped.len(),
            report.skipped.join("\n  ")
        );
    }
    result.map(|()| report)
}

/// [`run`], recording into `report` as it goes so a failed run still says
/// what it ran and skipped.
fn run_into<W: Surface>(
    source: Box<dyn PageSource>,
    document: Document,
    canvas: Option<&Path>,
    args: &HeadlessArgs,
    out: &Path,
    report: &mut Report,
) -> anyhow::Result<()> {
    let script = match &args.script {
        Some(path) => Script::read(path)?,
        None => Script::default(),
    };
    let base = (args.script.as_deref())
        .and_then(Path::parent)
        .map_or_else(PathBuf::new, Path::to_owned);
    let document = script.given_document()?.unwrap_or(document);
    let mut run = Headless::<W>::new(source, canvas, args, out)?;
    let drawn = run.hands.sink().window().is_some();
    if args.script.is_some() {
        run.slot_window = Some(glam::Vec2::new(args.size.0 as f32, args.size.1 as f32));
    }
    run.drive(|app| {
        // A script's positions and cameras are the Kit window's, whose
        // chrome covers the viewport's top and left edges.
        if args.script.is_some() {
            app.send(Event::ChromeLayout);
        }
        if let Some(theme) = args.theme {
            app.send(Event::ThemeLoaded(theme));
        }
        if let Some(folder) = run_folder(app.sink()) {
            app.send(Event::DocumentFolder(folder));
        }
        app.send(Event::DocumentOpened(Box::new(document)))
    })?;
    // A script's first step may ask a page something, and a real page has
    // nothing to say until it has loaded.
    if run.live {
        run.runtime().settle(true);
    }
    run.follow_slot()?;
    run.step(Step::Camera(args.camera))?;
    run.checks = Checks::begin(run.hands.app(), &base)?;
    for line in script.steps {
        if line.step.window_only() {
            report
                .skipped
                .push(format!("line {}: {}", line.number, line.text));
            continue;
        }
        report.executed += 1;
        if !drawn && line.step.needs_pixels() {
            (report.undrawn).push(format!("line {}: {}", line.number, line.text));
        }
        run.step(line.step)
            .with_context(|| format!("line {}: `{}`", line.number, line.text))?;
        report.states.push((line.number, run.state()?));
    }
    if let Some(path) = &args.snapshot {
        run.snapshot(path)?;
    }
    run.runtime().shut_down();
    Ok(())
}

/// The folder of the canvas a run shows, which its relative paths start
/// from.
fn run_folder<W: ShellWindow>(runtime: &Runtime<W>) -> Option<String> {
    let folder = runtime.space_folder()?;
    Some(folder.to_string_lossy().into_owned())
}

struct Headless<W = HeadlessWindow> {
    /// The script's hands, sending to the runtime.
    hands: Driver<Runtime<W>>,
    /// Whether the pages are real ones, which load and paint in their own
    /// time.
    live: bool,
    now_ms: u64,
    /// The folder a script's relative paths are written in.
    out: PathBuf,
    /// What the `expect` steps compare with.
    checks: Checks,
    /// The size of the Kit window a script stands for, whose canvas slot is
    /// the app's viewport. `None` when the viewport is the whole image.
    slot_window: Option<glam::Vec2>,
}

impl<W: Surface> Headless<W> {
    fn new(
        source: Box<dyn PageSource>,
        canvas: Option<&Path>,
        args: &HeadlessArgs,
        out: &Path,
    ) -> anyhow::Result<Self> {
        let mut runtime = Runtime::new(
            source,
            RuntimeOptions {
                canvas: canvas.map(Path::to_owned),
                paint_policy: PaintPolicy::FullRate,
                chrome: true,
                settings: false,
                motion: false,
                agents: false,
                writes: false,
                start_ms: Some(0),
            },
        );
        W::attach(&mut runtime, args.size, args.scale)?;
        runtime.clear_sent();
        Ok(Self {
            hands: Driver::over(runtime),
            live: args.source == SourceKind::Cef,
            now_ms: START_MS,
            out: out.to_owned(),
            checks: Checks::default(),
            slot_window: None,
        })
    }

    fn runtime(&mut self) -> &mut Runtime<W> {
        self.hands.sink_mut()
    }

    /// Scripts input into the app. The runtime runs each effect as it
    /// comes; one that fails ends the run.
    fn drive(
        &mut self,
        input: impl for<'hands> FnOnce(&'hands mut Driver<Runtime<W>>) -> &'hands mut Driver<Runtime<W>>,
    ) -> anyhow::Result<()> {
        input(&mut self.hands);
        self.runtime().take_error().map_or(Ok(()), Err)
    }

    /// Draws the app as it stands and writes the frame to `path`. With no
    /// window (the CPU lane) it does all but the drawing, so the two lanes'
    /// clocks and loads stay in step.
    fn snapshot(&mut self, path: &Path) -> anyhow::Result<()> {
        // Two ticks with the camera held still: svgs are drawn at the size
        // they are shown at once the zoom has stopped.
        let now = self.now_ms;
        self.drive(|app| app.tick(now).tick(now))?;
        let live = self.live;
        self.runtime().settle(live);
        if self.hands.sink().window().is_none() {
            return Ok(());
        }
        let path = self.out.join(path);
        // The second frame is the settled one: text held at a zoom's old
        // size is put right by it.
        self.runtime().draw();
        self.runtime().draw();
        let window = (self.hands.sink().window()).context("the headless window is gone")?;
        window.save(&path)?;
        tracing::info!(path = %path.display(), "snapshot");
        Ok(())
    }

    /// Draws a frame when a Document is on the canvas: its rows are only
    /// measured when drawn, and their heights move what is below them.
    /// With no window to draw in, the run cannot go on past a Document or
    /// an image asked for.
    fn frame_for_documents(&mut self) -> anyhow::Result<()> {
        let documents = (self.hands.document().entities()).any(
            |entity| matches!(&entity.kind, Kind::File(file) if script::is_markdown(&file.file)),
        );
        let drawn = self.hands.sink().window().is_some();
        if documents && !drawn {
            return Err(NeedsGpu("a Document's rows are measured by the GPU text pass").into());
        }
        if !drawn && !self.hands.sink().loads.images.is_empty() {
            return Err(NeedsGpu("an image is installed by the compositor first").into());
        }
        if documents {
            self.runtime().draw();
        }
        self.runtime().take_error().map_or(Ok(()), Err)
    }

    /// A hash of the state the `expect` steps read and the canvas a save
    /// would write now.
    fn state(&self) -> anyhow::Result<u64> {
        use std::hash::{Hash as _, Hasher as _};
        let app = self.hands.app();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        script::dump(app).hash(&mut hasher);
        script::saved_text(app)?.hash(&mut hasher);
        Ok(hasher.finish())
    }

    /// Writes the `.canvas` text an autosave would write now to `path`.
    fn save(&self, path: &Path) -> anyhow::Result<()> {
        let path = self.out.join(path);
        let text = script::saved_text(self.hands.app())?;
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
    }
}
