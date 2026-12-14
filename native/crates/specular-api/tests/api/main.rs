//! The API driven through a scripted app, with no socket: a request goes
//! in, the event it plans goes through `update`, and the response and the
//! document come out.

mod bridge;
mod cdp;
mod commands;
mod common;
mod fix;
mod pages;
mod plan;
mod routes;
mod tabs;
mod tasks;
mod verbs;
