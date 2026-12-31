# UniLang 設計書

![UniLang の流れ図：書く、変換する、戻す、確かめる](../assets/unilang-flow.jpg)

本書は日本語版が正本です。

## 現行状態（2026-12-31時点）

- 公開版は v0.1.0（言語生成9種・形式変換7種・逆変換2種）。
  `main` 側では第二・第三段階まで実装済みで、次版 **v0.2.0** として
  提案中です（未リリース）。詳細は
  [../CHANGELOG.md](../CHANGELOG.md) の [Unreleased] 節と
  [release-notes-v0.2.0-draft.md](release-notes-v0.2.0-draft.md) を
  参照してください。
- 言語生成は13種、逆変換は JSON／CSV／YAML／TOML と
  Python／JavaScript／Go の部分集合に対応します。クラスと単一継承・
  例外・ジェネリクス（実行時消去）・非同期の最小仕様を実装済みです。
- 第四段階（型推論・型検査、逆変換対象言語の拡大、非同期生成の
  全ターゲット化、多重継承・静的メンバー・可視性）は本書の範囲では
  未実装です。範囲外の構文は明示エラーで停止します。
- ソースからのビルドには Go 1.26 以降（推奨は最新安定版の1.27系）が
  必要です。外部依存は無く、Go 標準ライブラリのみで構成します。
- 後段の「第二段階」「第三段階」の節は、各段階の設計判断の記録です。
  第二段階時点の「継承・可視性・静的メンバーは入れない」
  「非同期は実装しない」「Kotlin／Swift は生成のみ確認」は、
  第三段階と2026-12-31のコンパイラ実行検証で更新されています。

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
- `unilang --version` バージョン表示（現行公開版は 0.1.0）

## 変換対応表
| 対象 | 種別 | 状態 |
|---|---|---|
| Python | 言語 | 実装・実行一致検証 |
| JavaScript | 言語 | 実装・実行一致検証 |
| TypeScript | 言語 | 実装（any型付け） |
| Go | 言語 | 実装・実行一致検証 |
| Ruby | 言語 | 実装 |
| PHP | 言語 | 実装 |
| Rust | 言語 | 実装・実行一致検証（Value型ランタイム同梱生成） |
| Java | 言語 | 実装（Object+ヘルパー生成） |
| C# | 言語 | 実装・実行一致検証（object+ヘルパー生成） |
| Kotlin | 言語 | 実装・実行一致検証（Any?＋ヘルパー） |
| Swift | 言語 | 実装・実行一致検証（Any?＋ヘルパー） |
| C | 言語 | 実装・実行一致検証（値型ランタイム同梱） |
| C++ | 言語 | 実装・実行一致検証（値型ランタイム同梱） |
| JSON / YAML / TOML / XML / CSV / Markdown / HTML | 形式 | 実装 |
| JSON→UniLang、CSV→UniLang | 逆変換 | 実装 |
| YAML→UniLang、TOML→UniLang | 逆変換 | 実装（部分集合パーサ） |
| Python/JavaScript/Go→UniLang | 逆変換 | 実装（部分集合パーサ） |
| その他言語→UniLang | 逆変換 | 未対応（明示エラー） |

## 段階計画
1. 第一段階（実装済み・v0.1.0）: コア言語＋9言語生成＋7形式＋逆変換2種
2. 第二段階（実装済み・v0.2.0提案中）: Kotlin/Swift/C/C++生成、
   YAML/TOML逆変換、クラス・例外
3. 第三段階（実装済み・v0.2.0提案中）: Python/JavaScript/Goの
   部分集合からUniLangへの逆変換、非同期の最小仕様、ジェネリクス、
   クラス継承
4. 第四段階（未実装）: 型推論による静的型付けターゲットでの自然な
   型付け生成、逆変換対象言語の拡大、非同期生成の全ターゲット化

## 制約
- 動的型付けが前提。静的型付けターゲットでは汎用値型（any/Value/Object）
  を使うため、生成コードは動作優先で慣用表現ではない
- 非同期は対応ターゲット以外で明示エラー。ジェネリクスは実行時消去
- 形式変換はトップレベル変数の直列化。関数値は変換不可（明示エラー）

## 第二段階（対応範囲の拡大）
- 言語生成に Kotlin / Swift / C / C++ を追加（計13言語）。
  Kotlin/Swift は `Any?`/`Any?` 相当の汎用値＋ヘルパー、C/C++ は
  汎用値型 `V` のランタイム同梱生成。C/C++ は gcc/g++ で実行一致を検証し、
  Kotlin/Swift は第二段階時点では生成のみ確認としたが、
  2026-12-31に公式ツールチェーンで実行一致を検証済み（末尾参照）。
- YAML / TOML の逆変換（→UniLang）を追加。部分集合パーサで、
  対応範囲は下記のとおり。範囲外は明示エラーで停止する。
  - YAML: インデントによるマップ、リスト（`- 値` / `-`＋入れ子）、
    スカラー（引用符付き・素の文字列・数値・真偽値・null）、
    フロー形式 `[a, b]` / `{k: v}`、コメント。アンカー・タグ・
    複数行文字列・複数ドキュメントは未対応。
  - TOML: `key = 値`、テーブル `[a]`、配列テーブル `[[a]]`、
    配列、インラインテーブル、基本文字列・リテラル文字列、
    数値・真偽値。日時型は文字列として取り込む。複数行文字列は未対応。
