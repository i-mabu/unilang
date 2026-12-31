# UniLang 設計書

![UniLang の流れ図：書く、変換する、戻す、確かめる](../assets/unilang-flow.jpg)

本書は日本語版が正本です。

## 現行状態（2026-12-31時点）

- 公開版は **v0.2.0** です。第一〜第五段階まで実装済みで、詳細は
  [../CHANGELOG.md](../CHANGELOG.md) の [0.2.0] 節を参照してください。
- 言語生成は13種・形式変換は7種、逆変換は JSON／CSV／YAML／TOML と
  全13言語の部分集合（生成コードの往復含む）に対応します。
  クラスと多重継承・静的メンバー・private・宣言フィールド、例外
  （`finally` 含む）、`switch`／`match`／`when`、クロージャ意味論の
  ラムダ、`struct`、ジェネリクス（静的型検査＋実行時検査）・型注釈・
  型推論、非同期（全13ターゲット）を実装済みです。同じ範囲を
  Rust単体バイナリ（`rust/`）でも提供し、リリース資産はGo版・
  Rust版各4件と `SHA256SUMS` です。
- 範囲外の構文は明示エラーで停止します（import／require、
  goroutine／channel、スレッド生成等）。
- ソースからのビルドには Go 1.26 以降（推奨は最新安定版の1.27系）が
  必要です。外部依存は無く、Go 標準ライブラリのみで構成します。
- 後段の各段階の節は、各段階の設計判断の記録です。途中の段階で
  「未対応」「生成のみ確認」とした事項（継承・可視性・静的メンバー、
  非同期の対応ターゲット、逆変換の対応言語と構文、ジェネリクスの
  型検査、Kotlin／Swift／Ruby／PHP／Java生成物の実行検証等）は、
  後段の段階と2026-12-31のコンパイラ実行検証で更新されています。
  現行の対応範囲は本節と README の「未対応範囲」が正です。

## 名前と由来
UniLang（ユニラング）: Universal（普遍的な）+ Language。1つのソースを
主要開発言語とデータ形式へ変換し、そのまま実行もできる統一言語。
拡張子は `.uni`。

## 方式
- Go標準ライブラリのみ、CGO無効の静的リンク単一バイナリ
- 同じ範囲をRust単体バイナリ（`rust/`）でも提供する。依存は逆変換の
  正規表現用 `regex` クレートのみで、それ以外はRust標準ライブラリのみ。
  ビルドは `rust/` で `cargo build --release`（生成物は
  `rust/target/release/unilang`）
- Go版とRust版は、コマンド（`run` / `convert` / `targets` / `--version`）、
  生成物、エラー文面、未対応範囲（明示エラー）を一致させる方針とし、
  片方だけ範囲を広げない。言語仕様・変換対応表・段階計画は両版共通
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
- `unilang --version` バージョン表示（現行公開版は 0.2.0）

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
| 全13言語→UniLang | 逆変換 | 実装（部分集合パーサ、生成コード往復含む） |

## 段階計画
1. 第一段階（実装済み・v0.1.0）: コア言語＋9言語生成＋7形式＋逆変換2種
2. 第二段階（実装済み・v0.2.0）: Kotlin/Swift/C/C++生成、
   YAML/TOML逆変換、クラス・例外
3. 第三段階（実装済み・v0.2.0）: Python/JavaScript/Goの
   部分集合からUniLangへの逆変換、非同期の最小仕様、ジェネリクス、
   クラス継承
4. 第四段階（実装済み・v0.2.0）: 逆変換対象言語の拡大（全13言語）、
   非同期生成の全ターゲット化、静的メンバー・可視性・多重継承・
   宣言フィールド、ジェネリクス型検査・型注釈・型推論
5. 第五段階（実装済み・v0.2.0）: switch/match/when、try/finally、
   クロージャ意味論のラムダ、struct、ジェネリクス実行時検査と
   静的型付けターゲットの自然な型付け生成、逆変換の再拡大と
   生成コード往復の修正、Rust単体バイナリ

## 制約
- 動的型付けが前提。静的型付けターゲットでは汎用値型（any/Value/Object）
  を使うため、生成コードは動作優先で慣用表現ではない
- 非同期は全13ターゲット対応（async initはlowering系で明示エラー）。
  ジェネリクスは静的型検査のうえ実行時消去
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
  可視性・静的メンバー・多重継承は第四段階で追加した。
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

## 第四段階（逆変換拡大・非同期全対応・クラス拡張・型検査）

### 逆変換の拡大
- TypeScript/Ruby/PHP/Rust/Java/C#/Kotlin/Swift/C/C++ の部分集合から
  UniLang への逆変換を追加し、全13言語に対応した。変数・制御・関数・
  クラス（単一継承）・例外・print相当・文字列補間等を変換し、
  switch/match/when・ラムダ・struct/impl/trait・finally等は明示エラー。
- 生成コードの往復も対応する: ランタイム前置部を読み飛ばし、
  ヘルパー呼び出しと lowering 済みクラスを元の演算・メソッド呼び出しへ
  戻す。hello/class/inherit 等のサンプル×10言語で往復実行一致を検証。

### 非同期生成の全ターゲット化
- Ruby/PHP/Rust/Java/C#/Kotlin/Swift/C/C++ へタスク型ヘルパー同梱の
  lowering で対応し、全13ターゲットで async/await が生成できる。
  意味論は第三段階の最小仕様（遅延実行・結果/例外キャッシュ・
  例外は await 時点で伝播・非タスク await は恒等）に統一。
- `async fn init` はコンストラクタの意味と統一できないため
  lowering系9ターゲットで明示エラー。
