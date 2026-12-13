//! The relative URLs a site file names, so a page is published with what
//! it loads and nothing else beside it. Text is scanned, not parsed: an
//! HTML file's `src`, `href`, `poster`, `data` and `srcset` attributes, a
//! stylesheet's `url()` and `@import`, a script's `import`, `from`,
//! `fetch` and `new URL` string literals, and an HTML file's inline styles
//! and module scripts the same way. A URL built at run time is not found.

/// The URLs the site file `name` names in `text`, as written.
pub(super) fn references(name: &str, text: &str) -> Vec<String> {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let extension = extension.to_ascii_lowercase();
    let mut found = Vec::new();
    match extension.as_str() {
        "html" | "htm" => {
            html_attributes(text, &mut found);
            css_urls(text, &mut found);
            script_strings(text, &mut found);
        }
        "css" => css_urls(text, &mut found),
        "js" | "mjs" => script_strings(text, &mut found),
        _ => {}
    }
    found
}

/// Whether a site file of this name can name other files.
pub(super) fn can_reference(name: &str) -> bool {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    ["html", "htm", "css", "js", "mjs"]
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
}

/// The path beside the canvas that `reference`, named by the file `from`,
/// loads: `None` for another origin, a scheme (`data:`, `mailto:`), a path
/// from the root, or one that climbs out of the canvas's folder.
pub(super) fn resolve(from: &str, reference: &str) -> Option<String> {
    let reference = reference.trim();
    let reference = reference.split(['?', '#']).next().unwrap_or("");
    if reference.is_empty() || reference.starts_with('/') || reference.contains('\\') {
        return None;
    }
    let first = reference.split('/').next().unwrap_or("");
    if first.contains(':') {
        return None;
    }
    let reference = percent_decoded(reference)?;
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in reference.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// `text` with its `%XX` escapes decoded, or `None` if they are not UTF-8.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|pair| {
            let pair = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(pair, 16).ok()
        });
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The values of the attributes that load a URL.
fn html_attributes(text: &str, found: &mut Vec<String>) {
    let lower = text.to_ascii_lowercase();
    for attribute in ["src", "href", "poster", "data", "srcset"] {
        for (start, _) in lower.match_indices(attribute) {
            let before = lower[..start].chars().next_back();
            if !before.is_some_and(char::is_whitespace) {
                continue;
            }
            let rest = lower[start + attribute.len()..].trim_start();
            let Some(rest) = rest.strip_prefix('=') else {
                continue;
            };
            let at = text.len() - rest.trim_start().len();
            let Some(value) = attribute_value(&text[at..]) else {
                continue;
            };
            if attribute == "srcset" {
                for candidate in value.split(',') {
                    if let Some(url) = candidate.split_whitespace().next() {
                        found.push(url.to_owned());
                    }
                }
            } else {
                found.push(value.to_owned());
            }
        }
    }
}

/// An attribute value at the start of `text`, quoted or bare.
fn attribute_value(text: &str) -> Option<&str> {
    if let quote @ ('"' | '\'') = text.chars().next()? {
        let inner = &text[1..];
        inner.find(quote).map(|end| &inner[..end])
    } else {
        let end = text
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(text.len());
        Some(&text[..end])
    }
}

/// The URLs in `url(...)` and `@import "..."`.
fn css_urls(text: &str, found: &mut Vec<String>) {
    for (start, _) in text.match_indices("url(") {
        let rest = text[start + 4..].trim_start();
        let value = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => rest[1..].find(quote).map(|end| &rest[1..=end]),
            Some(_) => rest.find(')').map(|end| rest[..end].trim_end()),
            None => None,
        };
        if let Some(value) = value {
            found.push(value.to_owned());
        }
    }
    for (start, _) in text.match_indices("@import") {
        if let Some(value) = string_at(text[start + 7..].trim_start()) {
            found.push(value.to_owned());
        }
    }
}

/// The string literals after `import`, `from`, `fetch(` and `URL(`.
fn script_strings(text: &str, found: &mut Vec<String>) {
    for keyword in ["import", "from", "fetch", "URL"] {
        for (start, _) in text.match_indices(keyword) {
            let before = text[..start].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$' || c == '.') {
                continue;
            }
            let rest = text[start + keyword.len()..].trim_start();
            let rest = rest.strip_prefix('(').unwrap_or(rest).trim_start();
            if let Some(value) = string_at(rest) {
                found.push(value.to_owned());
            }
        }
    }
}

/// A quoted string at the start of `text`, without its quotes; a template
/// literal with a `${}` in it is not one.
fn string_at(text: &str) -> Option<&str> {
    let quote = text
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let inner = &text[1..];
    let value = &inner[..inner.find(quote)?];
    (!value.contains("${")).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::{references, resolve};

    #[test]
    fn an_html_file_names_its_attributes_inline_styles_and_module_imports() {
        let html = r#"<img SRC="a b.png" data-src="lazy.png" srcset="s1.png 1x, s2.png 2x">
            <link href='style.css'><video poster=poster.jpg></video>
            <div style="background:url(bg.png)"></div>
            <script type="module">import { x } from "./mod.js"; import("./late.js")</script>"#;
        let mut found = references("demo.html", html);
        found.sort();
        assert_eq!(
            found,
            [
                "./late.js",
                "./mod.js",
                "a b.png",
                "bg.png",
                "poster.jpg",
                "s1.png",
                "s2.png",
                "style.css"
            ]
        );
    }

    #[test]
    fn a_stylesheet_and_a_script_name_their_imports() {
        let css = r#"@import "base.css"; a { background: url( 'img/a.png' ) }"#;
        assert_eq!(references("s.css", css), ["img/a.png", "base.css"]);
        let js = "import a from './a.js';\nexport * from \"./b.js\";\nfetch(`data.json`); fetch(`x${y}`);\nnew URL('w.wasm', import.meta.url); obj.from('no')";
        let mut found = references("m.js", js);
        found.sort();
        assert_eq!(found, ["./a.js", "./b.js", "data.json", "w.wasm"]);
    }

    #[test]
    fn only_a_relative_url_inside_the_folder_resolves() {
        let cases = [
            (
                "demo/index.html",
                "style.css?v=2#top",
                Some("demo/style.css"),
            ),
            (
                "demo/index.html",
                "../shared/a%20b.png",
                Some("shared/a b.png"),
            ),
            ("demo/js/app.js", "./../lib.js", Some("demo/lib.js")),
            ("index.html", "../secret.txt", None),
            ("index.html", "/root.css", None),
            ("index.html", "//cdn.example/x.js", None),
            ("index.html", "https://example.com/x.js", None),
            ("index.html", "data:image/png;base64,AA", None),
            ("index.html", "#anchor", None),
            ("index.html", "..\\up.txt", None),
        ];
        for (from, reference, expected) in cases {
            assert_eq!(resolve(from, reference).as_deref(), expected, "{reference}");
        }
    }
}
