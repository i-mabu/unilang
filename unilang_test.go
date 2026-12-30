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

func TestAsyncExplicitError(t *testing.T) {
	if _, err := parse("async fn f() { return 1 }\n"); err == nil {
		t.Fatal("asyncは明示エラーになるはず")
	}
}
