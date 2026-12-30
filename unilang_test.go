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
