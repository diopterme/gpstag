mod common;

use std::fs;

use chrono::DateTime;
use common::{EPOCH, TAKEN, exiftool, photo, video};
use gpstag::capture::{photo_time, video_time};
use gpstag::exiftool::{has_gps, read, write};
use gpstag::media::Kind;
use gpstag::track::Fix;

const SOUTH_WEST: Fix = Fix {
    lat: -33.8688123,
    lon: -70.6693456,
    alt: Some(-54.42),
};
const LUZERN: Fix = Fix {
    lat: 47.0505123,
    lon: 8.3103456,
    alt: Some(438.25),
};

fn taken() -> DateTime<chrono::Utc> {
    DateTime::from_timestamp(EPOCH, 0).unwrap()
}

#[test]
fn reads_many_files_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let a = photo(dir.path(), "사진 1.jpg", &TAKEN);
    let b = video(dir.path(), "b.mp4", &[]);
    let missing = dir.path().join("none.jpg");
    let records = read(&[a.clone(), missing.clone(), b.clone()]).unwrap();
    assert_eq!(photo_time(records.get(&a).unwrap(), None), Some(taken()));
    assert_eq!(video_time(records.get(&b).unwrap(), None), Some(taken()));
    assert!(records.get(&missing).is_none());
}

#[cfg(unix)]
#[test]
fn file_name_with_line_break_is_not_passed_as_option() {
    let dir = tempfile::tempdir().unwrap();
    let odd = photo(dir.path(), "a\n-overwrite_original.jpg", &[]);
    let ok = photo(dir.path(), "b.jpg", &[]);
    let records = read(&[odd.clone(), ok.clone()]).unwrap();
    assert!(records.get(&odd).is_none());
    assert!(records.get(&ok).is_some());
    assert!(write(&odd, Kind::Image, LUZERN, taken()).is_err());
}

#[test]
fn image_gets_signed_position_and_altitude() {
    let dir = tempfile::tempdir().unwrap();
    // XMP 에 옛 좌표가 있으면 exiftool 이 함께 고친다. 부호가 맞아야 한다.
    let path = photo(
        dir.path(),
        "a.jpg",
        &["-XMP-exif:GPSLatitude=1", "-XMP-exif:GPSLongitude=2"],
    );
    write(&path, Kind::Image, SOUTH_WEST, taken()).unwrap();
    let get = |tag: &str| exiftool(&["-n", "-s3", tag], &path);
    assert_eq!(get("-GPS:GPSLatitude"), "33.8688123");
    assert_eq!(get("-GPS:GPSLatitudeRef"), "S");
    assert_eq!(get("-GPS:GPSLongitude"), "70.6693456");
    assert_eq!(get("-GPS:GPSLongitudeRef"), "W");
    assert_eq!(get("-GPS:GPSAltitude"), "54.42");
    assert_eq!(get("-GPS:GPSAltitudeRef"), "1");
    assert_eq!(get("-XMP-exif:GPSLatitude"), "-33.8688123");
}

#[test]
fn raw_sidecar_is_created_with_signed_position() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.xmp");
    write(&path, Kind::Raw, SOUTH_WEST, taken()).unwrap();
    let get = |tag: &str| exiftool(&["-n", "-s3", tag], &path);
    assert_eq!(get("-XMP-exif:GPSLatitude"), "-33.8688123");
    assert_eq!(get("-XMP-exif:GPSLongitude"), "-70.6693456");
    assert_eq!(get("-XMP-exif:GPSAltitude"), "54.42");
    assert_eq!(get("-XMP-exif:GPSAltitudeRef"), "1");
}

#[test]
fn video_gets_apple_keys_with_local_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = video(
        dir.path(),
        "a.mp4",
        &["-XMP-pdf:CreationDate=2020:01:01 00:00:00"],
    );
    write(&path, Kind::Video, LUZERN, taken()).unwrap();
    let get = |tag: &str| exiftool(&["-n", "-s3", tag], &path);
    assert_eq!(get("-Keys:GPSCoordinates"), "47.050512 8.310346 438.25");
    assert_eq!(get("-Keys:CreationDate"), "2025:04:28 02:00:00+02:00");
    assert_eq!(get("-XMP-pdf:CreationDate"), "");
    assert_eq!(get("-QuickTime:CreateDate"), "2025:04:28 00:00:00");
    let raw = fs::read(&path).unwrap();
    assert!(
        raw.windows(30)
            .any(|w| w == b"+47.050512+008.310346+438.250/")
    );
}

