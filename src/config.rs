//! 사용자 설정. ~/.config/gpstag/config.toml 에 저장한다.
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use ureq::http::Uri;

/// API 키가 로그에 섞이지 않게 Debug 를 두지 않는다.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dawarich {
    pub url: String,
    pub api_key: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config<T> {
    dawarich: Option<T>,
}

impl Dawarich {
    pub fn new(url: &str, api_key: &str) -> Result<Self> {
        let url = url.trim().trim_end_matches('/');
        let valid = url.parse::<Uri>().is_ok_and(|uri| {
            matches!(uri.scheme_str(), Some("http" | "https"))
                && uri.host().is_some_and(|host| !host.is_empty())
        });
        if !valid {
            bail!(
                "Dawarich 주소는 https://example.com 처럼 http:// 나 https:// 로 시작해야 합니다"
            );
        }
        let api_key = api_key.trim();
        if api_key.is_empty() || !api_key.bytes().all(|b| b.is_ascii_graphic()) {
            bail!("API 키가 비어 있거나 쓸 수 없는 글자가 들어 있습니다");
        }
        Ok(Self {
            url: url.into(),
            api_key: api_key.into(),
        })
    }
}

/// XDG_CONFIG_HOME 이 있으면 따르고, 없으면 ~/.config 를 쓴다.
pub fn default_path() -> Result<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
        .map(|dir| dir.join("gpstag").join("config.toml"))
        .context("홈 폴더를 찾을 수 없습니다")
}

/// 설정이 없으면 None.
pub fn load(path: &Path) -> Result<Option<Dawarich>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("설정 파일 {}", path.display())),
    };
    // toml 의 오류 메시지에는 파일 내용이 들어가 API 키가 보일 수 있어 쓰지 않는다.
    let broken = || {
        format!(
            "설정 파일 {} 의 내용이 잘못됐습니다. 다시 설정하세요: gpstag config dawarich",
            path.display()
        )
    };
    let config: Config<Dawarich> = toml::from_str(&text).ok().with_context(broken)?;
    config
        .dawarich
        .map(|d| Dawarich::new(&d.url, &d.api_key).ok().with_context(broken))
        .transpose()
}

pub fn save(path: &Path, dawarich: &Dawarich) -> Result<()> {
    let text = toml::to_string(&Config {
        dawarich: Some(dawarich),
    })?;
    write_private(path, &text)
        .with_context(|| format!("설정을 저장할 수 없습니다 {}", path.display()))
}

/// 키를 쓰기 전에 권한부터 좁힌다.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.write_all(text.as_bytes())
}
