#!/bin/sh
# 📌 UniLang 1行インストーラー（Linux / macOS向け）
set -eu

REPO="unilang-dev/unilang"
EDITION="${UNILANG_EDITION:-go}"
VERSION="${UNILANG_VERSION:-latest}"
INSTALL_DIR="${UNILANG_INSTALL_DIR:-${HOME}/.local/bin}"
NO_PATH="${UNILANG_NO_PATH:-0}"
API_URL="${UNILANG_API_URL:-https://api.github.com/repos/${REPO}/releases/latest}"
DOWNLOAD_BASE="${UNILANG_DOWNLOAD_BASE:-https://github.com/${REPO}/releases/download}"

# 💡 ヘルプを表示する
usage() {
  cat <<'EOF'
使い方: install.sh [オプション]

オプション:
  --edition <go|rust>   取得するエディション（既定: go）
  --version <tag>       バージョン指定（例: v0.2.2、既定: latest）
  --install-dir <dir>   配置先ディレクトリ（既定: $HOME/.local/bin）
  --no-path             シェル設定ファイルへの PATH 追記を行わない
  -h, --help            このヘルプを表示

環境変数:
  UNILANG_EDITION       --edition の既定値
  UNILANG_VERSION       --version の既定値
  UNILANG_INSTALL_DIR   --install-dir の既定値
  UNILANG_NO_PATH       1 を指定すると PATH 追記を行わない
EOF
}

# 💡 引数を解析する
while [ "$#" -gt 0 ]; do
  case "$1" in
    --edition)
      [ "$#" -ge 2 ] || { echo "エラー: --edition には go または rust を指定してください" >&2; exit 1; }
      EDITION="$2"
      shift 2
      ;;
    --edition=*)
      EDITION="${1#--edition=}"
      shift
      ;;
    --version)
      [ "$#" -ge 2 ] || { echo "エラー: --version にはタグ名を指定してください" >&2; exit 1; }
      VERSION="$2"
      shift 2
      ;;
    --version=*)
      VERSION="${1#--version=}"
      shift
      ;;
    --install-dir)
      [ "$#" -ge 2 ] || { echo "エラー: --install-dir にはディレクトリを指定してください" >&2; exit 1; }
      INSTALL_DIR="$2"
      shift 2
      ;;
    --install-dir=*)
      INSTALL_DIR="${1#--install-dir=}"
      shift
      ;;
    --no-path)
      NO_PATH="1"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "エラー: 不明なオプションです: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

case "$EDITION" in
  go|rust) ;;
  *)
    echo "エラー: --edition は go または rust を指定してください: $EDITION" >&2
    exit 1
    ;;
esac

# 💡 OS とアーキテクチャを検出する
detect_platform() {
  raw_os="$(uname -s)"
  raw_arch="$(uname -m)"

  case "$raw_os" in
    Linux) OS="linux" ;;
    Darwin) OS="darwin" ;;
    *)
      echo "エラー: 未対応のOSです: ${raw_os}（Linux / macOS 向け。Windows は install.ps1 を使ってください）" >&2
      exit 1
      ;;
  esac

  case "$raw_arch" in
    x86_64|amd64) ARCH="amd64" ;;
    arm64|aarch64) ARCH="arm64" ;;
    *)
      echo "エラー: 未対応のアーキテクチャです: ${raw_arch}" >&2
      exit 1
      ;;
  esac

  if [ "$OS" = "darwin" ] && [ "$ARCH" = "amd64" ]; then
    echo "エラー: macOS (amd64) の配布バイナリはありません。ソースからビルドしてください。" >&2
    exit 1
  fi
}

# 💡 HTTPS では TLS 1.2 以上とプロトコル固定を強制して取得する
fetch_to_file() {
  url="$1"
  out="$2"
  case "$url" in
    https://*)
      curl -fsSL --proto '=https' --proto-redir '=https' --tlsv1.2 \
        --user-agent "unilang-installer" \
        --connect-timeout 15 --max-time 120 \
        -o "$out" "$url"
      ;;
    http://*)
      curl -fsSL \
        --user-agent "unilang-installer" \
        --connect-timeout 15 --max-time 120 \
        -o "$out" "$url"
      ;;
    *)
      echo "エラー: 未対応のURLスキームです: $url" >&2
      exit 1
      ;;
  esac
}

# 💡 SHA-256 を計算する（Linux の sha256sum / macOS の shasum に対応）
compute_sha256() {
  target="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$target" | awk '{print tolower($1)}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$target" | awk '{print tolower($1)}'
  else
    echo "エラー: sha256sum または shasum が見つかりません" >&2
    exit 1
  fi
}

