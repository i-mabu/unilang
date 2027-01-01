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

func TestConvertMissingOptionValues(t *testing.T) {
	tests := []struct {
		args []string
		want string
	}{
		{[]string{"convert", "--to"}, "--to"},
		{[]string{"convert", "--from"}, "--from"},
		{[]string{"convert", "-o"}, "-o"},
	}
	for _, tc := range tests {
		err := run(tc.args)
		if err == nil || !strings.Contains(err.Error(), tc.want) {
			t.Errorf("run(%v): want error containing %q, got %v", tc.args, tc.want, err)
		}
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

// 💡 インラインラムダ一般式化・switch break・finally跨ぎの代表/境界ケース
func TestLambdaGeneralSwitchBreakFinallyCrossing(t *testing.T) {
	cases := []struct{ src, want string }{
		{`fn apply(f, x) { return f(x) }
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
`, `42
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
`},
		{`async fn fetch(x) { return x + 1 }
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
`, `42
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
`},
	}
	for _, c := range cases {
		prog, err := parse(c.src)
		if err != nil {
			t.Fatal(err)
		}
		if err := checkProgram(prog); err != nil {
			t.Fatal(err)
		}
		out, _, err := runProgram(prog)
		if err != nil || out != c.want {
			t.Fatalf("実行不一致: %q %v", out, err)
		}
		for _, target := range langTargets {
			fresh, err := parse(c.src)
			if err != nil {
				t.Fatal(err)
			}
			code, err := generate(fresh, target)
			if err != nil {
				t.Fatalf("%s生成: %v", target, err)
			}
			uni, err := fromFormat(target, code)
			if err != nil {
				t.Fatalf("%s逆変換: %v", target, err)
			}
			p, err := parse(uni)
			if err != nil {
				t.Fatalf("%s再パース: %v", target, err)
			}
			out, _, err := runProgram(p)
			if err != nil || out != c.want {
				t.Fatalf("%s往復不一致: %q %v", target, out, err)
			}
		}
	}
	// 💡 明示エラーになる形
	for _, bad := range []string{
		"break\n",
		"continue\n",
		"return 1\n",
		"fn f() { return await 1 }\nprint(f())\n",
		"class C { fn m() { let f = lambda() super.m() return f() } }\nprint(C().m())\n",
		"let f = print\n",
	} {
		p, err := parse(bad)
		if err != nil {
			continue
		}
		if err := checkProgram(p); err == nil {
			if _, _, err := runProgram(p); err == nil {
				t.Fatalf("明示エラーになるはず: %s", bad)
			}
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

// 💡 逆変換往復の代表ケース（全13ターゲット生成→逆変換→再実行）
func TestReverseRoundTripAllTargets(t *testing.T) {
	cases := []struct{ name, src string }{
		{"hello", "let scores = [80, 90, 100]\nfn total(xs) { let s = 0\nfor x in xs { s = s + x }\nreturn s }\nprint(total(scores))\nprint(\"n=\" + str(len(scores)))\n"},
		{"match_multi", "let x = 2\nmatch x {\n 2, 3 => { print(\"a\") }\n _ => { print(\"b\") }\n}\nlet y = 5\nswitch y {\n case 1, 2 { print(\"low\") }\n case 5, 6 { print(\"mid\") }\n default { print(\"other\") }\n}\n"},
		{"fields", "class A {\n private let secret: int = 40\n static let count: int = 0\n let x = 1\n let note\n fn reveal() { return this.secret }\n fn get() { return this.x }\n}\nclass B extends A {\n let y = this.x + 1\n}\nlet b = B()\nprint(b.get())\nprint(b.y)\nprint(b.note)\nprint(b.reveal())\nprint(A.count)\n"},
		{"class_basic", "class Point {\n let x\n let y\n fn init(a, b) { this.x = a\n this.y = b }\n fn sum() { return this.x + this.y }\n}\nlet p = Point(3, 4)\nprint(p.sum())\np.x = 10\nprint(p.x)\n"},
		{"inherit", "class Animal {\n fn init(name) { this.name = name }\n fn speak() { return this.name + \" speaks\" }\n}\nclass Dog extends Animal {\n fn speak() { return super.speak() + \" (wan)\" }\n}\nprint(Dog(\"Pochi\").speak())\n"},
		{"generics", "fn id<T>(x: T): T { return x }\nclass Box<T> {\n let v\n fn init(x: T) { this.v = x }\n fn get(): T { return this.v }\n}\nprint(id<int>(42))\nprint(Box<string>(\"hi\").get())\n"},
		{"static_private", "class A { fn hello() { return \"A\" } }\nclass C extends A {\n static let count: int = 0\n private fn secret() { return 42 }\n static fn make() { C.count = C.count + 1\n return C.count }\n fn reveal() { return this.secret() }\n}\nprint(C.make())\nprint(C.make())\nprint(C().hello())\nprint(C().reveal())\n"},
		{"multi_inherit", "class A { fn hello() { return \"A\" } }\nclass B { fn world() { return \"B\" } }\nclass C extends A, B {\n fn both() { return this.hello() + this.world() }\n}\nprint(C().both())\n"},
		{"arith", "print(7 + 2)\nprint(7 - 2)\nprint(7 * 2)\nprint(7 / 2)\nprint(7 % 3)\nprint(-5)\nprint(1.5 + 2.25)\nprint(\"a\" + \"b\")\nprint(str(42))\nprint(int(\"7\") + 1)\n"},
		{"for_range", "for i in range(3) { print(i) }\nlet xs = [10, 20]\nfor x in xs { print(x) }\n"},
	}
	for _, c := range cases {
		prog, err := parse(c.src)
		if err != nil {
			t.Fatalf("%s: %v", c.name, err)
		}
		want, _, err := runProgram(prog)
		if err != nil {
			t.Fatalf("%s: %v", c.name, err)
		}
		for _, target := range langTargets {
			fresh, err := parse(c.src)
			if err != nil {
				t.Fatal(err)
			}
			code, err := generate(fresh, target)
			if err != nil {
				t.Fatalf("%s/%s生成: %v", c.name, target, err)
			}
			uni, err := fromFormat(target, code)
			if err != nil {
				t.Fatalf("%s/%s逆変換: %v", c.name, target, err)
			}
			if strings.Contains(uni, "uniTruthy") {
				t.Fatalf("%s/%s: uniTruthy が残留しています: %s", c.name, target, uni)
			}
			p, err := parse(uni)
			if err != nil {
				t.Fatalf("%s/%s再パース: %v (%s)", c.name, target, err, uni)
			}
			out, _, err := runProgram(p)
			if err != nil || out != want {
				t.Fatalf("%s/%s往復不一致: %q != %q (%v) uni=%s", c.name, target, out, want, err, uni)
			}
		}
	}
}

// 💡 手書きコードの逆変換拡大（内包表記・テンプレート・静的・フィールド初期化子）
func TestReverseHandwrittenExpansion(t *testing.T) {
	cases := []struct{ lang, src, want string }{
		{"python", "xs = [x * 2 for x in [1, 2, 3]]\nprint(xs)\n", "[2, 4, 6]\n"},
		{"python", "xs = [x for x in [1, 2, 3] if x > 1]\nprint(xs)\n", "[2, 3]\n"},
		{"python", "d = {x: x * 2 for x in [1, 2]}\nprint(d)\n", "{1: 2, 2: 4}\n"},
		{"python", "s = sum(x for x in [1, 2, 3])\nprint(s)\n", "6\n"},
		{"python", "n = 'mabu'\nprint(f'hi {n} {1 + 2}')\n", "hi mabu 3\n"},
		{"python", "class C:\n    count = 0\n    @staticmethod\n    def make():\n        C.count = C.count + 1\n        return C.count\nprint(C.make())\nprint(C.make())\n", "1\n2\n"},
		{"python", "for i in list(range(3)):\n    print(i)\n", "0\n1\n2\n"},
		{"javascript", "let xs = [1, 2, 3].map(x => x * 2);\nconsole.log(xs);\n", "[2, 4, 6]\n"},
		{"javascript", "let xs = [1, 2, 3].filter(x => x > 1);\nconsole.log(xs);\n", "[2, 3]\n"},
		{"javascript", "let n = 'mabu';\nconsole.log(`hi ${n} ${1 + 2}`);\n", "hi mabu 3\n"},
		{"javascript", "class C {\n  static make() {\n    C.count = C.count + 1;\n    return C.count;\n  }\n}\nC.count = 0;\nconsole.log(C.make());\nconsole.log(C.make());\n", "1\n2\n"},
		{"javascript", "let x = 2;\nswitch (x) {\n  case 2:\n  case 3:\n    console.log('a');\n    break;\n  default:\n    console.log('b');\n}\n", "a\n"},
		{"javascript", "for (let i of Array.from({length: 3}, (_, i) => i)) {\n  console.log(i);\n}\n", "0\n1\n2\n"},
		{"typescript", "class A {\n  x = 1;\n  name = 'mabu';\n  static count: any;\n  get() { return this.x; }\n}\nA.count = 0;\nconsole.log(new A().get());\nconsole.log(new A().name);\nconsole.log(A.count);\n", "1\nmabu\n0\n"},
		{"php", "<?php\nclass A {\n  public $x = 1;\n  public static $count = 0;\n  public static function make() {\n    A::$count = A::$count + 1;\n    return A::$count;\n  }\n  public function get() { return $this->x; }\n}\necho (new A())->get() . \"\\n\";\necho A::make() . \"\\n\";\necho A::make() . \"\\n\";\n", "1\n1\n2\n"},
		{"ruby", "xs = [1, 2, 3].map { |x| x * 2 }\nputs xs\n", "[2, 4, 6]\n"},
		{"ruby", "class A\n  attr_accessor :x\n  def initialize\n    @x = 1\n  end\n  def get\n    @x\n  end\nend\nputs A.new.get\n", "1\n"},
		{"go", "package main\nimport \"fmt\"\nfunc main() {\n  x := 2\n  switch x {\n  case 2, 3:\n    fmt.Println(\"a\")\n  default:\n    fmt.Println(\"b\")\n  }\n}\n", "a\n"},
	}
	for _, c := range cases {
		uni, err := fromFormat(c.lang, c.src)
		if err != nil {
			t.Fatalf("%s逆変換: %v (src=%s)", c.lang, err, c.src)
		}
		p, err := parse(uni)
		if err != nil {
			t.Fatalf("%s再パース: %v (%s)", c.lang, err, uni)
		}
		out, _, err := runProgram(p)
		if err != nil || out != c.want {
			t.Fatalf("%s出力不一致: %q != %q (%v) uni=%s", c.lang, out, c.want, err, uni)
		}
	}
	// 💡 明示エラー（理由付き）になる形
	bad := []struct{ lang, src string }{
		{"python", "import math\nprint(math.sqrt(9))\n"},
		{"python", "from math import sqrt\nprint(sqrt(9))\n"},
		{"javascript", "import fs from 'fs';\nconsole.log(1);\n"},
		{"javascript", "const fs = require('fs');\nconsole.log(1);\n"},
		{"typescript", "import { x } from './m';\nconsole.log(x);\n"},
		{"php", "<?php\nuse Foo\\Bar;\necho 1;\n"},
		{"rust", "use std::collections::HashMap;\nfn main() { println!(\"{}\", 1); }\n"},
		{"kotlin", "import kotlin.math.sqrt\nfun main() { println(sqrt(9.0)) }\n"},
		{"ruby", "require 'json'\nputs 1\n"},
		{"go", "package main\nfunc f() {}\nfunc main() { go f() }\n"},
		{"go", "package main\nfunc main() { ch := make(chan int); println(ch) }\n"},
	}
	for _, c := range bad {
		if _, err := fromFormat(c.lang, c.src); err == nil {
			t.Fatalf("%s: 明示エラーになるはず: %s", c.lang, c.src)
		}
	}
}

// 💡 print/str/len と文字列連結の整形はインタプリタの stringify に合わせる
// （真偽値・null・リスト・辞書・インスタンス・絵文字の len・引数なし print）
func TestPrintStrLenFormatting(t *testing.T) {
	src := `
print()
print(true, false, null, 1, 1.5, "x")
print([1, "a", true, null, [2], {"k": 3}])
print({"b": 2, "a": [3, true]})
print([])
print(str(true) + "|" + str(null) + "|" + str([1, "a"]) + "|" + str({"a": 1}))
print(len("a😀b"), len([1, 2]), len({"a": 1, "b": 2}), len(""))
print("v=" + true + "," + null + "," + [1, "a"])
print(4 / 2, 5 / 2)
class Point { fn init(x, y) { this.x = x; this.y = y } }
let p = Point(3, true)
print(p)
print(str(p))
print(len(p))
`
	want := "\ntrue false null 1 1.5 x\n[1, a, true, null, [2], {k: 3}]\n{b: 2, a: [3, true]}\n[]\ntrue|null|[1, a]|{a: 1}\n3 2 2 0\nv=true,null,[1, a]\n2 2.5\n{x: 3, y: true}\n{x: 3, y: true}\n2\n"
	prog, err := parse(src)
	if err != nil {
		t.Fatal(err)
	}
	out, _, err := runProgram(prog)
	if err != nil || out != want {
		t.Fatalf("インタプリタ出力不一致: %q %v", out, err)
	}
	// 💡 生成コードは uni_str 系ヘルパー経由で整形し、逆変換で戻せること
	for _, target := range []string{"python", "javascript", "typescript", "ruby", "php"} {
		code, err := generate(prog, target)
		if err != nil {
			t.Fatalf("%s生成: %v", target, err)
		}
		for _, marker := range []string{"uni_str", "uni_print", "uni_len", "uni_add"} {
			if target == "javascript" || target == "typescript" {
				marker = "uni" + strings.ToUpper(marker[4:5]) + marker[5:]
			}
			if !strings.Contains(code, marker) {
				t.Fatalf("%s生成に %s がありません:\n%s", target, marker, code)
			}
		}
		if target == "php" && (!strings.Contains(code, `["k" => 3]`) || strings.Contains(code, `{"k" =>`)) {
			t.Fatalf("php辞書リテラルが連想配列になっていません:\n%s", code)
		}
		uni, err := fromFormat(target, code)
		if err != nil {
			t.Fatalf("%s逆変換: %v", target, err)
		}
		p, err := parse(uni)
		if err != nil {
			t.Fatalf("%s再パース: %v (%s)", target, err, uni)
		}
		got, _, err := runProgram(p)
		if err != nil || got != want {
			t.Fatalf("%s往復不一致: %q %v (%s)", target, got, err, uni)
		}
	}
}
