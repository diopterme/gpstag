//! exiftool 로 메타데이터를 읽고 쓴다.
//!
//! 쓰는 방식은 종류마다 다르며 섞으면 안 된다.
//! - RAW: XMP 사이드카에 부호 있는 좌표
//! - 이미지: EXIF 에 절대값과 N/S/E/W
//! - 영상: Apple 의 Keys 에 ISO 6709 문자열
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::LazyLock;
use std::thread;

use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serde_json::Value;
use tzf_rs::DefaultFinder;

use crate::capture::{Record, number};
use crate::media::Kind;
use crate::track::Fix;

/// 쓴 값을 다시 읽었을 때 허용하는 차이. 좌표는 도(약 1m), 고도는 미터.
const POSITION_TOLERANCE: f64 = 1e-5;
const ALTITUDE_TOLERANCE: f64 = 0.1;

const READ_ARGS: [&str; 13] = [
    "-j",
    "-n",
    "-G1",
    "-time:all",
    "-OffsetTimeOriginal",
    "-OffsetTimeDigitized",
    "-OffsetTime",
    "-TimeZone",
    "-DaylightSavings",
    "-GPSLatitude",
    "-GPSLongitude",
    "-Keys:CreationDate",
    "-Error",
];

static TIME_ZONES: LazyLock<DefaultFinder> = LazyLock::new(DefaultFinder::new);

/// 파일별 메타데이터.
pub struct Records(HashMap<String, Record>);

impl Records {
    /// 읽지 못한 파일은 None.
    pub fn get(&self, path: &Path) -> Option<&Record> {
        self.0.get(&source_file(path))
    }
}

/// exiftool 이 설치돼 있는지 확인한다.
pub fn check() -> Result<()> {
    let output = run(&["-ver"], None)?;
    ensure!(
        output.status.success(),
        "exiftool을 실행할 수 없습니다: {}",
        message(&output)
    );
    Ok(())
}

/// 모든 파일을 한 번에 읽는다. 파일마다 실행하면 NAS 에서 몇 배 느리다.
pub fn read(paths: &[PathBuf]) -> Result<Records> {
    let mut records = HashMap::new();
    for record in read_json(&READ_ARGS, paths)? {
        // 열 수 없거나 깨진 파일도 이름과 오류만 든 기록이 온다.
        if record.contains_key("ExifTool:Error") {
            continue;
        }
        if let Some(Value::String(source)) = record.get("SourceFile") {
            records.insert(source.clone(), record);
        }
    }
    Ok(Records(records))
}

/// 위치가 어디에든 있으면 참. (0, 0)은 위치를 못 잡은 것으로 본다.
/// 영상의 좌표도 exiftool 이 GPSLatitude·GPSLongitude 로 풀어 준다.
pub fn has_gps(record: &Record) -> bool {
    let numbers = |tag: &str| -> Vec<f64> {
        record
            .iter()
            .filter(|(key, _)| key.rsplit(':').next() == Some(tag))
            .filter_map(|(_, value)| number(value))
            .collect()
    };
    let (lats, lons) = (numbers("GPSLatitude"), numbers("GPSLongitude"));
    !lats.is_empty() && !lons.is_empty() && lats.iter().chain(&lons).any(|n| *n != 0.0)
}

/// 위치를 쓰고 다시 읽어 확인한다. RAW 는 사이드카 경로를 받으며 없으면 만든다.
/// time 은 촬영시각이며 영상에만 쓴다.
pub fn write(path: &Path, kind: Kind, fix: Fix, time: DateTime<Utc>) -> Result<()> {
    let created = match kind {
        Kind::Video => local_time(fix, time),
        Kind::Raw | Kind::Image => None,
    };
    let args = match kind {
        Kind::Raw => raw_args(fix),
        Kind::Image => image_args(fix),
        Kind::Video => video_args(fix, created.as_deref()),
    };
    let output = run(&args, Some(&[path.to_path_buf()]))?;
    ensure!(output.status.success(), "{}", message(&output));
    verify(path, kind, fix, created.as_deref())
}

fn raw_args(fix: Fix) -> Vec<String> {
    [
        vec![
            "-overwrite_original".into(),
            format!("-XMP-exif:GPSLatitude={}", fix.lat),
            format!("-XMP-exif:GPSLongitude={}", fix.lon),
        ],
        altitude_args("XMP-exif:", fix.alt),
    ]
    .concat()
}

