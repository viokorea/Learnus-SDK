# LearnUs SDK

**개인 백업을 돕는 비공식 읽기 전용 SDK입니다.** 강좌와 학기, 주차별 활동, 게시판, 과제 정보를 조회하고 저장이 허용된 파일을 일정한 크기로 나눠 읽습니다. Rust, Python, CLI와 기존 LearnUs Archive가 같은 Rust Core를 사용합니다.

[English](README.md) · [API](docs/API.md) · [검증 보고서](docs/VERIFICATION.md) · [성능 측정](docs/BENCHMARKS.md) · [보안](SECURITY.md)

**본인에게 저장이 허용된 자료만 개인 백업 목적으로 사용하세요.** 다른 사람의 제출물 수집, 강의자료 재배포, 다운로드 및 접근 제한 우회를 금합니다. [MIT 라이선스](LICENSE)는 SDK 코드에 적용되며 학교 서비스나 자료에 대한 권리를 부여하지 않습니다. 이 프로젝트는 학교나 플랫폼 운영사의 공식 제품이 아닙니다.

## 현재 후보 버전의 범위

| 환경 | 확인한 동작 |
|---|---|
| Rust | Core 독립 빌드와 테스트, Linux Rust 1.88 검사. Windows에서는 소유자가 공식 로그인 창에서 인증한 뒤 대시보드만 한 번 조회해 연결을 확인했습니다. |
| Python | Windows x64와 manylinux 2.28 x86-64용 ABI3 휠의 실제 설치·실행을 검증했습니다. 배포명은 `learnus-sdk`, import 이름은 `learnus`입니다. |
| CLI | Windows와 Linux x64에서 합성 예제, 로컬 입력, 일반 출력과 JSON 출력을 확인했습니다. |
| Archive | Windows와 macOS 개발 브랜치에 같은 Core를 연결했습니다. [마이그레이션과 복구](docs/MIGRATION.md)를 참고하세요. |
| macOS | Apple Silicon과 Intel 대상 교차 빌드와 타입 검사를 수행했습니다. Mac 실기기에서의 링크·설치·GUI 실행과 휠 검증은 남아 있습니다. |

Python과 CLI에서 학교에 직접 로그인하는 기능은 제공하지 않습니다. 비밀번호, 쿠키, 서명된 URL을 입력하지 마세요. 아래 예제는 합성 데이터만 사용하고 외부에 접속하지 않습니다. 게시된 버전과 지원 환경은 [릴리스](https://github.com/viokorea/Learnus-SDK/releases)에서 확인하세요.

## Python 시작하기

일반 CPython 3.10 이상의 가상환경에서 시작합니다. 사용하는 운영체제의 휠이 [PyPI](https://pypi.org/project/learnus-sdk/0.1.0rc1/)에 게시되면 `python -m pip install --only-binary=:all: learnus-sdk==0.1.0rc1`로 설치할 수 있습니다. 휠을 설치하는 컴퓨터에는 Rust가 필요하지 않습니다. 소스 체크아웃의 `dist/`에 검토한 휠이 있으면 아래 명령으로 오프라인 설치합니다.

```sh
python -m pip install --no-index --no-deps --only-binary=:all: --find-links dist learnus-sdk==0.1.0rc1
python -X utf8 examples/explore.py
```

```python
from learnus import CourseFilter, LearnUsClient

with LearnUsClient.synthetic() as client:
    client.check_session()
    listing = client.courses(CourseFilter(semester="2026-2"))
    for course in listing:
        room = client.classroom(course.id)
        for item in room.activities:
            print(item.key, item.kind, item.name)
    print(client.detail("42:a:21").deadline)
```

첫 자료의 키는 `42:f:20`이고 과제 마감일은 `2026-09-08 23:59`입니다. 일부 페이지 조회에 실패해도 읽은 정보는 반환될 수 있으므로 `listing.warning`과 `room.warning`을 확인하세요.

## Rust 시작하기

SDK 루트에서 `cargo run --locked -p learnus-core --example explore`를 실행합니다. SDK와 같은 상위 폴더에 있는 별도 프로젝트라면 다음 의존성을 추가하세요.

```toml
[dependencies]
learnus-core = { path = "../Learnus-SDK/crates/learnus-core", version = "=0.1.0-rc.1" }
```

```rust
use learnus_core::{LearnUsClient, Result};

fn main() -> Result<()> {
    let client = LearnUsClient::synthetic()?;
    let courses = client.courses(Default::default())?;
    let room = client.classroom(&courses.courses[0].id)?;
    for activity in room.items {
        println!("{} {}", activity.meta.key(), activity.meta.name);
    }
    client.close();
    Ok(())
}
```

승인된 호스트 세션 연결과 스트리밍 예제는 [Rust 가이드](crates/learnus-core/README.md)에 있습니다. `cargo doc --locked -p learnus-core --no-deps --open`으로 전체 API 문서를 열 수 있습니다.

## CLI 시작하기

`cargo install --locked --path crates/learnus-cli`로 설치하거나 `dist/learnus-win32-amd64.exe` 또는 `dist/learnus-linux-x86_64`를 직접 실행합니다. Linux에서 파일을 복사한 뒤 실행 권한을 확인하세요.

```sh
learnus doctor
learnus --synthetic --json courses --semester 2026-2
learnus --synthetic course 42
learnus --synthetic detail 42:a:21
learnus --synthetic metadata 42:f:20
learnus --synthetic verify 42:f:20
```

`metadata`에서 알 수 없는 크기는 `null`입니다. `verify`는 파일을 저장하지 않고 합성 데이터 24바이트의 길이와 SHA-256을 계산합니다. `42:f:23`을 지정하면 제한 오류가 납니다. `--json`을 붙이면 오류도 표준 출력에서 읽을 수 있습니다.

## 유지보수

사이트 구조가 바뀌면 [기여 가이드](CONTRIBUTING.md)에 따라 합성 예제를 추가하고 Core 파서 한 곳을 수정하세요. Tauri, Svelte, SQLite, Drive, 스케줄러, 저장 경로, 동영상 처리와 FFmpeg는 Archive에 남아 있습니다. [설계 결정](docs/DECISIONS.md), [배포 절차](docs/RELEASE.md), [의존성 고지](docs/THIRD_PARTY.md), [변경 기록](CHANGELOG.md)에서 세부 내용을 확인할 수 있습니다.
