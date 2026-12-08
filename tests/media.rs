use std::fs;
use std::path::Path;

use gpstag::media::{Kind, classify, collect};

fn touch(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "x").unwrap();
}

fn names(dir: &Path, recursive: bool) -> Vec<String> {
    collect(dir, recursive)
        .unwrap()
        .iter()
        .map(|(p, _)| p.file_name().unwrap().to_str().unwrap().to_owned())
        .collect()
}

#[test]
fn classifies_by_extension_ignoring_case() {
    let kind = |name: &str| classify(Path::new(name));
    assert_eq!(kind("/a/b.ARW"), Some(Kind::Raw));
    assert_eq!(kind("/a/b.dng"), Some(Kind::Raw));
    assert_eq!(kind("/a/b.JPG"), Some(Kind::Image));
    assert_eq!(kind("/a/b.HIF"), Some(Kind::Image));
    assert_eq!(kind("/a/b.mov"), Some(Kind::Video));
    assert_eq!(kind("/a/b.xmp"), None);
    assert_eq!(kind("/a/b"), None);
}

#[test]
fn folder_is_sorted_and_skips_subfolders_by_default() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["b.mp4", "a.ARW", "note.txt", "sub/c.jpg"] {
        touch(&dir.path().join(name));
    }
    assert_eq!(names(dir.path(), false), ["a.ARW", "b.mp4"]);
    assert_eq!(names(dir.path(), true), ["a.ARW", "b.mp4", "c.jpg"]);
}

#[test]
fn skips_backup_hidden_and_synology_entries() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        ".bak/x/a.jpg",
        "._a.jpg",
        "@eaDir/a.jpg",
        "#recycle/a.jpg",
        "a.jpg",
    ] {
        touch(&dir.path().join(name));
    }
    assert_eq!(names(dir.path(), true), ["a.jpg"]);
}

#[test]
fn single_file_and_missing_target() {
    let dir = tempfile::tempdir().unwrap();
    let photo = dir.path().join("a.jpg");
    touch(&photo);
    touch(&dir.path().join("a.txt"));
    assert_eq!(collect(&photo, false).unwrap(), [(photo, Kind::Image)]);
    assert!(
        collect(&dir.path().join("a.txt"), false)
            .unwrap()
            .is_empty()
    );
    assert!(collect(&dir.path().join("none"), false).is_err());
}

#[test]
fn never_enters_a_photos_library() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("Photos Library.photoslibrary");
    let original = library.join("originals/0/a.jpg");
    touch(&original);
    touch(&dir.path().join("b.jpg"));
    assert_eq!(names(dir.path(), true), ["b.jpg"]);
    // 보관함이나 그 안을 직접 지정해도 막는다.
    for target in [library.as_path(), original.parent().unwrap(), &original] {
        let error = collect(target, true).unwrap_err().to_string();
        assert!(error.contains("사진 앱 보관함"), "{error}");
    }
}
