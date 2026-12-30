# UniLang

Universal + Language。1つのソース（`.uni`）を実行し、主要開発言語と
データ形式へ変換できる統一言語。Go単一バイナリ（標準ライブラリのみ、
静的リンク）で動く。

## 使い方

```sh
unilang run examples/hello.uni
unilang convert --to python examples/hello.uni
unilang convert --to json examples/data.uni
unilang convert --from json examples/data.json
unilang targets
```

## 対応

- 言語生成: Python / JavaScript / TypeScript / Go / Ruby / PHP / Rust / Java / C#
- 形式変換: JSON / YAML / TOML / XML / CSV / Markdown / HTML
- 逆変換: JSON→UniLang、CSV→UniLang
- 詳細と制約は design.md を参照

## ビルド

```sh
CGO_ENABLED=0 go build -o unilang .
```
