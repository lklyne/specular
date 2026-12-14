//! A write never goes through a link at its staging place, and a layout
//! someone changed since it was read is not written over.

use serde_json::{Map, Value, json};

use super::{replace_object, write_object};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("specular-json-file-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(object) => object,
        _ => Map::new(),
    }
}

#[test]
fn a_link_at_the_staging_place_is_refused_and_a_stale_file_replaced() {
    let dir = scratch("staging");
    let outside = dir.join("outside.txt");
    std::fs::write(&outside, "someone else's").expect("outside");
    let path = dir.join("custom.json");
    std::os::unix::fs::symlink(&outside, dir.join("custom.writing")).expect("a link");
    assert!(write_object(&path, object(json!({ "a": 1 }))).is_err());
    assert_eq!(
        std::fs::read_to_string(&outside).expect("outside"),
        "someone else's"
    );
    assert!(!path.exists(), "nothing written");

    std::fs::remove_file(dir.join("custom.writing")).expect("the link");
    std::fs::hard_link(&outside, dir.join("custom.writing")).expect("a second name");
    write_object(&path, object(json!({ "a": 1 }))).expect("a stale file is replaced");
    assert_eq!(
        std::fs::read_to_string(&outside).expect("outside"),
        "someone else's"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("written"),
        "{\n  \"a\": 1\n}\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_layout_changed_since_it_was_read_is_left_as_it_is() {
    let dir = scratch("changed");
    let path = dir.join("custom.json");
    std::fs::write(&path, "{}").expect("layout");
    std::fs::write(&path, "{ \"edited\": true }").expect("an edit meanwhile");
    assert!(replace_object(&path, object(json!({ "a": 1 })), Some(b"{}")).is_err());
    assert_eq!(
        std::fs::read_to_string(&path).expect("layout"),
        "{ \"edited\": true }"
    );
    assert!(
        replace_object(&dir.join("new.json"), Map::new(), Some(b"{}")).is_err(),
        "a layout that went is not written again"
    );
    let unchanged = std::fs::read(&path).expect("layout");
    replace_object(&path, object(json!({ "a": 1 })), Some(&unchanged)).expect("unchanged");
    replace_object(&dir.join("fresh.json"), Map::new(), None).expect("still not there");
    let _ = std::fs::remove_dir_all(&dir);
}
