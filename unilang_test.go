// 📌 UniLang テスト
package main

import (
	"strings"
	"testing"
)

const sample = `
let xs = [1, 2, 3]
fn sum(a) {
  let s = 0
  for x in a { s = s + x }
  return s
}
print(sum(xs))
print("n=" + str(len(xs)))
`

func TestRun(t *testing.T) {
	prog, err := parse(sample)
	if err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil {
		t.Fatal(err)
	}
	if out != "6\nn=3\n" {
		t.Fatalf("出力不一致: %q", out)
	}
}

func TestGenerateAll(t *testing.T) {
	prog, err := parse(sample)
	if err != nil {
		t.Fatal(err)
	}
	for _, target := range langTargets {
		code, err := generate(prog, target)
		if err != nil {
			t.Fatalf("%s: %v", target, err)
		}
		if len(code) == 0 {
			t.Fatalf("%s: 空の生成結果", target)
		}
	}
}

func TestFormats(t *testing.T) {
	prog, err := parse("let title = \"x\"\nlet rows = [{\"name\": \"a\", \"score\": 1}]\n")
	if err != nil {
		t.Fatal(err)
	}
	_, env, err := runProgram(prog)
	if err != nil {
		t.Fatal(err)
	}
	for _, f := range formatTargets {
		out, err := convertFormat(env, f)
		if err != nil {
			t.Fatalf("%s: %v", f, err)
		}
		if !strings.Contains(out, "x") && f != "csv" {
			t.Fatalf("%s: 内容不足: %s", f, out)
		}
	}
}

func TestReverse(t *testing.T) {
	uni, err := fromFormat("json", `{"a": 1, "b": [2, 3]}`)
	if err != nil {
		t.Fatal(err)
	}
	prog, err := parse(uni + "print(a + b[1])\n")
	if err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil {
		t.Fatal(err)
	}
	if out != "4\n" {
		t.Fatalf("逆変換後の実行不一致: %q", out)
	}
}

const classSample = `
class Point {
  fn init(x, y) { this.x = x; this.y = y }
  fn sum() { return this.x + this.y }
}
let p = Point(3, 4)
print(p.sum())
p.x = 10
print(p.x)
try { throw "boom" } catch e { print("caught: " + e) }
`

func TestClassAndException(t *testing.T) {
	prog, err := parse(classSample)
	if err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil {
		t.Fatal(err)
	}
	if out != "7\n10\ncaught: boom\n" {
		t.Fatalf("出力不一致: %q", out)
	}
	for _, target := range langTargets {
		code, err := generate(prog, target)
		if err != nil {
			t.Fatalf("%s: %v", target, err)
		}
		if len(code) == 0 {
			t.Fatalf("%s: 空の生成結果", target)
		}
	}
}

func TestReverseYAMLAndTOML(t *testing.T) {
	yamlSrc := "title: \"x\"\ncount: 2\ntags:\n  - a\n  - b\nowner:\n  name: mabu\n  active: true\nrows:\n  - name: python\n    score: 90\n"
	uni, err := fromFormat("yaml", yamlSrc)
	if err != nil {
		t.Fatal(err)
	}
	prog, err := parse(uni + "print(title + str(count) + tags[1] + owner[\"name\"] + str(rows[0][\"score\"]))\n")
	if err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil {
		t.Fatal(err)
	}
	if out != "x2bmabu90\n" {
		t.Fatalf("YAML逆変換後の実行不一致: %q (%s)", out, uni)
	}
	tomlSrc := "title = \"x\"\ncount = 2\ntags = [\"a\", \"b\"]\n\n[owner]\nname = \"mabu\"\nactive = true\n\n[[rows]]\nname = \"python\"\nscore = 90\n"
	uni, err = fromFormat("toml", tomlSrc)
	if err != nil {
		t.Fatal(err)
	}
	prog, err = parse(uni + "print(title + str(count) + tags[1] + owner[\"name\"] + str(rows[0][\"score\"]))\n")
	if err != nil {
		t.Fatal(err)
	}
	out, _, err = runProgram(prog)
	if err != nil {
		t.Fatal(err)
	}
	if out != "x2bmabu90\n" {
		t.Fatalf("TOML逆変換後の実行不一致: %q (%s)", out, uni)
	}
}

