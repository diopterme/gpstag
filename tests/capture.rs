use chrono::FixedOffset;
use gpstag::capture::{Record, parse_offset, photo_time, video_time};
use serde_json::json;

fn record(value: serde_json::Value) -> Record {
    value.as_object().unwrap().clone()
}

fn photo(value: serde_json::Value, tz: Option<&str>) -> Option<String> {
    let tz = tz.map(|t| parse_offset(t).unwrap());
    photo_time(&record(value), tz).map(|t| t.format("%F %T").to_string())
}

fn video(value: serde_json::Value, tz: Option<&str>) -> Option<String> {
    let tz = tz.map(|t| parse_offset(t).unwrap());
    video_time(&record(value), tz).map(|t| t.format("%F %T").to_string())
}

#[test]
fn parses_offsets() {
    let hm = |h: i32, m: i32| FixedOffset::east_opt(h * 3600 + m * 60);
    assert_eq!(parse_offset("9"), hm(9, 0));
    assert_eq!(parse_offset("-5"), hm(-5, 0));
    assert_eq!(parse_offset("+05:30"), hm(5, 30));
    assert_eq!(parse_offset("-03:30"), hm(-3, -30));
    assert_eq!(parse_offset("Z"), hm(0, 0));
    for bad in [
        "", "abc", "15", "+09:60", "540", "+", "   :  ", "9:", "+-9", "9:+5",
    ] {
        assert_eq!(parse_offset(bad), None, "{bad:?}");
    }
}

#[test]
fn offset_attached_to_the_capture_time_wins() {
    let rec = json!({
        "XMP-exif:DateTimeOriginal": "2023:09:02 10:36:05+09:00",
        "ExifIFD:OffsetTime": "+00:00",
    });
    assert_eq!(photo(rec, None).as_deref(), Some("2023-09-02 01:36:05"));
    let rec = json!({
        "ExifIFD:DateTimeOriginal": "2023:09:02 10:36:05",
        "ExifIFD:OffsetTimeOriginal": "+02:00",
        "XMP-xmp:CreateDate": "2023:09:02 10:36:05+09:00",
    });
    assert_eq!(photo(rec, None).as_deref(), Some("2023-09-02 08:36:05"));
}

#[test]
fn edit_time_offset_is_used_only_if_not_edited() {
    let rec = |modified: &str, key: &str, value: &str| {
        json!({
            "ExifIFD:DateTimeOriginal": "2023:09:02 10:36:05",
            "IFD0:ModifyDate": modified,
            key: value,
        })
    };
    let (same, edited) = ("2023:09:02 10:36:05", "2024:01:01 00:00:00");
    let used = Some("2023-09-02 01:36:05");
    assert_eq!(
        photo(rec(same, "ExifIFD:OffsetTime", "+09:00"), None).as_deref(),
        used
    );
    assert_eq!(
        photo(rec(edited, "ExifIFD:OffsetTime", "+09:00"), None),
        None
    );
    let xmp = |date: &str| rec(edited, "XMP-xmp:ModifyDate", &format!("{date}+09:00"));
    assert_eq!(photo(xmp(same), None).as_deref(), used);
    assert_eq!(photo(xmp(edited), None), None);
}

#[test]
fn photo_uses_inline_offset_and_z() {
    let rec = json!({"XMP-exif:DateTimeOriginal": "2011:06:24 18:07:23+09:00"});
    assert_eq!(photo(rec, None).as_deref(), Some("2011-06-24 09:07:23"));
    let rec = json!({"XMP-exif:DateTimeOriginal": "2023:09:02 10:36:05.25Z"});
    assert_eq!(photo(rec, None).as_deref(), Some("2023-09-02 10:36:05"));
    let rec = json!({
        "ExifIFD:DateTimeOriginal": "2023:09:02 10:36:05",
        "XMP-xmp:CreateDate": "2023:09:02 10:36:05+02:00",
    });
    assert_eq!(photo(rec, None).as_deref(), Some("2023-09-02 08:36:05"));
}

