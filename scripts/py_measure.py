"""Isolated worker. Only imports and objects used in the measurement belong here."""

import json
import os
import sys
import time

import learnus
from learnus._native import NativeClient

count, warmup = map(int, sys.argv[1:3])
if sys.argv[3] == "typed":
    client = learnus.LearnUsClient.synthetic()

    def run() -> None:
        listing = client.courses()
        room = client.classroom(listing.courses[0].id)
        task = client.detail("42:a:21")
        assert (len(listing), len(room.activities), len(task.attachments)) == (4, 7, 1)

    cancel = client.cancel
else:
    native = NativeClient.synthetic(50, 512 * 1024 * 1024)

    def raw() -> None:
        native.courses(None)
        native.classroom("42")
        native.detail("42:a:21", True, False)

    run = raw
    cancel = native.cancel

for _ in range(warmup):
    run()
samples = []
for _ in range(count):
    start = time.perf_counter_ns()
    run()
    samples.append(time.perf_counter_ns() - start)
start = time.perf_counter_ns()
for _ in range(100_000):
    cancel()
print(
    json.dumps(
        {
            "pid": os.getpid(),
            "ns": samples,
            "cancel_ns": (time.perf_counter_ns() - start) / 100_000,
        }
    ),
    flush=True,
)
sys.stdin.readline()
