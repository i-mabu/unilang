# UniLang 設計書

## 名前と由来
UniLang（ユニラング）: Universal（普遍的な）+ Language。1つのソースを
主要開発言語とデータ形式へ変換し、そのまま実行もできる統一言語。
拡張子は `.uni`。

## 方式
- Go標準ライブラリのみ、CGO無効の静的リンク単一バイナリ
- ソース → 字句解析 → AST（中間表現）→ インタプリタ実行 / 各ターゲット生成
- ASTを中心に置くため、ターゲット追加は生成器の追加だけで済む
- 意味を黙って変えない: 未対応構文・型差異は変換時に明示エラー

## 言語仕様（第一段階）
- 値: 数値（整数・小数）、文字列、真偽値、null、リスト、辞書
- 変数: `let x = 1`、代入 `x = 2`、添字代入 `xs[0] = 9`
- 演算: `+ - * / %`、比較 `== != < <= > >=`、論理 `&& || !`、文字列連結は `+`
- 制御: `if / else`、`while`、`for x in list`、`break`、`continue`
- 関数: `fn add(a, b) { return a + b }`（再帰可）
- 組み込み: `print`、`len`、`range`、`str`、`int`、`push`
- コメント: `//` と `#`
- 文の区切りは改行または `;`、ブロックは `{ }`

## CLI
- `unilang run file.uni` 実行
- `unilang convert --to python file.uni` 言語変換（stdout、-oでファイル）
- `unilang convert --to json data.uni` 形式変換
  （プログラムを実行し、トップレベル変数をデータとして直列化）
- `unilang convert --from json data.json` 逆変換（統一言語ソース生成）
- `unilang targets` 対応一覧

## 変換対応表
| 対象 | 種別 | 状態 |
|---|---|---|
| Python | 言語 | 実装・実行一致検証 |
| JavaScript | 言語 | 実装・実行一致検証 |
| TypeScript | 言語 | 実装（any型付け） |
| Go | 言語 | 実装・実行一致検証 |
| Ruby | 言語 | 実装 |
| PHP | 言語 | 実装 |
| Rust | 言語 | 実装（Value型ランタイム同梱生成） |
| Java | 言語 | 実装（Object+ヘルパー生成） |
| C# | 言語 | 実装（object+ヘルパー生成） |
| Kotlin / Swift / C / C++ | 言語 | 次段階 |
| JSON / YAML / TOML / XML / CSV / Markdown / HTML | 形式 | 実装 |
| JSON→UniLang、CSV→UniLang | 逆変換 | 実装 |
| YAML/TOML→UniLang、各言語→UniLang | 逆変換 | 次段階（部分集合パーサ） |

## 段階計画
1. 第一段階（本実装）: コア言語＋9言語生成＋7形式＋逆変換2種
2. 第二段階: Kotlin/Swift/C/C++生成、クラス・例外・非同期の意味対応表
3. 第三段階: 各言語の部分集合からUniLangへの逆変換、型推論による
   静的型付けターゲットでの自然な型付け生成

## 制約
- 動的型付けが前提。静的型付けターゲットでは汎用値型（any/Value/Object）
  を使うため、生成コードは動作優先で慣用表現ではない
- クラス、例外、非同期、ジェネリクスは第一段階では未対応（明示エラー）
- 形式変換はトップレベル変数の直列化。関数値は変換不可（明示エラー）
