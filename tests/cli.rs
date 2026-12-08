mod common;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{EPOCH, TAKEN, exiftool, photo, serve, video};

const KEY: &str = "s3cr3t";
const GPX: &str = r#"<gpx version="1.1"><trk><trkseg>
<trkpt lat="10" lon="20"><time>2025-04-27T23:50:00Z</time></trkpt>
<trkpt lat="20" lon="40"><time>2025-04-28T00:10:00Z</time></trkpt>
</trkseg></trk></gpx>"#;

/// root/photos 를 처리 대상으로, root/config 를 설정 폴더로 쓴다.
struct Env(tempfile::TempDir);

impl Env {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("photos")).unwrap();
        fs::write(root.path().join("track.gpx"), GPX).unwrap();
        Self(root)
    }

    fn photos(&self) -> PathBuf {
        self.0.path().join("photos")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gpstag"));
        command
            .args(args)
            .current_dir(self.photos())
            .env("XDG_CONFIG_HOME", self.0.path().join("config"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn run(&self, args: &[&str], input: &str) -> (i32, String) {
        let mut child = self.command(args).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        finish(child.wait_with_output().unwrap())
    }

    fn with_track(&self, args: &[&str]) -> (i32, String) {
        self.run(&[&["--track", "../track.gpx"], args].concat(), "")
    }
}

fn finish(output: Output) -> (i32, String) {
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    (output.status.code().unwrap(), text.into_owned())
}

fn lat(path: &Path) -> String {
    exiftool(&["-n", "-s3", "-GPSLatitude"], path)
}

#[test]
fn tags_raw_image_and_video_from_gpx() {
    let env = Env::new();
    let raw = photo(&env.photos(), "a.ARW", &TAKEN);
    let image = photo(&env.photos(), "b.jpg", &TAKEN);
    let movie = video(&env.photos(), "c.mp4", &[]);
    let original = fs::read(&raw).unwrap();
    let (code, out) = env.with_track(&[]);
    assert_eq!(code, 0, "{out}");
    for path in [env.photos().join("a.xmp"), image, movie] {
        assert_eq!(lat(&path), "15", "{}", path.display());
    }
    assert_eq!(fs::read(&raw).unwrap(), original);
    for expected in ["a.ARW", "WRITE_NEW", "b.jpg", "WRITE"] {
        assert!(out.contains(expected), "{out}");
    }
    let (code, out) = env.with_track(&[]);
    assert_eq!(
        (code, out.matches(" SKIP_HAS_GPS").count()),
        (0, 3),
        "{out}"
    );
}

#[test]
fn dry_run_changes_nothing() {
    let env = Env::new();
    photo(&env.photos(), "a.ARW", &TAKEN);
    let image = photo(&env.photos(), "b.jpg", &TAKEN);
    let original = fs::read(&image).unwrap();
    let (code, out) = env.with_track(&["-n"]);
    assert_eq!(code, 0);
    assert!(out.contains("WRITE_NEW"), "{out}");
    assert_eq!(fs::read(&image).unwrap(), original);
    assert_eq!(fs::read_dir(env.photos()).unwrap().count(), 2);
}

#[test]
fn skips_with_reason() {
    let env = Env::new();
    let gps = ["-GPSLatitude=1", "-GPSLongitude=2"];
    photo(&env.photos(), "gps.ARW", &[&TAKEN[..], &gps].concat());
    photo(&env.photos(), "time.jpg", &[]);
    photo(
        &env.photos(),
        "far.jpg",
        &[
            "-DateTimeOriginal=2020:01:01 00:00:00",
            "-OffsetTimeOriginal=+09:00",
        ],
    );
    let (code, out) = env.with_track(&["--overwrite"]);
    assert_eq!(code, 0);
    for expected in ["SKIP_RAW_HAS_GPS", "SKIP_NO_TIME", "SKIP_NO_MATCH"] {
        assert!(out.contains(expected), "{out}");
    }
}

#[test]
fn backup_option_keeps_the_original_sidecar() {
    let env = Env::new();
    fs::create_dir(env.photos().join("sub")).unwrap();
    // 같은 사이드카를 쓰는 RAW 두 장. 백업에는 처음 내용이 남아야 한다.
    photo(&env.photos(), "sub/a.ARW", &TAKEN);
    photo(&env.photos(), "sub/a.DNG", &TAKEN);
    let sidecar = env.photos().join("sub/a.xmp");
    exiftool(
        &[
            "-XMP-exif:GPSLatitude=1",
            "-XMP-exif:GPSLongitude=2",
            "-XMP-dc:Title=kept",
        ],
        &sidecar,
    );
    let original = fs::read(&sidecar).unwrap();

    assert!(env.with_track(&["-r"]).1.contains("SKIP_HAS_GPS"));
    let (code, out) = env.with_track(&["-r", "--overwrite", "--backup"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("WRITE_UPDATE"), "{out}");
    assert_eq!(lat(&sidecar), "15");
    assert_eq!(exiftool(&["-s3", "-XMP-dc:Title"], &sidecar), "kept");
    let backup = fs::read_dir(env.photos().join(".bak"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(backup.path().join("sub/a.xmp")).unwrap(), original);
}

#[test]
fn single_file_without_backup_by_default() {
    let env = Env::new();
    photo(&env.photos(), "a.ARW", &TAKEN);
    let other = photo(&env.photos(), "b.jpg", &TAKEN);
    exiftool(&["-XMP-dc:Title=kept"], &env.photos().join("a.xmp"));
    let (code, out) = env.with_track(&["a.ARW"]);
    assert_eq!(code, 0, "{out}");
    assert!(!env.photos().join(".bak").exists());
    assert_eq!(lat(&other), "");
}

#[test]
fn write_failure_gives_exit_code_1_and_continues() {
    let env = Env::new();
    photo(&env.photos(), "a.ARW", &TAKEN);
    fs::write(env.photos().join("a.xmp"), "깨진 사이드카").unwrap();
    let image = photo(&env.photos(), "b.jpg", &TAKEN);
    let (code, out) = env.with_track(&[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("WRITE_FAIL"), "{out}");
    assert_eq!(lat(&image), "15");
}

#[test]
fn tz_and_gap_options() {
    let env = Env::new();
    let image = photo(
        &env.photos(),
        "a.jpg",
        &["-DateTimeOriginal=2025:04:27 20:30:00"],
    );
    assert!(env.with_track(&[]).1.contains("SKIP_NO_TIME"));
    assert!(
        env.with_track(&["--tz", "-03:30", "--max-gap-minutes", "19"])
            .1
            .contains("SKIP_NO_MATCH")
    );
    assert!(env.with_track(&["--tz", "-03:30"]).1.contains("WRITE"));
    assert_eq!(lat(&image), "15");
    assert_eq!(env.with_track(&["--tz", "99"]).0, 2);
    assert_eq!(env.with_track(&["--max-gap-minutes", "0"]).0, 2);
}

#[test]
fn first_setup_then_dawarich_is_the_default() {
    let env = Env::new();
    let image = photo(&env.photos(), "a.jpg", &TAKEN);
    let (code, out) = env.run(&[], "");
    assert_eq!(code, 2);
    assert!(
        out.contains("gpstag config dawarich") && out.contains("--track"),
        "{out}"
    );

    let server = serve(|_| {
        let body = format!(r#"[{{"latitude":"15","longitude":"30","timestamp":{EPOCH}}}]"#);
        (200, String::new(), body)
    });
    let (code, out) = env.run(&["config", "dawarich"], &format!("{}\n{KEY}\n", server.url));
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains(KEY), "{out}");
    let (code, out) = env.run(&[], "");
    assert_eq!(code, 0, "{out}");
    assert_eq!(lat(&image), "15");
}

#[test]
fn wrong_key_is_not_saved() {
    let env = Env::new();
    let server = serve(|_| (401, String::new(), String::new()));
    let (code, out) = env.run(&["config", "dawarich"], &format!("{}\n{KEY}\n", server.url));
    assert_eq!(code, 2);
    assert!(out.contains("API 키가 맞지 않습니다"), "{out}");
    assert!(!out.contains(KEY));
    assert!(!env.0.path().join("config").exists());
}

#[test]
fn server_error_stops_before_writing() {
    let env = Env::new();
    let image = photo(&env.photos(), "a.jpg", &TAKEN);
    let original = fs::read(&image).unwrap();
    let dir = env.0.path().join("config/gpstag");
    fs::create_dir_all(&dir).unwrap();
    let server = serve(|_| (502, String::new(), String::new()));
    fs::write(
        dir.join("config.toml"),
        format!(
            "[dawarich]\nurl = \"{}\"\napi_key = \"{KEY}\"\n",
            server.url
        ),
    )
    .unwrap();
    let (code, out) = env.run(&[], "");
    assert_eq!(code, 2);
    assert!(out.contains("502") && !out.contains(KEY), "{out}");
    assert_eq!(fs::read(&image).unwrap(), original);
}

#[test]
fn explains_missing_things() {
    let env = Env::new();
    let (code, out) = env.with_track(&[]);
    assert_eq!(code, 0);
    assert!(out.contains("대상 파일이 없습니다"), "{out}");
    assert_eq!(env.with_track(&["없는폴더"]).0, 2);

    photo(&env.photos(), "a.jpg", &TAKEN);
    assert_eq!(env.run(&["--track", "none.gpx"], "").0, 2);
    let output = env
        .command(&["--track", "../track.gpx"])
        .env("PATH", "")
        .output()
        .unwrap();
    let (code, out) = finish(output);
    assert_eq!(code, 2);
    assert!(out.contains("exiftool") && out.contains("설치"), "{out}");
}

#[cfg(unix)]
#[test]
fn symbolic_link_target_writes_to_the_original() {
    let env = Env::new();
    let original = video(env.0.path(), "original.mp4", &[]);
    let link = env.photos().join("link.mp4");
    std::os::unix::fs::symlink(&original, &link).unwrap();
    assert_eq!(env.with_track(&["link.mp4"]).0, 0);
    assert!(link.is_symlink());
    assert_eq!(lat(&original), "15");
}

#[cfg(unix)]
#[test]
fn keeps_going_when_output_is_closed() {
    let env = Env::new();
    let images = ["a.jpg", "b.jpg"].map(|name| photo(&env.photos(), name, &TAKEN));
    let mut child = env.command(&["--track", "../track.gpx"]).spawn().unwrap();
    drop(child.stdout.take());
    assert_eq!(child.wait().unwrap().code(), Some(0));
    for image in images {
        assert_eq!(lat(&image), "15");
    }
}
