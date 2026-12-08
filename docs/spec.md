# gpstag 동작 명세

`gpstag`의 현재 동작이다.

## 1. 처리 순서

1. 대상 파일을 찾고 확장자로 분류한다
2. `exiftool`이 있는지, 위치를 가져올 곳(`--track` 파일 또는 Dawarich 설정)이 있는지 확인한다
3. `exiftool` 1회로 모든 파일과 RAW 사이드카를 읽는다
4. 건너뛸 파일을 빼고 남은 촬영시각의 위치 기록을 한꺼번에 받는다. 실패하면 **아무것도 쓰기 전에** 중단
5. 파일마다 보간, 쓰기, 재읽기 검증
6. 상태별 개수를 출력한다

사이드카를 3번에서 함께 읽는 이유: 파일마다 `exiftool`을 띄우면 NAS에서 288개를 건너뛰기만 해도 85초가 걸렸다. 묶어서 22초로 줄었다.

## 2. CLI

```
gpstag [대상]             # 폴더 또는 파일 1개. 생략하면 현재 폴더
gpstag config dawarich    # 처음 한 번. 주소와 API 키를 물어보고 저장
```

| 옵션 | 기본 | 의미 |
|---|---|---|
| `-r`, `--recursive` | 꺼짐 | 하위 폴더 포함 |
| `-n`, `--dry-run` | 꺼짐 | 쓰지 않고 미리보기. Dawarich 조회는 한다 |
| `--track <GPX>` | 없음 | Dawarich 대신 이 GPX 파일만 사용 |
| `--overwrite` | 꺼짐 | 이미 GPS가 있어도 덮어쓰기. RAW 내장 GPS는 예외 |
| `--backup` | 꺼짐 | 기존 XMP 사이드카를 고치기 전에 백업. 이미지·영상은 백업하지 않는다 |
| `--max-gap-minutes N` | 60 | 앞뒤 위치 기록의 최대 간격. 1~1440 |
| `--tz` | 없음 | 시간대 강제 지정: `9`, `-5`, `+05:30` |

| 종료 코드 | 뜻 |
|---|---|
| 0 | 정상. 건너뛴 파일만 있거나 대상이 없어도 0 |
| 1 | 읽거나 쓰지 못한 파일이 있음 |
| 2 | 시작하지 못했거나 중단함 (경로·`exiftool`·설정 없음, 서버 오류, 잘못된 옵션) |

### 처음 설정

- 주소와 API 키를 `points` 조회로 확인한 뒤에만 `~/.config/gpstag/config.toml`에 저장한다 (`XDG_CONFIG_HOME` 우선, 권한 600)
- 터미널에서는 키가 화면에 보이지 않는다. 터미널이 아니면 표준 입력에서 주소, 키 순서로 한 줄씩 읽는다
- 설정 없이 `--track`도 안 주면 두 방법을 안내하고 끝난다

## 3. 대상 파일

확장자는 대소문자를 가리지 않는다.

| 분류 | 확장자 |
|---|---|
| RAW | `arw cr2 cr3 dng nef raf orf rw2` |
| 이미지 | `jpg jpeg avif jxl png heic heif hif tif tiff webp` |
| 영상 | `mp4 mov m4v` |

- 결과는 경로순 정렬
- 이름이 `.`, `@`, `#`로 시작하는 파일과 폴더는 제외 (`.bak`, macOS의 `._*`, Synology의 `@eaDir`·`#recycle`)
- macOS 사진 앱의 보관함(`*.photoslibrary`)에는 들어가지 않는다. 보관함이나 그 안을 대상으로 지정하면 종료 코드 2로 멈춘다
- RAW 사이드카는 확장자를 바꾼 이름이다: `a.ARW` → `a.xmp`

## 4. 메타데이터 읽기

```
exiftool -@ -      # 아래 인수와 파일 목록을 표준 입력으로 한 줄씩 넘긴다
  -j -n -G1 -time:all
  -OffsetTimeOriginal -OffsetTimeDigitized -OffsetTime -TimeZone -DaylightSavings
  -GPSLatitude -GPSLongitude -Keys:CreationDate -Error <파일들>
```

명령줄로 넘기면 파일이 많을 때 길이 한도를 넘는다. 이름에 줄바꿈이 있는 파일은 옵션으로 읽힐 수 있어 `READ_FAIL`로 둔다. `Error`가 나온 파일(빈 파일, 권한 없음, 깨진 파일)도 `READ_FAIL`이다.

자릿수가 많은 숫자는 JSON **문자열**로 온다. 좌표가 0도에 가까울 때 그렇다.

### 이미 GPS가 있는지

| 분류 | 건너뛰는 조건 | `--overwrite` |
|---|---|---|
| RAW | RAW 자체에 GPS 있음 → `SKIP_RAW_HAS_GPS` | 무시됨 |
| RAW | 사이드카에 GPS 있음 → `SKIP_HAS_GPS` | 적용됨 |
| 이미지·영상 | 어느 자리에든 GPS 있음 → `SKIP_HAS_GPS` | 적용됨 |

영상의 `Keys`·`UserData` 좌표는 `exiftool`이 `GPSLatitude`·`GPSLongitude`로도 풀어 준다.

