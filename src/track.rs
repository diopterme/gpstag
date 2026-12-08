//! 위치 기록에서 촬영시각의 위치를 구한다.

/// 앞뒤 중 한쪽 기록만 있을 때 그 위치를 그대로 쓰는 한도(초).
const SINGLE_SIDE_LIMIT: i64 = 30 * 60;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fix {
    pub lat: f64,
    pub lon: f64,
    /// 해수면 기준 미터.
    pub alt: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub epoch: i64,
    pub fix: Fix,
}

impl Point {
    /// 좌표가 범위를 벗어나면 None. 고도 0 은 값이 없는 것으로 본다.
    /// Dawarich 가 고도 없는 기록을 0 으로 저장하기 때문이다.
    pub fn new(epoch: i64, lat: f64, lon: f64, alt: Option<f64>) -> Option<Self> {
        let valid = (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
        let alt = alt.filter(|alt| alt.is_finite() && *alt != 0.0);
        valid.then_some(Self {
            epoch,
            fix: Fix { lat, lon, alt },
        })
    }
}

/// 시각순으로 정렬된 위치 기록.
pub struct Track(Vec<Point>);

impl Track {
    /// (0, 0)은 위성을 잡지 못한 기록이라 뺀다.
    pub fn new(mut points: Vec<Point>) -> Self {
        points.retain(|p| p.fix.lat != 0.0 || p.fix.lon != 0.0);
        points.sort_by_key(|p| p.epoch);
        Self(points)
    }

    /// 앞뒤 기록을 시간 비율로 보간한다. max_gap 은 앞뒤 기록의 최대 간격(초)이다.
    pub fn locate(&self, epoch: i64, max_gap: i64) -> Option<Fix> {
        let next = self.0.partition_point(|p| p.epoch <= epoch);
        let near = |p: &&Point| (p.epoch - epoch).abs() <= max_gap;
        let before = self.0[..next].last().filter(near);
        let after = self.0.get(next).filter(near);
        match (before, after) {
            (Some(before), _) if before.epoch == epoch => Some(before.fix),
            (Some(before), Some(after)) => {
                let total = after.epoch - before.epoch;
                let ratio = (epoch - before.epoch) as f64 / total as f64;
                (total <= max_gap).then(|| interpolate(before.fix, after.fix, ratio))
            }
            (Some(only), None) | (None, Some(only)) => {
                ((only.epoch - epoch).abs() <= SINGLE_SIDE_LIMIT).then_some(only.fix)
            }
            (None, None) => None,
        }
    }
}

fn interpolate(a: Fix, b: Fix, ratio: f64) -> Fix {
    let mix = |a: f64, b: f64| a * (1.0 - ratio) + b * ratio;
    // 날짜변경선을 넘으면 지구를 반대로 돌지 않게 360도를 더하거나 뺀다.
    let b_lon = match b.lon - a.lon {
        diff if diff > 180.0 => b.lon - 360.0,
        diff if diff < -180.0 => b.lon + 360.0,
        _ => b.lon,
    };
    let lon = match mix(a.lon, b_lon) {
        lon if lon > 180.0 => lon - 360.0,
        lon if lon < -180.0 => lon + 360.0,
        lon => lon,
    };
    let alt = match (a.alt, b.alt) {
        (Some(a), Some(b)) => Some(mix(a, b)),
        (a, b) => a.or(b),
    };
    Fix {
        lat: mix(a.lat, b.lat),
        lon,
        alt,
    }
}

/// 촬영시각들을 조회할 구간으로 묶는다. 이웃 간격이 max_gap 의 2배를 넘으면
/// 서로 쓰는 기록이 겹치지 않으므로 따로 받는다.
pub fn windows(epochs: &[i64], max_gap: i64) -> Vec<(i64, i64)> {
    let mut epochs = epochs.to_vec();
    epochs.sort_unstable();
    epochs
        .chunk_by(|a, b| b - a <= 2 * max_gap)
        .map(|group| (group[0] - max_gap, group[group.len() - 1] + max_gap))
        .collect()
}
