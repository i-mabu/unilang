#!/bin/sh
# 📌 リリース時の SHA256SUMS から Homebrew / Scoop 用マニフェストを生成する
set -eu

if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "使い方: $0 <version> <SHA256SUMS> [output_dir]" >&2
  exit 1
fi

RAW_VERSION="$1"
VERSION="${RAW_VERSION#v}"
TAG="v${VERSION}"
SUMS_FILE="$2"
OUT_DIR="${3:-packaging}"
REPO="unilang-dev/unilang"

if [ ! -f "$SUMS_FILE" ]; then
  echo "エラー: SHA256SUMS が見つかりません: $SUMS_FILE" >&2
  exit 1
fi

# 💡 SHA256SUMS から対象ファイル名と完全一致するハッシュを取得する
get_sha() {
  asset="$1"
  sha="$(awk -v name="$asset" '
    NF >= 2 {
      file = $2
      sub(/^\*/, "", file)
      if (file == name) {
        print tolower($1)
        exit
      }
    }
  ' "$SUMS_FILE")"
  if [ -z "$sha" ]; then
    echo "エラー: SHA256SUMS に ${asset} が見つかりません" >&2
    exit 1
  fi
  printf '%s' "$sha"
}

SHA_DARWIN_ARM64="$(get_sha unilang-darwin-arm64)"
SHA_LINUX_AMD64="$(get_sha unilang-linux-amd64)"
SHA_LINUX_ARM64="$(get_sha unilang-linux-arm64)"
SHA_WINDOWS_AMD64="$(get_sha unilang-windows-amd64.exe)"

SHA_RUST_DARWIN_ARM64="$(get_sha unilang-rust-darwin-arm64)"
SHA_RUST_LINUX_AMD64="$(get_sha unilang-rust-linux-amd64)"
SHA_RUST_LINUX_ARM64="$(get_sha unilang-rust-linux-arm64)"
SHA_RUST_WINDOWS_AMD64="$(get_sha unilang-rust-windows-amd64.exe)"

mkdir -p "${OUT_DIR}/homebrew" "${OUT_DIR}/scoop"

cat > "${OUT_DIR}/homebrew/unilang.rb" <<EOF
# 📌 UniLang（Go版）の Homebrew Formula テンプレート
class Unilang < Formula
  desc "Unified language runnable directly and convertible to 13 languages and 7 formats (Go edition)"
  homepage "https://github.com/${REPO}"
  version "${VERSION}"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/${REPO}/releases/download/${TAG}/unilang-darwin-arm64"
      sha256 "${SHA_DARWIN_ARM64}"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/${REPO}/releases/download/${TAG}/unilang-linux-arm64"
      sha256 "${SHA_LINUX_ARM64}"
    else
      url "https://github.com/${REPO}/releases/download/${TAG}/unilang-linux-amd64"
      sha256 "${SHA_LINUX_AMD64}"
    end
  end

  def install
    asset =
      if OS.mac?
        "unilang-darwin-arm64"
      elsif Hardware::CPU.arm?
        "unilang-linux-arm64"
      else
        "unilang-linux-amd64"
      end
    bin.install asset => "unilang"
  end

  test do
    assert_match "unilang #{version}", shell_output("#{bin}/unilang --version")
  end
end
EOF

cat > "${OUT_DIR}/homebrew/unilang-rust.rb" <<EOF
# 📌 UniLang（Rust版）の Homebrew Formula テンプレート
class UnilangRust < Formula
  desc "Unified language runnable directly and convertible to 13 languages and 7 formats (Rust edition)"
  homepage "https://github.com/${REPO}"
  version "${VERSION}"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/${REPO}/releases/download/${TAG}/unilang-rust-darwin-arm64"
      sha256 "${SHA_RUST_DARWIN_ARM64}"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/${REPO}/releases/download/${TAG}/unilang-rust-linux-arm64"
      sha256 "${SHA_RUST_LINUX_ARM64}"
    else
      url "https://github.com/${REPO}/releases/download/${TAG}/unilang-rust-linux-amd64"
      sha256 "${SHA_RUST_LINUX_AMD64}"
    end
  end

  def install
    asset =
      if OS.mac?
        "unilang-rust-darwin-arm64"
      elsif Hardware::CPU.arm?
        "unilang-rust-linux-arm64"
      else
        "unilang-rust-linux-amd64"
      end
    bin.install asset => "unilang"
  end

  test do
    assert_match "unilang #{version}", shell_output("#{bin}/unilang --version")
  end
end
EOF

cat > "${OUT_DIR}/scoop/unilang.json" <<EOF
{
  "version": "${VERSION}",
  "description": "Unified language runnable directly and convertible to 13 languages and 7 formats (Go edition)",
  "homepage": "https://github.com/${REPO}",
  "license": "MIT",
  "architecture": {
    "64bit": {
      "url": "https://github.com/${REPO}/releases/download/${TAG}/unilang-windows-amd64.exe#/unilang.exe",
      "hash": "${SHA_WINDOWS_AMD64}"
    }
  },
  "bin": "unilang.exe",
  "checkver": {
    "github": "https://github.com/${REPO}"
  },
  "autoupdate": {
    "architecture": {
      "64bit": {
        "url": "https://github.com/${REPO}/releases/download/v\$version/unilang-windows-amd64.exe#/unilang.exe"
      }
    },
    "hash": {
      "url": "\$baseurl/SHA256SUMS",
      "regex": "(?m)^(\$sha256)\\\\s+\\\\*?unilang-windows-amd64\\\\.exe\\\\s*\$"
    }
  }
}
EOF

cat > "${OUT_DIR}/scoop/unilang-rust.json" <<EOF
{
  "version": "${VERSION}",
  "description": "Unified language runnable directly and convertible to 13 languages and 7 formats (Rust edition)",
  "homepage": "https://github.com/${REPO}",
  "license": "MIT",
  "architecture": {
    "64bit": {
      "url": "https://github.com/${REPO}/releases/download/${TAG}/unilang-rust-windows-amd64.exe#/unilang.exe",
      "hash": "${SHA_RUST_WINDOWS_AMD64}"
    }
  },
  "bin": "unilang.exe",
  "checkver": {
    "github": "https://github.com/${REPO}"
  },
  "autoupdate": {
    "architecture": {
      "64bit": {
        "url": "https://github.com/${REPO}/releases/download/v\$version/unilang-rust-windows-amd64.exe#/unilang.exe"
      }
    },
    "hash": {
      "url": "\$baseurl/SHA256SUMS",
      "regex": "(?m)^(\$sha256)\\\\s+\\\\*?unilang-rust-windows-amd64\\\\.exe\\\\s*\$"
    }
  }
}
EOF

echo "マニフェストを生成しました: ${OUT_DIR} (${TAG})"
