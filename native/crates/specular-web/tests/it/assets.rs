//! Files with an edit link (ADR 0065): a file dropped in the browser is
//! uploaded, named in the live canvas by its hash and written by the
//! desktop into its space folder; an image the desktop adds while shared
//! is uploaded and loads in the browser; a peer never has the desktop
//! write outside the folder or over a file that is there.

use std::io::Cursor;

use glam::Vec2;
use specular_doc::{Document, Kind};
use specular_interact::{Action, DroppedFile, Effect, Event, ImageNotice, ShareEvent};
use specular_web::{Upload, Viewer};

use crate::edit::{CMD, Live, live, same};
use crate::support::{key, screen};

/// A 4 by 3 PNG.
fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let image = image::RgbaImage::from_pixel(4, 3, image::Rgba([200, 40, 40, 255]));
    if let Err(error) = image.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png) {
        panic!("{error}");
    }
    bytes
}

/// The files the document's entities show.
fn files(document: &Document) -> Vec<String> {
    (document.entities())
        .filter_map(|entity| {
            let Kind::File(file) = &entity.kind else {
                return None;
            };
            Some(file.file.clone())
        })
        .collect()
}

/// The fetches the desktop asked its shell for, as (file, hash).
fn fetches(effects: &[Effect]) -> Vec<(String, String)> {
    (effects.iter())
        .filter_map(|effect| match effect {
            Effect::ShareFetchAsset { file, hash, .. } => Some((file.clone(), hash.clone())),
            _ => None,
        })
        .collect()
}

fn canvas_of(live: &Live) -> specular_interact::CanvasId {
    live.desktop.app().space().active().id.clone()
}

fn uploaded_image(viewer: &mut Viewer) -> bool {
    (viewer.take_uploads().iter()).any(|upload| matches!(upload, Upload::Image { .. }))
}

