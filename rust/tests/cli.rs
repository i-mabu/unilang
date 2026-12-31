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
