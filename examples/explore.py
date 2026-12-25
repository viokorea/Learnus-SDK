"""Run after installing the wheel. No credentials are needed."""

from io import BytesIO

from learnus import CourseFilter, LearnUsClient

with LearnUsClient.synthetic() as client:
    courses = client.courses(CourseFilter(semester="2026-2"))
    for course in courses:
        room = client.classroom(course.id)
        for activity in room.activities:
            print(activity.key, activity.kind, activity.name)
    print(client.detail("42:a:21").deadline)
    output = BytesIO()
    receipt = client.stream("42:f:20", output.write)
    assert receipt.bytes == len(output.getvalue()) == 24
    print(receipt.sha256)
