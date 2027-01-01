# 変更履歴

このプロジェクトの主な変更をここに記録します。日本語版が正本です。

形式は [Keep a Changelog](https://keepachangelog.com/ja/1.1.0/) に基づき、
バージョン番号は [Semantic Versioning](https://semver.org/lang/ja/) に
従います。1.0.0 未満のため、機能追加はマイナーバージョンを上げます。

## [Unreleased]

### Changed

- リポジトリを GitHub 組織 `unilang-dev` へ移管したため、README のバッジ・
  Releases リンク・導入コマンド、導入スクリプトと自動更新の取得先、
  Homebrew/Scoop テンプレート、Release ワークフローの案内文中の旧
  `i-mabu/unilang` 参照を `unilang-dev/unilang` へ置き換えた
  （外部 `i-mabu/homebrew-tap` / `i-mabu/scoop-bucket` は移管対象外のため
  変更なし。本体版 `0.2.2` は変更なし）。
- ドキュメント（`README.md`、`README.en.md`、`SECURITY.md`、`docs/design.md`、`packaging/README.md`）・`install.sh` ヘルプ例・`packaging/` の Homebrew/Scoop テンプレートを、公開済み `v0.2.2` と公式 `SHA256SUMS` に同期した（外部 `i-mabu/homebrew-tap` / `i-mabu/scoop-bucket` は未作成・未公開のまま。ドキュメント・テンプレート同期のみのため本体版 `0.2.2` は変更なし）。

## [0.2.2] - 2027-01-01

### Fixed

- `v0.2.1` タグの Release ワークフローが `CHANGELOG.md` の `## [0.2.1]` 節欠落により
  `Create release notes` ステップで失敗していたため、`[0.2.1]`（既存タグ時点の内容、
  GitHub Release は未公開）と `[0.2.2]` の節を追加し、`[Unreleased]` を整理した。
- Go / Rust のバージョン定義（`main.go`、`rust/Cargo.toml`、`rust/Cargo.lock`、
  `rust/src/main.rs`）を `0.2.2` に同期した。

### Changed

- 再発防止として、現行バージョンが Go / Rust の4箇所で一致し、`CHANGELOG.md` に
  対応する `## [<version>]` 節（非空）が存在することを `go test` と
  `.github/workflows/ci.yml`（`release.yml` と同一の `awk` 抽出ロジック）で
  検証するようにした。

## [0.2.1] - 2027-01-01

### Performance

- PR #7 で Go / Rust 両版の逆変換用正規表現を上限付きキャッシュにし、
  事前フィルターを追加した。Rust の字句解析・構文解析を省アロケーション化し、
  両版インタプリタの代入・比較・関数呼び出しのホットパスを最適化した。

### Maintenance

- PR #8 で未使用コードと構造体フィールドを整理し、Rust の浮動小数点
  フォーマッターを共通化した。Go / Rust のコメント規約とフォーマットを
  統一し、Clippy の全警告を解消した。

### Fixed

- `convert --to` / `--from` / `-o` の値が欠けていると Go 版が panic していた。
  Go / Rust 両版でフラグごとの明示エラーを返すようにし、回帰テストを追加した。
- Rust CLI統合テストの一時ファイル名を排他的な連番採番にし、並列実行時に
  テスト同士が入力ファイルを上書きする競合を防いだ。

### Added

- Linux / macOS 向け1行インストーラー `install.sh` と Windows PowerShell
  向け1行インストーラー `install.ps1` を追加した。GitHub Releases から
  取得し、`SHA256SUMS` を検証して配置・PATH追記を行う（`--edition` /
  `UNILANG_EDITION` で Go版 / Rust版を切替可、バージョン・配置先指定対応）。
- Go版・Rust版の両方に `self-update` / `self-update --check` コマンド
  （`--edition go|rust` 対応）を追加した。最新リリースの確認、`SHA256SUMS`
  検証、原子的バイナリ差し替え（Windowsは旧exeの `.old` リネーム退避）を
  外部依存追加なしで行う。通常コマンド成功終了時は TTY かつ
  `CI` / `UNILANG_NO_UPDATE_CHECK` 未設定の場合のみ、24時間キャッシュ付きで
  `stderr` へ更新通知のみ行う（自動で書き換えない設計）。
- Homebrew Tap / Scoop Bucket 向けテンプレートと自動生成スクリプト
  `packaging/update-manifests.sh` を追加し、`release.yml` から
  artifact 出力とシークレット設定時の任意自動更新を連携した
  （外部 tap / bucket リポジトリ自体は未作成・未公開）。

### Changed

- `README.md` / `README.en.md` / `packaging/README.md` を表形式で整理し、
  機能・Go/Rust比較・導入方法・対応環境・更新コマンド・環境変数・
  CLIコマンド・未対応範囲・CI確認・リポジトリ構成を見やすく改善した。
- `.github/workflows/ci.yml` に `install.sh` / `packaging/update-manifests.sh`
  の構文確認と Scoop JSON 検証を追加した。Windows / macOS でも自己更新テスト、
  インストーラーモック、PowerShell 構文、Homebrew Ruby Formula、Scoop JSON を
  検証するようにした。

## [0.2.0] - 2026-12-31

### Added

- Rust単体バイナリ（`rust/`）を追加した。Go版と同じ範囲
  （`run`／`convert`／`targets`／`--version`、言語生成13種・
  形式変換7種、全13言語からの逆変換）に対応し、依存は逆変換用の
  `regex` クレートのみで、それ以外はRust標準ライブラリのみ。
  `rust/` で `cargo build --release` してビルドする。リリース資産にも
  Go版4件に加えてRust版4件（Linux amd64／arm64、Windows amd64、
  macOS arm64）を添付する。
- 言語生成に Kotlin、Swift、C、C++ を追加し、計13言語とした。
  hello／クラス／継承サンプルは全13言語で実行一致を検証済み
  （Kotlin、Swift、Rust、C# は2026-12-31に公式ツールチェーンで検証）。
- クラス（`class`／`this`／メソッド）と継承
  （`extends`／`super.init`／`super.method`、多重継承は線形化した
  ミックスイン lowering）を、インタプリタと全生成器で実装した。
  静的メンバー（`static fn`／`static let`）、`private` メソッド、
  宣言インスタンスフィールド（クラス内 `let x = 1`／
  `private let secret: int = 0`、初期値任意）にも対応し、
  継承チェーン全体分を `init` より前に初期化する。private は
  静的検査と実行時の両方で確認する。ネイティブクラス系
  （Python／JavaScript／TypeScript／Ruby／PHP）は線形化・静的共有・
  private可視性を保つため継承を平坦化し、Rustの静的フィールドは
  `thread_local!`、Swiftはグローバル変数を使う。
- 例外（`try`／`catch`／`finally`／`throw`）をインタプリタと
  全生成器で実装した。`finally` は catch の有無によらず使え、
  `return`／`break`／`continue`／例外を跨いでも必ず実行される
  （C／C++／Rust生成含む）。
- `switch`／`match`／`when` 文、`struct`（classの別名）、
  クロージャ意味論を持つ一般の式値としてのラムダ
  （`apply(lambda(x) x + 1, 41)`、箱で共有するキャプチャ、
  ループ反復ごとのキャプチャ、フィールド／静的フィールドのラムダ、
  非同期ラムダ）をインタプリタと全13生成器で実装した。
  switch arm内の `break` は外側ループを抜ける。
- ジェネリクス（`fn f<T>(...)`、`class Box<T>`、`f<int>(...)`）に
  静的型検査と、型引数に対する実行時検査を追加した。型注釈
  （`let x: int`、`fn f<T>(x: T): T`）と型推論にも対応し、
  `run`／`convert` 前に検査する。静的型付けターゲットでは自然な
  型付け生成に実行時検査を組み込む。
- 非同期（`async fn`／`await`、決定的な逐次意味論）を全13ターゲットで
  生成できるようにした（遅延実行タスク意味論）。Ruby／PHP／Java
  生成物も Ruby 3.2／PHP 8.3／OpenJDK 21 で実行一致を検証した。
- 逆変換に YAML→UniLang、TOML→UniLang（部分集合パーサ）を追加した。
- 逆変換を全13言語の部分集合へ拡大した
  （`convert --from <言語>`）。生成コードの往復
  （生成→逆変換→再実行）も、フィールド／静的／private・多重継承・
  ジェネリクス・複数値の `match`／`switch` arm・算術・`range` を
  含む代表プログラムで全13ターゲット対応する。フィールド初期化子・
  静的メンバー・`_this` 経由のディスパッチを復元し、手書き構文
  （Python内包表記・辞書内包表記・`sum(... for ...)`・
  `@staticmethod`・f文字列・`list(range(...))`、JavaScript
  テンプレートリテラル・`map`／`filter` 代入形・静的メソッド・
  switchフォールスルー・`Array.from({length: n})`、PHPキャストと
  `Class::method`／`Class::$field`、Ruby `instance_variable_*`／
  `send`／`attr_accessor`／暗黙return／`map { |x| ... }`、
  Python `match`／`finally`／`lambda`、JavaScriptアロー関数／
  `switch`、Go `switch`／`struct`／メソッド／関数リテラル、
  brace系言語の `switch`／`match`／`when`／`finally`／`struct`／
  `impl`／`trait`／`interface`／静的メソッド、同名クラス再オープン
  （struct＋impl）の統合）も意味を保てる範囲で展開する。
  import／`require`、goroutine／channel、スレッド生成は、
  UniLangに対応機構が無いため理由付きの明示エラーで停止する。
- Rust／Java／C# 生成で辞書と添字代入に対応し、Java 生成物の
  実行一致を検証した。
- 日本語の [CONTRIBUTING.md](CONTRIBUTING.md) と
  [SECURITY.md](SECURITY.md) を追加し、Dependabot（GitHub Actions／
  Go modules／Cargo、週次）を有効化した。
- README・docs・CONTRIBUTING・SECURITYへ説明画像と流れ図を追加した。

### Changed

- ドキュメント構成を整理した。日本語 README を正本（`README.md`）とし、
  英語版を `README.en.md` へ移した（旧 `README.ja.md` は廃止）。
  設計書を `docs/design.md` へ移し、両 README の相互リンクと参照を
  追随させた。
- 本変更履歴を日本語正本化した。
- ソースからのビルドに必要な Go を 1.23 から 1.26 以降へ引き上げた
  （推奨は最新安定版 1.27 系）。配布バイナリの利用と既存の `.uni`
  ソースには影響しない。Go版の外部依存は引き続き無く、
  Go 標準ライブラリのみで構成する。
- CI を最新化した。`actions/setup-go` を v6 から v7 へ更新し
  （`actions/checkout` は v7 のまま）、Go 1.26／1.27 の
  マトリクスで `gofmt` 確認・`go vet`・テストを実行する。
  クロスビルド確認は Go 1.27 側でのみ行い、Rust版は
  `cargo test --release --locked`（警告をエラー扱い）で確認する。
- リリースワークフローを最新化した。`actions/setup-go` v7 と
  Go 1.27 系（最新パッチを解決）でGo版をビルドし、Rust版は各OSの
  ネイティブランナーでビルドする。タグと `main.go`／
  `rust/Cargo.toml` のバージョン一致、およびタグに対応する
  本変更履歴の節が空でないことを確認し、不一致・空の場合は
  リリースを作成せず失敗させる。

### Fixed

- 宣言インスタンスフィールド（クラス内 `let`／`private let`）が
  実行時型検査変換で落ち、静的型付けターゲット
  （TypeScript／Go／Rust／Java／C#／Kotlin／Swift／C／C++）の
  コンストラクタにフィールド初期化子と private キーが出ず、値が
  黙って null になっていた問題を修正した。Kotlin／Swift／C# の
  公式ツールチェーンで静的／private／多重継承／宣言フィールドの
  クラスサンプルを実行して確認した。
- 関数・メソッド・フィールド初期化子から参照されるトップレベル
  変数が、lowering系ターゲット（Go／Rust／Java／C#／Kotlin／
  Swift／C／C++）・Ruby・PHP の生成物で参照できなかった問題を
  修正した。グローバルとして生成し（Rubyは `$name`、PHPは
  `global` 宣言）、定義位置での初期化とその後の代入を保つ。
- TOML 出力で入れ子の辞書を `[a.b.c]` テーブルとして出力するように
  した（従来は2階層で明示エラー）。あわせて、末尾のキーが直前の
  テーブルへ取り込まれないよう素のキーをテーブルより先に出力する。
- 生成先言語の予約語と衝突する識別子（C#の `base`、Kotlinの
  `object`、Go／Swiftの `type`、Pythonの `yield` 等）を、その
  ターゲットの生成物でのみ `_uni` 付きへ改名するようにした
  （Go版・Rust版共通）。
- Python／JavaScript／TypeScript／Ruby／PHP 生成で、`print`／
  `str`／`len` と文字列連結がインタプリタと同じ書式
  （`true`／`false`／`null`、`[1, a]`、`{k: 3}`、インスタンス
  フィールド、コードポイント単位の `len`、引数なし `print`）に
  なるよう修正した。PHPの辞書は連想配列（`["k" => 3]`）として
  出力する（空の辞書と空のリストはどちらも `[]` になるため、
  PHP生成物では `print({})` が `[]` と表示される）。逆変換では
  ヘルパーを取り除いて元の呼び出しへ戻す。
- 古くなっていた生成例（`hello.go` の `uniSetIndex` 欠落、
  `hello.cs` の `ListOf`／`ListLit` 等）を現行生成器で再生成した。
- C# 生成で `CallMethod` の閉じ括弧が不足し、クラスサンプルが
  コンパイルできなかった問題を修正した。
- Rust 生成で、例外を捕捉したときに panic フックのノイズが出る
  問題を抑制した。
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

[Unreleased]: https://github.com/unilang-dev/unilang/compare/v0.2.2...HEAD
[0.2.2]: https://github.com/unilang-dev/unilang/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/unilang-dev/unilang/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/unilang-dev/unilang/releases/tag/v0.2.0
[0.1.0]: https://github.com/unilang-dev/unilang/releases/tag/v0.1.0
