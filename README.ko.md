# LearnUs SDK

**개인 백업을 돕는 비공식 읽기 전용 SDK입니다.** 강좌와 학기, 주차별 활동, 게시판, 과제 정보를 조회하고 저장이 허용된 파일을 일정한 크기로 나눠 읽습니다. Rust, Python, CLI와 기존 LearnUs Archive가 같은 Rust Core를 사용합니다.

[English](README.md) · [API](docs/API.md) · [검증 보고서](docs/VERIFICATION.md) · [성능 측정](docs/BENCHMARKS.md) · [보안](SECURITY.md)

**본인에게 저장이 허용된 자료만 개인 백업 목적으로 사용하세요.** 다른 사람의 제출물 수집, 강의자료 재배포, 다운로드 및 접근 제한 우회를 금합니다. [MIT 라이선스](LICENSE)는 SDK 코드에 적용되며 학교 서비스나 자료에 대한 권리를 부여하지 않습니다. 이 프로젝트는 학교나 플랫폼 운영사의 공식 제품이 아닙니다.

## 현재 후보 버전의 범위

| 환경 | 확인한 동작 |
|---|---|
| Rust | Core 독립 빌드와 테스트, Linux Rust 1.88 검사. Windows에서는 소유자가 공식 로그인 창에서 인증한 뒤 대시보드만 한 번 조회해 연결을 확인했습니다. |
| Python | [PyPI의 `learnus-sdk` 0.1.0rc1](https://pypi.org/project/learnus-sdk/0.1.0rc1/)을 `learnus`로 불러옵니다. Windows x64, Linux x86-64(manylinux 2.28), macOS Apple Silicon용 ABI3 휠을 제공합니다. |
| CLI | 위 세 환경에서 합성 예제, 로컬 입력, 일반 출력과 JSON 출력을 확인했습니다. |
| Archive | 두 앱의 개발 브랜치가 공개된 같은 Core를 사용합니다. Windows에서는 앱 시작과 데이터 호환성을 확인했습니다. macOS에서 앱 실행은 미검증입니다. [마이그레이션과 복구](docs/MIGRATION.md)를 참고하세요. |

Python과 CLI에서 학교에 직접 로그인하는 기능은 제공하지 않습니다. 비밀번호, 쿠키, 서명된 URL을 입력하지 마세요. 아래 예제는 합성 데이터만 사용하고 외부에 접속하지 않습니다. [GitHub 사전 릴리스](https://github.com/viokorea/Learnus-SDK/releases/tag/v0.1.0-rc.1)와 [체크섬 및 설치 검증 기록](docs/evidence/0.1.0rc1/README.md)에서 배포 파일과 검증 범위를 확인할 수 있습니다.

## Python 시작하기

일반 CPython 3.10~3.15 가상환경에서 후보 버전을 지정해 설치하세요. 휠을 설치할 때 Rust가 필요하지 않습니다.

```sh
python -m pip install --only-binary=:all: learnus-sdk==0.1.0rc1
```

Python에서 아래 코드를 실행하거나 SDK 저장소에서 `python -X utf8 examples/explore.py`를 실행하세요.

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

[릴리스 태그](https://github.com/viokorea/Learnus-SDK/tree/v0.1.0-rc.1)를 체크아웃하고 SDK 루트에서 `cargo run --locked -p learnus-core --example explore`를 실행합니다. SDK와 같은 상위 폴더에 있는 별도 프로젝트라면 다음 의존성을 추가하세요. [Git 태그로 고정](docs/evidence/0.1.0rc1/README.md#rust)해도 됩니다. Core와 CLI는 crates.io에 게시하지 않았습니다.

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

Cargo로 공개 태그에서 CLI를 설치하세요. 이미 소스를 내려받았다면 `cargo install --locked --path crates/learnus-cli`로 설치해도 됩니다.

```sh
cargo install --git https://github.com/viokorea/Learnus-SDK.git --tag v0.1.0-rc.1 --locked learnus-cli
```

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
