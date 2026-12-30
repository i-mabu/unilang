# 🌐 UniLang

UniLang（Universal + Language）は、1つのソース（`.uni`）をそのまま実行でき、
主要な開発言語とデータ形式へ変換できる統一言語です。Go標準ライブラリのみで
作った静的リンクの単一バイナリで動き、UniLang自体の実行にPythonや
Node.jsなどの実行系は要りません。

[English README](README.md)

## 機能

- **言語生成（13種）**: Python、JavaScript、TypeScript、Go、Ruby、PHP、
  Rust、Java、C#、Kotlin、Swift、C、C++
- **形式変換（7種）**: JSON、YAML、TOML、XML、CSV、Markdown、HTML
- **逆変換**: JSON→UniLang、CSV→UniLang、YAML→UniLang、TOML→UniLang
- **言語コア**: 変数、算術、文字列連結、比較・論理、`if`/`else`、
  `while`、`for-in`、関数（再帰可）、リスト、辞書、
  組み込み（`print`、`len`、`range`、`str`、`int`、`push`）、
  クラス（`class` / `this` / メソッド）、例外（`try` / `catch` / `throw`）
- **単一バイナリ**: 静的リンク・標準ライブラリのみ。
  Linux / Windows / macOS向けにクロスビルド

## 導入

[Releases](https://github.com/i-mabu/unilang/releases) からお使いの
プラットフォーム向けバイナリを入手し、`PATH`の通った場所へ置いてください。
必要に応じて `SHA256SUMS` で照合できます。

ソースからビルドする場合（Go 1.23以降）:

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

- 各言語からUniLangへの逆変換は未対応です。
- 非同期、ジェネリクス、クラスの継承は、意味を黙って変えず
  明示エラーで停止します。
- Rust、Java、C#、Kotlin、Swift、C、C++の生成物には汎用値型
  ランタイムを同梱します。C、C++、Javaは実行一致を検証済みで、
  Rust、C#、Kotlin、Swiftは生成のみ確認です
  （検証環境にコンパイラが無いため）。

設計と段階計画は [design.md](design.md) を参照してください。

## ライセンス

[MIT](LICENSE)
