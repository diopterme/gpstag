use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use chrono::FixedOffset;
use clap::{Args, Parser, Subcommand};
use gpstag::config::Dawarich;
use gpstag::dawarich::Client;
use gpstag::tag::{Options, Source, Status};
use gpstag::{capture, config, exiftool, gpx, media, tag};

/// 일부 파일만 실패했을 때.
const PARTIAL_FAILURE: u8 = 1;
/// 시작하지 못했거나 중간에 멈췄을 때. clap 의 사용법 오류와 같다.
const ABORTED: u8 = 2;

/// Dawarich 위치 기록이나 GPX 파일로 사진·영상에 GPS를 넣습니다.
#[derive(Parser)]
#[command(version, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    run: RunArgs,
}

#[derive(Subcommand)]
enum Command {
    /// 기본 설정을 바꿉니다
    Config {
        #[command(subcommand)]
        setting: Setting,
    },
}

#[derive(Subcommand)]
enum Setting {
    /// Dawarich 주소와 API 키를 물어보고 저장합니다
    Dawarich,
}

#[derive(Args)]
struct RunArgs {
    /// 파일 또는 폴더 (생략하면 현재 폴더)
    #[arg(default_value = ".")]
    target: PathBuf,
    /// 하위 폴더까지 처리
    #[arg(short, long)]
    recursive: bool,
    /// 쓰지 않고 미리보기
    #[arg(short = 'n', long)]
    dry_run: bool,
    /// Dawarich 대신 이 GPX 파일에서 위치를 찾기
    #[arg(long, value_name = "GPX")]
    track: Option<PathBuf>,
    /// 이미 GPS가 있어도 덮어쓰기 (RAW 자체에 든 GPS는 제외)
    #[arg(long)]
    overwrite: bool,
    /// 기존 XMP 사이드카를 고치기 전에 .bak 폴더에 백업 (이미지·영상은 제외)
    #[arg(long)]
    backup: bool,
    /// 앞뒤 위치 기록의 최대 간격(분)
    #[arg(long, value_name = "N", default_value_t = 60, value_parser = clap::value_parser!(i64).range(1..=1440))]
    max_gap_minutes: i64,
    /// 촬영시각의 시간대 강제 지정 (예: 9, -5, +05:30)
    #[arg(long, allow_hyphen_values = true, value_parser = parse_tz)]
    tz: Option<FixedOffset>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(Command::Config {
            setting: Setting::Dawarich,
        }) => set_dawarich().map(|()| true),
        None => run(&cli.run),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(PARTIAL_FAILURE),
        Err(e) => {
            eprintln!("오류: {e:#}");
            ExitCode::from(ABORTED)
        }
    }
}

fn parse_tz(text: &str) -> Result<FixedOffset, String> {
    capture::parse_offset(text).ok_or_else(|| "9, -5, +05:30 처럼 적어 주세요".into())
}

/// 연결을 확인한 뒤에만 저장한다.
fn set_dawarich() -> Result<()> {
    let path = config::default_path()?;
    let url = ask("Dawarich 주소: ")?;
    let prompt = "API 키 (화면에 보이지 않음): ";
    // 명령줄 옵션으로 받으면 셸 기록에 남는다.
    let api_key = if io::stdin().is_terminal() {
        rpassword::prompt_password(prompt).context("API 키를 읽을 수 없습니다")?
    } else {
        ask(prompt)?
    };
    let dawarich = Dawarich::new(&url, &api_key)?;
    Client::new(&dawarich).check()?;
    config::save(&path, &dawarich)?;
    println!("연결을 확인하고 저장했습니다: {}", path.display());
    Ok(())
}

fn ask(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer)
}

/// Ok(false) 는 일부 파일이 실패했다는 뜻이다.
fn run(args: &RunArgs) -> Result<bool> {
    let mut target = std::path::absolute(&args.target)?;
    // 링크에 쓰면 exiftool 이 링크를 새 파일로 바꾸고 원본은 그대로 둔다.
    if target.is_symlink() && target.is_file() {
        target = target.canonicalize()?;
    }
    let files =
        media::collect(&target, args.recursive).with_context(|| target.display().to_string())?;
    if files.is_empty() {
        println!("대상 파일이 없습니다: {}", target.display());
        return Ok(true);
    }
    exiftool::check()?;
    let source = source(args.track.as_deref())?;
    let options = Options {
        overwrite: args.overwrite,
        dry_run: args.dry_run,
        backup: args.backup,
        max_gap: args.max_gap_minutes * 60,
        tz: args.tz,
    };
    let root = if target.is_dir() {
        target.as_path()
    } else {
        target.parent().unwrap_or(&target)
    };

    eprintln!("{}개 파일의 정보를 읽는 중...", files.len());
    let mut totals = BTreeMap::new();
    let mut done = 0;
    tag::run(root, &files, &source, &options, |path, status, error| {
        done += 1;
        *totals.entry(status).or_insert(0) += 1;
        let name = path.strip_prefix(root).unwrap_or(path).display();
        // 출력이 끊겨도(gpstag | head) 남은 파일은 끝까지 처리한다.
        let _ = writeln!(
            io::stdout(),
            "[{done}/{}] {name}  {}",
            files.len(),
            status.code()
        );
        if let Some(error) = error {
            let _ = writeln!(io::stderr(), "  {error:#}");
        }
    })?;

    let suffix = if args.dry_run { " (미리보기)" } else { "" };
    let _ = writeln!(io::stdout(), "\n결과{suffix}");
    for (status, count) in &totals {
        let _ = writeln!(io::stdout(), "  {}: {count}", status.label());
    }
    Ok(!totals.keys().any(|status: &Status| status.is_failure()))
}

fn source(track: Option<&Path>) -> Result<Source> {
    if let Some(path) = track {
        return Ok(Source::Track(gpx::read(path)?));
    }
    let dawarich = config::load(&config::default_path()?)?.context(
        "위치를 가져올 곳이 없습니다.\n  \
         Dawarich를 쓰려면 한 번만 설정하세요: gpstag config dawarich\n  \
         GPX 파일을 쓰려면: gpstag --track 기록.gpx",
    )?;
    Ok(Source::Dawarich(Client::new(&dawarich)))
}