# 💡 SHA256SUMS から対象ファイル名と完全一致するハッシュを取り出す
lookup_sha256() {
  sums_file="$1"
  asset_name="$2"
  awk -v name="$asset_name" '
    NF >= 2 {
      file = $2
      sub(/^\*/, "", file)
      if (file == name) {
        print tolower($1)
        exit
      }
    }
  ' "$sums_file"
}

# 💡 latest タグを GitHub Releases API から解決する
resolve_tag() {
  if [ "$VERSION" = "latest" ]; then
    api_json="${TMP_DIR}/release.json"
    fetch_to_file "$API_URL" "$api_json"
    tag="$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$api_json" | head -n 1)"
    if [ -z "$tag" ]; then
      echo "エラー: 最新リリースのタグ名を取得できませんでした" >&2
      exit 1
    fi
    TAG="$tag"
  else
    case "$VERSION" in
      v*) TAG="$VERSION" ;;
      *) TAG="v${VERSION}" ;;
    esac
  fi
}

# 💡 必要に応じてシェル設定ファイルへ PATH を追記する
configure_path() {
  case ":${PATH}:" in
    *":${INSTALL_DIR}:"*)
      return 0
      ;;
  esac

  if [ "$NO_PATH" = "1" ]; then
    echo "ヒント: ${INSTALL_DIR} が PATH に含まれていません。必要に応じて PATH へ追加してください。"
    return 0
  fi

  shell_name="$(basename "${SHELL:-sh}")"
  case "$shell_name" in
    zsh)
      rc_file="${ZDOTDIR:-$HOME}/.zshrc"
      line="export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
    bash)
      if [ -f "${HOME}/.bashrc" ]; then
        rc_file="${HOME}/.bashrc"
      else
        rc_file="${HOME}/.profile"
      fi
      line="export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
    fish)
      rc_file="${HOME}/.config/fish/config.fish"
      line="fish_add_path \"${INSTALL_DIR}\""
      ;;
    *)
      rc_file="${HOME}/.profile"
      line="export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
  esac

  mkdir -p "$(dirname "$rc_file")"
  marker="# Added by UniLang installer"
  if [ -f "$rc_file" ] && grep -Fq "$INSTALL_DIR" "$rc_file"; then
    echo "PATH 設定はすでに ${rc_file} に含まれています。"
  else
    printf '\n%s\n%s\n' "$marker" "$line" >> "$rc_file"
    echo "PATH を ${rc_file} に追記しました。"
  fi
  echo "現在のシェルに反映するには、シェルを再起動するか次を実行してください:"
  echo "  ${line}"
}

command -v curl >/dev/null 2>&1 || {
  echo "エラー: curl が見つかりません" >&2
  exit 1
}

detect_platform

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT INT TERM

resolve_tag

if [ "$EDITION" = "rust" ]; then
  ASSET="unilang-rust-${OS}-${ARCH}"
else
  ASSET="unilang-${OS}-${ARCH}"
fi

ASSET_URL="${DOWNLOAD_BASE}/${TAG}/${ASSET}"
SUMS_URL="${DOWNLOAD_BASE}/${TAG}/SHA256SUMS"
TMP_BIN="${TMP_DIR}/${ASSET}"
TMP_SUMS="${TMP_DIR}/SHA256SUMS"

echo "UniLang ${TAG}（${EDITION}版 / ${OS}-${ARCH}）を取得しています..."
fetch_to_file "$ASSET_URL" "$TMP_BIN"
fetch_to_file "$SUMS_URL" "$TMP_SUMS"

# 💡 SHA256SUMS と照合して改ざんや破損を検出する
EXPECTED_HASH="$(lookup_sha256 "$TMP_SUMS" "$ASSET")"
if [ -z "$EXPECTED_HASH" ]; then
  echo "エラー: SHA256SUMS に ${ASSET} の項目が見つかりません" >&2
  exit 1
fi
ACTUAL_HASH="$(compute_sha256 "$TMP_BIN")"
if [ "$ACTUAL_HASH" != "$EXPECTED_HASH" ]; then
  echo "エラー: SHA256 チェックサムが一致しません（期待: ${EXPECTED_HASH} / 実際: ${ACTUAL_HASH}）" >&2
  exit 1
fi

mkdir -p "$INSTALL_DIR"
DEST="${INSTALL_DIR}/unilang"
STAGE="${INSTALL_DIR}/.unilang.tmp.$$"
cp "$TMP_BIN" "$STAGE"
chmod 0755 "$STAGE"
mv -f "$STAGE" "$DEST"

echo "インストール完了: ${DEST}"
"$DEST" --version
configure_path
