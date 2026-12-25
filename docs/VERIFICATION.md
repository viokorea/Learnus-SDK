# LearnUs SDK 0.1.0-rc.1 검증 보고서

2026-12-25 UTC에 [PyPI에 `learnus-sdk==0.1.0rc1`](https://pypi.org/project/learnus-sdk/0.1.0rc1/)과
[GitHub 사전 릴리스 `v0.1.0-rc.1`](https://github.com/viokorea/Learnus-SDK/releases/tag/v0.1.0-rc.1)을 공개했다.
Windows x64, Linux x86-64와 macOS Apple Silicon에서 SDK를 실행했다.
Python·CLI 단독 학교 로그인과 macOS용 Archive 앱 실행은 검증하지 못했다.
[게시 기록과 파일별 SHA-256](evidence/0.1.0rc1/README.md)에서 검토한 소스와 배포물을 확인할 수 있다.

[시작하기](../README.ko.md) · [API](API.md) · [기준 조사](baseline.md) ·
[설계 결정](DECISIONS.md) · [앱 마이그레이션과 복구](MIGRATION.md) ·
[테스트 발췌](evidence/offline.txt) · [커버리지](evidence/coverage.txt) ·
[성능 원자료와 분석](BENCHMARKS.md) · [배포 절차](RELEASE.md)

## 완료 기준별 결과

| 명세서 항목 | 상태 | 근거와 경계 |
|---|---|---|
| 독립 Rust SDK | 통과 | 기본 기능만으로 빌드, 테스트, 문서 예제와 외부 프로젝트 사용. GUI·SQLite·Drive·FFmpeg·PyO3 의존성 0개. |
| Python 설치 및 실행 | 세 플랫폼 통과 | Windows와 Linux의 일반 CPython 3.10~3.15에서 PyPI 직접 설치, import 및 예제 실행. macOS Apple Silicon에서 게시한 것과 같은 wheel로 3.10·3.15 설치 및 계약 검사 통과. |
| Rust·Python·CLI 계약 | 합성 입력 통과 | 고정 입력 18개에서 세 결과를 정규화해 비교. 오류 코드, 경고, 제출물 선택, 파일 영수증 포함. 별도 replay 입력과 제한 표시도 검사했다. |
| 기존 앱과 저장 데이터 | Windows 통과, Mac 실기기 대기 | 두 앱 작업 트리가 같은 Core를 사용한다. Windows에서 각 151개 테스트, 앱 시작 및 원본 → 변경 후 → 원본 데이터 왕복 통과. 교차 빌드와 실기기 결과를 아래에 구분했다. |
| 정상 인증 | 데스크톱 단일 확인 성공, standalone 차단 | 소유자의 승인과 직접 로그인으로 Windows에서 대시보드만 한 번 확인했다. 독립 세션 전달 계약은 확인되지 않았다. |
| 권한·세션·취소·보안 | 로컬 검사 통과 | 루프백 실패 주입, 기본 저장 거부, 응답 제한, 세션 분리, 오래된 참조 폐기, 산출물 정적 검사. 실서비스의 모든 동작이나 보안을 보증할 수 없다. |
| 성능 및 원자료 | 측정 목표 충족 | 원본 대비 Core p95 −13.26%, 처리량 +16.28%, 프로세스 최대 메모리 +2.46%. 1~256 MiB 스트림 검사. |
| CI·문서·배포 후보 | 통과 | [일반 CI 5개](https://github.com/viokorea/Learnus-SDK/actions/runs/51828189173), [후보 검토 6개](https://github.com/viokorea/Learnus-SDK/actions/runs/51829080316), 한·영 예제, API·위협 모델·ADR, 배포 파일과 체크섬을 확인했다. |
| 공개와 승인 | SDK 소스와 Python 후보 공개 | 소유자가 추출 권리와 MIT를 확인하고 SDK 공개와 PyPI·GitHub 후보 배포를 승인했다. Rust 패키지와 비공개 앱 변경은 로컬에 유지했다. 학교 자료는 본인에게 저장이 허용된 개인 백업만 안내한다. |

## 소스와 변경 경계

- 두 앱과 공개 태그, 배포 휠은 같은 [SDK 커밋](https://github.com/viokorea/Learnus-SDK/commit/11e9f6d9ab702e8ea237225a7b3452a6f06a608a)
  `11e9f6d9ab702e8ea237225a7b3452a6f06a608a`을 사용했다. Core 트리 ID는
  `776d3413746b4dbfbf5b5eaf00e767e552255c8e`다. 로컬 검토 묶음의
  `CANDIDATE.json`에는 문서와 검증 도구를 포함한 소스 커밋, Cargo 패키지
  커밋과 Core 트리 ID를 구분해 기록한다.
- 원본 두 비공개 작업 트리의 원격 브랜치와 기준 커밋을 대조했다.
  앱의 커밋 기록은 비공개로 유지한다. [의존성 고정과 호출부 매핑](MIGRATION.md)을 참고한다.
- `crates/learnus-core/src`에서 `client.rs`가 세션과 발견한 항목을,
  `transport.rs`와 `routes.rs`가 HTTP 경계를, `parser.rs`와 `terms.rs`가
  페이지 판독을 담당한다. `model.rs`, `error.rs`, `limits.rs`, `policy.rs`,
  `file.rs`가 공통 데이터, 상태, 요청 제한과 스트리밍을 정의한다.
- `crates/learnus-python/src/lib.rs`와 `python/learnus`는 PyO3와 타입 모델을,
  `crates/learnus-cli/src/main.rs`는 명령 및 화면 출력을 담당한다.
  `tests`, `examples`, `scripts`, `benchmarks`, `docs`, `.github/workflows`에
  언어 간 계약, 사용 예, 검증 및 측정 도구와 원자료를 둔다.
- 앱의 `desktop/src-tauri/src/learnus.rs`는 세션·오류 변환만 담당하고
  중복 학기 파서를 제거했다. WebView와 계정 상태, 저장 계획, SQLite,
  Drive, 미디어 처리와 열람은 앱이 소유한다. 기존 공개 앱과 릴리스 태그를
  변경하거나 비공개 앱 Git 이력을 소스 압축에 포함하지 않았다.

```text
Rust 사용자 코드 ───────────────┐
learnus CLI ──────────────────┤
Python 모델 → PyO3 ────────────┼→ learnus-core → HTTP / 합성 응답 / replay
Archive 로그인·작업 어댑터 ──────┘                 ↳ 공통 파서·타입·오류·정책
```

## 측정한 환경과 검사

| 대상 | 확인한 내용 |
|---|---|
| Windows x64 | 빌드 26300, Rust/Cargo 1.100.1, Node 24.13.0, npm 11.6.2, CPython 3.10.6, maturin 1.17.0. 두 앱의 Svelte 검사 오류·경고 0개, 정적 빌드와 네이티브 디버그 시작 통과. 두 작업 트리 모두 Windows용 최적화 실행 파일 빌드 성공. |
| Linux x86-64 | Docker의 고정 manylinux 2.28 이미지. Rust 1.100.1과 최소 1.88.0에서 잠금 파일 사용. 1.88.0으로 Core 전체 기능 테스트 및 workspace 모든 대상 check 통과. |
| 설치한 Windows wheel | `cp310-abi3-win_amd64`. CPython 3.10.6, 3.11.16, 3.12.14, 3.13.15, 3.14.7, 3.15.3. 새 venv마다 PATH에서 Rust 도구를 제외했다. |
| 설치한 Linux wheel | `cp310-abi3-manylinux_2_28_x86_64`. CPython 3.10.22, 3.11.18, 3.12.16, 3.13.18, 3.14.11, 3.15.3. 별도의 네트워크 차단 컨테이너에서 Rust 부재와 Linux CLI까지 확인했다. |
| macOS Apple Silicon 네이티브 SDK | [호스팅 환경](https://github.com/viokorea/Learnus-SDK/actions/runs/51829080316/job/160239408369)에서 Rust Core, CLI, `cp310-abi3-macosx_11_0_arm64` 휠 설치와 실행, CPython 3.10.11·3.15.3 테스트, sdist 재빌드를 확인했다. |
| macOS 교차 검사 | Windows 호스트에서 Apple Silicon과 Intel 두 대상의 SDK workspace check, Core 빌드, 앱 Rust 라이브러리 생성, 앱 테스트와 인증 예제 check 통과. 두 대상의 앱 라이브러리와 실행 파일에 대해 릴리스 설정의 cargo check도 통과했다. Intel Mac 네이티브 실행 및 두 아키텍처의 Archive 앱 링크·실행, WKWebView, 키체인과 미디어 동작은 미확인이다. |

- 기본 Core 44개, 전체 기능 Core 46개(단위 38, 공개 API 4, replay 4)와
  문서 예제 2개가 각각 통과했다. 두 구성의 중복 테스트를 합산하지 않았다.
  별도의 PyO3 panic 경계 테스트 1개가 통과했다. Rust fmt, Clippy 경고 오류
  처리, rustdoc 경고 오류 처리, Ruff와 mypy strict를 실행했다.
  Windows에서 `cargo test --locked -p learnus-core --all-features --lib -- --test-threads=8`을
  10회 반복해 매번 38개가 통과했다.
- 출시 태그에서 Windows와 Linux의 일반 CPython 3.10~3.15, 총 12개 환경에서 설치된
  wheel로 각각 pytest 35개를 통과했다. 이 중 10개는 Python·CLI·계약·replay, 19개는 배포물 검사,
  6개는 검토 기록과 패키지 게시 조건 검사다.
  18개 비교 사례는 단일 계약 테스트 내부의 비교 횟수다.
  [계약 코드](../tests/test_contract.py)에서 Rust 결과, dataclass와 CLI의
  JSON 및 종료 코드를 비교한다. [replay 검사](../tests/test_replay.py)는
  새 입력과 접근 거부를 별도로 검증한다.
- 게시 후 위 12개 환경에서 `python scripts/smoke.py --pypi --contracts`를 실행했다.
  임시 가상환경마다 새로 내려받은 휠의 해시를 검사한 뒤 설치하고 예제와 `pip check`,
  체크섬 파일 오류 검사 1건을 추가한 pytest 36개를 모두 통과했다.
  [게시 후 설치 검사](https://github.com/viokorea/Learnus-SDK/actions/workflows/check-pypi.yml)는
  소스 빌드 없이 공개 PyPI에서 직접 설치하는 과정을 별도로 실행한다.
- 설치된 두 Python 모듈을 `mypy.stubtest`로 대조해 확장의 내보내기 목록과
  상속 제한 누락을 수정했다. mypy 2.5가 다중 값 `Literal`을 합집합으로
  표현해 생기는 `learnus.Kind` 한 항목은 [대조 예외](../tests/stubtest-allowlist.txt)로
  기록하고 [실행 테스트](../tests/test_binding.py)에서 실제 타입과 허용값 다섯 개를
  검사한다. 사용되지 않은 예외도 검사 실패로 처리한다.
- `cargo tree`의 일반·빌드 경로에서 루트 포함 고유 패키지명은 Windows 146개,
  Linux 159개다. 금지된 앱 런타임 의존성이 없었다. `cargo audit`은
  당시 1,691개 권고 데이터와 잠금 파일의 의존성 257개를 확인했고 경고나
  취약점을 보고하지 않았다. 새 권고가 나오면 다시 실행해야 한다.
- Windows 줄 커버리지는 2,121줄 중 1,989줄로 **93.78%**다.
  파서 92.38%, 학기 95.77%, 전송 95.74%, 오류 97.73%, 정책 100%,
  요청 제한 96.43%, 클라이언트 91.55%, 파일 93.65%다.
  모의 서버·테스트·예제는 제외했다. 분기 커버리지 수치는 산출하지 않았다.
- 두 앱 각각 원본 155개 중 공통 파서 6개와 학기 3개의 이름이 Core 테스트에
  대응한다. 기존 146개에 어댑터 검사 2개를 추가해 148개가 기본 통과했고,
  합성 보관함과 로컬 FFmpeg 입력으로 무시된 3개를 지정해 추가 통과했다.
  세션 갱신과 만료, 게시물·과제, 작업 중단·재시도와 복구, 파일 무결성,
  Drive 모의 응답, 열람·미리보기 경로를 포함한다.
- `library.sqlite`와 `transfers.sqlite`의 임시 프로필 시작 및 무결성 검사,
  두 버전의 논리 덤프·외래키·파일 해시·미리보기 왕복 검사가 모두 통과했다.
  이 결과는 합성 데이터에 한정된다. 실사용자 자료와 Drive에 쓰지 않았다.

## 인증과 저장 범위

Windows 인증 어댑터의 **대시보드 1회 확인은 성공**했다. 사용자가 승인한
격리 창에서 직접 로그인했다. 인증 확인 이후의 검증은 합성 입력으로 진행했다.
SDK의 `check_session()`은 리다이렉트 추적과 재시도를 끈 GET 1회만 수행했다.
학기 이력, 강의실, 제출물, 파일, Drive에 대한 실서비스 검증은 하지 않았다.
보고서에는 계정, 쿠키, 응답 본문, 강좌나 개인 식별 정보를 기록하지 않는다.
이후 후보와 임시 프로필 정리 변경은 합성 입력과 로컬 테스트로 검증했다.
실계정으로 반복하지 않았다.

Python·CLI에는 승인된 독립 세션 전달 방식이 없다. 기본 입력은 인증 오류를
반환하고 명시적 합성·replay만 사용한다. 재개 조건은 제공자가 허용하는 사용자
주도 교환 절차, 세션 수명·해지·사용자 구분 계약, 새 테스트 범위의 확인이다.
먼저 가짜 발급자와 루프백으로 실패·취소·격리를 검증하고 별도 승인 후
최소한의 실제 확인을 한다. 브라우저 저장소나 기존 앱의 로그인 정보를
가져오는 기능은 제공하지 않는다.

## 발견한 문제와 수정 근거

| 재현 | 변경 및 재검사 |
|---|---|
| 초기 p95 +15.76%, 최대 메모리 +13.48% | 반복 CSS 선택자 컴파일을 제거하고 합성 응답 처리와 네트워크 코드를 분리했다. 속성 검사를 한 번에 처리하고 첨부 개수를 누적 계산했다. 마지막 접근 권한 수정 후 다시 측정했다. |
| 금지된 정상 응답의 HEAD 크기가 앱에 전달됨 | 성공·리다이렉트·조건부 캐시 응답 반환 전에 공통 전송 경계가 거부 표시를 검사한다. 중복 헤더가 충돌해도 중단한다. |
| 첨부 ID 충돌과 다른 게시판의 같은 공지 키 | 원본 키를 유지하면서 모호한 참조를 버린다. 순서가 바뀐 경우와 동일 항목 중복을 회귀 검사한다. |
| 동시에 조회한 강의실의 이전 응답이 최신 제한을 덮어씀 | 갱신 시작 시 참조를 무효화하고 세대 및 요청 번호를 비교한다. 실패한 재발견과 지연된 승인 콜백도 검사한다. |
| 레이블에 포함된 인증 문자열과 패키지의 빌드 경로 | 인증 형태의 표시 텍스트를 가리고 로컬 경로를 치환했다. wheel SBOM과 RECORD를 대조하고 UTF-8·UTF-16 경로와 합성 비밀값 거부를 검사했다. |
| 동일 버전의 이전 컴파일 결과가 sdist 재검증에 재사용될 가능성 | 새 Cargo 타깃과 캐시 없는 pip 빌드를 사용했다. 각 플랫폼 빌드의 입력 해시와 산출물 해시를 묶음 생성 전에 비교한다. |
| CPython 3.15에서 패키지 경로 검사 실패 | 제거된 `PureWindowsPath.is_reserved` 호출을 대체했다. 운영체제와 무관하게 중간 경로의 예약 장치명과 금지 문자를 검사한다. |
| Python 3.10의 격리된 sdist 빌드에서 tomli 누락 | 빌드 도구의 전이 의존성까지 내려받아 새 환경에서 pip 인덱스를 끄고 재빌드했다. Windows와 Linux에서 재설치와 예제를 확인했다. |
| manylinux 환경에 정적 libpython이 없어 워크스페이스 테스트 링크 실패 | 인터프리터를 내장하지 않는 Linux 테스트에 PyO3 확장 모듈 설정을 적용했다. 실제 Python 호출은 설치한 wheel로 별도 검사한다. |

## 성능

Windows에서 같은 입력을 사용해 300회 예열 후 3,000회 측정을 다섯 차례
수행했다. 다음은 회차별 통계의 중앙값이다. 실제 서비스 부하와 데스크톱
전체 메모리는 측정 대상에서 제외했다.

| 실행 경로 | p50 µs | p95 µs | 초당 처리 | 최대 메모리 MiB |
|---|---:|---:|---:|---:|
| 기존 Rust | 161.70 | 293.3 | 5,408 | 5.867 |
| SDK Rust | 136.60 | 254.4 | 6,288 | 6.012 |
| Python 네이티브 모듈 | 137.90 | 244.4 | 6,338 | 15.762 |
| Python 타입 모델 | 203.70 | 366.2 | 4,303 | 16.191 |

Python 신규 import 중앙값은 37.33ms였다. 루프백 1·64·256 MiB를 각각
세 번 완주하고 한 번씩 중단했다. 모든 완주 결과에서 길이와 SHA-256이
일치했다. 콜백은 최대 65,536바이트였고, 최대 메모리의 중앙값은
1 MiB 입력 시 8.477 MiB, 256 MiB 입력 시 8.793 MiB였다.
[측정 조건과 모든 회차](BENCHMARKS.md)에 원자료와 재현 명령이 있다.

## 재현 절차

신뢰하는 SDK 소스에서 [개발 환경](../CONTRIBUTING.md)을 준비한다. 최초
도구 설치와 의존성 다운로드에만 패키지 저장소가 필요하다. 개발용 venv를
활성화한 후 다음 명령으로 검사한다.

```sh
python scripts/verify.py quality core wheel
python -m pip download --only-binary=:all: --dest .work/build-tools -r requirements-build.txt
python scripts/rebuild.py --build-tools .work/build-tools
python scripts/rust_packages.py
python scripts/notices.py --check
python scripts/bench_report.py
python scripts/check_docs.py
cargo audit
cargo +1.88.0 test -p learnus-core --all-features --locked
cargo +1.88.0 check --workspace --all-targets --locked
cargo llvm-cov -p learnus-core --locked --all-features --ignore-filename-regex '(mock.rs|examples|tests)' --summary-only
```

`cargo-audit 0.23.0`, `cargo-llvm-cov 0.9.4`, Rust의 `llvm-tools-preview`를
사용했다. 기본 기능 확인은 `cargo build --locked -p learnus-core --no-default-features`,
의존성 확인은 `cargo tree --locked -p learnus-core --edges normal,build`다.
Windows의 교차 빌드에는 아래 명령을 쓴다. 앱 소스가 없는 경우
`--archive-port`와 경로를 생략하면 SDK만 검사한다.

```powershell
rustup target add aarch64-apple-darwin x86_64-apple-darwin
python -m pip install ziglang==0.17.1
python scripts/check_apple.py --archive-port $env:ARCHIVE_MACOS_PATH
python scripts/check_apple.py --arch x86_64 --archive-port $env:ARCHIVE_MACOS_PATH
```

Mac에서 SDK 검증을 재현하려면 `python scripts/verify.py core wheel`과
`python scripts/rebuild.py --build-tools .work/build-tools`를 실행한다.
비공개 [macOS 앱 실행](MIGRATION.md)은 별도로 남았다. 두 OS 앱의 회귀
검사 및 원본으로 복귀하는 방법은 같은 문서에 있다.

## 공개 배포와 검증

[사전 검사](https://github.com/viokorea/Learnus-SDK/actions/runs/51832034916)에서
세 플랫폼 빌더가 만든 Python 파일만 담은 검토 ZIP과 커밋을 대조했다.
[PyPI 게시 및 검증](https://github.com/viokorea/Learnus-SDK/actions/runs/51832138731)은
보호된 `pypi` 환경에서 Trusted Publishing을 사용했다. 공개 후 두 사이트에서
각각 받은 휠 세 개와 sdist 한 개가 전부 [검토한 SHA-256](evidence/0.1.0rc1/SHA256SUMS)과 일치했다.
PyPI의 파일 네 개에 대해 GitHub 저장소, `release.yml`, 환경과 게시 증명을 확인했다.
공개 태그를 지정한 별도 Rust 프로젝트와 `cargo install --git`으로 설치한
CLI에서도 합성 예제 파일의 길이와 해시가 일치했다.

## 로컬 묶음과 게시 연습

`dist/`의 로컬 검토 묶음에는 소스 스냅숏, Core·CLI 두 Cargo 패키지,
Windows·Linux 실행 파일과 ABI3 wheel, 공통 sdist, 빌드 기록 2개,
LICENSE, 제3자 고지 ZIP, 후보 매니페스트와 SHA256SUMS가 들어간다.
`python scripts/finalize.py --check`로 확인한다. 로컬 패키지는 서명하지 않았다.

두 wheel의 `abi3audit --strict`에서 ABI 불일치 및 위반은 모두 0건이다.
`check-wheel-contents`와 sdist를 포함한 `twine check --strict`가 통과했다.
`auditwheel show`는 Linux용 wheel의 manylinux 2.28 태그와 일치했다.
`python scripts/review.py --history`로 SDK 개발 브랜치의 파일과 커밋 메시지를
정적 검사하고 소스 tar와 현재 커밋을 바이트 단위로 대조했다. 임시 복사본에서
묶음 내 14개 파일의 누락 14건과 변조 14건을 모두 거부했다. 이 검사는
인증서나 전자서명을 제공하지 않으며 패턴 검사에 잡히지 않는 개인정보는
공개 전 별도 검토해야 한다.

각 wheel과 sdist에는 SDK 라이선스와 `THIRD_PARTY_NOTICES.txt`를 함께
포함했다. 열두 개의 새 Python 환경에서 설치 후 고지 원문을 확인했다.
`python scripts/smoke_index.py`는 로컬 인덱스에 두 플랫폼용 wheel을
제공하고 별도 환경에서 `learnus-sdk==0.1.0rc1`로 설치한다. Windows와
외부 네트워크를 끈 Linux에서 각각 해당 플랫폼용 파일 하나를 선택해
예제를 실행했다. 별도의 [배포 연습](../scripts/rehearse_index.sh)에서는
외부망을 차단한 Docker 컨테이너 내부에서 Twine 7.0.0으로 pypiserver 2.4.3에
세 파일을 올렸다. 세 해시를 원본과 대조하고 새 환경에 설치한 뒤
`pip check`와 예제가 통과했다. 이 연습 결과와 공개 인덱스의 설치 결과는 따로 기록했다.

[게시 검사](../scripts/index_release.py)는 로컬 검토 ZIP에서 Python 파일만
선택했다. 이 묶음은 게시에 사용할 수 없다. 실제 게시에는 세 플랫폼에서
빌드한 Python 파일만 모은 별도 검토 ZIP이 필요하다.
[수동 게시 절차](RELEASE.md)에는 실제 게시 후
레지스트리 응답을 해시와 대조하는 단계도 있다.

두 플랫폼의 소스 입력 SHA-256은
`67b31b6071c219daa94f1158516f73a64b07c05ece07dc592bf3ca5236409485`,
sdist는 `acbb67b98432b51eb7418ccacaad8b433e451212c59a4c7e888d7136911aa50a`,
고지 ZIP은 `7230b04bb8b9e646dc65775e417de78f6f6b1a0103da64c829f94a143e2bebe4`로
일치했다. 네이티브 바이너리와 wheel의 비트 단위 재현성을 주장하지 않는다.

[의존성 고지](THIRD_PARTY.md)는 정상 및 빌드 경로의 215개 의존성을
기록한다. 하위 고지 8개와 최상위 라이선스가 없는 selectors의 보충 MPL
본문을 포함했다. `python scripts/notices.py --check --verify-sources`로
MPL 의존성 4개의 원본 링크와 잠금 파일의 SHA-256 일치를 확인했다.
[학교의 저작권 안내](https://www.yonsei.ac.kr/bbs/sc/58/945000/artclView.do)와
[사용 제한](../SECURITY.md)을 함께 검토했다. 자료에 대한 개인별 저장 권한이나
별도 로그인 연동 허용 여부는 이 검사로 판정할 수 없다.
[배포 체크리스트](RELEASE.md)에 따라 추가 배포나 실서비스 검증은 소유자가
별도로 결정한다. Rust 패키지는 로컬에서 검증하고 Cargo의 게시 설정을 꺼 두었다.
앱 저장소와 이전 비공개 기록은 공개 대상에서 제외했다.
