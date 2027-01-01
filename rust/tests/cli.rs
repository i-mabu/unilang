// 📌 UniLang Rust単体バイナリのCLIテスト（Go版テスト相当）
use std::io::Write;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn run_cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_unilang"))
        .args(args)
        .output()
        .expect("unilangを実行できること")
}

fn run_src(src: &str) -> Output {
    let mut f = tempfile_path();
    f.write_all(src.as_bytes()).unwrap();
    let path = f.path().to_string_lossy().to_string();
    run_cli(&["run", &path])
}

// 💡 一時ファイル（外部クレートなしの簡易実装）
struct TempFile {
    path: std::path::PathBuf,
    file: std::fs::File,
}
impl TempFile {
    fn path(&self) -> &std::path::Path {
        &self.path
    }
}
impl Write for TempFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.file.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
fn tempfile_path() -> TempFile {
    loop {
        let id = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("unilang-test-{}-{}.uni", std::process::id(), id));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return TempFile { path, file },
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => panic!("一時ファイルを作成できません: {err}"),
        }
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn run_sample() {
    let out = run_src(
        "let xs = [1, 2, 3]\nfn sum(a) { let s = 0; for x in a { s = s + x } return s }\nprint(sum(xs))\nprint(\"n=\" + str(len(xs)))\n",
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(stdout(&out), "6\nn=3\n");
}

#[test]
fn class_and_exception() {
    let out = run_src(
        "class Point { fn init(x, y) { this.x = x; this.y = y } fn sum() { return this.x + this.y } }\nlet p = Point(3, 4)\nprint(p.sum())\np.x = 10\nprint(p.x)\ntry { throw \"boom\" } catch e { print(\"caught: \" + e) }\n",
    );
    assert_eq!(stdout(&out), "7\n10\ncaught: boom\n");
}

#[test]
fn async_generics_inheritance() {
    let out = run_src(
        "async fn fetch(x) { return x * 2 }\nclass Animal { fn init(name) { this.name = name } fn speak() { return this.name + \" speaks\" } }\nclass Dog extends Animal { fn init(name) { super.init(name) } fn speak() { return super.speak() + \" (wan)\" } }\nfn identity<T>(x) { return x }\nclass Box<T> { fn init(v) { this.v = v } fn get() { return this.v } }\nprint(await fetch(21))\nprint(Dog(\"Pochi\").speak())\nprint(identity<int>(42))\nprint(Box<string>(\"hi\").get())\n",
    );
    assert_eq!(stdout(&out), "42\nPochi speaks (wan)\n42\nhi\n");
}

#[test]
fn stage4_static_private_multiple() {
    let out = run_src(
        "class A { fn hello() { return \"A\" } }\nclass B { fn world() { return \"B\" } }\nclass C extends A, B { static let count: int = 0 private fn secret() { return 42 } static fn make() { C.count = C.count + 1; return C.count } fn reveal() { return this.secret() } }\nfn identity<T>(x: T): T { return x }\nprint(C.make())\nprint(C.make())\nprint(C().hello() + C().world())\nprint(C().reveal())\nprint(identity<int>(7))\n",
    );
    assert_eq!(stdout(&out), "1\n2\nAB\n42\n7\n");
    // 💡 型不一致は検査エラー
    let bad = run_src("fn id<T>(x: T): T { return x }\nprint(id<int>(\"x\"))\n");
    assert!(!bad.status.success());
}

#[test]
fn generate_all_targets() {
    let mut f = tempfile_path();
    f.write_all(b"let xs = [1, 2, 3]\nfn sum(a) { let s = 0; for x in a { s = s + x } return s }\nprint(sum(xs))\n").unwrap();
    let path = f.path().to_string_lossy().to_string();
    for target in [
        "python",
        "javascript",
        "typescript",
        "go",
        "ruby",
        "php",
        "rust",
        "java",
        "csharp",
        "kotlin",
        "swift",
        "c",
        "cpp",
    ] {
        let out = run_cli(&["convert", "--to", target, &path]);
        assert!(
            out.status.success(),
            "{}: {}",
            target,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.stdout.is_empty(), "{}: 空の生成結果", target);
    }
    let mut f2 = tempfile_path();
    f2.write_all(b"let title = \"x\"\nlet rows = [{\"name\": \"a\", \"score\": 1}]\n")
        .unwrap();
    let path2 = f2.path().to_string_lossy().to_string();
    for fmt in ["json", "yaml", "toml", "xml", "csv", "markdown", "html"] {
        let out = run_cli(&["convert", "--to", fmt, &path2]);
        assert!(
            out.status.success(),
            "{}: {}",
            fmt,
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn reverse_formats_and_languages() {
    // 💡 JSON逆変換
    let mut f = tempfile_path();
    f.write_all(b"{\"a\": 1, \"b\": [2, 3]}").unwrap();
    let path = f.path().to_string_lossy().to_string();
    let out = run_cli(&["convert", "--from", "json", &path]);
    assert!(out.status.success());
    let uni = stdout(&out) + "print(a + b[1])\n";
    assert_eq!(stdout(&run_src(&uni)), "4\n");
    // 💡 Python逆変換
    let mut f2 = tempfile_path();
    f2.write_all(b"scores = [80, 90, 100]\ndef total(xs):\n    s = 0\n    for x in xs:\n        s += x\n    return s\nprint(total(scores))\n").unwrap();
    let path2 = f2.path().to_string_lossy().to_string();
    let out2 = run_cli(&["convert", "--from", "python", &path2]);
    assert!(
        out2.status.success(),
        "{}",
        String::from_utf8_lossy(&out2.stderr)
    );
    assert_eq!(stdout(&run_src(&stdout(&out2))), "270\n");
    // 💡 範囲外は明示エラー
    let mut f3 = tempfile_path();
    f3.write_all(b"import os\n").unwrap();
    let path3 = f3.path().to_string_lossy().to_string();
    assert!(!run_cli(&["convert", "--from", "python", &path3])
        .status
        .success());
}

#[test]
fn class_features_all_targets() {
    // 💡 静的共有・private フィールド/静的/メソッド・多重継承の線形化・
    // super・フィールド初期化順・初期値なし・トップレベル参照の静的初期化
    let src = "let base = 5\nclass A {\n  private let secret: int = 40\n  static let count: int = 0\n  private static let hidden = 2\n  let x = 1\n  fn who() { return \"A\" }\n  fn reveal() { return this.secret + A.hidden }\n  fn same(other) { return other.secret }\n  static fn make() { A.count = A.count + 1; return A.count }\n  private fn whisper() { return \"shh\" }\n  fn say() { return this.whisper() }\n  fn get() { return this.secret }\n}\nclass B extends A {\n  let y = this.x + 1\n  fn get() { return super.get() + 1 }\n}\nclass C {\n  fn who() { return \"C\" }\n  fn world() { return \"B\" }\n}\nclass D extends B, C {\n  let label = \"d\"\n  let note\n  fn both() { return this.who() + this.world() + this.label }\n}\nclass S {\n  static let v = base + 1\n  static fn get() { return S.v }\n}\nprint(D.make())\nprint(D.make())\nprint(A.count)\nlet d = D()\nprint(d.both())\nprint(d.reveal())\nprint(d.same(A()))\nprint(d.say())\nprint(d.get())\nprint(d.y)\nprint(d.note)\nd.note = \"n\"\nprint(d.note)\nprint(S.get())\n";
    let out = run_src(src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        stdout(&out),
        "1\n2\n2\nABd\n42\n40\nshh\n41\n2\nnull\nn\n6\n"
    );
    let mut f = tempfile_path();
    f.write_all(src.as_bytes()).unwrap();
    let path = f.path().to_string_lossy().to_string();
    for target in [
        "python",
        "javascript",
        "typescript",
        "go",
        "ruby",
        "php",
        "rust",
        "java",
        "csharp",
        "kotlin",
        "swift",
        "c",
        "cpp",
    ] {
        let out = run_cli(&["convert", "--to", target, &path]);
        assert!(
            out.status.success(),
            "{}: {}",
            target,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.stdout.is_empty(), "{}: 空の生成結果", target);
    }
    // 💡 private フィールドのクラス外アクセス・型不一致・重複宣言は検査エラー
    for bad in [
        "class A { private let secret = 1 }\nprint(A().secret)\n",
        "class A { let n: int = \"x\" }\nprint(A().n)\n",
        "class A { let n = 1; fn n() { return 2 } }\nprint(A().n)\n",
        "class A { let n = 1 }\nprint(A.n)\n",
    ] {
        let out = run_src(bad);
        assert!(!out.status.success(), "検査エラーになるはず: {}", bad);
    }
}

#[test]
fn lambda_general_switch_break_finally_crossing() {
    // 💡 一般式ラムダ・switch arm 内 break・finally 跨ぎを全13ターゲット往復で確認する
    let cases: [(&str, &str); 2] = [
        (
            r#"fn apply(f, x) { return f(x) }
print(apply(lambda(v) v * 2, 21))
let c = 0
let inc = lambda() { c = c + 1 return c }
print(inc())
print(inc())
c = 10
print(inc())
print(c)
let fs = []
let i = 0
while i < 3 {
  let base = i * 10
  fs = push(fs, lambda() base + i)
  i = i + 1
}
print(fs[0]())
print(fs[1]())
print(fs[2]())
let gs = []
for x in [1, 2, 3] {
  gs = push(gs, lambda() x)
}
print(gs[0]())
print(gs[1]())
print(gs[2]())
let fact = lambda(n) { if n <= 1 { return 1 } return n * fact(n - 1) }
print(fact(5))
fn makeAdder(n) { return lambda(x) x + n }
let add5 = makeAdder(5)
print(add5(37))
print((lambda(x) x + 1)(41))
let d = {"f": lambda(x) x + 2}
print(d["f"](40))
class Counter {
  private let secret = 40
  static let make = lambda(x) x + 1
  let handler = lambda(x) x + 2
  fn getFn() { return lambda() this.secret + 2 }
  fn run() { return this.handler(40) }
}
let counter = Counter()
print(counter.getFn()())
print(counter.run())
print(Counter.make(41))
let obj = Counter()
print(obj.handler(40))
let j = 0
while j < 5 {
  j = j + 1
  switch j {
    case 2 { print("two") break print("after") }
    default { print(j) }
  }
  print("loopend")
}
print("done")
fn finReturn() {
  try { return 1 } finally { print("fin-return") }
}
print(finReturn())
let k = 0
while k < 3 {
  k = k + 1
  try {
    if k == 2 { continue }
    if k == 3 { break }
    print(k)
  } finally { print("fin-loop") }
}
try {
  try { throw "boom" } finally { print("fin-throw") }
} catch e { print(e) }
fn finCatchReturn() {
  try { throw "x" } catch e { return 7 } finally { print("fin-catch") }
}
print(finCatchReturn())
"#,
            r#"42
1
2
11
11
3
13
23
1
2
3
120
42
42
42
42
42
42
42
1
loopend
two
done
fin-return
1
1
fin-loop
fin-loop
fin-loop
fin-throw
boom
fin-catch
7
"#,
        ),
        (
            r#"async fn fetch(x) { return x + 1 }
let af = async lambda(x) x + 2
print(await af(40))
print(await fetch(41))
fn id<T>(x: T): T { return x }
let f = id
print(f<int>(42))
try { print(f<int>("x")) } catch e { print(e) }
let g = lambda(x: int): int x + 1
print(g(41))
try { print(g("x")) } catch e { print(e) }
let i = 0
while i < 4 {
  i = i + 1
  match i {
    2 => break
    _ => print(i)
  }
  print("end")
}
print("done")
fn nestedFinally() {
  try {
    try { return 1 } finally { print("inner") }
  } finally { print("outer") }
}
print(nestedFinally())
fn finallyOverride() {
  try { return 1 } finally { return 2 }
}
print(finallyOverride())
let j = 0
while j < 3 {
  j = j + 1
  try { break } finally { print("fin-break") }
}
print(j)
print(lambda(x) x + 1)
print([lambda(x) x])
try { print(len(lambda(x) x)) } catch e { print(e) }
"#,
            r#"42
42
42
型検査エラー: 期待 int、実際 string
42
型検査エラー: 期待 int、実際 string
1
end
done
inner
outer
1
2
fin-break
1
<lambda>
[<lambda>]
ラムダの長さは取得できません
"#,
        ),
    ];
    for (src, want) in cases {
        let out = run_src(src);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(stdout(&out), want);
        let mut f = tempfile_path();
        f.write_all(src.as_bytes()).unwrap();
        let path = f.path().to_string_lossy().to_string();
        for target in [
            "python",
            "javascript",
            "typescript",
            "go",
            "ruby",
            "php",
            "rust",
            "java",
            "csharp",
            "kotlin",
            "swift",
            "c",
            "cpp",
        ] {
            let gen = run_cli(&["convert", "--to", target, &path]);
            assert!(
                gen.status.success(),
                "{}生成: {}",
                target,
                String::from_utf8_lossy(&gen.stderr)
            );
            let mut gf = tempfile_path();
            gf.write_all(&gen.stdout).unwrap();
            let gpath = gf.path().to_string_lossy().to_string();
            let rev = run_cli(&["convert", "--from", target, &gpath]);
            assert!(
                rev.status.success(),
                "{}逆変換: {}",
                target,
                String::from_utf8_lossy(&rev.stderr)
            );
            let rerun = run_src(&stdout(&rev));
            assert!(
                rerun.status.success(),
                "{}往復実行: {}",
                target,
                String::from_utf8_lossy(&rerun.stderr)
            );
            assert_eq!(stdout(&rerun), want, "{}往復不一致", target);
        }
    }
    // 💡 明示エラーになる形
    for bad in [
        "break\n",
        "continue\n",
        "return 1\n",
        "fn f() { return await 1 }\nprint(f())\n",
        "class C { fn m() { let f = lambda() super.m() return f() } }\nprint(C().m())\n",
        "let f = print\n",
    ] {
        assert!(
            !run_src(bad).status.success(),
            "検査エラーになるはず: {}",
            bad
        );
    }
}

#[test]
fn declared_fields_and_reserved_idents() {
    // 💡 宣言フィールド初期化子が静的型付けターゲットでも落ちず、
    // 生成先予約語（C# base / Kotlin object）が改名されること
    let src = "let base = 5\nlet object = 1\nclass A {\n  private let secret: int = 40\n  let x = base\n  fn reveal() { return this.secret + this.x + object }\n}\nclass B extends A { let y = this.x + 1 }\nprint(B().reveal())\nprint(B().y)\n";
    let out = run_src(src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(stdout(&out), "46\n6\n");
    let mut f = tempfile_path();
    f.write_all(src.as_bytes()).unwrap();
    let path = f.path().to_string_lossy().to_string();
    for target in [
        "python",
        "javascript",
        "typescript",
        "go",
        "ruby",
        "php",
        "rust",
        "java",
        "csharp",
        "kotlin",
        "swift",
        "c",
        "cpp",
    ] {
        let out = run_cli(&["convert", "--to", target, &path]);
        assert!(
            out.status.success(),
            "{}: {}",
            target,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout(&out).contains("40"),
            "{}: 宣言フィールド初期化子が無い",
            target
        );
    }
    let out = run_cli(&["convert", "--to", "csharp", &path]);
    assert!(
        stdout(&out).contains("base_uni"),
        "csharp: base が改名されていない"
    );
    let out = run_cli(&["convert", "--to", "kotlin", &path]);
    assert!(
        stdout(&out).contains("object_uni"),
        "kotlin: object が改名されていない"
    );
}

#[test]
fn captured_globals_all_targets() {
    // 💡 関数・メソッド・フィールド初期化子からトップレベル変数を参照できること
    let src = "let g = 5\nlet counter = 0\nfn bump() { counter = counter + 1; return counter + g }\nclass C {\n  let x = g + 1\n  fn get() { return this.x + g }\n}\nprint(bump())\ng = 10\nprint(bump())\nprint(C().get())\n";
    let out = run_src(src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(stdout(&out), "6\n12\n21\n");
    let mut f = tempfile_path();
    f.write_all(src.as_bytes()).unwrap();
    let path = f.path().to_string_lossy().to_string();
    for target in [
        "python",
        "javascript",
        "typescript",
        "go",
        "ruby",
        "php",
        "rust",
        "java",
        "csharp",
        "kotlin",
        "swift",
        "c",
        "cpp",
    ] {
        let out = run_cli(&["convert", "--to", target, &path]);
        assert!(
            out.status.success(),
            "{}: {}",
            target,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.stdout.is_empty(), "{}: 空の生成結果", target);
    }
    let out = run_cli(&["convert", "--to", "ruby", &path]);
    assert!(
        stdout(&out).contains("$g = 5"),
        "ruby: 捕捉変数が$name化されていない"
    );
    let out = run_cli(&["convert", "--to", "php", &path]);
    assert!(stdout(&out).contains("global $"), "php: global宣言が無い");
}

#[test]
fn reverse_round_trip_all_targets() {
    let cases: [(&str, &str); 10] = [
        ("hello", "let scores = [80, 90, 100]\nfn total(xs) { let s = 0\nfor x in xs { s = s + x }\nreturn s }\nprint(total(scores))\nprint(\"n=\" + str(len(scores)))\n"),
        ("match_multi", "let x = 2\nmatch x {\n 2, 3 => { print(\"a\") }\n _ => { print(\"b\") }\n}\nlet y = 5\nswitch y {\n case 1, 2 { print(\"low\") }\n case 5, 6 { print(\"mid\") }\n default { print(\"other\") }\n}\n"),
        ("fields", "class A {\n private let secret: int = 40\n static let count: int = 0\n let x = 1\n let note\n fn reveal() { return this.secret }\n fn get() { return this.x }\n}\nclass B extends A {\n let y = this.x + 1\n}\nlet b = B()\nprint(b.get())\nprint(b.y)\nprint(b.note)\nprint(b.reveal())\nprint(A.count)\n"),
        ("class_basic", "class Point {\n let x\n let y\n fn init(a, b) { this.x = a\n this.y = b }\n fn sum() { return this.x + this.y }\n}\nlet p = Point(3, 4)\nprint(p.sum())\np.x = 10\nprint(p.x)\n"),
        ("inherit", "class Animal {\n fn init(name) { this.name = name }\n fn speak() { return this.name + \" speaks\" }\n}\nclass Dog extends Animal {\n fn speak() { return super.speak() + \" (wan)\" }\n}\nprint(Dog(\"Pochi\").speak())\n"),
        ("generics", "fn id<T>(x: T): T { return x }\nclass Box<T> {\n let v\n fn init(x: T) { this.v = x }\n fn get(): T { return this.v }\n}\nprint(id<int>(42))\nprint(Box<string>(\"hi\").get())\n"),
        ("static_private", "class A { fn hello() { return \"A\" } }\nclass C extends A {\n static let count: int = 0\n private fn secret() { return 42 }\n static fn make() { C.count = C.count + 1\n return C.count }\n fn reveal() { return this.secret() }\n}\nprint(C.make())\nprint(C.make())\nprint(C().hello())\nprint(C().reveal())\n"),
        ("multi_inherit", "class A { fn hello() { return \"A\" } }\nclass B { fn world() { return \"B\" } }\nclass C extends A, B {\n fn both() { return this.hello() + this.world() }\n}\nprint(C().both())\n"),
        ("arith", "print(7 + 2)\nprint(7 - 2)\nprint(7 * 2)\nprint(7 / 2)\nprint(7 % 3)\nprint(-5)\nprint(1.5 + 2.25)\nprint(\"a\" + \"b\")\nprint(str(42))\nprint(int(\"7\") + 1)\n"),
        ("for_range", "for i in range(3) { print(i) }\nlet xs = [10, 20]\nfor x in xs { print(x) }\n"),
    ];
    for (name, src) in cases {
        let want = stdout(&run_src(src));
        let mut f = tempfile_path();
        f.write_all(src.as_bytes()).unwrap();
        let path = f.path().to_string_lossy().to_string();
        for target in [
            "python",
            "javascript",
            "typescript",
            "go",
            "ruby",
            "php",
            "rust",
            "java",
            "csharp",
            "kotlin",
            "swift",
            "c",
            "cpp",
        ] {
            let gen = run_cli(&["convert", "--to", target, &path]);
            assert!(
                gen.status.success(),
                "{}/{}生成: {}",
                name,
                target,
                String::from_utf8_lossy(&gen.stderr)
            );
            let mut gf = tempfile_path();
            gf.write_all(&gen.stdout).unwrap();
            let gpath = gf.path().to_string_lossy().to_string();
            let rev = run_cli(&["convert", "--from", target, &gpath]);
            assert!(
                rev.status.success(),
                "{}/{}逆変換: {}",
                name,
                target,
                String::from_utf8_lossy(&rev.stderr)
            );
            assert!(
                !stdout(&rev).contains("uniTruthy"),
                "{}/{}: uniTruthy残留",
                name,
                target
            );
            let rerun = run_src(&stdout(&rev));
            assert!(
                rerun.status.success(),
                "{}/{}往復実行: {}",
                name,
                target,
                String::from_utf8_lossy(&rerun.stderr)
            );
            assert_eq!(stdout(&rerun), want, "{}/{}往復不一致", name, target);
        }
    }
}

#[test]
fn reverse_handwritten_expansion() {
    let cases: [(&str,&str,&str); 18] = [
        ("python","xs = [x * 2 for x in [1, 2, 3]]\nprint(xs)\n","[2, 4, 6]\n"),
        ("python","xs = [x for x in [1, 2, 3] if x > 1]\nprint(xs)\n","[2, 3]\n"),
        ("python","d = {x: x * 2 for x in [1, 2]}\nprint(d)\n","{1: 2, 2: 4}\n"),
        ("python","s = sum(x for x in [1, 2, 3])\nprint(s)\n","6\n"),
        ("python","n = 'mabu'\nprint(f'hi {n} {1 + 2}')\n","hi mabu 3\n"),
        ("python","class C:\n    count = 0\n    @staticmethod\n    def make():\n        C.count = C.count + 1\n        return C.count\nprint(C.make())\nprint(C.make())\n","1\n2\n"),
        ("python","for i in list(range(3)):\n    print(i)\n","0\n1\n2\n"),
        ("javascript","let xs = [1, 2, 3].map(x => x * 2);\nconsole.log(xs);\n","[2, 4, 6]\n"),
        ("javascript","let xs = [1, 2, 3].filter(x => x > 1);\nconsole.log(xs);\n","[2, 3]\n"),
        ("javascript","let n = 'mabu';\nconsole.log(`hi ${n} ${1 + 2}`);\n","hi mabu 3\n"),
        ("javascript","class C {\n  static make() {\n    C.count = C.count + 1;\n    return C.count;\n  }\n}\nC.count = 0;\nconsole.log(C.make());\nconsole.log(C.make());\n","1\n2\n"),
        ("javascript","let x = 2;\nswitch (x) {\n  case 2:\n  case 3:\n    console.log('a');\n    break;\n  default:\n    console.log('b');\n}\n","a\n"),
        ("javascript","for (let i of Array.from({length: 3}, (_, i) => i)) {\n  console.log(i);\n}\n","0\n1\n2\n"),
        ("typescript","class A {\n  x = 1;\n  name = 'mabu';\n  static count: any;\n  get() { return this.x; }\n}\nA.count = 0;\nconsole.log(new A().get());\nconsole.log(new A().name);\nconsole.log(A.count);\n","1\nmabu\n0\n"),
        ("php","<?php\nclass A {\n  public $x = 1;\n  public static $count = 0;\n  public static function make() {\n    A::$count = A::$count + 1;\n    return A::$count;\n  }\n  public function get() { return $this->x; }\n}\necho (new A())->get() . \"\\n\";\necho A::make() . \"\\n\";\necho A::make() . \"\\n\";\n","1\n1\n2\n"),
        ("ruby","xs = [1, 2, 3].map { |x| x * 2 }\nputs xs\n","[2, 4, 6]\n"),
        ("ruby","class A\n  attr_accessor :x\n  def initialize\n    @x = 1\n  end\n  def get\n    @x\n  end\nend\nputs A.new.get\n","1\n"),
        ("go","package main\nimport \"fmt\"\nfunc main() {\n  x := 2\n  switch x {\n  case 2, 3:\n    fmt.Println(\"a\")\n  default:\n    fmt.Println(\"b\")\n  }\n}\n","a\n"),
    ];
    for (lang, src, want) in cases {
        let mut f = tempfile_path();
        f.write_all(src.as_bytes()).unwrap();
        let path = f.path().to_string_lossy().to_string();
        let rev = run_cli(&["convert", "--from", lang, &path]);
        assert!(
            rev.status.success(),
            "{}逆変換: {}",
            lang,
            String::from_utf8_lossy(&rev.stderr)
        );
        let rerun = run_src(&stdout(&rev));
        assert!(
            rerun.status.success(),
            "{}往復実行: {}",
            lang,
            String::from_utf8_lossy(&rerun.stderr)
        );
        assert_eq!(stdout(&rerun), want, "{}出力不一致", lang);
    }
    let bad: [(&str, &str); 11] = [
        ("python", "import math\nprint(math.sqrt(9))\n"),
        ("python", "from math import sqrt\nprint(sqrt(9))\n"),
        ("javascript", "import fs from 'fs';\nconsole.log(1);\n"),
        ("javascript", "const fs = require('fs');\nconsole.log(1);\n"),
        ("typescript", "import { x } from './m';\nconsole.log(x);\n"),
        ("php", "<?php\nuse Foo\\Bar;\necho 1;\n"),
        (
            "rust",
            "use std::collections::HashMap;\nfn main() { println!(\"{}\", 1); }\n",
        ),
        (
            "kotlin",
            "import kotlin.math.sqrt\nfun main() { println(sqrt(9.0)) }\n",
        ),
        ("ruby", "require 'json'\nputs 1\n"),
        ("go", "package main\nfunc f() {}\nfunc main() { go f() }\n"),
        (
            "go",
            "package main\nfunc main() { ch := make(chan int); println(ch) }\n",
        ),
    ];
    for (lang, src) in bad {
        let mut f = tempfile_path();
        f.write_all(src.as_bytes()).unwrap();
        let path = f.path().to_string_lossy().to_string();
        assert!(
            !run_cli(&["convert", "--from", lang, &path])
                .status
                .success(),
            "{}: 明示エラーになるはず",
            lang
        );
    }
}

#[test]
fn print_str_len_formatting() {
    // 💡 print/str/len と文字列連結の整形はインタプリタの stringify に合わせる
    let src = "print()\nprint(true, false, null, 1, 1.5, \"x\")\nprint([1, \"a\", true, null, [2], {\"k\": 3}])\nprint({\"b\": 2, \"a\": [3, true]})\nprint([])\nprint(str(true) + \"|\" + str(null) + \"|\" + str([1, \"a\"]) + \"|\" + str({\"a\": 1}))\nprint(len(\"a😀b\"), len([1, 2]), len({\"a\": 1, \"b\": 2}), len(\"\"))\nprint(\"v=\" + true + \",\" + null + \",\" + [1, \"a\"])\nprint(4 / 2, 5 / 2)\nclass Point { fn init(x, y) { this.x = x; this.y = y } }\nlet p = Point(3, true)\nprint(p)\nprint(str(p))\nprint(len(p))\n";
    let want = "\ntrue false null 1 1.5 x\n[1, a, true, null, [2], {k: 3}]\n{b: 2, a: [3, true]}\n[]\ntrue|null|[1, a]|{a: 1}\n3 2 2 0\nv=true,null,[1, a]\n2 2.5\n{x: 3, y: true}\n{x: 3, y: true}\n2\n";
    assert_eq!(stdout(&run_src(src)), want);
    let mut f = tempfile_path();
    f.write_all(src.as_bytes()).unwrap();
    let path = f.path().to_string_lossy().to_string();
    for target in ["python", "javascript", "typescript", "ruby", "php"] {
        let out = run_cli(&["convert", "--to", target, &path]);
        assert!(
            out.status.success(),
            "{}: {}",
            target,
            String::from_utf8_lossy(&out.stderr)
        );
        let code = stdout(&out);
        let markers: &[&str] = if target == "javascript" || target == "typescript" {
            &["uniStr", "uniPrint", "uniLen", "uniAdd"]
        } else {
            &["uni_str", "uni_print", "uni_len", "uni_add"]
        };
        for marker in markers {
            assert!(
                code.contains(marker),
                "{}生成に {} がありません",
                target,
                marker
            );
        }
        if target == "php" {
            assert!(
                code.contains("[\"k\" => 3]"),
                "php辞書が連想配列でない: {}",
                code
            );
            assert!(!code.contains("{\"k\" =>"), "php辞書が {{}} 形式: {}", code);
        }
        // 💡 生成コードを逆変換して実行し、出力が一致すること
        let mut f2 = tempfile_path();
        f2.write_all(code.as_bytes()).unwrap();
        let path2 = f2.path().to_string_lossy().to_string();
        let rev = run_cli(&["convert", "--from", target, &path2]);
        assert!(
            rev.status.success(),
            "{}逆変換: {}",
            target,
            String::from_utf8_lossy(&rev.stderr)
        );
        assert_eq!(
            stdout(&run_src(&stdout(&rev))),
            want,
            "{}往復不一致",
            target
        );
    }
}

#[test]
fn self_update_help_and_invalid_flags() {
    let help = run_cli(&["self-update", "--help"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("self-update"));

    let bad_flag = run_cli(&["self-update", "--unknown"]);
    assert!(!bad_flag.status.success());

    let bad_edition = run_cli(&["self-update", "--edition", "invalid"]);
    assert!(!bad_edition.status.success());
}

#[test]
fn convert_requires_option_values() {
    for (args, expected) in [
        (&["convert", "--to"][..], "--to"),
        (&["convert", "--from"][..], "--from"),
        (&["convert", "-o"][..], "-o"),
    ] {
        let output = run_cli(args);
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "expected {} in stderr: {}",
            expected,
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