- クラスを実装する: `class Point { fn init(x, y) { this.x = x; this.y = y }
  fn sum() { return this.x + this.y } }`、`let p = Point(1, 2)`、
  `p.x`、`p.sum()`、`p.x = 9`。第二段階では継承・可視性・
  静的メンバーは入れなかった（統一言語のコアを小さく保ち、
  全ターゲットで意味を一致させるため）。単一継承は第三段階で追加し、
  可視性・静的メンバー・多重継承は現行でも未対応。
  生成は Python/JavaScript/TypeScript/Ruby/PHP では各言語のクラス、
  その他では辞書＋メソッドディスパッチへの lowering で意味を一致させる。
- 例外を実装する: `try { throw "msg" } catch e { print(e) }`。
  投げる値は任意の値で、`catch` 変数にその値が入る
  （Java/C#/Kotlin/Swift 等では文字列化されたメッセージが入る場合がある）。
  `finally` は入れない。Go/Rust/C の生成では `try` 本体内の
  `return`/`break`/`continue` は意味が変わるため明示エラーとする。
- 非同期は第二段階では実装しなかった: イベントループ・
  Promise/Future・スレッドの意味がターゲットごとに大きく異なり、
  I/O を持たない現行コアでは一致した意味を定義できないため。
  第三段階で、決定的な逐次意味論に限った最小仕様を実装した
  （対応ターゲット以外は明示エラー）。

## 第三段階（逆変換・非同期・ジェネリクス・継承）

### 各言語→UniLang逆変換（部分集合）
- Python: 変数・代入（複合代入含む）、`def`/`async def`、`class`（単一継承・
  `super()`）、`if`/`elif`/`else`、`while`、`for-in`、`try`/`except`、
  `raise`、`return`/`break`/`continue`、`True`/`False`/`None`、
  `and`/`or`/`not`。`import`・内包表記・`lambda`・`with`・`finally`等は明示エラー。
- JavaScript: `let`/`const`/`var`、`function`/`async function`、`class`
  （`extends`・`constructor`・`super`）、`for-of`、`try`/`catch`/`throw`、
  `console.log`、`===`/`!==`、`new`。アロー関数・テンプレートリテラル・
  `import`/`export`・`switch`は明示エラー。
- Go: `package`/`import`除去、`func`（型は落とす）、`func main`の外枠除去、
  `var`/`:=`、`for range`、`for`条件式、`fmt.Println`、`[]any{}`/`map[string]any{}`、
  複合代入。`go`/`defer`/`select`/`switch`/`type`宣言・`chan`・`struct`は明示エラー。
- 変換結果はUniLangとして再パースし、範囲外構文は明示エラーで停止する。

### 非同期の最小仕様（統一できる範囲）
- 構文: `async fn f() { ... }`、`await expr`（asyncメソッドも可）。
- 意味論: async関数の呼び出しはタスクを返し、`await`で結果を得る。
  例外は`await`時点で伝播する。並行実行の順序・タイミングは保証せず、
  決定的な逐次実行として意味を統一する（I/Oを持たないコアのため）。
  `await`をタスク以外へ適用した場合はその値自体を返す。
- 対応ターゲット: インタプリタ（遅延実行タスク、結果キャッシュ）、
  Python（`async def`＋`asyncio.run`でトップレベルを包む）、
  JavaScript/TypeScript（`async function`＋即時async関数で包む）、
  Go（`chan any`を返すgoroutineへlowering）。
  その他ターゲット（Ruby/PHP/Rust/Java/C#/Kotlin/Swift/C/C++）は明示エラー。
  Go生成ではasync内の例外はpanicとして伝播し、try/catchでは捕捉できない。

### ジェネリクス
- 構文: `fn identity<T>(x) { ... }`、`class Box<T> { ... }`、
  呼び出し時の型引数 `identity<int>(42)`、`Box<string>("hi")`。
- 意味論: 型パラメータ・型引数は実行時消去（型検査は行わない）。
  TypeScript生成では型パラメータを保持し、その他は消去する。

### クラス継承
- 構文: `class Dog extends Animal { ... }`、`super.init(...)`、
  `super.method(...)`。単一継承のみ。多重継承・可視性・静的メンバーは入れない。
- 意味論: メソッドは子→親の順で解決し、子が親を上書きする。
  `init`が子に無ければ親の`init`を使う。`super`は定義クラスの親から解決する。
- 生成: Python/JavaScript/TypeScript/Ruby/PHPは各言語の継承構文、
  その他（Go/Rust/Java/C#/Kotlin/Swift/C/C++）はメソッド平坦化＋
  `super.init`の親init展開＋`super.m()`の親メソッド直接呼び出しへloweringする。

### コンパイラ実行検証（2026-12-31）
公式配布物から取得したツールチェーンでhello/class/継承サンプルの
生成物を実行し、出力一致を確認した。
- Kotlin 2.1.0（＋Temurin JRE 21）: 一致
- Swift 6.0.3: 一致
- Rust（rustc 1.101.0）: 一致。例外捕捉時のpanicノイズは
  生成コードでpanicフックを空にして抑制した
- C#（.NET SDK 8.0.428）: 一致。検証で見つかったCallMethodの
  閉じ括弧不足と、旧生成物のhello.cs（括弧不足）を修正・再生成した
