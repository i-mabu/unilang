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
	// 💡 非同期対応ターゲットと明示エラーターゲット
	for _, target := range []string{"python", "javascript", "typescript", "go"} {
		if _, err := generate(prog, target); err != nil {
			t.Fatalf("%s: %v", target, err)
		}
	}
	for _, target := range []string{"rust", "java", "csharp", "kotlin", "swift", "c", "cpp", "ruby", "php"} {
		if _, err := generate(prog, target); err == nil {
			t.Fatalf("%s: 非同期は明示エラーになるはず", target)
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
	if _, err := fromFormat("javascript", "const f = () => 1;\n"); err == nil {
		t.Fatal("javascriptアロー関数は明示エラーになるはず")
	}
	if _, err := fromFormat("go", "package main\nfunc main() { go f() }\n"); err == nil {
		t.Fatal("go goroutineは明示エラーになるはず")
	}
}
