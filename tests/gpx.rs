use gpstag::gpx::parse;

fn gpx(points: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><gpx xmlns="http://www.topografix.com/GPX/1/1" version="1.1"><trk><trkseg>{points}</trkseg></trk></gpx>"#
    )
}

#[test]
fn reads_track_points() {
    let points = parse(&gpx(
        r#"<trkpt lat="37.5" lon="-127.1"><ele>-54.42</ele><time>2025-04-28T00:00:21Z</time></trkpt>
           <trkpt lat="37.6" lon="127.2"><time>2025-04-28T09:00:22.5+09:00</time></trkpt>"#,
    ))
    .unwrap();
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].epoch, 1745798421);
    assert_eq!(points[0].fix.lat, 37.5);
    assert_eq!(points[0].fix.lon, -127.1);
    assert_eq!(points[0].fix.alt, Some(-54.42));
    assert_eq!(points[1].epoch, 1745798422);
    assert_eq!(points[1].fix.alt, None);
}

#[test]
fn time_without_zone_is_utc() {
    let points = parse(&gpx(
        r#"<trkpt lat="1" lon="2"><time>2025-04-28T00:00:21</time></trkpt>"#,
    ))
    .unwrap();
    assert_eq!(points[0].epoch, 1745798421);
}

#[test]
fn zero_altitude_means_missing() {
    let points = parse(&gpx(
        r#"<trkpt lat="1" lon="2"><ele>0.0</ele><time>2025-04-28T00:00:21Z</time></trkpt>"#,
    ))
    .unwrap();
    assert_eq!(points[0].fix.alt, None);
}

#[test]
fn skips_points_without_time_but_needs_at_least_one() {
    let untimed = r#"<trkpt lat="1" lon="2"/>"#;
    let timed = r#"<trkpt lat="1" lon="2"><time>2025-04-28T00:00:21Z</time></trkpt>"#;
    assert_eq!(parse(&gpx(&format!("{untimed}{timed}"))).unwrap().len(), 1);
    let error = parse(&gpx(untimed)).unwrap_err().to_string();
    assert!(
        error.contains("시각이 있는 위치 기록이 없습니다"),
        "{error}"
    );
}

#[test]
fn rejects_broken_files() {
    assert!(parse("이건 GPX 가 아니다").is_err());
    let time = "<time>2025-04-28T00:00:21Z</time>";
    for attrs in [
        r#"lat="91" lon="2""#,
        r#"lat="1" lon="181""#,
        r#"lat="NaN" lon="2""#,
        r#"lat="1""#,
    ] {
        assert!(
            parse(&gpx(&format!("<trkpt {attrs}>{time}</trkpt>"))).is_err(),
            "{attrs}"
        );
    }
    assert!(parse(&gpx(r#"<trkpt lat="1" lon="2"><time>어제</time></trkpt>"#)).is_err());
}

#[test]
fn accepts_common_variations() {
    let body = gpx(r#"<trkpt lat="1" lon="2"><time> </time></trkpt>
           <trkpt lat="1" lon="2"><time>2025-04-28T09:00:21+0900</time></trkpt>"#);
    let points = parse(&format!("\n  {body}")).unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].epoch, 1745798421);
}

#[test]
fn explains_other_encodings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.gpx");
    std::fs::write(&path, b"<gpx><name>\xe9</name></gpx>").unwrap();
    let error = format!("{:#}", gpstag::gpx::read(&path).err().unwrap());
    assert!(error.contains("UTF-8"), "{error}");
}
