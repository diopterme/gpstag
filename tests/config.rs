use std::fs;

use gpstag::config::{Dawarich, load, save};

#[test]
fn saves_and_loads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gpstag/config.toml");
    assert!(load(&path).unwrap().is_none());
    save(
        &path,
        &Dawarich::new(" https://example.com/ ", " secret\n").unwrap(),
    )
    .unwrap();
    let loaded = load(&path).unwrap().unwrap();
    assert_eq!(loaded.url, "https://example.com");
    assert_eq!(loaded.api_key, "secret");
}

#[cfg(unix)]
#[test]
fn only_owner_can_read_even_if_file_was_open_before() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    save(
        &path,
        &Dawarich::new("https://example.com", "secret").unwrap(),
    )
    .unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn rejects_bad_address_and_key() {
    for url in [
        "",
        "example.com",
        "ftp://example.com",
        "https://",
        "https://a b",
    ] {
        assert!(Dawarich::new(url, "secret").is_err(), "{url:?}");
    }
    for key in ["", "  ", "sec\nret", "비밀키"] {
        let error = Dawarich::new("https://example.com", key).err().unwrap();
        assert!(key.trim().is_empty() || !format!("{error:#}").contains(key));
    }
}

#[test]
fn broken_file_error_does_not_show_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    for text in [
        "[dawarich]\nurl = \"https://example.com\"\napi_key = \"s3cr3t",
        "[dawarich]\nurl = \"https://example.com\"\napi_key = s3cr3t\n",
        "[dawarich]\nurl = \"s3cr3t\"\napi_key = \"s3cr3t\"\n",
        "[dawarich]\ns3cr3t = 1\n",
    ] {
        fs::write(&path, text).unwrap();
        let error = format!("{:#}", load(&path).err().unwrap());
        assert!(!error.contains("s3cr3t"), "{error}");
        assert!(error.contains("gpstag config dawarich"), "{error}");
    }
}
