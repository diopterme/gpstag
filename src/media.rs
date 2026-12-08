//! 대상 파일 찾기와 분류.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const RAW_EXTS: [&str; 8] = ["arw", "cr2", "cr3", "dng", "nef", "raf", "orf", "rw2"];
const IMAGE_EXTS: [&str; 11] = [
    "jpg", "jpeg", "avif", "jxl", "png", "heic", "heif", "hif", "tif", "tiff", "webp",
];
const VIDEO_EXTS: [&str; 3] = ["mp4", "mov", "m4v"];

/// 종류마다 GPS를 쓰는 방식이 다르다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Raw,
    Image,
    Video,
}

pub fn classify(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    let ext = ext.as_str();
    if RAW_EXTS.contains(&ext) {
        Some(Kind::Raw)
    } else if IMAGE_EXTS.contains(&ext) {
        Some(Kind::Image)
    } else if VIDEO_EXTS.contains(&ext) {
        Some(Kind::Video)
    } else {
        None
    }
}

/// macOS 사진 앱의 보관함. 앱이 관리하는 원본이라 밖에서 바꾸면 안 된다.
fn is_photos_library(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("photoslibrary"))
}

/// 파일 또는 폴더에서 처리할 미디어를 경로순으로 돌려준다.
pub fn collect(target: &Path, recursive: bool) -> io::Result<Vec<(PathBuf, Kind)>> {
    // 링크를 거쳐 보관함을 가리켜도 막는다.
    if target.canonicalize()?.ancestors().any(is_photos_library) {
        return Err(io::Error::other(
            "사진 앱 보관함 안의 파일은 바꾸지 않습니다. 다른 폴더로 내보낸 뒤 쓰세요",
        ));
    }
    let with_kind = |path: PathBuf| classify(&path).map(|kind| (path, kind));
    if fs::metadata(target)?.is_file() {
        return Ok(with_kind(target.to_path_buf()).into_iter().collect());
    }
    let mut found = Vec::new();
    let mut pending = vec![target.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            // 숨김(.bak 포함)·AppleDouble(._), Synology 의 @eaDir·#recycle 은 사용자 사진이 아니다.
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(['.', '@', '#'])
            {
                continue;
            }
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                if recursive && !is_photos_library(&entry.path()) {
                    pending.push(entry.path());
                }
            } else if file_type.is_file() {
                found.extend(with_kind(entry.path()));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}
