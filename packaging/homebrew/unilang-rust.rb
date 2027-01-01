# 📌 UniLang（Rust版）の Homebrew Formula テンプレート
class UnilangRust < Formula
  desc "Unified language runnable directly and convertible to 13 languages and 7 formats (Rust edition)"
  homepage "https://github.com/unilang-dev/unilang"
  version "0.2.2"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/unilang-dev/unilang/releases/download/v0.2.2/unilang-rust-darwin-arm64"
      sha256 "1be8cab1ec1f46744242622cb533008ceb28f9ede1ff931bf79515c3f6834e56"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/unilang-dev/unilang/releases/download/v0.2.2/unilang-rust-linux-arm64"
      sha256 "7189cae83bb8700dca53fbc4399ddb5e14e7934aee15fb331dbc36f4625552c8"
    else
      url "https://github.com/unilang-dev/unilang/releases/download/v0.2.2/unilang-rust-linux-amd64"
      sha256 "893a64daf26661bec38f35116808314c2b70f1f44eab738e58cecb58fbddb14e"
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
