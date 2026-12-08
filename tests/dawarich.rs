mod common;

use common::serve;
use gpstag::config::Dawarich;
use gpstag::dawarich::Client;

const KEY: &str = "s3cr3t";

fn client(url: &str) -> Client {
    Client::new(&Dawarich::new(url, KEY).unwrap())
}

#[test]
fn reads_every_page_of_every_window() {
    let server = serve(|line| {
        let body = if line.contains("1970-01-02") {
            "[]"
        } else if line.contains("page=2") {
            r#"[{"latitude":"20","longitude":"40","timestamp":100,"accuracy":null,"altitude":42}]"#
        } else {
            r#"[{"latitude":"10","longitude":"20","timestamp":0,"altitude":0,"altitude_decimal":"10.5"}]"#
        };
        let pages = if line.contains("1970-01-02") { 1 } else { 2 };
        (200, format!("X-Total-Pages: {pages}\r\n"), body.into())
    });
    let track = client(&server.url).track(&[50, 50 + 86400], 3600).unwrap();
    let fix = track.locate(50, 3600).unwrap();
    assert!((fix.lat - 15.0).abs() < 1e-9);
    assert!((fix.alt.unwrap() - 26.25).abs() < 1e-9);

    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(
        requests[0].contains("start_at=1969-12-31T23:00:50Z"),
        "{}",
        requests[0]
    );
    assert!(requests[0].contains("end_at=1970-01-01T01:00:50Z"));
    assert!(requests[0].contains("order=asc&per_page=1000&page=1"));
    assert!(requests[1].contains("page=2"));
}

#[test]
fn key_goes_in_header_not_in_url() {
    let server = serve(|_| (200, String::new(), "[]".into()));
    client(&server.url).check().unwrap();
    let requests = server.requests.lock().unwrap();
    assert!(!requests[0].lines().next().unwrap().contains(KEY));
    assert!(
        requests[0]
            .to_lowercase()
            .contains(&format!("authorization: bearer {KEY}"))
    );
    assert!(requests[0].starts_with("GET /api/v1/points?"));
}

#[test]
fn zero_or_missing_altitude_is_none() {
    for altitude in [
        r#""altitude":0,"altitude_decimal":"0.0""#,
        r#""altitude":null"#,
    ] {
        let body = format!(r#"[{{"latitude":"1.5","longitude":"2","timestamp":0,{altitude}}}]"#);
        let server = serve(move |_| (200, String::new(), body.clone()));
        let fix = client(&server.url)
            .track(&[0], 60)
            .unwrap()
            .locate(0, 60)
            .unwrap();
        assert_eq!((fix.lat, fix.alt), (1.5, None));
    }
}

#[test]
fn explains_failures_without_the_key() {
    let cases = [
        (401, "", "API 키"),
        (502, "<html>Bad Gateway</html>", "502"),
        (200, "<html>login</html>", "주소"),
        (200, r#"[{"latitude":"1"}]"#, "형식"),
    ];
    for (status, body, expected) in cases {
        let server = serve(move |_| (status, String::new(), body.into()));
        let error = format!("{:#}", client(&server.url).check().unwrap_err());
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains(KEY), "{error}");
    }
    let error = format!("{:#}", client("http://127.0.0.1:1").check().unwrap_err());
    assert!(error.contains("연결할 수 없습니다"), "{error}");
}

#[test]
fn key_is_not_sent_to_another_host_on_redirect() {
    let other = serve(|_| (200, String::new(), "[]".into()));
    let target = other.url.replace("127.0.0.1", "localhost");
    let server = serve(move |_| (302, format!("Location: {target}/x\r\n"), String::new()));
    let _ = client(&server.url).check();
    for request in other.requests.lock().unwrap().iter() {
        assert!(!request.contains(KEY));
    }
}

#[test]
fn stops_if_page_count_is_missing_and_the_page_is_full() {
    let server = serve(|_| {
        let point = r#"{"latitude":"1","longitude":"2","timestamp":0}"#;
        (200, String::new(), format!("[{}]", [point; 1000].join(",")))
    });
    assert!(client(&server.url).track(&[0], 60).is_err());
}
