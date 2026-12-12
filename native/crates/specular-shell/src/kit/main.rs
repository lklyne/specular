//! `specular`: the GPUI Kit shell (ADR 0040).
//!
//! One GPUI window. GPUI Kit draws the toolbar, the sidebar, the menus and
//! the dialogs from the app's pure models, and the compositor draws the
//! canvas and its pages into a view under GPUI's. The runtime, the command
//! line, the `--snapshot` and `--script` modes and the `--bench` driver are
//! this crate's library.
//!
//! ```sh
//! cargo run -p specular-shell -- fixtures/kitchen-sink.canvas
//! ```

#[cfg(target_os = "macos")]
mod assets;
#[cfg(target_os = "macos")]
mod avatar;
#[cfg(target_os = "macos")]
mod canvas;
#[cfg(target_os = "macos")]
mod canvas_clip;
#[cfg(target_os = "macos")]
mod cursors;
#[cfg(target_os = "macos")]
mod debug_input;
#[cfg(target_os = "macos")]
mod key_bindings;
#[cfg(target_os = "macos")]
mod keys;
#[cfg(target_os = "macos")]
mod look;
#[cfg(target_os = "macos")]
mod menus;
#[cfg(target_os = "macos")]
mod mods;
#[cfg(target_os = "macos")]
mod motion;
#[cfg(target_os = "macos")]
mod native;
#[cfg(target_os = "macos")]
mod pacing;
#[cfg(target_os = "macos")]
mod paint;
#[cfg(target_os = "macos")]
mod pins;
#[cfg(target_os = "macos")]
mod refresh;
#[cfg(target_os = "macos")]
mod resize_trace;
#[cfg(target_os = "macos")]
mod settings;
#[cfg(target_os = "macos")]
#[cfg(target_os = "macos")]
mod setup;
#[cfg(target_os = "macos")]
mod shell;
#[cfg(target_os = "macos")]
mod spaces;
#[cfg(target_os = "macos")]
mod surface;
#[cfg(target_os = "macos")]
mod theme;
#[cfg(target_os = "macos")]
mod tip;
#[cfg(target_os = "macos")]
mod updates;
#[cfg(target_os = "macos")]
mod view;
#[cfg(target_os = "macos")]
mod whole_shot;
#[cfg(target_os = "macos")]
mod window_buttons;

#[cfg(target_os = "macos")]
fn main() {
    if let Some(code) = specular_shell::run_subprocess_if_needed() {
        std::process::exit(code);
    }
    let launch = match specular_shell::launch(std::env::args_os().skip(1)) {
        Ok(Some(launch)) => launch,
        // Help was printed, or a headless run is finished.
        Ok(None) => return,
        Err(error) => {
            eprintln!("specular: {error:#}");
            std::process::exit(1);
        }
    };
    let application = gpui_kit::application().with_assets(assets::ShellAssets);
    application.on_open_urls(|urls| spaces::opened_from_finder(&urls));
    application.run(move |cx| {
        resize_trace::start();
        gpui_kit::init(cx);
        theme::load_fonts(cx);
        theme::apply(specular_interact::Appearance::Light, cx);
        if let Err(error) = shell::open(launch, cx) {
            // Loud on purpose: a pin that moved lands here.
            eprintln!("specular could not start: {error:#}");
            std::process::exit(1);
        }
        // A scripted run must not have an update sheet or the setup dialog
        // opened over it, and must not write outside the folders it was
        // given.
        if !debug_input::scripted() {
            updates::start();
            std::thread::spawn(specular_shell::agent_tools::update_skill);
            setup::open_when_wanted(cx);
        }
    });
}

/// The headless modes run anywhere; the window is macOS only for now.
#[cfg(not(target_os = "macos"))]
fn main() {
    match specular_shell::launch(std::env::args_os().skip(1)) {
        Ok(None) => {}
        Ok(Some(_)) => {
            eprintln!(
                "specular: the window is macOS only for now; --snapshot and --script run anywhere"
            );
            std::process::exit(2);
        }
        Err(error) => {
            eprintln!("specular: {error:#}");
            std::process::exit(1);
        }
    }
}
