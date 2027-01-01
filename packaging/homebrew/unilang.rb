# 📌 UniLang（Go版）の Homebrew Formula テンプレート
class Unilang < Formula
  desc "Unified language runnable directly and convertible to 13 languages and 7 formats (Go edition)"
  homepage "https://github.com/unilang-dev/unilang"
  version "0.2.2"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/unilang-dev/unilang/releases/download/v0.2.2/unilang-darwin-arm64"
      sha256 "75d7db17c4a2e937f72f3a5564ea12f4ef7eef469aacea833b1cac9815607275"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/unilang-dev/unilang/releases/download/v0.2.2/unilang-linux-arm64"
      sha256 "3fc3b7a1e59e476a866564a693a0c232f405e8432cb26bdd3e34e5cef35598a9"
    else
      url "https://github.com/unilang-dev/unilang/releases/download/v0.2.2/unilang-linux-amd64"
      sha256 "356a513491a7999b61ac1ffdb52e670cb9dbe9a58bd16c322d17dac22485b848"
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
