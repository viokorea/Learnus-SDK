# LearnUs SDK

Unofficial read-only bindings for CPython 3.10+. This release candidate supports the bundled example and local synthetic fixtures. Standalone school sign-in is unavailable.

Use only your own authorized resources for personal backup. Do not redistribute course material. The MIT license covers the SDK code and grants no rights to school content.

Install this release candidate into a virtual environment with regular CPython 3.10 or newer.

```sh
python -m pip install --only-binary=:all: learnus-sdk==0.1.0rc1
```

The example runs offline. Never paste passwords or cookies into SDK scripts.

```python
from learnus import CourseFilter, LearnUsClient

with LearnUsClient.synthetic() as client:
    client.check_session()
    for course in client.courses(CourseFilter(semester="2026-2")):
        for activity in client.classroom(course.id).activities:
            print(activity.key, activity.kind, activity.name)
```

See the [API reference](https://github.com/viokorea/Learnus-SDK/blob/main/docs/API.md)
for local replay, immutable models, warnings, exceptions and stream callbacks.
Third-party notices are installed in the distribution's `licenses` directory.

비공식 읽기 전용 SDK입니다. 독립 로그인은 제공하지 않으며 합성 데이터로 실행합니다.
본인에게 저장이 허용된 자료만 개인 백업 목적으로 사용하세요. 강의자료를 재배포하지 마세요.
MIT 라이선스는 SDK 코드에 적용되며 학교 자료에 대한 권리를 부여하지 않습니다.