func TestAsyncGenericsInheritance(t *testing.T) {
	src := `
async fn fetch(x) { return x * 2 }
class Animal {
  fn init(name) { this.name = name }
  fn speak() { return this.name + " speaks" }
}
class Dog extends Animal {
  fn init(name) { super.init(name) }
  fn speak() { return super.speak() + " (wan)" }
}
fn identity<T>(x) { return x }
class Box<T> {
  fn init(v) { this.v = v }
  fn get() { return this.v }
}
print(await fetch(21))
print(Dog("Pochi").speak())
print(identity<int>(42))
print(Box<string>("hi").get())
`
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil {
		t.Fatal(err)
	}
	if out != "42\nPochi speaks (wan)\n42\nhi\n" {
		t.Fatalf("出力不一致: %q", out)
	}
	// 💡 非同期は全13ターゲットで生成可
	for _, target := range langTargets {
		if _, err := generate(prog, target); err != nil {
			t.Fatalf("%s: %v", target, err)
		}
	}
	// 💡 継承・ジェネリクス単体は全ターゲット生成可
	prog2, err := parse("class A { fn init(x) { this.x = x } fn get() { return this.x } }\nclass B extends A { fn init(x) { super.init(x) } }\nfn id<T>(x) { return x }\nprint(B(1).get() + id<int>(2))\n")
	if err != nil {
		t.Fatal(err)
	}
	out, _, err = runProgram(prog2)
	if err != nil || out != "3\n" {
		t.Fatalf("継承実行不一致: %q %v", out, err)
	}
	for _, target := range langTargets {
		if _, err := generate(prog2, target); err != nil {
			t.Fatalf("%s: %v", target, err)
		}
	}
}

func TestReverseLanguages(t *testing.T) {
	cases := map[string]struct{ src, want string }{
		"python":     {"scores = [80, 90, 100]\ndef total(xs):\n    s = 0\n    for x in xs:\n        s += x\n    return s\nprint(total(scores))\n", "270\n"},
		"javascript": {"let scores = [80, 90, 100];\nfunction total(xs) {\n  let s = 0;\n  for (let x of xs) { s = s + x; }\n  return s;\n}\nconsole.log(total(scores));\n", "270\n"},
		"go":         {"package main\nimport \"fmt\"\nfunc total(xs any) any {\n\ts := 0\n\tfor _, x := range xs { s = s + x }\n\treturn s\n}\nfunc main() {\n\tscores := []any{80, 90, 100}\n\tfmt.Println(total(scores))\n}\n", "270\n"},
	}
	for lang, c := range cases {
		uni, err := fromFormat(lang, c.src)
		if err != nil {
			t.Fatalf("%s: %v", lang, err)
		}
		prog, err := parse(uni)
		if err != nil {
			t.Fatalf("%s: %v (%s)", lang, err, uni)
		}
		out, _, err := runProgram(prog)
		if err != nil || out != c.want {
			t.Fatalf("%s: 出力不一致 %q %v (%s)", lang, out, err, uni)
		}
	}
	// 💡 範囲外は明示エラー
	if _, err := fromFormat("python", "import os\n"); err == nil {
		t.Fatal("python importは明示エラーになるはず")
	}
	if uni, err := fromFormat("javascript", "const f = () => 1;\nprint(f())\n"); err != nil || uni == "" {
		t.Fatalf("javascriptアロー関数変換失敗: %v", err)
	}
	if _, err := fromFormat("go", "package main\nfunc main() { go f() }\n"); err == nil {
		t.Fatal("go goroutineは明示エラーになるはず")
	}
}

