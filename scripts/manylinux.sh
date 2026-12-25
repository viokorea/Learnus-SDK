#!/usr/bin/env bash
# Run inside the manylinux_2_28 x86_64 image. Workspace is /sdk.
set -euo pipefail
cd /sdk
if [[ ! -x "$HOME/.cargo/bin/rustup" ]]; then
  curl --fail --silent --show-error --proto '=https' https://sh.rustup.rs -o /tmp/rustup.sh
  sh /tmp/rustup.sh -y --profile minimal --default-toolchain 1.100.1
fi
source "$HOME/.cargo/env"
export CARGO_BUILD_JOBS=4
/opt/python/cp310-cp310/bin/python -m venv /tmp/sdk-venv
source /tmp/sdk-venv/bin/activate
python -m pip install -r requirements-dev.txt
python scripts/verify.py core wheel
auditwheel show dist/*manylinux*.whl
python -m pip download --only-binary=:all: --dest /tmp/sdk-build-tools -r requirements-build.txt
python scripts/rebuild.py --build-tools /tmp/sdk-build-tools
for abi in 311 312 313 314 315; do
  "/opt/python/cp$abi-cp$abi/bin/python" scripts/smoke.py --contracts dist/*manylinux*.whl
done
