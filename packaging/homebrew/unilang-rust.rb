# 📌 UniLang（Rust版）の Homebrew Formula テンプレート
class UnilangRust < Formula
  desc "Unified language runnable directly and convertible to 13 languages and 7 formats (Rust edition)"
  homepage "https://github.com/i-mabu/unilang"
  version "0.2.0"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/i-mabu/unilang/releases/download/v0.2.0/unilang-rust-darwin-arm64"
      sha256 "b45331ae84137a5710bfa656207e1f8d78eb4ff5e8c23a3f2bcf4089022dea0d"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/i-mabu/unilang/releases/download/v0.2.0/unilang-rust-linux-arm64"
      sha256 "146d73dee998472b5e8ce767e011daf6f715ca2f6e70d604afd356b8b08fe39f"
    else
      url "https://github.com/i-mabu/unilang/releases/download/v0.2.0/unilang-rust-linux-amd64"
      sha256 "b2cedc888e53ac49b5f028ca7f3038de664220bdac8d65d1952c132283507d72"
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