func TestStage4(t *testing.T) {
	// 💡 静的・private・多重継承・ジェネリクス型検査
	src := `
class A { fn hello() { return "A" } }
class B { fn world() { return "B" } }
class C extends A, B {
  static let count: int = 0
  private fn secret() { return 42 }
  static fn make() { C.count = C.count + 1; return C.count }
  fn reveal() { return this.secret() }
}
fn identity<T>(x: T): T { return x }
print(C.make())
print(C.make())
print(C().hello() + C().world())
print(C().reveal())
print(identity<int>(7))
`
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	if err := checkProgram(prog); err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil || out != "1\n2\nAB\n42\n7\n" {
		t.Fatalf("第四段階実行不一致: %q %v", out, err)
	}
	// 💡 型不一致・private外部呼び出しは検査エラー
	for _, bad := range []string{
		"fn id<T>(x: T): T { return x }\nprint(id<int>(\"x\"))\n",
		"class C { private fn s() { return 1 } }\nprint(C().s())\n",
	} {
		p, err := parse(bad)
		if err != nil {
			t.Fatal(err)
		}
		if err := checkProgram(p); err == nil {
			t.Fatalf("検査エラーになるはず: %s", bad)
		}
	}
	// 💡 静的/private/多重継承は全13ターゲットで生成可
	// （ネイティブ系は平坦化、Rust は thread_local、Swift はグローバル変数）
	for _, target := range langTargets {
		if _, err := generate(prog, target); err != nil {
			t.Fatalf("%s: %v", target, err)
		}
	}
	// 💡 全13言語の逆変換（生成コード往復）
	hello, err := parse("let scores = [80, 90, 100]\nfn total(xs) { let s = 0; for x in xs { s = s + x } return s }\nprint(total(scores))\n")
	if err != nil {
		t.Fatal(err)
	}
	for _, target := range []string{"typescript", "ruby", "php", "rust", "java", "csharp", "kotlin", "swift", "c", "cpp"} {
		code, err := generate(hello, target)
		if err != nil {
			t.Fatalf("%s生成: %v", target, err)
		}
		uni, err := fromFormat(target, code)
		if err != nil {
			t.Fatalf("%s逆変換: %v", target, err)
		}
		p, err := parse(uni)
		if err != nil {
			t.Fatalf("%s再パース: %v (%s)", target, err, uni)
		}
		out, _, err := runProgram(p)
		if err != nil || out != "270\n" {
			t.Fatalf("%s往復不一致: %q %v", target, out, err)
		}
	}
}

func TestClassFeaturesAllTargets(t *testing.T) {
	// 💡 静的共有・private フィールド/メソッド・多重継承線形化・super・
	// フィールド初期化順を全13ターゲット生成とインタプリタで確認する
	src := `
let base = 5
class A {
  private let secret: int = 40
  static let count: int = 0
  private static let hidden = 2
  let x = 1
  fn who() { return "A" }
  fn reveal() { return this.secret + A.hidden }
  fn same(other) { return other.secret }
  static fn make() { A.count = A.count + 1; return A.count }
  private fn whisper() { return "shh" }
  fn say() { return this.whisper() }
  fn get() { return this.secret }
}
class B extends A {
  let y = this.x + 1
  fn get() { return super.get() + 1 }
}
class C {
  fn who() { return "C" }
  fn world() { return "B" }
}
class D extends B, C {
  let label = "d"
  let note
  fn both() { return this.who() + this.world() + this.label }
}
class S {
  static let v = base + 1
  static fn get() { return S.v }
}
print(D.make())
print(D.make())
print(A.count)
let d = D()
print(d.both())
print(d.reveal())
print(d.same(A()))
print(d.say())
print(d.get())
print(d.y)
print(d.note)
d.note = "n"
print(d.note)
print(S.get())
`
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	if err := checkProgram(prog); err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	want := "1\n2\n2\nABd\n42\n40\nshh\n41\n2\nnull\nn\n6\n"
	if err != nil || out != want {
		t.Fatalf("クラス機能実行不一致: %q %v", out, err)
	}
	for _, target := range langTargets {
		code, err := generate(prog, target)
		if err != nil {
			t.Fatalf("%s生成: %v", target, err)
		}
		if len(code) == 0 {
			t.Fatalf("%s: 空の生成結果", target)
		}
	}
	// 💡 private フィールドの外部アクセス・型不一致・重複宣言は検査エラー
	for _, bad := range []string{
		"class C { private let x = 1 }\nprint(C().x)\n",
		"class C { private let x = 1 }\nlet c = C()\nc.x = 2\n",
		"class A { private let x = 1 }\nclass B extends A { fn get() { return this.x } }\nprint(B().get())\n",
		"class C { let x: int = \"s\" }\nprint(C().x)\n",
		"class C { let x: int = 1 }\nlet c = C()\nc.x = \"s\"\n",
		"class C { let x = 1\nfn x() { return 2 } }\nprint(C().x)\n",
		"class C { let x = 1 }\nprint(C.x)\n",
	} {
		p, err := parse(bad)
		if err != nil {
			t.Fatal(err)
		}
		if err := checkProgram(p); err == nil {
			t.Fatalf("検査エラーになるはず: %s", bad)
		}
	}
	// 💡 検査を通さなくてもインタプリタが private 外部アクセスを止める
	p, err := parse("class C { private let x = 1 }\nprint(C().x)\n")
	if err != nil {
		t.Fatal(err)
	}
	if _, _, err := runProgram(p); err == nil {
		t.Fatal("private フィールド外部参照は実行時エラーになるはず")
	}
}