#[test]
fn blank_offset_tag_falls_through() {
    let rec = json!({
        "ExifIFD:DateTimeOriginal": "2023:09:02 10:36:05",
        "ExifIFD:OffsetTimeOriginal": "   :  ",
        "ExifIFD:OffsetTimeDigitized": "+02:00",
    });
    assert_eq!(photo(rec, None).as_deref(), Some("2023-09-02 08:36:05"));
}

#[test]
fn camera_time_zone_is_minutes() {
    let rec = |zone: i64, dst: i64| {
        json!({
            "ExifIFD:DateTimeOriginal": "2019:03:24 07:40:28",
            "Canon:TimeZone": zone,
            "Canon:DaylightSavings": dst,
        })
    };
    assert_eq!(
        photo(rec(540, 0), None).as_deref(),
        Some("2019-03-23 22:40:28")
    );
    assert_eq!(
        photo(rec(-210, 0), None).as_deref(),
        Some("2019-03-24 11:10:28")
    );
    // 서머타임이 TimeZone 에 포함되는지 확인하지 못했고, 0 은 설정하지 않은 값일 수 있다.
    assert_eq!(photo(rec(60, 60), None), None);
    assert_eq!(photo(rec(0, 0), None), None);
}

#[test]
fn tz_option_replaces_photo_offset() {
    let rec = json!({
        "ExifIFD:DateTimeOriginal": "2023:09:02 10:36:05",
        "ExifIFD:OffsetTimeOriginal": "+02:00",
    });
    assert_eq!(
        photo(rec, Some("9")).as_deref(),
        Some("2023-09-02 01:36:05")
    );
}

#[test]
fn photo_without_usable_time_is_none() {
    for rec in [
        json!({}),
        json!({"ExifIFD:DateTimeOriginal": "2023:09:02 10:36:05"}),
        json!({"ExifIFD:OffsetTimeOriginal": "+02:00"}),
        json!({"ExifIFD:DateTimeOriginal": "0000:00:00 00:00:00", "ExifIFD:OffsetTime": "+02:00"}),
        json!({"System:FileModifyDate": "2026:01:01 00:00:00+09:00"}),
        json!({"File:DateTimeOriginal": "2026:01:01 00:00:00+09:00"}),
    ] {
        assert_eq!(photo(rec.clone(), None), None, "{rec}");
    }
}

#[test]
fn video_creation_date_wins_even_with_tz() {
    let rec = json!({
        "QuickTime:CreateDate": "2020:01:01 00:00:00",
        "Keys:CreationDate": "2023:09:02 10:36:05+02:00",
    });
    assert_eq!(
        video(rec, Some("9")).as_deref(),
        Some("2023-09-02 08:36:05")
    );
}

#[test]
fn video_create_date_is_utc_unless_tz() {
    let rec = json!({"QuickTime:CreateDate": "2023:09:02 08:36:05"});
    assert_eq!(
        video(rec.clone(), None).as_deref(),
        Some("2023-09-02 08:36:05")
    );
    assert_eq!(
        video(rec, Some("2")).as_deref(),
        Some("2023-09-02 06:36:05")
    );
    let rec = json!({
        "Keys:CreationDate": "0000:00:00 00:00:00+02:00",
        "QuickTime:CreateDate": "2023:09:02 08:36:05",
    });
    assert_eq!(video(rec, None).as_deref(), Some("2023-09-02 08:36:05"));
}

#[test]
fn video_create_date_keeps_its_own_offset() {
    let rec = json!({
        "QuickTime:CreateDate": "0000:00:00 00:00:00",
        "XMP-xmp:CreateDate": "2025:04:28 09:00:00+09:00",
    });
    assert_eq!(
        video(rec, Some("2")).as_deref(),
        Some("2025-04-28 00:00:00")
    );
}

#[test]
fn video_without_usable_time_is_none() {
    assert_eq!(video(json!({}), None), None);
    assert_eq!(
        video(json!({"QuickTime:CreateDate": "0000:00:00 00:00:00"}), None),
        None
    );
}