좌표 `(0, 0)`은 위치를 못 잡은 것으로 보고 GPS가 없다고 판단한다.

## 5. 촬영시각 → UTC

### RAW·이미지

시각은 `DateTimeOriginal`. 오프셋은 아래에서 처음 나오는 값을 쓴다.

1. `DateTimeOriginal` 값 끝에 붙은 오프셋: `2011:06:24 18:07:23+09:00`. `Z`는 `+00:00`
2. `OffsetTimeOriginal`
3. `OffsetTimeDigitized`
4. `OffsetTime`. `IFD0:ModifyDate`가 촬영시각과 같을 때만
5. `TimeZone` (Canon·Nikon). `-n`에서는 분 단위 숫자다. 0이거나 `DaylightSavings`가 켜져 있으면 쓰지 않는다
6. 다른 날짜 끝에 붙은 오프셋: `SubSecDateTimeOriginal`, `DateTimeOriginal`, `SubSecCreateDate`, `CreateDate`, `DateTimeDigitized`
7. `SubSecModifyDate`, `ModifyDate` 끝에 붙은 오프셋. 그 시각이 촬영시각과 같을 때만

4번과 7번의 조건은 편집한 곳의 시간대를 촬영지의 것으로 잘못 쓰지 않기 위한 것이다.

**`System`·`File` 그룹은 무시한다.** 복사하거나 옮기면 바뀌는 값이다.

`--tz`가 있으면 오프셋을 그 값으로 바꾼다. 시각이나 오프셋이 없거나 깨졌으면 `SKIP_NO_TIME`.

### 영상

1. `CreationDate`에 오프셋이 있으면 그대로 쓴다. 이때 `--tz`는 무시된다
2. 없으면 `CreateDate`. 오프셋이 붙어 있으면 그대로 쓴다. 없으면 규격상 UTC로 보고, `--tz`가 있으면 그 지역 시각으로 해석한다 (지역 시각을 넣는 액션캠 대응)
3. `0000`으로 시작하는 값은 없는 것으로 본다

## 6. 위치 기록

### Dawarich API (v1.9.2에서 실측)

```
GET /api/v1/points?start_at=<ISO>&end_at=<ISO>&order=asc&per_page=1000&page=N
```

- 인증: `Authorization: Bearer <API 키>` 헤더. 다른 서버로 넘겨지면 보내지 않는다
- `/api/v1/health`는 키가 틀려도 200이라 쓰지 않는다
- 인증서는 OS의 저장소로 확인한다. 사설 인증서도 OS에 등록돼 있으면 된다
- 제한 시간 15초
- 페이지 수는 응답 헤더 `X-Total-Pages`. 없으면 1로 보되, 받은 기록이 1000개면 나머지를 놓칠 수 있어 중단한다
- `start_at`·`end_at` 경계를 **포함**한다

응답 형식의 함정:

| 필드 | 형식 |
|---|---|
| `latitude`, `longitude` | **문자열** |
| `timestamp` | **epoch 초 정수** |
| `altitude_decimal` | 문자열. 없으면 `altitude`(정수) 사용 |

**고도 0은 값 없음으로 본다.** GPX로 가져온 기록이 고도 없음을 0으로 저장한다. 실제 해발 0m 사진도 고도가 빠지지만 좌표에는 영향이 없다.

### GPX

- `trkpt`의 `lat`, `lon`, `ele`, `time`을 읽는다. 시각이 없는 점은 건너뛰고, 시각이 있는 점이 하나도 없으면 중단한다
- 시간대 표시가 없는 시각은 UTC로 본다
- UTF-8 파일만 읽는다
- 고도 0은 Dawarich와 같이 값 없음으로 본다

## 7. 조회 구간과 보간

`gap` = `--max-gap-minutes` × 60초

위치 기록의 `(0, 0)`은 위성을 못 잡은 점이라 뺀다.

**조회 구간**: 촬영시각을 정렬하고 이웃 간격이 `2 × gap`을 **넘으면** 끊는다. 묶음마다 `[첫 시각 - gap, 끝 시각 + gap]`을 받는다.

**앞뒤 점 찾기**
- 앞: `[시각 - gap, 시각]`의 마지막 점. 시각이 정확히 같으면 앞 점이다
- 뒤: `[시각 + 1, 시각 + gap]`의 첫 점

**보간**

| 상황 | 결과 |
|---|---|
| 앞 점의 시각이 촬영시각과 같음 | 앞 점 |
| 앞뒤 모두 없음 | 없음 (`SKIP_NO_MATCH`) |
| 한쪽만 있고 30분 이내 | 그 점 그대로 |
| 한쪽만 있고 30분 초과 | 없음 (`SKIP_NO_MATCH`) |
| 뒤 - 앞 > `gap` | 없음 (`SKIP_NO_MATCH`) |
| 그 외 | 위도·경도를 시간 비율로 각각 선형 보간 |

- 고도: 양쪽에 있으면 보간, 한쪽만 있으면 그 값, 없으면 생략
- 날짜변경선(경도 ±180°)은 가까운 쪽으로 넘는다