#[test]
fn a_file_dropped_in_the_browser_is_written_on_the_desktop() {
    let mut live = live(specular_web::Access::Edit, true);
    let start = live.viewer.app().document().clone();
    let at = screen(&live.viewer, (200.0, 600.0));
    let refused = live.viewer.drop_files(
        vec![
            ("shot.png".to_owned(), png()),
            ("notes.txt".to_owned(), b"plain".to_vec()),
        ],
        Some(at),
    );
    assert_eq!(refused, ["notes.txt"], "only images and markdown land");
    let [file] = files(live.viewer.app().document())
        .try_into()
        .unwrap_or_else(|files| panic!("one file entity was made: {files:?}"));
    assert!(
        file.starts_with("assets/") && file.rsplit('.').next() == Some("png"),
        "{file}"
    );
    assert!(
        uploaded_image(&mut live.viewer),
        "the browser shows it at once"
    );
    let [upload] = live
        .viewer
        .take_asset_uploads()
        .try_into()
        .unwrap_or_else(|uploads| panic!("one upload: {uploads:?}"));
    assert_eq!(
        (upload.file.as_str(), upload.content_type),
        (file.as_str(), "image/png")
    );

    live.shuttle();
    live.assert_converged();
    // Even read from disk, a file a peer named is the peer's to upload.
    let image = (live.desktop_effects.iter())
        .find_map(|effect| match effect {
            Effect::LoadImage { image, file: asked } if *asked == file => Some(*image),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the desktop asks for the image"));
    let notice = ImageNotice::Ready {
        width: 4,
        height: 3,
    };
    live.desktop.send(Event::Image { image, notice });
    live.shuttle();
    assert!(
        !(live.desktop_effects.iter()).any(|it| matches!(it, Effect::ShareUploadAsset { .. })),
        "the desktop never uploads a file a peer named"
    );
    live.viewer
        .asset_uploaded(file.clone(), "c0ffee".to_owned());
    live.shuttle();
    assert_eq!(live.desktop.document().asset(&file), Some("c0ffee"));
    assert_eq!(
        fetches(&live.desktop_effects),
        [(file.clone(), "c0ffee".to_owned())]
    );

    // The shell wrote it: the desktop loads it from disk.
    live.desktop_effects.clear();
    let canvas = canvas_of(&live);
    let written = ShareEvent::AssetWritten {
        canvas,
        file: file.clone(),
        hash: "c0ffee".to_owned(),
    };
    live.desktop.send(Event::Share(written));
    let effects = live.desktop.take_effects();
    let loads = |it: &Effect| matches!(it, Effect::LoadImage { file: asked, .. } if *asked == file);
    assert!(effects.iter().any(loads), "{effects:?}");

    // The drop is one undo step in the browser; the hash is none.
    key(&mut live.viewer, "KeyZ", "z", CMD);
    live.shuttle();
    live.assert_converged();
    assert!(same(live.viewer.app().document(), &start));
}

#[test]
fn an_image_the_desktop_adds_while_shared_loads_in_the_browser() {
    let mut live = live(specular_web::Access::Edit, true);
    live.viewer.files_complete();
    let file = "shots/new.png".to_owned();
    let dropped = DroppedFile {
        path: format!("/space/{file}"),
        space_path: Some(file.clone()),
        image_size: Some((4, 3)),
    };
    live.desktop.send(Event::FilesDropped {
        files: vec![dropped],
        screen: Some(Vec2::new(300.0, 500.0)),
    });
    live.shuttle();
    let image = (live.desktop_effects.iter())
        .find_map(|effect| match effect {
            Effect::LoadImage { image, file: asked } if *asked == file => Some(*image),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the desktop asks for the image"));
    let read = ImageNotice::Ready {
        width: 4,
        height: 3,
    };
    live.desktop.send(Event::Image {
        image,
        notice: read,
    });
    live.shuttle();
    let uploads =
        |it: &Effect| matches!(it, Effect::ShareUploadAsset { file: up, .. } if *up == file);
    assert!(
        live.desktop_effects.iter().any(uploads),
        "{:?}",
        live.desktop_effects
    );
    assert!(files(live.viewer.app().document()).contains(&file));

    let canvas = canvas_of(&live);
    let hash = "beef".to_owned();
    let shared = ShareEvent::AssetShared {
        canvas,
        file: file.clone(),
        hash: hash.clone(),
    };
    live.desktop.send(Event::Share(shared));
    live.shuttle();
    assert_eq!(live.viewer.app().document().asset(&file), Some("beef"));
    assert_eq!(
        live.viewer.take_asset_fetches(),
        [(file.clone(), hash.clone())]
    );
    live.viewer.asset_fetched(file, hash, png());
    assert!(uploaded_image(&mut live.viewer), "the browser draws it");

    live.desktop.assert_undo_returns_to_start();
}

#[test]
fn a_peer_never_has_the_desktop_write_outside_its_folder_or_over_a_file() {
    let mut live = live(specular_web::Access::Edit, true);
    for file in [
        "../out.png",
        "/etc/out.png",
        ".git/hooks/pre-commit",
        "board.canvas",
    ] {
        live.viewer
            .asset_uploaded(file.to_owned(), "bad".to_owned());
    }
    live.shuttle();
    assert_eq!(fetches(&live.desktop_effects), [], "none is written");

    // The folder holds other bytes where a peer dropped its own: the
    // folder's are kept and named, the peer's go to a copy shown beside.
    let start = live.viewer.app().document().clone();
    let at = screen(&live.viewer, (200.0, 600.0));
    live.viewer
        .drop_files(vec![("shot.png".to_owned(), png())], Some(at));
    let [file] = files(live.viewer.app().document())
        .try_into()
        .unwrap_or_else(|files| panic!("one file entity was made: {files:?}"));
    live.viewer
        .asset_uploaded(file.clone(), "theirs".to_owned());
    live.shuttle();
    assert_eq!(
        fetches(&live.desktop_effects),
        [(file.clone(), "theirs".to_owned())]
    );
    live.desktop_effects.clear();
    let conflict = ShareEvent::AssetConflict {
        canvas: canvas_of(&live),
        file: file.clone(),
        theirs: "theirs".to_owned(),
        ours: "ours".to_owned(),
    };
    live.desktop.send(Event::Share(conflict));
    live.shuttle();
    let desktop = live.desktop.document();
    assert_eq!(desktop.asset(&file), Some("ours"));
    let [(copy, theirs)] = fetches(&live.desktop_effects)
        .try_into()
        .unwrap_or_else(|asked| panic!("one copy is fetched: {asked:?}"));
    let stem = file.trim_end_matches(".png");
    assert!(copy.starts_with(&format!("{stem} (conflict ")), "{copy}");
    assert_eq!(
        (desktop.asset(&copy), theirs.as_str()),
        (Some("theirs"), "theirs")
    );
    assert!(files(desktop).contains(&copy), "the copy is shown beside");
    live.assert_converged();
    assert_eq!(live.viewer.app().document().asset(&file), Some("ours"));

    // The peer naming its bytes again is not asked about again, so two
    // shells that disagree cannot answer each other forever.
    live.desktop_effects.clear();
    live.viewer.asset_uploaded(file, "theirs".to_owned());
    live.shuttle();
    assert_eq!(fetches(&live.desktop_effects), []);

    // Each side's undo takes back its own: the copy, then the drop.
    while live.desktop.app().can_undo() {
        live.desktop.act(Action::Undo);
    }
    while live.viewer.app().can_undo() {
        key(&mut live.viewer, "KeyZ", "z", CMD);
    }
    live.shuttle();
    live.assert_converged();
    assert!(same(live.viewer.app().document(), &start));
}