/// SMB·NAS 에서는 임시 파일의 이름을 바꾸지 못해 원본에 직접 덮어쓴다.
/// 부호 있는 값을 주면 exiftool 이 EXIF 에는 절대값과 N/S/E/W 로 나눠 쓴다.
/// 절대값을 주면 이미 있던 XMP 좌표도 절대값으로 바뀌어 남반구·서반구가 틀린다.
fn image_args(fix: Fix) -> Vec<String> {
    [
        vec![
            "-overwrite_original_in_place".into(),
            format!("-GPSLatitude={}", fix.lat),
            format!("-GPSLatitudeRef={}", fix.lat),
            format!("-GPSLongitude={}", fix.lon),
            format!("-GPSLongitudeRef={}", fix.lon),
        ],
        altitude_args("", fix.alt),
    ]
    .concat()
}

/// `#` 을 빼면 exiftool 이 1 을 양수로 해석해 "해수면 위"로 쓴다.
/// 고도가 없으면 옛 위치의 고도가 새 좌표와 섞이지 않게 지운다.
fn altitude_args(group: &str, alt: Option<f64>) -> Vec<String> {
    let (value, below) = match alt {
        Some(alt) => (alt.abs().to_string(), u8::from(alt < 0.0).to_string()),
        None => (String::new(), String::new()),
    };
    vec![
        format!("-{group}GPSAltitude={value}"),
        format!("-{group}GPSAltitudeRef#={below}"),
    ]
}

/// `Keys:` 를 빼면 XMP-pdf 에 들어가 Photos.app 이 읽지 못한다.
fn video_args(fix: Fix, created: Option<&str>) -> Vec<String> {
    let altitude = fix
        .alt
        .map_or_else(String::new, |alt| format!("{alt:+08.3}"));
    let mut args = vec![
        "-overwrite_original".into(),
        "-api".into(),
        "QuickTimeUTC=1".into(),
        // 다른 자리에 남은 옛 위치를 읽는 앱이 있어 지운다.
        "-UserData:GPSCoordinates=".into(),
        "-ItemList:GPSCoordinates=".into(),
        format!(
            "-Keys:GPSCoordinates={:+010.6}{:+011.6}{altitude}/",
            fix.lat, fix.lon
        ),
    ];
    if let Some(created) = created {
        args.push(format!("-Keys:CreationDate={created}"));
        // 예전에 잘못 들어간 값을 지운다.
        args.push("-XMP-pdf:CreationDate=".into());
    }
    args
}

/// 촬영지의 시각. 서머타임을 반영한다. 시간대를 못 찾으면 None.
fn local_time(fix: Fix, time: DateTime<Utc>) -> Option<String> {
    let zone: Tz = TIME_ZONES.get_tz_name(fix.lon, fix.lat).parse().ok()?;
    let local = time.with_timezone(&zone);
    Some(local.format("%Y:%m:%d %H:%M:%S%:z").to_string())
}

fn verify(path: &Path, kind: Kind, fix: Fix, created: Option<&str>) -> Result<()> {
    let tags: &[&str] = match kind {
        Kind::Raw => &["-j", "-n", "-XMP-exif:GPS*"],
        Kind::Image => &["-j", "-n", "-GPS:GPS*"],
        Kind::Video => &["-j", "-n", "-Keys:GPSCoordinates", "-Keys:CreationDate"],
    };
    let records = read_json(tags, &[path.to_path_buf()])?;
    let record = records.first().context("쓴 뒤 다시 읽지 못했습니다")?;
    let found = match kind {
        Kind::Raw | Kind::Image => tagged_fix(record),
        Kind::Video => keys_fix(record),
    };
    let found = found.context("쓴 뒤 다시 읽었지만 위치가 없습니다")?;
    let close = |a: f64, b: f64, tolerance: f64| (a - b).abs() < tolerance;
    let same_altitude = fix.alt.is_none_or(|alt| {
        found
            .alt
            .is_some_and(|found| close(found, alt, ALTITUDE_TOLERANCE))
    });
    if !close(found.lat, fix.lat, POSITION_TOLERANCE)
        || !close(found.lon, fix.lon, POSITION_TOLERANCE)
        || !same_altitude
    {
        bail!("쓴 뒤 다시 읽은 위치가 다릅니다");
    }
    if created.is_some() && record.get("CreationDate").and_then(Value::as_str) != created {
        bail!("쓴 뒤 다시 읽은 촬영시각이 다릅니다");
    }
    Ok(())
}

