// 📌 UniLang Rust単体バイナリのCLIテスト（Go版テスト相当）
use std::io::Write;
use std::process::{Command, Output};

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
    let path = std::env::temp_dir().join(format!(
        "unilang-test-{}-{}.uni",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let file = std::fs::File::create(&path).unwrap();
    TempFile { path, file }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn run_sample() {
    let out = run_src(
        "let xs = [1, 2, 3]\nfn sum(a) { let s = 0; for x in a { s = s + x } return s }\nprint(sum(xs))\nprint(\"n=\" + str(len(xs)))\n",
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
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
        "python", "javascript", "typescript", "go", "ruby", "php", "rust", "java", "csharp",
        "kotlin", "swift", "c", "cpp",
    ] {
        let out = run_cli(&["convert", "--to", target, &path]);
        assert!(out.status.success(), "{}: {}", target, String::from_utf8_lossy(&out.stderr));
        assert!(!out.stdout.is_empty(), "{}: 空の生成結果", target);
    }
    let mut f2 = tempfile_path();
    f2.write_all(b"let title = \"x\"\nlet rows = [{\"name\": \"a\", \"score\": 1}]\n").unwrap();
    let path2 = f2.path().to_string_lossy().to_string();
    for fmt in ["json", "yaml", "toml", "xml", "csv", "markdown", "html"] {
        let out = run_cli(&["convert", "--to", fmt, &path2]);
        assert!(out.status.success(), "{}: {}", fmt, String::from_utf8_lossy(&out.stderr));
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
    assert!(out2.status.success(), "{}", String::from_utf8_lossy(&out2.stderr));
    assert_eq!(stdout(&run_src(&stdout(&out2))), "270\n");
    // 💡 範囲外は明示エラー
    let mut f3 = tempfile_path();
    f3.write_all(b"import os\n").unwrap();
    let path3 = f3.path().to_string_lossy().to_string();
    assert!(!run_cli(&["convert", "--from", "python", &path3]).status.success());
}

#[test]
fn class_features_all_targets() {
    // 💡 静的共有・private フィールド/静的/メソッド・多重継承の線形化・
    // super・フィールド初期化順・初期値なし・トップレベル参照の静的初期化
    let src = "let base = 5\nclass A {\n  private let secret: int = 40\n  static let count: int = 0\n  private static let hidden = 2\n  let x = 1\n  fn who() { return \"A\" }\n  fn reveal() { return this.secret + A.hidden }\n  fn same(other) { return other.secret }\n  static fn make() { A.count = A.count + 1; return A.count }\n  private fn whisper() { return \"shh\" }\n  fn say() { return this.whisper() }\n  fn get() { return this.secret }\n}\nclass B extends A {\n  let y = this.x + 1\n  fn get() { return super.get() + 1 }\n}\nclass C {\n  fn who() { return \"C\" }\n  fn world() { return \"B\" }\n}\nclass D extends B, C {\n  let label = \"d\"\n  let note\n  fn both() { return this.who() + this.world() + this.label }\n}\nclass S {\n  static let v = base + 1\n  static fn get() { return S.v }\n}\nprint(D.make())\nprint(D.make())\nprint(A.count)\nlet d = D()\nprint(d.both())\nprint(d.reveal())\nprint(d.same(A()))\nprint(d.say())\nprint(d.get())\nprint(d.y)\nprint(d.note)\nd.note = \"n\"\nprint(d.note)\nprint(S.get())\n";
    let out = run_src(src);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), "1\n2\n2\nABd\n42\n40\nshh\n41\n2\nnull\nn\n6\n");
    let mut f = tempfile_path();
    f.write_all(src.as_bytes()).unwrap();
    let path = f.path().to_string_lossy().to_string();
    for target in [
        "python", "javascript", "typescript", "go", "ruby", "php", "rust", "java", "csharp",
        "kotlin", "swift", "c", "cpp",
    ] {
        let out = run_cli(&["convert", "--to", target, &path]);
        assert!(out.status.success(), "{}: {}", target, String::from_utf8_lossy(&out.stderr));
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
            assert!(code.contains(marker), "{}生成に {} がありません", target, marker);
        }
        if target == "php" {
            assert!(code.contains("[\"k\" => 3]"), "php辞書が連想配列でない: {}", code);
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
        assert_eq!(stdout(&run_src(&stdout(&rev))), want, "{}往復不一致", target);
    }
}
