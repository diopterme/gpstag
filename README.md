<h1 align="center">gpstag</h1>

<p align="center">
  Dawarich 위치 기록이나 GPX 파일로 사진·영상에 GPS를 넣는 도구
</p>

<p align="center">
  <a href="https://github.com/diopterme/gpstag/releases/latest"><img src="https://img.shields.io/github/v/release/diopterme/gpstag" alt="최신 버전"></a>
  <a href="https://github.com/diopterme/gpstag/releases"><img src="https://img.shields.io/github/downloads/diopterme/gpstag/total" alt="내려받기 수"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/diopterme/gpstag" alt="라이선스: MIT"></a>
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey" alt="플랫폼: macOS | Linux | Windows">
</p>

```
10:10 위치 기록 ─────── 10:15에 찍은 사진 ─────── 10:20 위치 기록
                        └ 두 기록 사이의 위치를 계산해 넣음
```

카메라로 찍은 사진에는 위치가 없는 경우가 많습니다. gpstag는 촬영 시각 앞뒤의 이동 기록을 찾아 그 시각의 위치를 계산하고 파일에 넣습니다.

- 직접 운영하는 [Dawarich](https://dawarich.app) 서버나 GPX 파일을 씁니다. 사진은 밖으로 보내지 않습니다.
- RAW, 일반 사진, 영상을 한 번에 처리합니다. RAW 원본은 바꾸지 않습니다.
- 쓰기 전에 미리 볼 수 있고, 쓴 뒤에는 파일을 다시 읽어 확인합니다.

> [!WARNING]
> 일반 사진과 영상은 **백업 없이 원본 파일이 바뀝니다.** 처음에는 복사본으로 시험해 보세요.

## 목차

- [설치](#설치)
- [빠른 시작](#빠른-시작)
- [사용법](#사용법)
- [동작 방식](#동작-방식)
- [지원 파일](#지원-파일)
- [기여](#기여)
- [라이선스](#라이선스)

## 설치

### Homebrew (macOS, Linux)

[Homebrew](https://brew.sh)가 있으면 이 방법을 권장합니다. 파일을 읽고 쓰는 데 필요한 [ExifTool](https://exiftool.org)도 함께 설치됩니다.

```sh
brew install diopterme/tap/gpstag
```

### ExifTool

Homebrew로 gpstag를 설치하지 않는다면 ExifTool을 먼저 설치합니다.

| 운영체제 | 설치 |
|---|---|
| macOS | [exiftool.org](https://exiftool.org)의 macOS 패키지 |
| Debian, Ubuntu | `sudo apt install libimage-exiftool-perl` |
| Windows | [exiftool.org](https://exiftool.org)에서 받아 `exiftool.exe`로 이름을 바꾸고 `PATH`에 추가 |

### 직접 내려받기 (macOS, Linux)

아래에서 컴퓨터에 맞는 파일 이름을 고릅니다.

| 컴퓨터 | 파일 이름 |
|---|---|
| Mac (Apple Silicon) | `gpstag-macos-apple-silicon.tar.gz` |
| Mac (Intel) | `gpstag-macos-intel.tar.gz` |
| Linux (x64) | `gpstag-linux-x64.tar.gz` |
| Linux (ARM64) | `gpstag-linux-arm64.tar.gz` |

첫 줄의 파일 이름을 고른 것으로 바꿔 실행합니다.

```sh
curl -fL https://github.com/diopterme/gpstag/releases/latest/download/gpstag-macos-apple-silicon.tar.gz | tar xz gpstag
sudo mkdir -p /usr/local/bin
sudo mv gpstag /usr/local/bin/
```

브라우저로 받은 파일을 macOS가 막으면, 압축을 푼 폴더에서 `xattr -d com.apple.quarantine gpstag`를 한 번 실행합니다.

### 직접 내려받기 (Windows x64)

PowerShell에서 실행합니다.

```powershell
curl.exe -fLo gpstag.zip https://github.com/diopterme/gpstag/releases/latest/download/gpstag-windows-x64.zip
tar -xf gpstag.zip -C "$env:LOCALAPPDATA\Microsoft\WindowsApps" gpstag.exe
```

### 소스에서 설치

최신 안정 버전의 [Rust](https://rustup.rs)와 C 컴파일러가 필요합니다.

```sh
cargo install --locked --git https://github.com/diopterme/gpstag
```

### 업데이트와 삭제

| 설치 방법 | 업데이트 | 삭제 |
|---|---|---|
| Homebrew | `brew upgrade gpstag` | `brew uninstall gpstag` |
| 직접 내려받기 | 설치 명령을 다시 실행 | 설치한 `gpstag` 파일을 삭제 |
| 소스 | 설치 명령을 다시 실행 | `cargo uninstall gpstag` |

설정(`~/.config/gpstag`)은 남습니다. 필요 없으면 직접 지웁니다.

## 빠른 시작

Dawarich를 쓴다면 한 번만 연결합니다. 주소와 API 키를 물어보며, API 키는 Dawarich의 계정(Account) 화면에 있습니다.

```sh
gpstag config dawarich
```

`-n`을 붙여 미리 봅니다. 파일은 바뀌지 않습니다.

```console
$ gpstag 사진폴더 -n
6개 파일의 정보를 읽는 중...
[1/6] DSC_0005.ARW  WRITE_NEW
[2/6] IMG_0001.jpg  WRITE
[3/6] IMG_0002.jpg  SKIP_HAS_GPS
[4/6] IMG_0003.jpg  SKIP_NO_TIME
[5/6] IMG_0004.jpg  SKIP_NO_MATCH
[6/6] MOV_0006.mp4  WRITE

결과 (미리보기)
  기록함: 2
  사이드카 새로 만듦: 1
  이미 GPS 있음: 1
  촬영시각이나 시간대 없음: 1
  가까운 위치 기록 없음: 1
```

`-n`을 빼면 실제로 씁니다.

```sh
gpstag 사진폴더
```

Dawarich 대신 GPX 파일을 쓸 수도 있습니다. 이때는 설정이 필요 없습니다.

```sh
gpstag 사진폴더 --track 기록.gpx
```

## 사용법

### 옵션

폴더나 파일을 생략하면 현재 폴더를 처리합니다. 전체 도움말은 `gpstag --help`로 봅니다.

| 옵션 | 설명 | 예 |
|---|---|---|
| `-r`, `--recursive` | 하위 폴더까지 처리 | `gpstag 사진폴더 -r` |
| `-n`, `--dry-run` | 쓰지 않고 미리보기 | `gpstag 사진폴더 -n` |
| `--track <GPX>` | Dawarich 대신 이 GPX 파일만 사용 | `gpstag 사진폴더 --track 기록.gpx` |
| `--overwrite` | 이미 GPS가 있어도 덮어쓰기. RAW 자체에 든 GPS는 제외 | `gpstag 사진폴더 --overwrite` |
| `--backup` | 기존 XMP 파일을 고치기 전에 `.bak` 폴더에 백업. 사진과 영상은 제외 | `gpstag 사진폴더 --backup` |
| `--max-gap-minutes <N>` | 앞뒤 위치 기록의 최대 간격(분). 기본 60, 최대 1440 | `gpstag 사진폴더 --max-gap-minutes 120` |
| `--tz <TZ>` | 카메라 시계의 시간대 지정 | `gpstag IMG_0003.jpg --tz +05:30` |

이름이 `config`인 폴더는 `gpstag ./config`처럼 지정합니다.

### 결과

| 표시 | 뜻 |
|---|---|
| `WRITE` | 사진이나 영상에 위치를 씀 |
| `WRITE_NEW`, `WRITE_UPDATE` | RAW의 XMP 파일을 새로 만듦, 기존 XMP 파일을 고침 |
| `SKIP_HAS_GPS` | 이미 위치가 있음 |
| `SKIP_RAW_HAS_GPS` | RAW 자체에 위치가 있음 |
| `SKIP_NO_TIME` | 촬영 시각이나 시간대가 없음. 시간대만 없으면 `--tz`로 지정 |
| `SKIP_NO_MATCH` | 촬영 시각 근처에 위치 기록이 없음 |
| `READ_FAIL`, `WRITE_FAIL` | 파일을 읽지 못함, 쓰지 못함 |

종료 코드는 정상이면 `0`, 일부 파일을 읽거나 쓰지 못하면 `1`, 시작하지 못했거나 중단되면 `2`입니다.

### 시간대

- `--tz`에는 촬영한 나라가 아니라 **카메라 시계가 맞춰져 있던 곳**의 시간대를 넣습니다. 한국 시각이면 `9`입니다.
- `--tz`는 이미 시간대가 있는 사진에도 적용됩니다. 필요한 파일에만 쓰세요.
- 시간대가 없는 영상은 규격에 따라 UTC로 봅니다. 현지 시각을 저장하는 액션캠 영상은 처음부터 `--tz`를 지정하세요. 한 번 쓴 영상은 `--tz`로 바로잡을 수 없습니다.

## 동작 방식

- **위치 계산:** 앞뒤 기록의 간격이 60분 이내면 시간 비율로 그 사이의 위치를 계산합니다. 한쪽 기록만 있으면 30분 이내일 때만 그 위치를 씁니다.
- **RAW:** 원본 대신 같은 이름의 XMP 파일(`DSC_0005.ARW`는 `DSC_0005.xmp`)에 씁니다. 사진을 옮길 때 함께 옮기세요.
- **일반 사진:** 파일 안의 EXIF에 씁니다.
- **영상:** Apple 사진 앱이 읽는 자리에 위치와 촬영지 시각을 씁니다.
- **서버 오류:** 위치 기록을 받지 못하면 아무 파일도 바꾸지 않고 멈춥니다.
- **건너뛰는 폴더:** macOS 사진 앱 보관함과, 이름이 `.`, `@`, `#`로 시작하는 파일과 폴더는 처리하지 않습니다.
- **설정:** Dawarich 주소와 API 키는 `~/.config/gpstag/config.toml`에 암호화하지 않고 저장합니다. macOS와 Linux에서는 본인만 읽을 수 있습니다. `XDG_CONFIG_HOME`이 있으면 그 아래에 저장합니다.

자세한 동작은 [동작 명세](docs/spec.md)에 있습니다.

## 지원 파일

| 종류 | 확장자 |
|---|---|
| RAW | `arw` `cr2` `cr3` `dng` `nef` `raf` `orf` `rw2` |
| 사진 | `jpg` `jpeg` `heic` `heif` `hif` `png` `tif` `tiff` `webp` `avif` `jxl` |
| 영상 | `mp4` `mov` `m4v` |

## 기여

질문, 버그 신고, 제안은 [이슈](https://github.com/diopterme/gpstag/issues)에 남겨 주세요. 버그를 신고할 때는 운영체제, `gpstag --version`과 `exiftool -ver` 결과, 카메라 모델, 파일 확장자를 함께 적어 주세요. API 키와 공개하고 싶지 않은 위치는 지우고 올려 주세요.

풀 리퀘스트도 환영합니다. 보내기 전에 아래 검사를 통과하는지 확인해 주세요. 테스트에는 ExifTool이 필요합니다.

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 라이선스

[MIT](LICENSE) © 2026 diopterme

실행 파일에 들어가는 시간대 경계 자료는 [timezone-boundary-builder](https://github.com/evansiroky/timezone-boundary-builder)에서 만든 것으로, [ODbL](https://opendatacommons.org/licenses/odbl/1-0/)을 따릅니다. © [OpenStreetMap](https://www.openstreetmap.org/copyright) 기여자

---

<p align="center">
  <a href="https://www.diopter.me">diopter.me</a> 가 퇴근하고 만들었습니다<br>
  <a href="https://www.diopter.me">홈페이지</a> · <a href="https://www.youtube.com/@diopterme">YouTube</a> · <a href="https://www.instagram.com/diopter.me">Instagram</a>
</p>