/// EXIF 는 절대값과 Ref, XMP 는 부호 있는 좌표다. 고도는 둘 다 절대값과 Ref 다.
fn tagged_fix(record: &Record) -> Option<Fix> {
    let signed = |tag: &str, negative: &str| {
        let value = number(record.get(tag)?)?;
        let reference = record.get(&format!("{tag}Ref")).and_then(Value::as_str);
        Some(if reference == Some(negative) {
            -value
        } else {
            value
        })
    };
    let below = record.get("GPSAltitudeRef").and_then(number) == Some(1.0);
    let alt = record.get("GPSAltitude").and_then(number);
    Some(Fix {
        lat: signed("GPSLatitude", "S")?,
        lon: signed("GPSLongitude", "W")?,
        alt: alt.map(|alt| if below { -alt } else { alt }),
    })
}

/// "47.050512 8.310346 438.25"
fn keys_fix(record: &Record) -> Option<Fix> {
    let mut numbers = record
        .get("GPSCoordinates")?
        .as_str()?
        .split(' ')
        .map(|n| n.parse().ok());
    Some(Fix {
        lat: numbers.next()??,
        lon: numbers.next()??,
        alt: numbers.next().flatten(),
    })
}

fn read_json(args: &[&str], paths: &[PathBuf]) -> Result<Vec<Record>> {
    // 인수를 줄 단위로 넘기므로 이름에 줄바꿈이 있으면 옵션으로 읽힐 수 있다.
    let safe: Vec<PathBuf> = paths
        .iter()
        .filter(|p| !has_line_break(p))
        .cloned()
        .collect();
    if safe.is_empty() {
        return Ok(Vec::new());
    }
    let output = run(args, Some(&safe))?;
    if output.stdout.trim_ascii().is_empty() {
        // 읽을 수 있는 파일이 하나도 없다. 실행 자체가 실패했는지는 check 가 먼저 확인한다.
        return Ok(Vec::new());
    }
    serde_json::from_slice(&output.stdout).context("exiftool 결과를 해석할 수 없습니다")
}

/// 인수를 표준 입력으로 넘긴다. 명령줄로 넘기면 파일이 많을 때 길이 한도를 넘는다.
fn run<S: AsRef<str>>(args: &[S], paths: Option<&[PathBuf]>) -> Result<Output> {
    let mut input = Vec::new();
    // Windows 의 exiftool 은 이 옵션이 있어야 한글 파일 이름을 읽는다.
    if cfg!(windows) {
        input.extend_from_slice(b"-charset\nfilename=utf8\n");
    }
    for arg in args {
        input.extend_from_slice(arg.as_ref().as_bytes());
        input.push(b'\n');
    }
    for path in paths.unwrap_or_default() {
        ensure!(!has_line_break(path), "파일 이름에 줄바꿈이 있습니다");
        input.extend_from_slice(path.as_os_str().as_encoded_bytes());
        input.push(b'\n');
    }

    let mut child = Command::new("exiftool")
        .args(["-@", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => anyhow::anyhow!(INSTALL_GUIDE),
            _ => anyhow::Error::new(e).context("exiftool을 실행할 수 없습니다"),
        })?;
    let mut stdin = child
        .stdin
        .take()
        .context("exiftool 입력을 열 수 없습니다")?;
    // 입력과 출력이 모두 길면 서로 기다리다 멈출 수 있어 따로 쓴다.
    let writer = thread::spawn(move || stdin.write_all(&input));
    let output = child.wait_with_output()?;
    match writer.join() {
        Ok(result) => result.context("exiftool에 파일 목록을 넘기지 못했습니다")?,
        Err(_) => bail!("exiftool에 파일 목록을 넘기지 못했습니다"),
    }
    Ok(output)
}

const INSTALL_GUIDE: &str = if cfg!(target_os = "macos") {
    "exiftool이 없습니다. 설치: brew install exiftool"
} else if cfg!(windows) {
    "exiftool이 없습니다. https://exiftool.org 에서 설치하고 PATH에 추가하세요"
} else {
    "exiftool이 없습니다. 패키지 관리자로 설치하세요 (Debian·Ubuntu: sudo apt install libimage-exiftool-perl)"
};

fn message(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr);
    text.lines()
        .find(|line| line.starts_with("Error"))
        .or_else(|| text.lines().next())
        .unwrap_or("exiftool이 이유 없이 실패했습니다")
        .to_owned()
}

fn has_line_break(path: &Path) -> bool {
    path.as_os_str()
        .as_encoded_bytes()
        .iter()
        .any(|b| matches!(b, b'\n' | b'\r'))
}

/// exiftool 이 돌려주는 SourceFile 과 같은 모양. Windows 에서도 `/` 를 쓴다.
fn source_file(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}