- 実行一致: C/C++/Rust/Kotlin/Swift/C#。Ruby/PHP/Java は生成のみ確認
  （実行系・javac が環境に無いため）。

### 静的メンバー・可視性・多重継承
- `static fn` / `static let count: int = 0` / `ClassName.method()` /
  `ClassName.field`。静的フィールドは定義クラス側で共有する。
- `private fn`（既定 public）。private は定義クラスのメソッド内からのみ
  許可し、外部呼び出しは検査時・実行時エラー。
- インスタンスフィールド宣言 `let x = 1` / `private let secret: int = 0`
  （初期値任意、無ければ null）。継承チェーン全体分を親から左順に
  `init` 本体より前に初期化する。private フィールドは定義クラスの
  メソッド内（別インスタンス経由含む）からのみ許可し、表示・`len` へ
  漏らさない。同名 private の親子宣言は別スロットで、解決は
  線形化の初出が勝つ（private メソッドと同じ）。
- 多重継承 `class C extends A, B` は線形化（自クラス→各親を左から
  深さ優先、重複は初出のみ、最初に見つかった定義が勝つ）の
  ミックスイン的 lowering。`super` は第一親。第一親以外の init は
  自動実行しない。
- 生成: 全13ターゲット対応。lowering系は静的フィールドを
  グローバル/静的変数（Rust は `thread_local!`、Swift はグローバル
  変数）として生成し、初期化はクラス定義位置で実行する。
  ネイティブクラス系（Python/JavaScript/TypeScript/Ruby/PHP）は
  静的/private/多重継承/宣言フィールドを含むクラスと継承でつながる
  クラスを平坦化生成する: インスタンスメソッドは線形化順にコピー、
  静的メンバーは定義クラスにだけ置いて参照をつなぎ共有を保ち、
  private は定義クラス修飾名（`_uni_priv_定義_名前`）で可視性を保ち、
  `super` は第一親の定義へ直接つなぐ（Ruby/PHP は定義クラス修飾
  コピー `_uni_m_定義_名前`）。無関係な単純クラスは従来どおり
  ネイティブ継承で生成する。平坦化クラスの `async fn init` は
  明示エラー。

### ジェネリクス型検査・型注釈・型推論
- 型注釈 `let x: int = ...`、`fn f<T>(x: T): T` を追加。
  `checkProgram` が run/convert 前に検査する: 型引数の件数・未定義型、
  型引数と実引数の照合、型パラメータ束縛の衝突、レシーバ束縛、
  引数個数・戻り値型・注釈付き変数への代入等。int→float と
  サブクラス→親クラスは可、unknown は通す緩い検査で動的な書き方を
  壊さない。実行時の型検査は行わない（型消去）。
- `inferTypes` が変数・引数・ローカル・静的フィールド・フィールドの
  推定型を返し、生成側の自然な型付けに使える形にした。
  静的型付けターゲットの生成自体は汎用値型のまま（動作優先）。

## 第五段階（switch/finally/ラムダ・実行時型検査・逆変換再拡大）

- 構文追加: `switch`/`match`/`when`（case複数値・default、match/whenは
  `値 => {}`・`_ =>`・ブロック無しarm）、`try`/`finally`
  （catch有無どちらも可）、let束縛ラムダ
  （`let f = lambda(x) x + 1`、`let f = fn(x) => x + 1`、ブロック本体可）、
  `struct`（classの別名）。インタプリタと全13生成に対応する。
  インラインラムダは一般の式値として使え、キャプチャ変数は箱で共有する
  クロージャ意味論を全13ターゲットで統一した。switch arm内の `break` は
  外側ループを抜け、`finally` は return/break/continue/例外を跨いでも
  必ず実行される（状態辞書＋番兵例外への共通 lowering）。
- ジェネリクス実行時検査: 型引数・型注釈に基づき、インタプリタと
  生成コード（静的型付けターゲットは自然な型付け生成＋
  `uniCheckType` 等の検査ヘルパー）で実値を検査し、不一致は実行時エラー。
- 逆変換再拡大: Python match/finally/lambda、JavaScriptアロー関数/switch、
  Go switch/struct/メソッド/関数リテラル、brace系
  switch/match/when/finally/struct/impl/trait/interface/静的メソッド。
  同名クラス再オープン（struct+impl等）は統合する。
  生成チェックヘルパーは読み飛ばし、`uniCheckType` 呼び出しは
  第一引数へ戻す。
- Ruby/PHP/Java非同期生成物を Ruby 3.2 / PHP 8.3 / OpenJDK 21 で
  実行検証し、インタプリタと出力一致（42/43）を確認した。
- examples の陳腐化生成物を現行生成器で再生成した。

- 宣言フィールドが実行時型検査変換（gencheck）で落ち、静的型付け
  9ターゲットのコンストラクタに初期化子と private 修飾キーが
  出ていなかった不具合を修正した。Kotlin/Swift/C# の公式
  ツールチェーンで静的/private/多重継承/宣言フィールドの
  クラスサンプルを実行し、インタプリタと出力一致を確認した。
- 生成先言語の予約語と衝突する識別子（C# `base`、Kotlin `object`、
  Go/Swift `type`、Python `yield` 等）は生成時に複製AST上で
  `_uni` 付きへ一貫改名する（メソッド名・フィールド名・辞書キー・
  組み込み呼び出し名は対象外、Go版/Rust版同範囲）。
- 関数・メソッド・フィールド初期化子から参照されるトップレベル
  変数が、lowering系8ターゲット（main内ローカル化）・Ruby・PHPの
  生成物で参照できなかった不具合を修正した。lowering系は静的
  フィールドと同じグローバル宣言＋定義位置代入、Rubyは `$name`、
  PHPは `global` 宣言で対応する（Go版/Rust版同範囲）。
