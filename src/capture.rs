//! 메타데이터에서 촬영시각을 구한다.
use chrono::{DateTime, FixedOffset, NaiveDateTime, SubsecRound, Utc};
use serde_json::Value;

/// `exiftool -j -n -G1` 이 돌려주는 파일 하나의 "그룹:태그" 목록.
pub type Record = serde_json::Map<String, Value>;

const MAX_OFFSET_HOURS: i32 = 14;
/// 날짜 끝에 붙은 오프셋을 찾을 태그.
const CAPTURE_TAGS: [&str; 5] = [
    "SubSecDateTimeOriginal",
    "DateTimeOriginal",
    "SubSecCreateDate",
    "CreateDate",
    "DateTimeDigitized",
];
const MODIFY_TAGS: [&str; 2] = ["SubSecModifyDate", "ModifyDate"];

/// 숫자이거나 숫자로 된 문자열. exiftool 은 자릿수가 많은 값을, Dawarich 는 좌표를 문자열로 준다.
pub fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.parse().ok())
}

/// "+09:00", "9", "-5", "5:30", "Z"
pub fn parse_offset(text: &str) -> Option<FixedOffset> {
    if text == "Z" {
        return FixedOffset::east_opt(0);
    }
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let (hours, minutes) = digits.split_once(':').unwrap_or((digits, "0"));
    let number = |s: &str| {
        let valid = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        valid.then(|| s.parse::<i32>().ok()).flatten()
    };
    let (hours, minutes) = (number(hours)?, number(minutes)?);
    if hours > MAX_OFFSET_HOURS || minutes >= 60 {
        return None;
    }
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
}

/// RAW·이미지의 촬영시각. tz 를 주면 파일에 적힌 오프셋 대신 쓴다.
pub fn photo_time(record: &Record, tz: Option<FixedOffset>) -> Option<DateTime<Utc>> {
    let (time, offset) = values(record, "DateTimeOriginal").find_map(parse_date)?;
    to_utc(time, tz.or(offset).or_else(|| photo_offset(record, time))?)
}

/// 영상의 촬영시각. 오프셋이 붙은 값은 그대로 믿고, 없는 CreateDate 는 규격상 UTC 다.
/// CreateDate 에 지역 시각을 넣는 카메라는 tz 로 해석한다.
pub fn video_time(record: &Record, tz: Option<FixedOffset>) -> Option<DateTime<Utc>> {
    let creation = values(record, "CreationDate").find_map(|value| {
        let (time, offset) = parse_date(value)?;
        to_utc(time, offset?)
    });
    creation.or_else(|| {
        let (time, offset) = values(record, "CreateDate").find_map(parse_date)?;
        to_utc(time, offset.or(tz).or_else(|| FixedOffset::east_opt(0))?)
    })
}

/// OffsetTime 과 ModifyDate 의 오프셋은 편집한 곳의 것일 수 있다.
/// 수정 시각이 촬영시각과 같을 때, 즉 편집하지 않았을 때만 쓴다.
fn photo_offset(record: &Record, taken: NaiveDateTime) -> Option<FixedOffset> {
    let tagged = |tag| values(record, tag).find_map(|v| parse_offset(v.as_str()?.trim()));
    let dates = |tags: &'static [&str]| {
        tags.iter()
            .flat_map(|tag| values(record, tag))
            .filter_map(parse_date)
    };
    let is_taken = |time: NaiveDateTime| time.trunc_subsecs(0) == taken.trunc_subsecs(0);
    let is_unedited = record
        .get("IFD0:ModifyDate")
        .and_then(parse_date)
        .is_some_and(|(time, _)| is_taken(time));

    tagged("OffsetTimeOriginal")
        .or_else(|| tagged("OffsetTimeDigitized"))
        .or_else(|| tagged("OffsetTime").filter(|_| is_unedited))
        .or_else(|| camera_zone(record))
        .or_else(|| dates(&CAPTURE_TAGS).find_map(|(_, offset)| offset))
        .or_else(|| {
            dates(&MODIFY_TAGS)
                .filter(|(time, _)| is_taken(*time))
                .find_map(|(_, offset)| offset)
        })
}

/// Canon·Nikon 의 TimeZone. `-n` 에서는 분 단위 숫자다.
/// 0 은 설정하지 않은 값일 수 있고, 서머타임이 이 값에 포함되는지는 확인하지 못했다.
/// 틀린 위치를 넣지 않도록 둘 다 쓰지 않는다.
fn camera_zone(record: &Record) -> Option<FixedOffset> {
    if values(record, "DaylightSavings").any(|value| value.as_i64() != Some(0)) {
        return None;
    }
    values(record, "TimeZone").find_map(|value| {
        let minutes = value.as_i64().filter(|m| *m != 0)?;
        if minutes.abs() > i64::from(MAX_OFFSET_HOURS) * 60 {
            return None;
        }
        FixedOffset::east_opt(i32::try_from(minutes).ok()? * 60)
    })
}

/// 태그 이름이 같은 값들. System·File 그룹은 복사하거나 옮기면 바뀌므로 뺀다.
fn values<'a>(record: &'a Record, tag: &'a str) -> impl Iterator<Item = &'a Value> {
    record.iter().filter_map(move |(key, value)| {
        let (group, name) = key.split_once(':')?;
        (name == tag && !group.starts_with("System") && !group.starts_with("File")).then_some(value)
    })
}

/// "2011:06:24 18:07:23[.25][+09:00|Z]"
fn parse_date(value: &Value) -> Option<(NaiveDateTime, Option<FixedOffset>)> {
    let text = value.as_str()?.trim();
    // 날짜에는 + 와 - 가 없으므로 있으면 오프셋의 시작이다.
    let split = text.find(['+', '-', 'Z']).unwrap_or(text.len());
    let (date, offset) = text.split_at(split);
    let date = date.trim();
    let time = NaiveDateTime::parse_from_str(date, "%Y:%m:%d %H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(date, "%Y:%m:%d %H:%M"))
        .ok()?;
    Some((time, parse_offset(offset)))
}

fn to_utc(time: NaiveDateTime, offset: FixedOffset) -> Option<DateTime<Utc>> {
    Some(time.and_local_timezone(offset).single()?.to_utc())
}