func TestSwitchFinallyLambdaGenericsRuntime(t *testing.T) {
	src := `
class Box<T> {
  private let v: T
  fn init(x: T) { this.v = x }
  fn get(): T { return this.v }
}
fn id<T>(x: T): T { return x }
let b = Box<int>(42)
print(b.get())
print(id<string>("hi"))
switch b.get() {
  case 42 { print("answer") }
  default { print("other") }
}
match 2 {
  1 => { print("one") }
  2, 3 => print("two-three")
  _ => { print("many") }
}
when "a" {
  case "a", "b" { print("ab") }
  default { print("z") }
}
let dbl = lambda(x) x * 2
let inc = fn(x) => x + 1
print(dbl(21))
print(inc(41))
struct Point { let x = 3
  fn sum() { return this.x + 4 } }
print(Point().sum())
try { throw "x" } catch e { print(e) } finally { print("fin") }
try { print("body") } finally { print("fin2") }
`
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	if err := checkProgram(prog); err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	want := "42\nhi\nanswer\ntwo-three\nab\n42\n42\n7\nx\nfin\nbody\nfin2\n"
	if err != nil || out != want {
		t.Fatalf("switch/finally/lambda実行不一致: %q %v", out, err)
	}
	for _, target := range langTargets {
		if _, err := generate(prog, target); err != nil {
			t.Fatalf("%s生成: %v", target, err)
		}
	}
	// 💡 ジェネリクス実行時検査: 型引数と実値の不一致は実行時エラー
	for _, bad := range []string{
		"fn id<T>(x: T): T { return x }\nlet f = id\nprint(f<int>(\"x\"))\n",
		"class Box<T> { private let v: T\nfn init(x: T) { this.v = x }\nfn get(): T { return this.v } }\nlet b = Box<int>(\"x\")\nprint(b.get())\n",
	} {
		p, err := parse(bad)
		if err != nil {
			t.Fatal(err)
		}
		if _, _, err := runProgram(p); err == nil {
			t.Fatalf("実行時型検査エラーになるはず: %s", bad)
		}
	}
	// 💡 逆変換拡大: switch/finally/lambda/struct/impl/trait
	cases := []struct{ lang, code, want string }{
		{"python", "x = 2\nmatch x:\n    case 2:\n        print(\"two\")\n    case _:\n        print(\"other\")\n", "two\n"},
		{"python", "try:\n    raise Exception(\"e\")\nexcept Exception as e:\n    print(e)\nfinally:\n    print(\"fin\")\n", "e\nfin\n"},
		{"python", "f = lambda x: x + 1\nprint(f(41))\n", "42\n"},
		{"javascript", "let x = 2;\nswitch (x) {\ncase 2:\n  console.log(\"two\");\n  break;\ndefault:\n  console.log(\"other\");\n}\n", "two\n"},
		{"javascript", "const f = (x) => x + 1;\nconsole.log(f(41));\n", "42\n"},
		{"go", "package main\nimport \"fmt\"\nfunc main() {\n x := 2\n switch x {\n case 2:\n  fmt.Println(\"two\")\n default:\n  fmt.Println(\"other\")\n }\n}\n", "two\n"},
		{"rust", "struct Point { x: i64 }\nimpl Point {\n fn sum(&self) -> i64 { return self.x + 4; }\n}\nfn main() { let p = Point { x: 3 }; println!(\"{}\", p.sum()); }\n", "7\n"},
		{"java", "class C {\n static int twice(int x) { return x * 2; }\n public static void main(String[] args) { System.out.println(C.twice(21)); }\n}\n", "42\n"},
	}
	for _, c := range cases {
		uni, err := fromFormat(c.lang, c.code)
		if err != nil {
			t.Fatalf("%s逆変換: %v", c.lang, err)
		}
		p, err := parse(uni)
		if err != nil {
			t.Fatalf("%s再パース: %v (%s)", c.lang, err, uni)
		}
		out, _, err := runProgram(p)
		if err != nil || out != c.want {
			t.Fatalf("%s往復不一致: %q %v (%s)", c.lang, out, err, uni)
		}
	}
}

