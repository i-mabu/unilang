![UniLang バナー：変換先ファイルが周回する光る球体](assets/unilang-banner.jpg)

# 🌐 UniLang

UniLang（Universal + Language）は、1つのソース（`.uni`）をそのまま実行でき、
主要な開発言語とデータ形式へ変換できる統一言語です。Go標準ライブラリのみで
作った静的リンクの単一バイナリで動き、UniLang自体の実行にPythonや
Node.jsなどの実行系は要りません。

[English README](README.en.md)（日本語版が正本です）

[![CI](https://github.com/i-mabu/unilang/actions/workflows/ci.yml/badge.svg)](https://github.com/i-mabu/unilang/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/i-mabu/unilang)](https://github.com/i-mabu/unilang/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

現行の公開版は **v0.1.0** です。`main` 側の未リリース変更（言語生成13種・
クラス／継承・例外・ジェネリクス・非同期・逆変換の拡大）は次版
**v0.2.0** として提案中で、内容は [CHANGELOG.md](CHANGELOG.md) の
[Unreleased] 節と
[リリースノート下書き](docs/release-notes-v0.2.0-draft.md) にまとめています。

## 機能

- **言語生成（13種）**: Python、JavaScript、TypeScript、Go、Ruby、PHP、
  Rust、Java、C#、Kotlin、Swift、C、C++
- **形式変換（7種）**: JSON、YAML、TOML、XML、CSV、Markdown、HTML
- **逆変換**: JSON→UniLang、CSV→UniLang、YAML→UniLang、TOML→UniLang、
  Python / JavaScript / Goの部分集合→UniLang
- **言語コア**: 変数、算術、文字列連結、比較・論理、`if`/`else`、
  `while`、`for-in`、関数（再帰可）、リスト、辞書、
  組み込み（`print`、`len`、`range`、`str`、`int`、`push`）、
  クラスと単一継承（`class` / `extends` / `super`）、
  例外（`try` / `catch` / `throw`）、
  ジェネリクス構文（実行時消去）、非同期（`async fn` / `await`、
  決定的な逐次意味論）
- **単一バイナリ**: 静的リンク・標準ライブラリのみ。
  Linux / Windows / macOS向けにクロスビルド

## 導入

[Releases](https://github.com/i-mabu/unilang/releases) からお使いの
プラットフォーム向けバイナリを入手し、`PATH`の通った場所へ置いてください。
必要に応じて `SHA256SUMS` で照合できます。

ソースからビルドする場合（Go 1.26以降、推奨は最新安定版の1.27系。外部依存はありません）:

```sh
CGO_ENABLED=0 go build -o unilang .
```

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

- 逆変換はPython / JavaScript / Goの部分集合のみ対応で、
  範囲外の構文は明示エラーで停止します。
- 非同期生成はPython、JavaScript、TypeScript、Goのみ対応で、
  その他は明示エラーです。ジェネリクスは実行時消去で型検査はしません。
- Rust、Java、C#、Kotlin、Swift、C、C++の生成物には汎用値型
  ランタイムを同梱します。全13言語の生成物はhello/class/継承
  サンプルで実行一致を検証済みです（Kotlin、Swift、Rust、C#は
  2026-12-31に公式ツールチェーンで検証）。

設計と段階計画は [docs/design.md](docs/design.md) を参照してください。

## 開発

```sh
gofmt -l *.go
go vet .
go test . -count=1
CGO_ENABLED=0 go build -o unilang .
```

CI では Go 1.26／1.27 の両方で上記確認と、Linux（amd64／arm64）・
Windows（amd64）・macOS（arm64）向けクロスビルドを行います。
貢献方法は [CONTRIBUTING.md](CONTRIBUTING.md)、脆弱性の報告は
[SECURITY.md](SECURITY.md) を参照してください。ドキュメントは
日本語版が正本で、英語 README はそれへ追随させます。

## リポジトリ構成

- `*.go`（ルート）: 字句解析・構文解析・インタプリタ・各ターゲット生成・
  逆変換・形式変換とテスト（`unilang_test.go`）。Goパッケージはルートの
  単一パッケージ構成です
- `examples/`: サンプルソース（`.uni`）と全変換例
- `docs/design.md`: 設計書と段階計画（日本語が正本）
- `docs/release-notes-v0.2.0-draft.md`: 次版リリースノート下書きと
  リリース手順・承認待ち事項
- `README.md`: 日本語README（正本）／ `README.en.md`: 英語README
- `CHANGELOG.md`: 変更履歴（日本語正本、Keep a Changelog形式）
- `CONTRIBUTING.md`／`SECURITY.md`: 貢献方法と脆弱性報告（日本語正本）
- `.github/workflows/`: CI（`ci.yml`）とタグ起点のリリース
  （`release.yml`）。依存更新は `.github/dependabot.yml` で週次提案

## ライセンス

[MIT](LICENSE)
