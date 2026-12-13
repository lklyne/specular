//! The web viewer's tests, as one binary.
#![expect(
    clippy::panic,
    reason = "a helper panics to fail the test it is called from"
)]

mod assets;
mod chrome;
mod clipboard;
mod edit;
mod notes;
mod presence;
mod support;
mod viewer;
