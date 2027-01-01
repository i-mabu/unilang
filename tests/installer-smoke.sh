#!/bin/sh
# 📌 install.sh の取得・検証・置換フローをローカルモックで確認する
set -eu
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT INT TERM
MOCK_DIR="$TMP_DIR/mock"
INSTALL_DIR="$TMP_DIR/install"
mkdir -p "$MOCK_DIR"

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=darwin ;;
  *) echo "unsupported test OS: $(uname -s)" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64|amd64) arch=amd64 ;;
  arm64|aarch64) arch=arm64 ;;
  *) echo "unsupported test architecture: $(uname -m)" >&2; exit 1 ;;
esac
asset="unilang-${os}-${arch}"
printf '#!/bin/sh\nprintf "unilang 0.2.1\\n"\n' > "$MOCK_DIR/$asset"
chmod 0755 "$MOCK_DIR/$asset"
if command -v sha256sum >/dev/null 2>&1; then
  hash="$(sha256sum "$MOCK_DIR/$asset" | awk '{print tolower($1)}')"
else
  hash="$(shasum -a 256 "$MOCK_DIR/$asset" | awk '{print tolower($1)}')"
fi
printf '%s  %s\n' "$hash" "$asset" > "$MOCK_DIR/SHA256SUMS"

cat > "$MOCK_DIR/curl" <<'MOCK_CURL'
#!/bin/sh
set -eu
out=
url=
while [ "$#" -gt 0 ]; do
  if [ "$1" = "-o" ]; then
    out="$2"
    shift 2
  else
    url="$1"
    shift
  fi
done
[ -n "$out" ] && [ -n "$url" ] || exit 2
case "$url" in
  */SHA256SUMS) cp "$UNILANG_MOCK_DIR/SHA256SUMS" "$out" ;;
  */*) cp "$UNILANG_MOCK_DIR/${url##*/}" "$out" ;;
  *) exit 2 ;;
esac
MOCK_CURL
chmod 0755 "$MOCK_DIR/curl"

PATH="$MOCK_DIR:$PATH" HOME="$TMP_DIR/home" SHELL=/bin/sh \
  UNILANG_MOCK_DIR="$MOCK_DIR" UNILANG_VERSION=0.2.1 \
  UNILANG_DOWNLOAD_BASE=https://mock.invalid \
  sh "$ROOT/install.sh" --install-dir "$INSTALL_DIR" --no-path
[ -x "$INSTALL_DIR/unilang" ]
"$INSTALL_DIR/unilang" --version | grep -Fx 'unilang 0.2.1' >/dev/null

cp "$INSTALL_DIR/unilang" "$TMP_DIR/original"
printf '%064d  %s\n' 0 "$asset" > "$MOCK_DIR/SHA256SUMS"
if PATH="$MOCK_DIR:$PATH" HOME="$TMP_DIR/home" SHELL=/bin/sh \
  UNILANG_MOCK_DIR="$MOCK_DIR" UNILANG_VERSION=0.2.1 \
  UNILANG_DOWNLOAD_BASE=https://mock.invalid \
  sh "$ROOT/install.sh" --install-dir "$INSTALL_DIR" --no-path >"$TMP_DIR/bad.out" 2>&1; then
  echo "installer accepted a bad checksum" >&2
  exit 1
fi
cmp "$TMP_DIR/original" "$INSTALL_DIR/unilang"
echo "install.sh mock smoke test passed"
