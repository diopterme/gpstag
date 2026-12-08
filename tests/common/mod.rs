use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

/// 요청마다 respond(요청 줄) 의 (상태, 추가 헤더, 본문)을 돌려주는 서버.
#[allow(dead_code)]
pub struct Server {
    pub url: String,
    pub requests: Arc<Mutex<Vec<String>>>,
}

#[allow(dead_code)]
pub fn serve(respond: impl Fn(&str) -> (u16, String, String) + Send + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let request: String = BufReader::new(&stream)
                .lines()
                .map(|line| line.unwrap())
                .take_while(|line| !line.is_empty())
                .map(|line| line + "\n")
                .collect();
            let (status, headers, body) = respond(request.lines().next().unwrap_or_default());
            seen.lock().unwrap().push(request);
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}",
                body.len()
            );
        }
    });
    Server { url, requests }
}

#[allow(dead_code)]
const JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
    0x00, 0x01, 0x00, 0x00, 0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, 0x37, 0xff,
    0xd9,
];

/// exiftool 을 실행하고 표준 출력을 돌려준다.
#[allow(dead_code)]
pub fn exiftool(args: &[&str], path: &Path) -> String {
    let output = Command::new("exiftool")
        .args(args)
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// 태그가 든 최소 JPEG. 이름이 a.ARW 면 RAW 대신 쓸 수 있다 (RAW 는 읽기만 한다).
#[allow(dead_code)]
pub fn photo(dir: &Path, name: &str, tags: &[&str]) -> PathBuf {
    let path = dir.join(name);
    // exiftool 은 내용과 확장자가 다르면 쓰지 않으므로 태그를 넣은 뒤 이름을 바꾼다.
    let jpeg = dir.join(format!("{}.tmp.jpg", name.len()));
    fs::write(&jpeg, JPEG).unwrap();
    if !tags.is_empty() {
        exiftool(&[&["-overwrite_original"], tags].concat(), &jpeg);
    }
    fs::rename(jpeg, &path).unwrap();
    path
}

/// CreateDate 가 2025-04-28 00:00:00 UTC 인 최소 MP4.
#[allow(dead_code)]
pub fn video(dir: &Path, name: &str, tags: &[&str]) -> PathBuf {
    const SECONDS_1904_TO_1970: u32 = 2_082_844_800;
    let path = dir.join(name);
    let atom =
        |name: &[u8], data: &[u8]| [&(data.len() as u32 + 8).to_be_bytes(), name, data].concat();
    let created = (SECONDS_1904_TO_1970 + EPOCH as u32).to_be_bytes();
    let header = [
        &[0; 4],
        &created[..],
        &created,
        &1000u32.to_be_bytes(),
        &[0; 4],
        &[0; 80],
    ]
    .concat();
    let bytes = [
        atom(b"ftyp", b"isom\0\0\0\0isom"),
        atom(b"moov", &atom(b"mvhd", &header)),
        atom(b"mdat", b"data"),
    ]
    .concat();
    fs::write(&path, bytes).unwrap();
    if !tags.is_empty() {
        exiftool(&[&["-overwrite_original"], tags].concat(), &path);
    }
    path
}

/// 2025-04-28 00:00:00 UTC
#[allow(dead_code)]
pub const EPOCH: i64 = 1_745_798_400;
/// EPOCH 과 같은 시각.
#[allow(dead_code)]
pub const TAKEN: [&str; 2] = [
    "-DateTimeOriginal=2025:04:28 09:00:00",
    "-OffsetTimeOriginal=+09:00",
];
