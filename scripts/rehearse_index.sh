#!/usr/bin/env bash
# Disposable manylinux container only. Never pass a registry URL or a credential.
set -euo pipefail
if [[ ! -f /.dockerenv || "$(ls -A /sys/class/net)" != lo ]]; then
  echo 'Run this rehearsal in an isolated Docker container with --network none.' >&2
  exit 2
fi
export HOME=/tmp/rehearsal-home
mkdir "$HOME" /tmp/distributions
export PIP_CONFIG_FILE=/dev/null PYTHON_KEYRING_BACKEND=keyring.backends.null.Keyring
unset HTTP_PROXY HTTPS_PROXY ALL_PROXY http_proxy https_proxy all_proxy
unset TWINE_REPOSITORY TWINE_REPOSITORY_URL TWINE_USERNAME TWINE_PASSWORD
unset PIP_INDEX_URL PIP_EXTRA_INDEX_URL PIP_TRUSTED_HOST
/opt/python/cp312-cp312/bin/python -m venv /tmp/uploader
source /tmp/uploader/bin/activate
python -m pip install -q --no-index --find-links /tools --only-binary=:all: \
  twine==7.0.0 pypiserver==2.4.3
# The reviewed files and the uploaded files live on different filesystems.
PYTHONPATH=/sdk/scripts python -c \
  'from pathlib import Path; from index_release import verify_directory; verify_directory(Path("/review"), require_mac=False)'
twine check --strict /review/*
pypi-server run -i 127.0.0.1 -p 8765 --server wsgiref -a . -P . --disable-fallback \
  --health-endpoint /ready --hash-algo sha256 /tmp/distributions &
server=$!
trap 'kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true' EXIT
curl -fsS --retry-connrefused --retry 5 --max-time 10 http://127.0.0.1:8765/ready >/dev/null
TWINE_USERNAME=local TWINE_PASSWORD=unused twine upload --non-interactive \
  --disable-progress-bar --config-file /dev/null --repository-url http://127.0.0.1:8765/ /review/*
PYTHONPATH=/sdk/scripts python - <<'PY'
from pathlib import Path
from index_release import verify_directory
want = verify_directory(Path("/review"), require_mac=False)
have = verify_directory(Path("/tmp/distributions"), require_mac=False)
if want != have:
    raise ValueError("Uploaded bytes differ from approved artifacts")
print(len(have), "uploaded files match the reviewed SHA-256 values")
PY
python -m venv /tmp/client
digest=$(sha256sum /review/*manylinux*.whl | cut -d' ' -f1)
echo "learnus-sdk==0.1.0rc1 --hash=sha256:$digest" > /tmp/approved.txt
/tmp/client/bin/python -I -m pip --isolated install --disable-pip-version-check \
  --no-cache-dir --only-binary=:all: --require-hashes --no-deps \
  --index-url http://127.0.0.1:8765/simple -r /tmp/approved.txt
/tmp/client/bin/python -I -m pip check
/tmp/client/bin/python -I -X utf8 /sdk/examples/explore.py
echo 'Local upload, digest comparison, indexed installation and example passed.'
