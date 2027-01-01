# 📌 UniLang（Go版）の Homebrew Formula テンプレート
class Unilang < Formula
  desc "Unified language runnable directly and convertible to 13 languages and 7 formats (Go edition)"
  homepage "https://github.com/i-mabu/unilang"
  version "0.2.0"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/i-mabu/unilang/releases/download/v0.2.0/unilang-darwin-arm64"
      sha256 "6ab5e7400a017ac8b844690a401a63a093eb0a6e8ff69c39e8e0b0804197882b"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/i-mabu/unilang/releases/download/v0.2.0/unilang-linux-arm64"
      sha256 "0fc4795ea75677fdcd213ef96e463bda5652c5cde885c03278b0978270971335"
    else
      url "https://github.com/i-mabu/unilang/releases/download/v0.2.0/unilang-linux-amd64"
      sha256 "bbeef2fad7ddd59ef4ecaa100815e8f51671ef9e983e42d34838a23c42a29cbf"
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
