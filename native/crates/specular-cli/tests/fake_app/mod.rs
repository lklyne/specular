//! A stand-in for the running app: a local HTTP server that answers each
//! path with a fixed body, and the discovery file that points at it.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// The stand-in, and every request it was sent.
pub(crate) struct FakeApp {
    seen: Arc<Mutex<Vec<String>>>,
}

impl FakeApp {
    /// Starts answering `routes` (path with its query → status and body)
    /// and writes the discovery file at `discovery`. A path not in
    /// `routes` gets a 404.
    pub(crate) fn start(routes: BTreeMap<String, (u16, Value)>, discovery: &Path) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &routes, &log);
            }
        });
        let file = json!({ "port": port, "secret": "s", "version": specular_api::VERSION });
        std::fs::write(discovery, file.to_string()).expect("the discovery file");
        Self { seen }
    }

    /// The paths it was asked for, in order.
    pub(crate) fn paths(&self) -> Vec<String> {
        self.seen.lock().expect("the log").clone()
    }
}

fn answer(stream: TcpStream, routes: &BTreeMap<String, (u16, Value)>, log: &Mutex<Vec<String>>) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let path = line.split_whitespace().nth(1).unwrap_or("").to_owned();
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    let _ = reader.read_exact(&mut body);
    log.lock().expect("the log").push(path.clone());
    let (status, payload) = routes
        .get(&path)
        .cloned()
        .unwrap_or((404, json!({ "error": "no such route" })));
    let text = payload.to_string();
    let reply = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
        text.len()
    );
    let _ = reader.get_mut().write_all(reply.as_bytes());
}
