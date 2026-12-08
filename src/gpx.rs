//! GPX 파일 읽기.
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, NaiveDateTime};
use roxmltree::{Document, Node};

use crate::track::{Point, Track};

pub fn read(path: &Path) -> Result<Track> {
    let context = || format!("GPX 파일 {}", path.display());
    let text = fs::read_to_string(path).with_context(context)?;
    Ok(Track::new(parse(&text).with_context(context)?))
}

/// 시각이 없는 점은 쓸 수 없어 건너뛴다.
pub fn parse(text: &str) -> Result<Vec<Point>> {
    let document = Document::parse(text.trim_start()).context("GPX 형식이 아닙니다")?;
    let points = document
        .descendants()
        .filter(|node| node.tag_name().name() == "trkpt")
        .filter_map(|node| child(node, "time").map(|time| point(node, time)))
        .collect::<Result<Vec<_>>>()?;
    if points.is_empty() {
        bail!("시각이 있는 위치 기록이 없습니다");
    }
    Ok(points)
}

fn point(node: Node, time: &str) -> Result<Point> {
    let number = |name| node.attribute(name)?.trim().parse().ok();
    let altitude = child(node, "ele").and_then(|ele| ele.parse().ok());
    let epoch = epoch(time).with_context(|| format!("시각이 잘못됐습니다: {time}"))?;
    number("lat")
        .zip(number("lon"))
        .and_then(|(lat, lon)| Point::new(epoch, lat, lon, altitude))
        .with_context(|| format!("{time} 기록의 좌표가 잘못됐습니다"))
}

fn child<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.children()
        .find(|child| child.tag_name().name() == name)?
        .text()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// GPX 시각은 규격상 UTC 다. 시간대 표시를 빠뜨린 파일도 UTC 로 읽는다.
fn epoch(time: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(time)
        .or_else(|_| DateTime::parse_from_str(time, "%Y-%m-%dT%H:%M:%S%.f%z"))
        .map(|t| t.timestamp())
        .or_else(|_| {
            NaiveDateTime::parse_from_str(time, "%Y-%m-%dT%H:%M:%S%.f")
                .map(|t| t.and_utc().timestamp())
        })
        .ok()
}
