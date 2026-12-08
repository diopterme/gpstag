//! 파일마다 위치를 찾아 쓴다.
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Error, Result};
use chrono::{DateTime, FixedOffset, Local, Utc};

use crate::capture::{photo_time, video_time};
use crate::dawarich::Client;
use crate::exiftool::{self, Records};
use crate::media::Kind;
use crate::track::{Fix, Track};

/// 위치 기록을 가져올 곳.
pub enum Source {
    Dawarich(Client),
    Track(Track),
}

pub struct Options {
    pub overwrite: bool,
    pub dry_run: bool,
    pub backup: bool,
    /// 앞뒤 위치 기록의 최대 간격(초).
    pub max_gap: i64,
    pub tz: Option<FixedOffset>,
}

/// 선언 순서대로 결과를 출력한다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Write,
    WriteNew,
    WriteUpdate,
    SkipHasGps,
    SkipRawHasGps,
    SkipNoTime,
    SkipNoMatch,
    ReadFail,
    WriteFail,
}

impl Status {
    pub fn code(self) -> &'static str {
        match self {
            Self::Write => "WRITE",
            Self::WriteNew => "WRITE_NEW",
            Self::WriteUpdate => "WRITE_UPDATE",
            Self::SkipHasGps => "SKIP_HAS_GPS",
            Self::SkipRawHasGps => "SKIP_RAW_HAS_GPS",
            Self::SkipNoTime => "SKIP_NO_TIME",
            Self::SkipNoMatch => "SKIP_NO_MATCH",
            Self::ReadFail => "READ_FAIL",
            Self::WriteFail => "WRITE_FAIL",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Write => "기록함",
            Self::WriteNew => "사이드카 새로 만듦",
            Self::WriteUpdate => "기존 사이드카 갱신",
            Self::SkipHasGps => "이미 GPS 있음",
            Self::SkipRawHasGps => "RAW 자체에 GPS 있음",
            Self::SkipNoTime => "촬영시각이나 시간대 없음",
            Self::SkipNoMatch => "가까운 위치 기록 없음",
            Self::ReadFail => "읽기 실패",
            Self::WriteFail => "쓰기 실패",
        }
    }

    pub fn is_failure(self) -> bool {
        matches!(self, Self::ReadFail | Self::WriteFail)
    }
}

/// 파일을 순서대로 처리하고 하나가 끝날 때마다 report 를 부른다.
/// 위치 기록을 받지 못하면 아무것도 쓰기 전에 오류로 끝난다.
/// root 는 사이드카를 백업할 폴더이며 files 는 모두 그 아래에 있어야 한다.
pub fn run(
    root: &Path,
    files: &[(PathBuf, Kind)],
    source: &Source,
    options: &Options,
    mut report: impl FnMut(&Path, Status, Option<Error>),
) -> Result<()> {
    let sidecars = files
        .iter()
        .filter(|(_, kind)| *kind == Kind::Raw)
        .map(|(path, _)| path.with_extension("xmp"))
        .filter(|path| path.exists());
    let paths: Vec<PathBuf> = files
        .iter()
        .map(|(path, _)| path.clone())
        .chain(sidecars)
        .collect();
    let records = exiftool::read(&paths)?;
    let times: Vec<Result<DateTime<Utc>, Status>> = files
        .iter()
        .map(|(path, kind)| capture_time(path, *kind, &records, options))
        .collect();

    let fetched;
    let track = match source {
        Source::Track(track) => track,
        Source::Dawarich(client) => {
            let epochs: Vec<i64> = times.iter().flatten().map(DateTime::timestamp).collect();
            fetched = client.track(&epochs, options.max_gap)?;
            &fetched
        }
    };

    let backup_dir = root
        .join(".bak")
        .join(Local::now().format("%Y%m%d_%H%M%S").to_string());
    for ((path, kind), time) in files.iter().zip(times) {
        let located = time.and_then(|time| {
            track
                .locate(time.timestamp(), options.max_gap)
                .map(|fix| (time, fix))
                .ok_or(Status::SkipNoMatch)
        });
        match located {
            Err(status) => report(path, status, None),
            Ok((time, fix)) => {
                let backup = options.backup.then_some((root, backup_dir.as_path()));
                match write(path, *kind, fix, time, backup, options.dry_run) {
                    Ok(status) => report(path, status, None),
                    Err(e) => report(path, Status::WriteFail, Some(e)),
                }
            }
        }
    }
    Ok(())
}

/// 처리할 파일이면 촬영시각, 아니면 건너뛰는 이유.
fn capture_time(
    path: &Path,
    kind: Kind,
    records: &Records,
    options: &Options,
) -> Result<DateTime<Utc>, Status> {
    let record = records.get(path).ok_or(Status::ReadFail)?;
    let has_gps = exiftool::has_gps(record);
    if kind == Kind::Raw {
        // RAW 원본은 바꾸지 않으므로 overwrite 여도 카메라가 넣은 위치를 존중한다.
        if has_gps {
            return Err(Status::SkipRawHasGps);
        }
        let sidecar = records.get(&path.with_extension("xmp"));
        if !options.overwrite && sidecar.is_some_and(exiftool::has_gps) {
            return Err(Status::SkipHasGps);
        }
    } else if has_gps && !options.overwrite {
        return Err(Status::SkipHasGps);
    }
    match kind {
        Kind::Raw | Kind::Image => photo_time(record, options.tz),
        Kind::Video => video_time(record, options.tz),
    }
    .ok_or(Status::SkipNoTime)
}

fn write(
    path: &Path,
    kind: Kind,
    fix: Fix,
    time: DateTime<Utc>,
    backup: Option<(&Path, &Path)>,
    dry_run: bool,
) -> Result<Status> {
    let (target, status) = match kind {
        Kind::Raw => {
            let sidecar = path.with_extension("xmp");
            let status = if sidecar.exists() {
                Status::WriteUpdate
            } else {
                Status::WriteNew
            };
            (sidecar, status)
        }
        Kind::Image | Kind::Video => (path.to_path_buf(), Status::Write),
    };
    if dry_run {
        return Ok(status);
    }
    if let (Status::WriteUpdate, Some((root, backup_dir))) = (status, backup) {
        back_up(&target, root, backup_dir).context("사이드카를 백업하지 못했습니다")?;
    }
    exiftool::write(&target, kind, fix, time)?;
    Ok(status)
}

fn back_up(sidecar: &Path, root: &Path, backup_dir: &Path) -> Result<()> {
    let copy = backup_dir.join(sidecar.strip_prefix(root)?);
    // a.ARW 와 a.DNG 는 a.xmp 를 함께 쓴다. 고치기 전 내용을 지킨다.
    if copy.exists() {
        return Ok(());
    }
    if let Some(dir) = copy.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::copy(sidecar, &copy)?;
    Ok(())
}
