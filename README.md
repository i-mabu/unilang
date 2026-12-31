![UniLang バナー：変換先ファイルが周回する光る球体](assets/unilang-banner.jpg)

# 🌐 UniLang

UniLang（Universal + Language）は、1つのソース（`.uni`）をそのまま実行でき、
主要な開発言語とデータ形式へ変換できる統一言語です。Go標準ライブラリのみで
作った静的リンクの単一バイナリで動き、UniLang自体の実行にPythonや
Node.jsなどの実行系は要りません。同じ範囲をRust単体バイナリ（`rust/`）でも
提供します（[導入](#導入)参照）。どちらも同じコマンドを受け付け、
同じ出力を生成します。

[English README](README.en.md)（日本語版が正本です）

[![CI](https://github.com/i-mabu/unilang/actions/workflows/ci.yml/badge.svg)](https://github.com/i-mabu/unilang/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/i-mabu/unilang)](https://github.com/i-mabu/unilang/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

現行の公開版は **v0.2.0** です。変更内容は
[CHANGELOG.md](CHANGELOG.md) を参照してください。

## 機能

- **言語生成（13種）**: Python、JavaScript、TypeScript、Go、Ruby、PHP、
  Rust、Java、C#、Kotlin、Swift、C、C++
- **形式変換（7種）**: JSON、YAML、TOML、XML、CSV、Markdown、HTML
- **逆変換**: JSON / CSV / YAML / TOML→UniLang、全13言語の部分集合→UniLang
  （生成コードの往復含む）
- **言語コア**: 変数、算術、文字列連結、比較・論理、`if`/`else`、
  `while`、`for-in`、関数（再帰可）、リスト、辞書、
  組み込み（`print`、`len`、`range`、`str`、`int`、`push`）、
  クラスと継承（多重継承・静的メンバー・`private`メソッド/フィールド含む）、
  例外（`try` / `catch` / `finally` / `throw`）、
  `switch` / `match` / `when`、let束縛ラムダ
  （`let f = lambda(x) x + 1`）、`struct`（classの別名）、
  ジェネリクス（静的型検査＋実行時検査付き）、型注釈・型推論、
  非同期（`async fn` / `await`、決定的な逐次意味論、全13ターゲット）
- **単一バイナリ**: Go版は静的リンク・標準ライブラリのみで、
  Linux / Windows / macOS向けにクロスビルド。同じ範囲のRust単体
  バイナリ（`rust/`）も提供し、依存は逆変換用の `regex` クレートのみで、
  それ以外はRust標準ライブラリのみ

## 導入

[Releases](https://github.com/i-mabu/unilang/releases) からお使いの
プラットフォーム向けバイナリを入手し、`PATH`の通った場所へ置いてください。
Go版は `unilang-<OS>-<アーキテクチャ>`、Rust版は
`unilang-rust-<OS>-<アーキテクチャ>` です。必要に応じて
`SHA256SUMS` で照合できます。

Go版をソースからビルドする場合（Go 1.26以降、推奨は最新安定版の
1.27系。外部依存はありません）:

```sh
CGO_ENABLED=0 go build -o unilang .
```

Rust単体バイナリをソースからビルドする場合（stable版Rustツールチェーン）。
依存は `regex` クレートのみで、それ以外はRust標準ライブラリのみです:

```sh
cd rust
cargo build --release
```

生成物は `rust/target/release/unilang`（Windowsでは `unilang.exe`）です。
Go版と同じ `run` / `convert` / `targets` / `--version` コマンド、
言語生成13種・形式変換7種、全13言語からの逆変換に対応し、
未対応範囲もGo版と同じです。

## 使い方

```sh
unilang --version
unilang run examples/hello.uni
unilang convert --to python examples/hello.uni
unilang convert --to json examples/data.uni
unilang convert --from json examples/data.json
unilang convert --from python examples/hello.py
unilang targets
```

`convert` に `-o <ファイル>` を付けると、標準出力ではなくファイルへ
書き出します。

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

- 逆変換は全13言語の部分集合に対応し、範囲外の構文は明示エラーで
  停止します。import/require、goroutine/channel、スレッド生成は、
  UniLangにモジュール機構やgoroutine/channel相当の並行実行機構が
  ないため明示エラーです。Python内包表記、JavaScriptテンプレート
  リテラルやmap/filter代入形など、意味を保てる手書き構文は
  ループ・連結式へ展開します。
- 非同期生成は全13ターゲット対応です（`async fn init` はlowering系
  9ターゲットで明示エラー）。ジェネリクスは静的型検査に加え、
  型引数に対する実行時検査も行います。静的型付けターゲットでは
  自然な型付け生成に実行時検査を組み込みます。インラインラムダは
  全13ターゲットでクロージャ意味論を持つ一般の式値として使えます。
  switch arm内の `break` は外側ループを抜け、`finally` は
  `return` / `break` / `continue` / 例外を跨いでも実行されます。
- 静的/private/多重継承クラスと宣言インスタンスフィールド
  （クラス内 `let` / `private let`）は全13ターゲットで生成します。
  ネイティブクラス系（Python/JavaScript/TypeScript/Ruby/PHP）は
  線形化・静的共有・private可視性を保つため継承を平坦化し、
  Rustの静的フィールドは `thread_local!`、Swiftはグローバル変数を
  使います。こうしたクラスの `async fn init` は明示エラーです。
- Rust、Java、C#、Kotlin、Swift、C、C++の生成物には汎用値型
  ランタイムを同梱します。全13言語の生成物はhello/class/継承
  サンプルで実行一致を検証済みです（Kotlin、Swift、Rust、C#は
  2026-12-31に公式ツールチェーンで検証。Kotlin/Swift/C#は
  静的/private/多重継承/宣言フィールドのクラスでも実行一致を確認）。
- 生成先言語の予約語と衝突する識別子（C#の `base`、Kotlinの
  `object` 等）は、そのターゲットの生成物でのみ `_uni` を付けて
  改名します。

設計と段階計画は [docs/design.md](docs/design.md) を参照してください。

## 開発

```sh
gofmt -l *.go
go vet .
go test . -count=1
CGO_ENABLED=0 go build -o unilang .
cd rust && cargo test --release --locked
```

CI では Go 1.26／1.27 の両方で上記確認と、Linux（amd64／arm64）・
Windows（amd64）・macOS（arm64）向けクロスビルドを行い、Rust版は
`cargo test --release --locked`（警告をエラー扱い）で確認します。
貢献方法は [CONTRIBUTING.md](CONTRIBUTING.md)、脆弱性の報告は
[SECURITY.md](SECURITY.md) を参照してください。ドキュメントは
日本語版が正本で、英語 README はそれへ追随させます。

## リポジトリ構成

- `*.go`（ルート）: 字句解析・構文解析・インタプリタ・各ターゲット生成・
  逆変換・形式変換とテスト（`unilang_test.go`）。Goパッケージはルートの
  単一パッケージ構成です
- `rust/`: 同じ範囲のRust単体バイナリ（依存は `regex` クレートのみ）
- `examples/`: サンプルソース（`.uni`）と全変換例
- `docs/design.md`: 設計書と段階計画（日本語が正本）
- `README.md`: 日本語README（正本）／ `README.en.md`: 英語README
- `CHANGELOG.md`: 変更履歴（日本語正本、Keep a Changelog形式）
- `CONTRIBUTING.md`／`SECURITY.md`: 貢献方法と脆弱性報告（日本語正本）
- `.github/workflows/`: CI（`ci.yml`）とタグ起点のリリース
  （`release.yml`、Go版・Rust版各4資産と `SHA256SUMS`）。
  依存更新は `.github/dependabot.yml` で週次提案

## ライセンス

[MIT](LICENSE)
