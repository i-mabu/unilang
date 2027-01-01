![UniLang バナー：変換先ファイルが周回する光る球体](assets/unilang-banner.jpg)

# 🌐 UniLang

UniLang（Universal + Language）は、1つのソース（`.uni`）をそのまま実行でき、
主要な開発言語とデータ形式へ変換できる統一言語です。Go標準ライブラリのみで
作った静的リンクの単一バイナリで動き、UniLang自体の実行にPythonや
Node.jsなどの実行系は要りません。同じ範囲をRust単体バイナリ（`rust/`）でも
提供します（[導入](#導入)参照）。どちらも同じコマンドを受け付け、
同じ出力を生成します。

[English README](README.en.md)（日本語版が正本です）

[![CI](https://github.com/unilang-dev/unilang/actions/workflows/ci.yml/badge.svg)](https://github.com/unilang-dev/unilang/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/unilang-dev/unilang)](https://github.com/unilang-dev/unilang/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

現行の公開版は **v0.2.2** です。変更内容は
[CHANGELOG.md](CHANGELOG.md) を参照してください。

## 機能

| 区分 | 内容 |
| --- | --- |
| 言語生成（13種） | Python、JavaScript、TypeScript、Go、Ruby、PHP、Rust、Java、C#、Kotlin、Swift、C、C++ |
| 形式変換（7種） | JSON、YAML、TOML、XML、CSV、Markdown、HTML |
| 逆変換 | JSON / CSV / YAML / TOML → UniLang、全13言語の部分集合 → UniLang（生成コードの往復含む） |
| 言語コア | 変数、算術、文字列連結、比較・論理、`if`/`else`、`while`、`for-in`、関数（再帰可）、リスト、辞書、組み込み（`print`、`len`、`range`、`str`、`int`、`push`） |
| 高度な構文 | クラスと継承（多重継承・静的メンバー・`private`メソッド/フィールド）、例外（`try`/`catch`/`finally`/`throw`）、`switch`/`match`/`when`、let束縛ラムダ（`let f = lambda(x) x + 1`）、`struct`（classの別名）、ジェネリクス（静的＋実行時型検査）、型注釈・型推論、`async fn`/`await`（決定的な逐次意味論、全13ターゲット） |
| 単一バイナリ | Go版（標準ライブラリのみ・静的リンク）とRust版（依存は逆変換用 `regex` クレートのみ）の2種類を提供 |

### Go版とRust版の比較

| 項目 | Go版（既定） | Rust版 |
| --- | --- | --- |
| 外部依存 | なし（標準ライブラリのみ） | `regex` クレートのみ（逆変換用） |
| 対応コマンド・出力 | `run` / `convert` / `targets` / `self-update` / `--version` | Go版と同一 |
| 配布アセット名 | `unilang-<OS>-<アーキテクチャ>` | `unilang-rust-<OS>-<アーキテクチャ>` |
| 自己更新の取得元 | Go標準 `net/http` + `crypto/sha256` | `curl`（Windowsは未導入時にPowerShell）+ 内蔵SHA-256 |

## 導入

### 導入方法の比較

| 方法 | 対象OS | 状態 | 特徴 |
| --- | --- | --- | --- |
| 1行インストーラー（`install.sh`） | Linux / macOS | 利用可能（`main`） | `SHA256SUMS` 検証・配置・PATH追記を自動実行。Go版/Rust版切替可 |
| 1行インストーラー（`install.ps1`） | Windows | 利用可能（`main`） | `SHA256SUMS` 検証・配置・ユーザーPATH追記を自動実行。Go版/Rust版切替可 |
| Homebrew Tap | macOS / Linux | 準備中（未公開） | `packaging/homebrew/` に Formula テンプレート配置済み |
| Scoop Bucket | Windows | 準備中（未公開） | `packaging/scoop/` に Manifest テンプレート配置済み |
| 手動ダウンロード | 全対象環境 | 利用可能（[Releases](https://github.com/unilang-dev/unilang/releases)） | バイナリを直接取得し `SHA256SUMS` で照合して配置 |
| ソースビルド | Go / Rust 環境 | 利用可能 | 任意のOS/アーキテクチャ向けにローカルビルド |

### 1行インストーラー

#### Linux / macOS（`install.sh`）

```sh
# Go版（既定）を最新リリースから導入
curl -fsSL https://raw.githubusercontent.com/unilang-dev/unilang/main/install.sh | sh

# Rust版を導入
curl -fsSL https://raw.githubusercontent.com/unilang-dev/unilang/main/install.sh | sh -s -- --edition rust

# バージョンと配置先を指定（PATH追記をスキップする場合は --no-path）
curl -fsSL https://raw.githubusercontent.com/unilang-dev/unilang/main/install.sh | sh -s -- --version v0.2.2 --install-dir "$HOME/.local/bin"
```

#### Windows PowerShell（`install.ps1`）

```powershell
# Go版（既定）を最新リリースから導入
irm https://raw.githubusercontent.com/unilang-dev/unilang/main/install.ps1 | iex

# Rust版を導入
$env:UNILANG_EDITION = "rust"
irm https://raw.githubusercontent.com/unilang-dev/unilang/main/install.ps1 | iex

# バージョンや配置先をパラメータ指定
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/unilang-dev/unilang/main/install.ps1))) -Edition go -Version v0.2.2
```

### 配布バイナリの対応環境

| OS / アーキテクチャ | Go版アセット | Rust版アセット | 備考 |
| --- | --- | --- | --- |
| Linux amd64 | `unilang-linux-amd64` | `unilang-rust-linux-amd64` | `install.sh` 対応 |
| Linux arm64 | `unilang-linux-arm64` | `unilang-rust-linux-arm64` | `install.sh` 対応 |
| macOS arm64 | `unilang-darwin-arm64` | `unilang-rust-darwin-arm64` | `install.sh` 対応（Intel Macはソースビルド） |
| Windows amd64 | `unilang-windows-amd64.exe` | `unilang-rust-windows-amd64.exe` | `install.ps1` 対応 |

手動導入する場合は [Releases](https://github.com/unilang-dev/unilang/releases) から
上記バイナリと `SHA256SUMS` を取得し、照合したうえで `PATH` の通った場所へ
配置してください。

### パッケージマネージャ（テンプレート準備済み・未公開）

Homebrew Tap（`i-mabu/homebrew-tap`）と Scoop Bucket（`i-mabu/scoop-bucket`）は
**未作成・未公開**です。Formula / Manifest テンプレートと自動生成スクリプトは
[`packaging/`](packaging/README.md) に用意しており、タグリリース時に
`.github/workflows/release.yml` が `SHA256SUMS` から自動生成します。

リポジトリ作成・公開後の導入コマンド予定:

| パッケージマネージャ | Go版 | Rust版 |
| --- | --- | --- |
| Homebrew（macOS / Linux） | `brew install i-mabu/tap/unilang` | `brew install i-mabu/tap/unilang-rust` |
| Scoop（Windows） | `scoop bucket add unilang https://github.com/i-mabu/scoop-bucket && scoop install unilang` | `scoop install unilang-rust` |

### ソースからビルド

| 対象 | 必要環境 | コマンド | 出力先 |
| --- | --- | --- | --- |
| Go版 | Go 1.26以降（推奨 1.27系）、外部依存なし | `CGO_ENABLED=0 go build -o unilang .` | `./unilang` |
| Rust版 | stable版 Rust、`regex` クレートのみ | `cd rust && cargo build --release` | `rust/target/release/unilang`（Windowsは `.exe`） |

## 更新

`self-update` コマンドで更新確認と手動更新が行えます。通常のコマンド実行中に
バイナリを勝手に書き換えることはありません。

| コマンド | 動作 |
| --- | --- |
| `unilang self-update --check` | 最新リリースを確認して表示のみ行う（ダウンロード・差し替えなし） |
| `unilang self-update` | 最新リリースを確認し、`SHA256SUMS` を検証してから原子的に差し替える |
| `unilang self-update --edition rust` | Rust版アセットを取得して差し替える（既定は実行中バイナリと同じ版） |

差し替え時は同一ディレクトリへ一時ファイルを書き出して検証した後に置換します。
Windows では実行中バイナリのロックを回避するため、既存の `unilang.exe` を
`.old` へリネーム退避してから配置します。

通常コマンド（`run` / `convert` / `targets`）が成功終了した際、標準エラー出力が
端末（TTY）かつ `CI` / `UNILANG_NO_UPDATE_CHECK` が未設定の場合のみ、
24時間キャッシュ付きで最新リリースを確認し、新しい版があれば1行だけ
`stderr` へ通知します（`stdout` には出しません）。

### インストーラー・更新の環境変数

| 環境変数 | 対象 | 説明 |
| --- | --- | --- |
| `UNILANG_EDITION` | インストーラー | `go`（既定）または `rust` |
| `UNILANG_VERSION` | インストーラー | 取得バージョン（例: `v0.2.2`、既定: `latest`） |
| `UNILANG_INSTALL_DIR` | インストーラー | 配置先ディレクトリ（Linux/macOS既定: `~/.local/bin`、Windows既定: `%LOCALAPPDATA%\Programs\UniLang\bin`） |
| `UNILANG_NO_PATH` | インストーラー | `1` を指定すると PATH 追記をスキップ |
| `UNILANG_NO_UPDATE_CHECK` | CLI | `1` または `true` で通常実行時の更新通知を無効化 |

## 使い方

| コマンド | 用途 |
| --- | --- |
| `unilang --version` | バージョンを表示 |
| `unilang run <file.uni>` | UniLang ソースを直接実行 |
| `unilang convert --to <target> <file.uni>` | 言語（13種）または形式（7種）へ変換 |
| `unilang convert --from <format> <file>` | 形式（json/csv/yaml/toml）または全13言語から逆変換 |
| `unilang convert ... -o <file>` | 標準出力ではなくファイルへ書き出し |
| `unilang targets` | 対応している言語・形式・逆変換の一覧を表示 |
| `unilang self-update [--check]` | 最新リリースの確認・手動更新 |

```sh
unilang --version
unilang run examples/hello.uni
unilang convert --to python examples/hello.uni
unilang convert --to json examples/data.uni
unilang convert --from json examples/data.json
unilang convert --from python examples/hello.py
unilang targets
unilang self-update --check
```

## サンプル

```uni
let name = "UniLang"
let scores = [80, 90, 100]
fn total(xs) {
  let sum = 0
  for x in xs {
    sum = sum + x
  }
  return sum
}
print("Hello, " + name)
print(total(scores))
```

このファイルの実行結果と、生成したPython・JavaScript・Go版の実行結果は
一致します。サンプルと全変換例は `examples/` にあります。

## 未対応範囲

| 領域 | 制約・挙動 |
| --- | --- |
| 逆変換 | 全13言語の部分集合に対応し、範囲外の構文（import/require、goroutine/channel、スレッド生成等）は明示エラーで停止します。Python内包表記、JSテンプレートリテラルやmap/filter代入形など意味を保てる手書き構文はループ・連結式へ展開します。 |
| 非同期 | 全13ターゲット対応。ただし `async fn init` は lowering系9ターゲットと静的/private/多重継承クラスで明示エラーです。 |
| ジェネリクス・ラムダ・制御構文 | ジェネリクスは静的型検査＋実行時検査付き。インラインラムダは全13ターゲットでクロージャ意味論を持つ一般式値。switch arm内 `break` は外側ループを抜け、`finally` は `return`/`break`/`continue`/例外を跨いでも実行されます。 |
| クラス機能 | 静的/private/多重継承・宣言フィールド（`let`/`private let`）は全13ターゲットで生成。ネイティブクラス系（Python/JS/TS/Ruby/PHP）は継承を平坦化し、Rustの静的フィールドは `thread_local!`、Swiftはグローバル変数を使います。 |
| ランタイム同梱・検証状況 | Rust/Java/C#/Kotlin/Swift/C/C++生成物には汎用値型ランタイムを同梱。全13言語はhello/class/継承サンプルで実行一致を検証済み（Kotlin/Swift/Rust/C#は2026-12-31に公式ツールチェーン検証、Kotlin/Swift/C#は静的/private/多重継承/宣言フィールドも検証済み）。 |
| 予約語衝突 | C#の `base`、Kotlinの `object` など生成先予約語と衝突する識別子は、そのターゲットの生成物でのみ `_uni` を付けて改名します。 |

設計と段階計画は [docs/design.md](docs/design.md) を参照してください。

## 開発

```sh
gofmt -l *.go
go vet .
go test . -count=1
CGO_ENABLED=0 go build -o unilang .
cd rust && cargo test --release --locked
```

| チェック対象 | CI での確認内容 |
| --- | --- |
| Go版（1.26 / 1.27） | `gofmt -l *.go`、`go vet .`、`go test . -count=1`、4環境クロスビルド（1.27のみ） |
| Rust版（stable） | `RUSTFLAGS="-D warnings" cargo test --release --locked` |
| Windows / macOS（Go 1.27 / Rust stable） | Go/Rustテストと自己更新モック、`install.ps1` の構文・チェックサム拒否モック、`install.sh` の導入・チェックサム拒否モック、Homebrew Ruby構文、Scoop JSON |
| インストーラー・配布設定（Linux） | `sh -n install.sh`、`sh -n packaging/update-manifests.sh`、Scoop JSON構文検証 |

貢献方法は [CONTRIBUTING.md](CONTRIBUTING.md)、脆弱性の報告は
[SECURITY.md](SECURITY.md) を参照してください。ドキュメントは
日本語版が正本で、英語 README はそれへ追随させます。

## リポジトリ構成

| パス | 役割 |
| --- | --- |
| `*.go`（ルート） | 字句解析・構文解析・インタプリタ・各ターゲット生成・逆変換・形式変換・自己更新（`update.go`）とテスト（`unilang_test.go` / `update_test.go`） |
| `rust/` | 同じ範囲のRust単体バイナリ（依存は `regex` クレートのみ） |
| `install.sh` / `install.ps1` | 1行インストーラー（Linux/macOS・Windows PowerShell向け） |
| `packaging/` | Homebrew Formula / Scoop Manifest テンプレートと自動生成スクリプト（[詳細](packaging/README.md)） |
| `examples/` | サンプルソース（`.uni`）と全変換例 |
| `docs/design.md` | 設計書と段階計画（日本語が正本） |
| `README.md` / `README.en.md` | 日本語README（正本）/ 英語README |
| `CHANGELOG.md` | 変更履歴（日本語正本、Keep a Changelog形式） |
| `CONTRIBUTING.md` / `SECURITY.md` | 貢献方法と脆弱性報告（日本語正本） |
| `.github/` | CI（`ci.yml`）・タグリリース（`release.yml`、Go/Rust各4資産＋`SHA256SUMS`＋マニフェスト生成）・Dependabot（`dependabot.yml`） |

## ライセンス

[MIT](LICENSE)
