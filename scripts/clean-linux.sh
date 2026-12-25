#!/usr/bin/env bash
# Run in a new manylinux container with networking disabled and just the
# candidate, example and scripts mounted read-only under /sdk.
set -euo pipefail
cd /sdk
if command -v cargo || command -v rustc; then
    echo "Use a fresh image without a Rust installation" >&2
    exit 1
fi
for abi in 310 311 312 313 314 315; do
    "/opt/python/cp$abi-cp$abi/bin/python" scripts/smoke.py dist/*manylinux*.whl
done
install -m 755 dist/learnus-linux-x86_64 /tmp/learnus
/tmp/learnus --synthetic --json verify 42:f:20 | grep -F '88f668fbb8bd18232178a725c57c8368e1988f40b82e5f1ec5d3269598d3d109'
echo 'Offline candidate verified'