func TestDeclaredFieldsAndReservedIdentsAllTargets(t *testing.T) {
	// 💡 宣言フィールド初期化子が静的型付けターゲットでも落ちないこと、
	// 生成先予約語（base/object/type/event等）が改名されることを確認する
	src := `
let base = 5
let object = 1
class A {
  private let secret: int = 40
  let x = base
  fn reveal() { return this.secret + this.x + object }
}
class B extends A { let y = this.x + 1 }
print(B().reveal())
print(B().y)
`
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	if err := checkProgram(prog); err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil || out != "46\n6\n" {
		t.Fatalf("実行不一致: %q %v", out, err)
	}
	for _, target := range langTargets {
		code, err := generate(prog, target)
		if err != nil {
			t.Fatalf("%s生成: %v", target, err)
		}
		// 💡 private フィールド初期値40と公開フィールド初期化が生成物に残る
		if !strings.Contains(code, "40") {
			t.Fatalf("%s: 宣言フィールド初期化子が生成物に無い", target)
		}
	}
	// 💡 C# の base / Kotlin の object はそのままではコンパイルできない
	cs, err := generate(prog, "csharp")
	if err != nil || !strings.Contains(cs, "base_uni") {
		t.Fatalf("csharp: base が改名されていない: %v", err)
	}
	kt, err := generate(prog, "kotlin")
	if err != nil || !strings.Contains(kt, "object_uni") {
		t.Fatalf("kotlin: object が改名されていない: %v", err)
	}
	// 💡 元ASTは改名で壊れない（他ターゲット生成へ影響しない）
	py, err := generate(prog, "python")
	if err != nil || !strings.Contains(py, "base = 5") {
		t.Fatalf("python: 元ASTが改名で壊れている: %v", err)
	}
}

func TestTOMLNestedTables(t *testing.T) {
	// 💡 2段以上の入れ子辞書は [a.b] 形式で出し、逆変換で戻る
	src := "let cfg = {\"server\": {\"host\": \"localhost\", \"tls\": {\"enabled\": true, \"port\": 443}}, \"name\": \"x\"}\n"
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	_, env, err := runProgram(prog)
	if err != nil {
		t.Fatal(err)
	}
	out, err := convertFormat(env, "toml")
	if err != nil {
		t.Fatal(err)
	}
	for _, want := range []string{"name = \"x\"", "[cfg]", "[cfg.server]", "[cfg.server.tls]", "enabled = true"} {
		if !strings.Contains(out, want) {
			t.Fatalf("TOML出力に %q が無い:\n%s", want, out)
		}
	}
	uni, err := fromFormat("toml", out)
	if err != nil {
		t.Fatal(err)
	}
	p, err := parse(uni + "print(cfg.server.tls.port)\n")
	if err != nil {
		t.Fatal(err)
	}
	got, _, err := runProgram(p)
	if err != nil || got != "443\n" {
		t.Fatalf("TOML往復不一致: %q %v (%s)", got, err, uni)
	}
}

func TestCapturedGlobalsAllTargets(t *testing.T) {
	// 💡 関数・メソッド・フィールド初期化子からトップレベル変数を参照・
	// 代入できること（lowering系はグローバル化、Rubyは$name、PHPはglobal宣言）
	src := `
let g = 5
let counter = 0
fn bump() { counter = counter + 1; return counter + g }
class C {
  let x = g + 1
  fn get() { return this.x + g }
}
print(bump())
g = 10
print(bump())
print(C().get())
`
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil || out != "6\n12\n21\n" {
		t.Fatalf("実行不一致: %q %v", out, err)
	}
	for _, target := range langTargets {
		code, err := generate(prog, target)
		if err != nil {
			t.Fatalf("%s生成: %v", target, err)
		}
		switch target {
		case "ruby":
			if !strings.Contains(code, "$g = 5") || !strings.Contains(code, "$counter") {
				t.Fatalf("ruby: 捕捉変数が$name化されていない:\n%s", code)
			}
		case "php":
			if !strings.Contains(code, "global $counter, $g;") && !strings.Contains(code, "global $g;") {
				t.Fatalf("php: global宣言が無い:\n%s", code)
			}
		}
	}
}

func TestGoDispatchAndStaticNil(t *testing.T) {
	// 💡 継承メソッドのディスパッチ引数キャストと静的メソッドの
	// 型付き nil _this が生成されること（生成Goがコンパイルできる形）
	src := `
class A {
  static let count: int = 0
  private let secret: int = 40
  static fn make() { A.count = A.count + 1; return A.count }
  fn same(other) { return other.secret }
}
class B extends A {}
print(B.make())
print(B().same(A()))
`
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	code, err := generate(prog, "go")
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(code, "args[0].(map[string]any)") {
		t.Fatalf("go: ディスパッチ引数キャストが無い:\n%s", code)
	}
	if !strings.Contains(code, "map[string]any(nil)") || strings.Contains(code, "nil.(map[string]any)") {
		t.Fatalf("go: 静的メソッドの _this が型付き nil でない:\n%s", code)
	}
}
