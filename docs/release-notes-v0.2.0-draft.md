# UniLang v0.2.0 リリースノート下書き

状態: **下書き（未リリース）**。タグ付け・GitHub Release 公開・
`main` へのマージは承認待ちです。現行の公開版は v0.1.0 で、
`main.go` の `version` も 0.1.0 のままです。本書の「リリース本文案」は
承認後にそのまま使える形で用意しています。検証結果の行は、リリース
直前の CI 結果で差し替えてください。

次版を v0.2.0 とする理由: 1.0.0 未満で、言語生成の拡大（9→13種）・
クラス／継承・例外・ジェネリクス・非同期・逆変換の拡大という
機能追加が中心のため、SemVer に従いマイナーバージョンを上げます。
破壊的変更は、ソースからビルドする場合の Go 要件引き上げ
（1.23→1.26以降）のみで、配布バイナリと `.uni` ソースの互換性は
保たれます。

---

## リリース本文案（ここから）

### Note

- ソースからビルドする場合に必要な Go が 1.23 から 1.26 以降へ
  変わります（推奨は最新安定版の1.27系）。配布バイナリの利用と
  既存の `.uni` ソースには影響ありません
- 非同期生成は Python／JavaScript／TypeScript／Go のみ対応で、
  その他の生成先は明示エラーで停止します。ジェネリクスは実行時消去で
  型検査は行いません。逆変換は各言語の部分集合のみ対応です

### General

- Enhance: 日本語 README を正本化し、英語版を `README.en.md` へ移行、
  設計書を `docs/design.md` へ移行
- Enhance: 変更履歴を日本語正本化し、CONTRIBUTING／SECURITY を追加、
  Dependabot（GitHub Actions／Go modules、週次）を有効化
- Enhance: CI／リリースワークフローを最新化
  （`actions/setup-go` v7、Go 1.26／1.27 マトリクス、gofmt 確認追加）

### Language

- Enhance: 言語生成に Kotlin／Swift／C／C++ を追加し計13言語に対応
- Enhance: クラスと単一継承（`class`／`extends`／`super`）を
  インタプリタと全生成器で実装
- Enhance: 例外（`try`／`catch`／`throw`）をインタプリタと
  全生成器で実装
- Enhance: ジェネリクス構文を追加（実行時消去、TypeScript 生成では保持）
- Enhance: 非同期の最小仕様（`async fn`／`await`、決定的な逐次意味論）を
  インタプリタと Python／JavaScript／TypeScript／Go 生成で実装
- Enhance: Rust／Java／C# 生成で辞書と添字代入に対応
- Fix: C# 生成でクラスサンプルがコンパイルできなかった問題を修正
- Fix: Rust 生成で例外捕捉時に panic ノイズが出る問題を抑制
- Fix: Java／C# 生成の条件式括弧と到達不能な `return` を修正
- Fix: TOML 出力で末尾キーが直前テーブルへ取り込まれる問題を修正

### CLI

- Enhance: 逆変換に YAML→UniLang／TOML→UniLang を追加
  （部分集合、範囲外は明示エラー）
- Enhance: 逆変換に Python／JavaScript／Go の部分集合→UniLang を追加
  （`convert --from python|javascript|go`、範囲外は明示エラー）

### Examples

- Enhance: hello／クラス／継承／非同期サンプルと全変換例を追加・再生成
  （全13言語で実行一致を検証済み。Kotlin／Swift／Rust／C# は
  2026-12-31に公式ツールチェーンで検証）

### Verification

- `gofmt -l *.go` 出力なし、`go vet .` 成功、`go test . -count=1` 成功
  （リリース直前の CI 結果で差し替え）
- Linux（amd64／arm64）・Windows（amd64）・macOS（arm64）の
  クロスビルド成功（CI）

### Assets

- `unilang-linux-amd64`／`unilang-linux-arm64`
- `unilang-windows-amd64.exe`
- `unilang-darwin-arm64`
- `SHA256SUMS`（照合用）

## リリース本文案（ここまで）

---

## リリース手順（承認後）

1. 本ブランチ（`chore/modernize-japanese-release-20261231`）を
   プルリクエストで `main` へマージする。CI（Go 1.26／1.27）が
   成功していることを確認する。
2. `main.go` の `const version = "0.1.0"` を `"0.2.0"` へ更新し、
   [CHANGELOG.md](../CHANGELOG.md) の [Unreleased] 見出しを
   `## [0.2.0] - <リリース日>` へ変え、新しい [Unreleased] 節を
   先頭へ追加する。README の「現行の公開版は v0.1.0／次版 v0.2.0
   提案中」の記述と、本書の状態表示も追随させる。
3. GPG 署名付きタグ `v0.2.0` を作成して push する。タグ push で
   リリースワークフロー（`.github/workflows/release.yml`）が
   バージョン一致確認・テスト・4プラットフォームのビルド・
   `SHA256SUMS` 生成・GitHub Release 作成まで行う。変更履歴に
   0.2.0 の節が無い場合はワークフローが失敗して止まる。
4. 作成された Release 本文を、本書の「リリース本文案」で差し替える
   （ワークフロー生成文は変更履歴の抜粋のため）。添付4バイナリと
   `SHA256SUMS` が揃っていることを確認し、1件をダウンロードして
   `unilang --version` が `unilang 0.2.0` と表示されることを確認する。
5. リリースファイルを保管用ストレージへも置く（配布の正本は
   GitHub Release）。

## 承認待ち事項

- [ ] 本ブランチの `main` へのマージ（プルリクエスト作成を含む）
- [ ] 次版バージョン v0.2.0 の確定と、タグ付け・Release 公開
- [ ] GitHub リポジトリ About 欄の更新（下記提案）
- [ ] Private Vulnerability Reporting の有効化
  （[SECURITY.md](../SECURITY.md) の報告経路として案内しているため、
  リポジトリ設定で有効化が必要）

## About 欄提案

絵文字＋日本語説明の統一形に合わせた提案です。設定変更は承認後に
行います（本ブランチでは変更していません）。

- Description:
  `🌐 統一言語UniLang — 1つのソースを実行でき、13言語・7形式へ変換できる単一バイナリ`
- Website: （未設定のまま。公式サイトができたら設定）
- Topics:
  `unilang`、`programming-language`、`transpiler`、`code-generator`、
  `interpreter`、`golang`、`single-binary`、`japanese`