## 8. 쓰기

고도가 있으면 절대값과 Ref(`0` = 해수면 위, `1` = 아래)를 쓴다. **Ref에는 `#`을 붙인다.** 빼면 `exiftool`이 `1`을 양수로 해석해 "해수면 위"로 쓴다. 새 위치에 고도가 없으면 파일에 있던 옛 고도를 지운다.

### RAW → XMP 사이드카

```
exiftool -overwrite_original \
  -XMP-exif:GPSLatitude=<부호 십진수> -XMP-exif:GPSLongitude=<부호 십진수> \
  [-XMP-exif:GPSAltitude=<절대값> -XMP-exif:GPSAltitudeRef#=<0|1>] a.xmp
```

- RAW 원본은 바꾸지 않는다
- XMP에는 `LatitudeRef`·`LongitudeRef`가 없다. 부호로 남북·동서를 나타낸다
- `--backup`을 주면 기존 사이드카를 먼저 `<대상 폴더>/.bak/<YYYYMMDD_HHMMSS>/<상대경로>`에 복사한다. 대상이 파일이면 그 파일의 폴더가 기준

### 이미지 → EXIF

```
exiftool -overwrite_original_in_place \
  -GPSLatitude=<부호 십진수> -GPSLatitudeRef=<같은 값> \
  -GPSLongitude=<부호 십진수> -GPSLongitudeRef=<같은 값> \
  [-GPSAltitude=<절대값> -GPSAltitudeRef#=<0|1>] a.jpg
```

부호 있는 값을 주면 `exiftool`이 EXIF에는 절대값과 N·S·E·W로 나눠 쓴다. 절대값을 주면 파일에 이미 있던 XMP 좌표까지 절대값으로 바뀌어 남반구·서반구가 틀린다.

`_in_place`를 쓰는 이유: SMB·NAS에서 `-overwrite_original`은 `Error renaming temporary file`로 실패한다.

### 영상 → Apple Keys

```
exiftool -overwrite_original -api QuickTimeUTC=1 \
  [-Keys:CreationDate='2023:09:02 10:36:05+02:00' -XMP-pdf:CreationDate=] \
  -UserData:GPSCoordinates= -ItemList:GPSCoordinates= \
  -Keys:GPSCoordinates='+47.050512+008.310346+438.250/' a.mp4
```

- **`Keys:`를 빼면 안 된다.** `-CreationDate=`는 `XMP-pdf`에 들어가고 Photos.app이 읽지 않는다. `-XMP-pdf:CreationDate=`는 그렇게 잘못 들어간 값을 지운다
- `UserData`·`ItemList`의 옛 좌표는 지운다. 남기면 앱마다 다른 위치를 보여준다
- 좌표 형식은 ISO 6709: 위도 `+DD.DDDDDD`, 경도 `+DDD.DDDDDD`, 고도 `+DDD.DDD`, 끝에 `/`
- `CreationDate`는 보간한 좌표의 IANA 타임존으로 계산한다. 서머타임을 반영한다. 타임존을 못 찾으면 시각은 빼고 GPS만 쓴다

### 검증

`exiftool`의 종료 코드가 0이고, 다시 읽은 값이 아래를 모두 만족해야 성공이다. 아니면 이유와 함께 `WRITE_FAIL`.

- 위도·경도 차이가 각각 1e-5도(약 1m) 미만
- 고도를 썼으면 차이가 0.1m 미만
- 영상 `CreationDate`를 썼으면 같은 값

## 9. 상태 코드

| 상태 | 뜻 |
|---|---|
| `WRITE` | 이미지·영상에 기록 |
| `WRITE_NEW` / `WRITE_UPDATE` | 사이드카 새로 만듦 / 기존 것 갱신 |
| `SKIP_HAS_GPS` | 이미 GPS 있음 |
| `SKIP_RAW_HAS_GPS` | RAW 자체에 GPS 있음 |
| `SKIP_NO_TIME` | 촬영시각이나 오프셋 없음 |
| `SKIP_NO_MATCH` | 위치 기록이 없거나 간격 초과 |
| `READ_FAIL` | `exiftool`이 파일을 읽지 못함 |
| `WRITE_FAIL` | 백업 실패 또는 검증 실패 |

## 10. Photos.app 참고

영상 시각을 읽는 순서:

```
Keys:CreationDate > UserData:DateTimeOriginal > QuickTime:CreateDate > 파일 생성일
```

- 가져온 뒤 파일을 고쳐도 Photos.app은 자체 DB의 값을 계속 보여준다. 지우고 다시 가져와야 한다
- Sony 영상은 카메라 시계의 오프셋이 서머타임을 빠뜨릴 수 있다. `QuickTime:CreateDate`(UTC)는 정확했다
- `ffmpeg -map_metadata`는 `com.apple.quicktime.creationdate`를 복사하지 않는다

## 11. 확인 명령

```sh
exiftool -G1 -s -a video.mp4 | grep -iE "^\[(Keys|QuickTime|UserData)\]"
exiftool -G1 -s -n -XMP-exif:GPSLatitude -XMP-exif:GPSLongitude photo.xmp
```
