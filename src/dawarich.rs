//! Dawarich API. 1.9.2 에서 확인했다.
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, SecondsFormat};
use serde_json::Value;
use ureq::Agent;
use ureq::config::RedirectAuthHeaders;
use ureq::tls::{RootCerts, TlsConfig};

use crate::capture::number;
use crate::config::Dawarich;
use crate::track::{Point, Track, windows};

const TIMEOUT: Duration = Duration::from_secs(15);
const PER_PAGE: usize = 1000;
const MAX_BODY_BYTES: u64 = 100 * 1024 * 1024;

pub struct Client {
    agent: Agent,
    url: String,
    authorization: String,
}

impl Client {
    pub fn new(config: &Dawarich) -> Self {
        // 사설 인증서를 쓰는 서버도 되도록 OS 의 인증서 저장소를 따른다.
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .redirect_auth_headers(RedirectAuthHeaders::SameHost)
            .build()
            .new_agent();
        Self {
            agent,
            url: format!("{}/api/v1/points", config.url),
            authorization: format!("Bearer {}", config.api_key),
        }
    }

    /// 주소와 API 키를 확인한다. health 는 키가 틀려도 200 을 주므로 쓰지 않는다.
    pub fn check(&self) -> Result<()> {
        self.page(0, 1, 1).map(|_| ())
    }

    /// 촬영시각들의 위치를 구하는 데 필요한 기록을 모두 받는다.
    pub fn track(&self, epochs: &[i64], max_gap: i64) -> Result<Track> {
        let mut points = Vec::new();
        for (start, end) in windows(epochs, max_gap) {
            let mut page = 1;
            loop {
                let (found, total_pages) = self.page(start, end, page)?;
                points.extend(found);
                if page >= total_pages {
                    break;
                }
                page += 1;
            }
        }
        Ok(Track::new(points))
    }

    /// (기록, 전체 페이지 수). start 와 end 시각의 기록도 포함된다.
    fn page(&self, start: i64, end: i64, page: u32) -> Result<(Vec<Point>, u32)> {
        let url = format!(
            "{}?start_at={}&end_at={}&order=asc&per_page={PER_PAGE}&page={page}",
            self.url,
            iso(start)?,
            iso(end)?
        );
        let mut response = self
            .agent
            .get(url)
            .header("Authorization", &self.authorization)
            .call()
            .context("Dawarich에 연결할 수 없습니다")?;
        match response.status().as_u16() {
            200 => {}
            401 => {
                bail!("Dawarich API 키가 맞지 않습니다. 다시 설정하세요: gpstag config dawarich")
            }
            status => bail!("Dawarich 서버가 오류를 돌려줬습니다 (HTTP {status})"),
        }
        let total_pages = response
            .headers()
            .get("X-Total-Pages")
            .and_then(|value| value.to_str().ok()?.parse().ok());
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()
            .context("Dawarich 응답을 받다가 끊겼습니다")?;
        let records: Vec<Value> = serde_json::from_slice(&body)
            .ok()
            .context("Dawarich 응답이 아닙니다. 주소를 확인하세요")?;
        let points = records
            .iter()
            .map(point)
            .collect::<Option<_>>()
            .context("Dawarich 위치 기록의 형식이 예상과 다릅니다")?;
        // 나머지 페이지를 놓치면 먼 위치를 쓰게 된다.
        if total_pages.is_none() && records.len() >= PER_PAGE {
            bail!("Dawarich 응답에 전체 페이지 수(X-Total-Pages)가 없습니다");
        }
        Ok((points, total_pages.unwrap_or(1)))
    }
}

fn point(record: &Value) -> Option<Point> {
    let number = |name| number(&record[name]);
    Point::new(
        record["timestamp"].as_i64()?,
        number("latitude")?,
        number("longitude")?,
        number("altitude_decimal").or_else(|| number("altitude")),
    )
}

fn iso(epoch: i64) -> Result<String> {
    let time = DateTime::from_timestamp(epoch, 0).context("시각이 범위를 벗어났습니다")?;
    Ok(time.to_rfc3339_opts(SecondsFormat::Secs, true))
}
