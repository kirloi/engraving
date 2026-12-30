//! What the README promises, checked against the source.

use std::path::{Path, PathBuf};

use engraving_kit::update_check::{is_newer, version};

fn sources() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut folders = vec![root.join("engraving-kit/src"), root.join("app/src"), root.join("app/ui")];
    let mut out = Vec::new();
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(&folder).into_iter().flatten().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs" || e == "js") {
                let text = std::fs::read_to_string(&path).unwrap();
                out.push((path, text));
            }
        }
    }
    assert!(out.len() > 10);
    out
}

#[test]
fn engraving_never_deletes_a_file() {
    for (path, text) in sources() {
        for word in ["remove_file", "remove_dir", "DeleteFile", "SHFileOperation", "unlink("] {
            assert!(!text.contains(word), "{} uses {word}", path.display());
        }
    }
}

#[test]
fn only_updates_and_google_fonts_go_online() {
    let online = ["ureq", "reqwest", "TcpStream", "UdpSocket", "fetch(", "XMLHttpRequest", "WebSocket"];
    for (path, text) in sources() {
        let may = path.ends_with("update_check.rs") || path.ends_with("google.rs");
        for word in online.iter().filter(|_| !may) {
            assert!(!text.contains(word), "{} uses {word}", path.display());
        }
    }
}

#[test]
fn versions_are_compared_by_number_and_nothing_else_gets_in() {
    assert!(is_newer("0.10.0", "0.9.2") && !is_newer("0.1.0", "0.1.0") && !is_newer("0.0.9", "0.1.0"));
    let read = |tag: &str| version(format!(r#"{{"tag_name":"{tag}"}}"#).as_bytes());
    assert_eq!((read("v1.2.3"), read("1.2")), (Some("1.2.3".into()), Some("1.2".into())));
    assert_eq!((read("v1.2 Click here"), read("beta"), version(b"no")), (None, None, None));
}
