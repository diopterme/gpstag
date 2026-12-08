use gpstag::track::{Fix, Point, Track, windows};

const HOUR: i64 = 3600;
const MIN: i64 = 60;

fn pt(epoch: i64, lat: f64, lon: f64, alt: Option<f64>) -> Point {
    Point {
        epoch,
        fix: Fix { lat, lon, alt },
    }
}

fn pair(a: i64, b: i64) -> Track {
    Track::new(vec![pt(b, 20.0, 40.0, None), pt(a, 10.0, 20.0, None)])
}

fn lat(track: &Track, epoch: i64, gap: i64) -> Option<f64> {
    track.locate(epoch, gap).map(|f| f.lat)
}

#[test]
fn interpolates_between_two_points() {
    let fix = pair(0, 100).locate(25, HOUR).unwrap();
    assert!((fix.lat - 12.5).abs() < 1e-9);
    assert!((fix.lon - 25.0).abs() < 1e-9);
}

#[test]
fn exact_match_uses_that_point() {
    assert_eq!(lat(&pair(0, 100), 0, HOUR), Some(10.0));
    assert_eq!(lat(&pair(0, 100), 100, HOUR), Some(20.0));
}

#[test]
fn rejects_pair_farther_apart_than_gap() {
    assert_eq!(lat(&pair(0, HOUR), 1800, HOUR), Some(15.0));
    assert_eq!(lat(&pair(0, HOUR + 1), 1800, HOUR), None);
    assert_eq!(lat(&pair(0, 100 * MIN), 50 * MIN, HOUR), None);
}

#[test]
fn single_side_is_limited_to_30_minutes() {
    let track = pair(0, 10 * HOUR);
    assert_eq!(lat(&track, 30 * MIN, HOUR), Some(10.0));
    assert_eq!(lat(&track, 30 * MIN + 1, HOUR), None);
    assert_eq!(lat(&track, 10 * HOUR - 30 * MIN, HOUR), Some(20.0));
    assert_eq!(lat(&track, 10 * HOUR - 30 * MIN - 1, HOUR), None);
    // Python 버전에서 통과하던 경우: 앞 50분, 뒤 61분
    assert_eq!(lat(&pair(0, 111 * MIN), 50 * MIN, HOUR), None);
}

#[test]
fn small_gap_also_limits_single_side() {
    let track = pair(0, 10 * HOUR);
    assert_eq!(lat(&track, 10 * MIN, 10 * MIN), Some(10.0));
    assert_eq!(lat(&track, 10 * MIN + 1, 10 * MIN), None);
}

#[test]
fn empty_track_has_no_location() {
    assert_eq!(Track::new(vec![]).locate(0, HOUR), None);
}

#[test]
fn altitude_is_interpolated_or_taken_from_one_side() {
    let alt = |a, b| {
        Track::new(vec![pt(0, 10.0, 20.0, a), pt(100, 20.0, 40.0, b)])
            .locate(50, HOUR)
            .unwrap()
            .alt
    };
    assert_eq!(alt(Some(100.0), Some(200.0)), Some(150.0));
    assert_eq!(alt(Some(100.0), None), Some(100.0));
    assert_eq!(alt(None, Some(200.0)), Some(200.0));
    assert_eq!(alt(None, None), None);
}

#[test]
fn crosses_date_line_the_short_way() {
    let lon = |a, b, t| {
        Track::new(vec![pt(0, 0.0, a, None), pt(100, 0.0, b, None)])
            .locate(t, HOUR)
            .unwrap()
            .lon
    };
    assert!((lon(179.0, -179.0, 25) - 179.5).abs() < 1e-9);
    assert!((lon(179.0, -179.0, 75) + 179.5).abs() < 1e-9);
    assert!((lon(-179.0, 179.0, 75) - 179.5).abs() < 1e-9);
}

#[test]
fn groups_capture_times_into_windows() {
    assert_eq!(
        windows(&[72000, 0, 100, 7301], HOUR),
        [(-3600, 3700), (3701, 10901), (68400, 75600)]
    );
    assert_eq!(windows(&[0, 7200], HOUR), [(-3600, 10800)]);
    assert!(windows(&[], HOUR).is_empty());
}

#[test]
fn ignores_points_without_a_satellite_fix() {
    let track = Track::new(vec![
        pt(0, 10.0, 20.0, None),
        pt(50, 0.0, 0.0, None),
        pt(100, 20.0, 40.0, None),
    ]);
    assert_eq!(lat(&track, 50, HOUR), Some(15.0));
}
