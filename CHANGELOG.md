# 変更履歴

このプロジェクトの主な変更をここに記録します。日本語版が正本です。

形式は [Keep a Changelog](https://keepachangelog.com/ja/1.1.0/) に基づき、
バージョン番号は [Semantic Versioning](https://semver.org/lang/ja/) に
従います。1.0.0 未満のため、機能追加はマイナーバージョンを上げます。

## [Unreleased]

- docs・CONTRIBUTING・SECURITY等へ説明画像と流れ図を追加しました。
- READMEへ生成バナー画像を追加しました。

次版は **v0.2.0** を提案します（未リリース。タグ付け・公開は承認待ち）。
現行の公開版は v0.1.0 で、`unilang --version` の表記も 0.1.0 のままです。
リリース時に `main.go` の `version` と本節の見出しを 0.2.0 へ更新します。
リリースノート下書きは
[docs/release-notes-v0.2.0-draft.md](docs/release-notes-v0.2.0-draft.md)
を参照してください。

### Added

- 言語生成に Kotlin、Swift、C、C++ を追加し、計13言語とした。
  hello／クラス／継承サンプルは全13言語で実行一致を検証済み
  （Kotlin、Swift、Rust、C# は2026-12-31に公式ツールチェーンで検証）。
- クラス（`class`／`this`／メソッド）と単一継承
  （`extends`／`super.init`／`super.method`）を、インタプリタと
  全生成器で実装した（各言語の継承構文、または平坦化 lowering）。
- 例外（`try`／`catch`／`throw`）をインタプリタと全生成器で実装した。
- ジェネリクス構文（`fn f<T>(...)`、`class Box<T>`、`f<int>(...)`）を
  追加した。実行時は型消去し、TypeScript 生成では型パラメータを保持する。
- 非同期の最小仕様（`async fn`／`await`、決定的な逐次意味論）を
  インタプリタと Python／JavaScript／TypeScript／Go 生成で実装した。
  その他の生成先は明示エラーで停止する。
- 逆変換に YAML→UniLang、TOML→UniLang（部分集合パーサ）を追加した。
  範囲外の構文は明示エラーで停止する。
- 逆変換に Python／JavaScript／Go の部分集合→UniLang を追加した
  （`convert --from python|javascript|go`）。
  範囲外の構文は明示エラーで停止する。
- Rust／Java／C# 生成で辞書と添字代入に対応し、Java 生成物の
  実行一致を検証した。
- 日本語の [CONTRIBUTING.md](CONTRIBUTING.md) と
  [SECURITY.md](SECURITY.md) を追加し、Dependabot（GitHub Actions／
  Go modules、週次）を有効化した。

### Changed

- ドキュメント構成を整理した。日本語 README を正本（`README.md`）とし、
  英語版を `README.en.md` へ移した（旧 `README.ja.md` は廃止）。
  設計書を `docs/design.md` へ移し、両 README の相互リンクと参照を
  追随させた。コード・CLI・生成物の挙動は変更していない。
- 本変更履歴を日本語正本化し、重複していた Added 節を統合した。
  Kotlin／Swift の検証状態（生成確認のみ→実行一致検証済み）と、
  非同期に関する古い記述を実態へ追随させた。
- ソースからのビルドに必要な Go を 1.23 から 1.26 以降へ引き上げた
  （推奨は最新安定版 1.27 系）。配布バイナリの利用には影響しない。
  外部依存は引き続き無く、Go 標準ライブラリのみで構成する。
- CI を最新化した。`actions/setup-go` を v6 から v7 へ更新し
  （`actions/checkout` は v7 のまま）、Go 1.26／1.27 の
  マトリクスで `gofmt` 確認・`go vet`・テストを実行する。
  クロスビルド確認は Go 1.27 側でのみ行う。
- リリースワークフローを最新化した。`actions/setup-go` v7 と
  Go 1.27 系（最新パッチを解決）でビルドし、タグに対応する
  本変更履歴の節が空の場合はリリースを作成せず失敗させる。

### Fixed

- C# 生成で `CallMethod` の閉じ括弧が不足し、クラスサンプルが
  コンパイルできなかった問題を修正した。古い生成例
  `examples/hello.rs`／`hello.cs` を再生成した。
- Rust 生成で、例外を捕捉したときに panic フックのノイズが出る
  問題を抑制した。
- TOML 出力で、末尾のキーが直前のテーブルへ取り込まれないよう、
  素のキーをテーブルより先に出力するようにした。
- Java／C# 生成で、`if`／`while` 条件の括弧と、関数末尾の
  到達不能な `return` を修正した。

## [0.1.0] - 2026-12-31

### Added

- UniLang 言語コア: 変数、算術、文字列連結、比較・論理、
  `if`／`else`、`while`、`for-in`、再帰可能な関数、リスト、辞書、
  組み込み（`print`、`len`、`range`、`str`、`int`、`push`）。
- 静的リンク単一バイナリによるインタプリタと変換器
  （`unilang run`／`convert`／`targets`／`--version`）。
- 言語生成9種: Python、JavaScript、TypeScript、Go、Ruby、PHP、
  Rust、Java、C#。
- 形式変換7種: JSON、YAML、TOML、XML、CSV、Markdown、HTML。
- 逆変換: JSON→UniLang、CSV→UniLang。
- 全変換例を含むサンプルと、UniLang／Python／JavaScript／Go の
  実行結果が一致することを検証するテスト。

[Unreleased]: https://github.com/i-mabu/unilang/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/i-mabu/unilang/releases/tag/v0.1.0