#[test]
fn video_below_sea_level_in_the_south_west() {
    let dir = tempfile::tempdir().unwrap();
    let path = video(dir.path(), "a.mov", &[]);
    write(&path, Kind::Video, SOUTH_WEST, taken()).unwrap();
    assert_eq!(
        exiftool(&["-n", "-s3", "-Keys:GPSCoordinates"], &path),
        "-33.868812 -70.669346 -54.42"
    );
}

#[test]
fn works_without_altitude() {
    let dir = tempfile::tempdir().unwrap();
    let fix = Fix {
        alt: None,
        ..LUZERN
    };
    write(&photo(dir.path(), "a.jpg", &[]), Kind::Image, fix, taken()).unwrap();
    write(&dir.path().join("a.xmp"), Kind::Raw, fix, taken()).unwrap();
    write(&video(dir.path(), "a.mp4", &[]), Kind::Video, fix, taken()).unwrap();
}

#[test]
fn reports_why_writing_failed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.jpg");
    fs::write(&path, "사진이 아님").unwrap();
    let error = format!(
        "{:#}",
        write(&path, Kind::Image, LUZERN, taken()).unwrap_err()
    );
    assert!(error.contains("Not a valid JPG"), "{error}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "사진이 아님");
}

#[test]
fn finds_existing_gps_in_any_place() {
    let dir = tempfile::tempdir().unwrap();
    let gps = |lat: &str, lon: &str| {
        [
            format!("-GPSLatitude={lat}"),
            format!("-GPSLongitude={lon}"),
        ]
        .join("\n")
    };
    let check = |path| {
        has_gps(
            read(std::slice::from_ref(&path))
                .unwrap()
                .get(&path)
                .unwrap(),
        )
    };
    let tagged =
        |name: &str, tags: String| photo(dir.path(), name, &tags.lines().collect::<Vec<_>>());
    assert!(!check(photo(dir.path(), "none.jpg", &[])));
    assert!(check(tagged("yes.jpg", gps("37.5", "127.1"))));
    assert!(!check(tagged("zero.jpg", gps("0", "0"))));
    assert!(check(tagged("equator.jpg", gps("0", "127.1"))));
    assert!(!check(video(dir.path(), "none.mp4", &[])));
    assert!(check(video(
        dir.path(),
        "keys.mp4",
        &["-Keys:GPSCoordinates=37.5,127.1"]
    )));
    assert!(check(video(
        dir.path(),
        "user.mp4",
        &["-UserData:GPSCoordinates=37.5,127.1"]
    )));
    assert!(!check(video(
        dir.path(),
        "zero.mp4",
        &["-UserData:GPSCoordinates=0,0"]
    )));
}

/// exiftool 은 자릿수가 많은 값을 JSON 문자열로 준다.
#[test]
fn handles_positions_near_zero_degrees() {
    let dir = tempfile::tempdir().unwrap();
    let tags = ["-GPSLatitude=0.00123333333", "-GPSLongitude=0.00123333333"];
    let path = photo(dir.path(), "a.jpg", &tags);
    let records = read(std::slice::from_ref(&path)).unwrap();
    assert!(has_gps(records.get(&path).unwrap()));
    let fix = Fix {
        lat: 0.00123333333333333,
        lon: -0.00456789123456789,
        alt: Some(0.00123333333333333),
    };
    write(&path, Kind::Image, fix, taken()).unwrap();
    write(&dir.path().join("a.xmp"), Kind::Raw, fix, taken()).unwrap();
    write(&video(dir.path(), "a.mp4", &[]), Kind::Video, fix, taken()).unwrap();
}

#[test]
fn old_position_does_not_remain_next_to_the_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let fix = Fix {
        alt: None,
        ..LUZERN
    };
    let high = Fix {
        alt: Some(3000.0),
        ..SOUTH_WEST
    };
    let image = photo(dir.path(), "a.jpg", &[]);
    let sidecar = dir.path().join("a.xmp");
    for (path, kind) in [(&image, Kind::Image), (&sidecar, Kind::Raw)] {
        write(path, kind, high, taken()).unwrap();
        write(path, kind, fix, taken()).unwrap();
        assert_eq!(
            exiftool(&["-s3", "-a", "-GPSAltitude", "-GPSAltitudeRef"], path),
            ""
        );
    }
    let movie = video(dir.path(), "a.mp4", &["-UserData:GPSCoordinates=1,2,3"]);
    write(&movie, Kind::Video, fix, taken()).unwrap();
    assert_eq!(exiftool(&["-s3", "-UserData:GPSCoordinates"], &movie), "");
}

#[test]
fn unreadable_file_has_no_record() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("a.jpg");
    fs::write(&empty, "").unwrap();
    assert!(
        read(std::slice::from_ref(&empty))
            .unwrap()
            .get(&empty)
            .is_none()
    );
}
