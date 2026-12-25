# Archive 연결과 복구

두 비공개 작업 트리의 원본 공통 코드를 [기준 조사](baseline.md)에 기록한 뒤
SDK를 직접 참조하도록 바꿨다. 아래 검사는 실제 사용자 라이브러리, Google
계정, 학교 자료 없이 실행한다. SDK 자체의 빌드에는 Archive 소스가 필요 없다.

Windows와 macOS 모두 원본과 SDK 통합용 브랜치를 분리했다.
원본 및 통합 커밋의 식별자는 앱의 비공개 작업 기록에서 관리한다.
[Apple Silicon SDK 검사](evidence/0.1.0rc1/README.md)는 공개 SDK만 실행했다.
비공개 Archive 앱의 macOS 실행 결과는 아직 없다.

## 의존성 고정

두 앱 루트와 `Learnus-SDK`를 같은 상위 폴더에 둔다. 검토용 소스 압축을 풀어도
이 이름의 폴더가 생긴다. 각 앱의 `desktop/src-tauri/Cargo.toml`에서
`../../../Learnus-SDK/crates/learnus-core`의 버전 `=0.1.0-rc.1`을 참조한다.
일반 빌드는 `archive`, 개발용 의존성만 `loopback-tests`를 켠다.

- 두 앱의 `desktop/learnus-sdk.lock.json`은 공개 태그 [v0.1.0-rc.1](https://github.com/viokorea/Learnus-SDK/tree/v0.1.0-rc.1)의 커밋
  `11e9f6d9ab702e8ea237225a7b3452a6f06a608a`를 가리킨다. SDK 문서와
  검증 도구가 바뀌어도 Core가 고정된 원본과 일치하는지 확인한다.
- Git의 `crates/learnus-core` 트리 ID는
  `776d3413746b4dbfbf5b5eaf00e767e552255c8e`다.
- `scripts/verify-sdk.mjs`는 Core 파일의 정렬된 상대경로와 SHA-256을 다시
  해시한다. 기대값은
  `96b455a3a5fb8afecafb684e7f9e241b912d50f47bac5f648ee3b13ff3250413`다.
  검사에는 Git 이력이 필요 없다. 소스 파일 줄바꿈은 LF를 유지한다.
- `npm run check`와 `npm run build`에서 자동 검사한다. Cargo를 직접 사용할
  때는 먼저 `npm run check:sdk`를 실행한다. Cargo의 경로 의존성은
  그 자체로 파일 내용까지 검증하지 않는다.

## 호출과 데이터 계약

| 경로 | 이전 후 동작 |
|---|---|
| `login.rs`, `login/state.rs` | 기존 사용자 주도 WebView와 계정별 상태가 새 메모리 세션을 만든다. 대시보드 파싱과 로그인 확인은 Core가 수행한다. |
| `backup::discover` → `Session::home_courses` → `with_history` | 현재·과거 학기를 병합한다. `terms` 재노출로 학기 분류, 유효성, 경로와 정렬 계약을 공유한다. 원래 `learnus/terms.rs`는 제거했다. |
| `backup::scan`, `backup::boards` → `Session::plan` | 주차·주제·과목공지·질의응답·자료실 페이지를 Core가 읽는다. 제한된 행은 경고를 남기고 크기 조회와 백업 대기열에서 제외한다. |
| `backup/inspection.rs`, `transfer.rs` | Core의 상세 정보, 첨부 ID, HEAD 조회, 조건부 요청, HTML 판독을 사용한다. 기존 저장소별 스트림 처리와 재시도 상태는 앱이 담당한다. |
| `engine.rs` | Core의 중단 신호와 오류를 기존 UI 및 작업 기록 형식으로 변환한다. `auth`, `expired`, `closed`는 기존 `Auth`로, `invalid`는 `Parse`로, `sink`는 `Storage`로 대응한다. |
| `learnus/vod.rs`, 저장·열람·Drive | 앱의 허용된 플레이어 처리, FFmpeg, 카탈로그, OAuth, 업로드, 스케줄러와 뷰어를 유지한다. SDK 기본 기능에는 해당 런타임이나 앱 프로필이 없다. |

`learnus.rs`는 앱의 기존 메서드 시그니처와 `Fault` 변환, 테스트용 변환기 경로를
유지하는 어댑터다. 앱의 저장·복구, ETag와 제어 신호가 이 계약을 쓰는 동안
유지한다. 이 호출부가 모두 공용 타입으로 전환되고 회귀 검사가 통과한 뒤
중복된 전달 메서드만 제거할 수 있다. 기존 파서를 선택하는 전환 스위치는 없다.

강좌 ID는 문자열로 유지한다. 활동 키는 `course:tag:id`다. 게시물은 게시판 ID를
포함하고 공지는 기존 키를 유지한다. 다른 게시판에서 같은 공지 키가 충돌하면
접근을 차단하고 부분 경고를 반환한다. `Description.type`, 선택 필드 누락,
첨부 식별자, 기존 전송 작업 JSON을 확인했다. SQLite 스키마와 실제 데이터에
대한 마이그레이션 명령은 없다.

## 재현

각 비공개 작업 트리의 `desktop/SDK-MIGRATION.md`에 의존성 준비와 명령을
기록했다. 새 체크아웃에서는 현재 및 원본 커밋의 Cargo 의존성을 캐시에 준비한다.
정상 앱 프로필에 접근하지 않도록 디버그 전용 임시 프로필 검사를 사용한다.

Windows의 각 앱 `desktop`에서 다음을 실행한다. Windows용 고정 remuxer와
테스트 입력을 만드는 별도 FFmpeg가 필요하다.

```powershell
npm.cmd run check:sdk
npm.cmd run check
npm.cmd run build
node scripts/prepare-notices.mjs --check
python scripts/sdk-regression.py --windows-startup
python scripts/sdk-compat.py
```

두 작업 트리의 Windows용 최적화 빌드는 기존 프로필 설정, 배포용 인증 정보와
테스트 기능을 지정하지 않은 별도 셸에서 검사했다. 프런트엔드 빌드와 앱
번들 리소스 준비 후 각 `desktop` 폴더에서 다음 명령으로 재현할 수 있다.
출력은 검사용 빌드 폴더에만 둔다. 실행, 설치, 서명 단계는 포함하지 않는다.

```powershell
cargo tree --manifest-path src-tauri/Cargo.toml --locked --offline --edges normal,build,features --invert learnus-core --features tauri/custom-protocol
cargo build --manifest-path src-tauri/Cargo.toml --target-dir src-tauri/target/sdk-release-check --locked --offline --release --features tauri/custom-protocol --bin desktop
```

Core의 `archive` 기능은 필요하다. 위 의존성 경로에 `loopback-tests`,
`sdk-auth-check` 또는 `live-drive-test`가 보이면 원인을 확인한다.

Apple Silicon 실기기에서는 macOS 작업 트리 루트에서 다음을 실행한다.
별도의 테스트용 OS 사용자와 기본 arm64 도구 체인을 권장한다. OS가 생성하는
WebKit 캐시는 테스트 사용자 환경에 남을 수 있다. 아직 실행 결과가 없다.

```sh
bash macos.sh check
bash macos.sh video
cd desktop
export TMPDIR="$(cd "${TMPDIR:-/tmp}" && pwd -P)"
python3 scripts/sdk-regression.py --macos-startup
python3 scripts/sdk-compat.py
```

`sdk-compat.py`는 임시 폴더에 원본 커밋과 변경한 HEAD의 필요한 소스만
내보내 동일한 Rust 테스트 모듈을 넣는다. 임시 사본에서는 번들 리소스를 비운다.
원본 앱 로직으로 HTML과 PDF 두 항목, 실패한 전송과 수업 정보를 만든다.
신규 코드와 원본 코드가 재색인 없이 차례로 열고 미리보기, 재시도 정보, 키와
직렬화 값, 외래키, 두 SQLite 파일의 논리 덤프 전체와 보관 파일 해시를 비교한다.
임시 사본에 승인하지 않은 Core 파일을 추가한 경우 버전 검사가 실패해야 한다.
실제 사용자 DB를 이 테스트에 제공할 필요가 없다.

실학교 및 Drive 기능 플래그나 모든 무시된 테스트를 일괄 활성화하지 않는다.
소유자가 허용한 Windows 대시보드 단일 확인은 이미 끝났다. 그 검사는
일반 재현 절차에 포함하지 않는다.

## 업데이트와 복구

1. SDK에서 합성 회귀를 검증한 뒤 Core 변경을 먼저 커밋한다. 앱에서 버전과
   의존성 고지를 검토하고 `node scripts/verify-sdk.mjs --pin`으로 다시 고정한다.
   정상 의존성과 테스트 의존성, `Cargo.lock`, 고지 생성기의 로컬 항목을 함께
   검토한다. 변경한 앱을 커밋하고 두 작업 트리에서 위 절차를 반복한다.
2. 되돌릴 때는 테스트 앱을 종료하고 작업 트리 변경을 별도로 보존한다.
   각 앱의 원본 브랜치로 복귀한다. 원본 브랜치가 나중에 바뀌면 이전에
   기록한 원본 커밋을 별도 detached 작업 트리로 연다.
3. 해당 커밋의 잠금 파일로 다시 빌드한다. 기존 프로필이나 SQLite를 삭제하거나
   새로 만들지 않는다. 두 SDK 개발 브랜치와 SDK 소스는 검토에 사용할 수 있다.
   원본 브랜치, main, 릴리스 태그, 공개 앱은 수정하지 않았다.
