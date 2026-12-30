// 📌 各言語→UniLang 逆変換（部分集合パーサ）
//
// 対応範囲は UniLang コア（変数・制御・関数・クラス・例外・非同期）に
// 収まる部分集合のみ。範囲外の構文は明示エラーで停止し、黙って
// 意味を変えない。変換結果は UniLang として再パースして検証する。
package main

import (
	"fmt"
	"regexp"
	"strings"
)

// 💡 fromLanguage は python/javascript/go の部分集合を UniLang ソースへ変換する
func fromLanguage(lang, src string) (string, error) {
	var out string
	var err error
	switch lang {
	case "python", "py":
		out, err = pythonToUni(src)
	case "javascript", "js":
		out, err = jsToUni(src)
	case "go", "golang":
		out, err = goToUni(src)
	case "typescript", "ts":
		out, err = typescriptToUni(src)
	case "ruby", "rb":
		out, err = rubyToUni(src)
	case "php":
		out, err = phpToUni(src)
	case "rust", "rs":
		out, err = rustToUni(src)
	case "java":
		out, err = javaToUni(src)
	case "csharp", "cs", "c#":
		out, err = csharpToUni(src)
	case "kotlin", "kt":
		out, err = kotlinToUni(src)
	case "swift":
		out, err = swiftToUni(src)
	case "c":
		out, err = cToUni(src)
	case "cpp", "c++", "cxx":
		out, err = cppToUni(src)
	default:
		return "", fmt.Errorf("未対応の逆変換元です: %s（対応: json, csv, yaml, toml, python, javascript, go, typescript, ruby, php, rust, java, csharp, kotlin, swift, c, cpp）", lang)
	}
	if err != nil {
		return "", err
	}
	if _, err := parse(out); err != nil {
		return "", fmt.Errorf("%s逆変換: 対応範囲外の構文が含まれています: %v", lang, err)
	}
	return out, nil
}

// 💡 replaceOutsideStrings は文字列リテラル外だけ正規表現置換する
func replaceOutsideStrings(s string, re *regexp.Regexp, repl string) string {
	var out strings.Builder
	i := 0
	for i < len(s) {
		if s[i] == '"' || s[i] == '\'' {
			j := i + 1
			for j < len(s) && s[j] != s[i] {
				if s[j] == '\\' {
					j++
				}
				j++
			}
			if j < len(s) {
				j++
			}
			out.WriteString(s[i:j])
			i = j
			continue
		}
		j := i
		for j < len(s) && s[j] != '"' && s[j] != '\'' {
			j++
		}
		out.WriteString(re.ReplaceAllString(s[i:j], repl))
		i = j
	}
	return out.String()
}

func wordRe(word string) *regexp.Regexp {
	return regexp.MustCompile(`\b` + regexp.QuoteMeta(word) + `\b`)
}

// 📌 Python 部分集合
func pythonToUni(src string) (string, error) {
	unsupported := []string{"import ", "from ", "lambda", "yield", "with ", "global ", "nonlocal ", "assert ", "del ", "@"}
	declared := map[string]bool{}
	type frame struct{ indent int }
	var stack []frame
	var out []string
	lines := strings.Split(src, "\n")
	for idx, raw := range lines {
		lineNo := idx + 1
		trimmedRight := strings.TrimRight(raw, " \t\r")
		content := strings.TrimSpace(trimmedRight)
		if content == "" || strings.HasPrefix(content, "#") {
			continue
		}
		for _, u := range unsupported {
			if strings.HasPrefix(content, u) {
				return "", fmt.Errorf("python逆変換: %d行目: %q は未対応です", lineNo, strings.TrimSpace(u))
			}
		}
		if strings.Contains(content, " for ") && strings.HasPrefix(content, "[") {
			return "", fmt.Errorf("python逆変換: %d行目: 内包表記は未対応です", lineNo)
		}
		indent := len(trimmedRight) - len(strings.TrimLeft(trimmedRight, " "))
		if strings.Contains(trimmedRight[:len(trimmedRight)-len(strings.TrimLeft(trimmedRight, " \t"))], "\t") {
			indent = (len(trimmedRight) - len(strings.TrimLeft(trimmedRight, "\t"))) * 4
		}
		// 💡 ブロックを閉じる
		for len(stack) > 0 && indent < stack[len(stack)-1].indent {
			stack = stack[:len(stack)-1]
			out = append(out, strings.Repeat(" ", indent)+"}")
		}
		// 💡 else/elif/except は直前ブロックを閉じてから開く
		isBranch := strings.HasPrefix(content, "else:") || strings.HasPrefix(content, "elif ") ||
			strings.HasPrefix(content, "except") || strings.HasPrefix(content, "finally")
		if isBranch {
			if strings.HasPrefix(content, "finally") {
				return "", fmt.Errorf("python逆変換: %d行目: finally は未対応です", lineNo)
			}
			if len(stack) > 0 && indent == stack[len(stack)-1].indent {
				stack = stack[:len(stack)-1]
				out = append(out, strings.Repeat(" ", indent)+"}")
			}
		}
		conv, opens, err := pythonLine(content, declared, lineNo)
		if err != nil {
			return "", err
		}
		if conv != "" {
			out = append(out, strings.Repeat(" ", indent)+conv)
		}
		if opens {
			stack = append(stack, frame{indent: indent + 1})
			// 💡 次行のインデントがこの値より大きい間ブロック内とみなすため
			// 実際の子インデントで上書きする
			stack[len(stack)-1].indent = indent + 4
		}
	}
	for len(stack) > 0 {
		stack = stack[:len(stack)-1]
		out = append(out, "}")
	}
	return strings.Join(out, "\n") + "\n", nil
}

func pythonExpr(s string) string {
	s = replaceOutsideStrings(s, wordRe("True"), "true")
	s = replaceOutsideStrings(s, wordRe("False"), "false")
	s = replaceOutsideStrings(s, wordRe("None"), "null")
	s = replaceOutsideStrings(s, wordRe("and"), "&&")
	s = replaceOutsideStrings(s, wordRe("or"), "||")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\bnot\s+`), "!")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\bself\.`), "this.")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\bsuper\(\)\.__init__\(`), "super.init(")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\bsuper\(\)\.`), "super.")
	return s
}

var (
	pyDefRe    = regexp.MustCompile(`^(async\s+)?def\s+(\w+)\s*\(([^)]*)\)\s*:$`)
	pyClassRe  = regexp.MustCompile(`^class\s+(\w+)(?:\((\w+)\))?\s*:$`)
	pyIfRe     = regexp.MustCompile(`^if\s+(.+):$`)
	pyElifRe   = regexp.MustCompile(`^elif\s+(.+):$`)
	pyWhileRe  = regexp.MustCompile(`^while\s+(.+):$`)
	pyForRe    = regexp.MustCompile(`^for\s+(\w+)\s+in\s+(.+):$`)
	pyExceptRe = regexp.MustCompile(`^except(?:\s+[\w.]+)?(?:\s+as\s+(\w+))?\s*:$`)
	pyAssignRe = regexp.MustCompile(`^([A-Za-z_][\w.\[\]"']*)\s*(\+|-|\*|/)?=\s*([^=].*)$`)
)

func pythonLine(content string, declared map[string]bool, lineNo int) (string, bool, error) {
	switch {
	case pyDefRe.MatchString(content):
		m := pyDefRe.FindStringSubmatch(content)
		name := m[2]
		if name == "__init__" {
			name = "init"
		}
		var params []string
		if strings.TrimSpace(m[3]) != "" {
			for _, p := range strings.Split(m[3], ",") {
				p = strings.TrimSpace(p)
				if p == "self" {
					continue
				}
				if i := strings.IndexAny(p, "=:"); i >= 0 {
					p = strings.TrimSpace(p[:i])
				}
				params = append(params, p)
				declared[p] = true
			}
		}
		prefix := "fn "
		if m[1] != "" {
			prefix = "async fn "
		}
		return prefix + name + "(" + strings.Join(params, ", ") + ") {", true, nil
	case pyClassRe.MatchString(content):
		m := pyClassRe.FindStringSubmatch(content)
		ext := ""
		if m[2] != "" && m[2] != "object" {
			ext = " extends " + m[2]
		}
		return "class " + m[1] + ext + " {", true, nil
	case pyIfRe.MatchString(content):
		return "if " + pythonExpr(pyIfRe.FindStringSubmatch(content)[1]) + " {", true, nil
	case pyElifRe.MatchString(content):
		return "else { if " + pythonExpr(pyElifRe.FindStringSubmatch(content)[1]) + " {", true, nil
	case content == "else:":
		return "else {", true, nil
	case pyWhileRe.MatchString(content):
		return "while " + pythonExpr(pyWhileRe.FindStringSubmatch(content)[1]) + " {", true, nil
	case pyForRe.MatchString(content):
		m := pyForRe.FindStringSubmatch(content)
		declared[m[1]] = true
		return "for " + m[1] + " in " + pythonExpr(m[2]) + " {", true, nil
	case content == "try:":
		return "try {", true, nil
	case pyExceptRe.MatchString(content):
		m := pyExceptRe.FindStringSubmatch(content)
		v := m[1]
		if v == "" {
			v = "_e"
		}
		declared[v] = true
		return "catch " + v + " {", true, nil
	case content == "pass":
		return "let _pass = null", false, nil
	case strings.HasPrefix(content, "raise "):
		rest := strings.TrimSpace(strings.TrimPrefix(content, "raise "))
		if strings.HasPrefix(rest, "Exception(") && strings.HasSuffix(rest, ")") {
			rest = rest[len("Exception(") : len(rest)-1]
		}
		return "throw " + pythonExpr(rest), false, nil
	case strings.HasPrefix(content, "return"):
		rest := strings.TrimSpace(strings.TrimPrefix(content, "return"))
		if rest == "" {
			return "return null", false, nil
		}
		return "return " + pythonExpr(rest), false, nil
	case content == "break" || content == "continue":
		return content, false, nil
	case pyAssignRe.MatchString(content):
		m := pyAssignRe.FindStringSubmatch(content)
		target, op, val := pythonExpr(m[1]), m[2], pythonExpr(m[3])
		if op != "" {
			return target + " = " + target + " " + op + " " + val, false, nil
		}
		if regexp.MustCompile(`^\w+$`).MatchString(target) && !declared[target] {
			declared[target] = true
			return "let " + target + " = " + val, false, nil
		}
		return target + " = " + val, false, nil
	default:
		return pythonExpr(content), false, nil
	}
}

// 📌 JavaScript 部分集合
func jsToUni(src string) (string, error) {
	if strings.Contains(src, "`") {
		return "", fmt.Errorf("javascript逆変換: テンプレートリテラルは未対応です")
	}
	if strings.Contains(src, "=>") {
		return "", fmt.Errorf("javascript逆変換: アロー関数は未対応です")
	}
	var out []string
	inClass := 0
	classDepth := 0
	for idx, raw := range strings.Split(src, "\n") {
		lineNo := idx + 1
		content := strings.TrimSpace(raw)
		if content == "" || strings.HasPrefix(content, "//") {
			continue
		}
		for _, u := range []string{"import ", "export ", "switch", "do {"} {
			if strings.HasPrefix(content, u) {
				return "", fmt.Errorf("javascript逆変換: %d行目: %q は未対応です", lineNo, strings.TrimSpace(u))
			}
		}
		indent := raw[:len(raw)-len(strings.TrimLeft(raw, " \t"))]
		s := content
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bconsole\.log\(`), "print(")
		s = replaceOutsideStrings(s, regexp.MustCompile(`===`), "==")
		s = replaceOutsideStrings(s, regexp.MustCompile(`!==`), "!=")
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bnew\s+(\w+)\(`), "$1(")
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bsuper\(`), "super.init(")
		// 💡 宣言・関数
		s = regexp.MustCompile(`^(?:let|const|var)\s+`).ReplaceAllString(s, "let ")
		s = regexp.MustCompile(`^async\s+function\s+`).ReplaceAllString(s, "async fn ")
		s = regexp.MustCompile(`^function\s+`).ReplaceAllString(s, "fn ")
		// 💡 for-of
		if m := regexp.MustCompile(`^for\s*\(\s*(?:let|const|var)\s+(\w+)\s+of\s+([^)]+)\)\s*\{(.*)$`).FindStringSubmatch(s); m != nil {
			s = "for " + m[1] + " in " + strings.TrimSpace(m[2]) + " {" + m[3]
		}
		// 💡 catch (e) → catch e
		s = regexp.MustCompile(`catch\s*\(\s*(\w+)\s*\)`).ReplaceAllString(s, "catch $1")
		// 💡 クラス内メソッド
		if inClass > 0 {
			if m := regexp.MustCompile(`^(async\s+)?(\w+)\s*\(([^)]*)\)\s*\{(.*)\}$`).FindStringSubmatch(s); m != nil && strings.TrimSpace(m[4]) != "" {
				name := m[2]
				if name == "constructor" {
					name = "init"
				}
				prefix := "fn "
				if m[1] != "" {
					prefix = "async fn "
				}
				body := strings.TrimSpace(strings.TrimSuffix(strings.TrimSpace(m[4]), ";"))
				s = prefix + name + "(" + m[3] + ") { " + body + " }"
			} else if m := regexp.MustCompile(`^(async\s+)?(\w+)\s*\(([^)]*)\)\s*\{$`).FindStringSubmatch(s); m != nil {
				name := m[2]
				if name == "constructor" {
					name = "init"
				}
				prefix := "fn "
				if m[1] != "" {
					prefix = "async fn "
				}
				s = prefix + name + "(" + m[3] + ") {"
			}
		}
		if strings.HasPrefix(s, "class ") {
			inClass++
			classDepth = 0
		}
		if inClass > 0 {
			classDepth += strings.Count(s, "{") - strings.Count(s, "}")
		}
		// 💡 末尾セミコロン除去（UniLangでも可だが揃える）
		s = strings.TrimSuffix(s, ";")
		out = append(out, indent+s)
		if inClass > 0 && classDepth <= 0 {
			inClass = 0
		}
	}
	return strings.Join(out, "\n") + "\n", nil
}

// 📌 Go 部分集合
func goToUni(src string) (string, error) {
	var out []string
	declared := map[string]bool{}
	inImport := false
	mainDepth := -1
	depth := 0
	for idx, raw := range strings.Split(src, "\n") {
		lineNo := idx + 1
		content := strings.TrimSpace(raw)
		if content == "" || strings.HasPrefix(content, "//") {
			continue
		}
		if strings.HasPrefix(content, "package ") {
			continue
		}
		if content == "import (" {
			inImport = true
			continue
		}
		if inImport {
			if content == ")" {
				inImport = false
			}
			continue
		}
		if strings.HasPrefix(content, "import ") {
			continue
		}
		for _, u := range []string{"go ", "defer ", "select", "switch", "type ", "chan ", "struct"} {
			if strings.HasPrefix(content, u) {
				return "", fmt.Errorf("go逆変換: %d行目: %q は未対応です", lineNo, strings.TrimSpace(u))
			}
		}
		opens := strings.Count(content, "{") - strings.Count(content, "}")
		// 💡 func main の外枠を外す
		if regexp.MustCompile(`^func\s+main\s*\(\s*\)\s*\{$`).MatchString(content) {
			mainDepth = depth
			depth++
			continue
		}
		if mainDepth >= 0 && depth == mainDepth+1 && content == "}" {
			mainDepth = -1
			depth--
			continue
		}
		depth += opens
		indent := raw[:len(raw)-len(strings.TrimLeft(raw, " \t"))]
		s := content
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bfmt\.Println\(`), "print(")
		s = replaceOutsideStrings(s, wordRe("nil"), "null")
		if strings.Contains(s, "[]any{") {
			s = strings.Replace(s, "[]any{", "[", 1)
			if i := strings.LastIndex(s, "}"); i >= 0 {
				s = s[:i] + "]" + s[i+1:]
			}
		}
		s = replaceOutsideStrings(s, regexp.MustCompile(`map\[string\]any\{`), "{")
		// 💡 関数宣言（型を落とす）
		if m := regexp.MustCompile(`^func\s+(\w+)\s*\(([^)]*)\)\s*(?:[\w\[\]]+\s*)?\{$`).FindStringSubmatch(s); m != nil {
			var params []string
			if strings.TrimSpace(m[2]) != "" {
				for _, p := range strings.Split(m[2], ",") {
					fields := strings.Fields(strings.TrimSpace(p))
					if len(fields) > 0 {
						params = append(params, fields[0])
						declared[fields[0]] = true
					}
				}
			}
			s = "fn " + m[1] + "(" + strings.Join(params, ", ") + ") {"
			out = append(out, indent+s)
			continue
		}
		// 💡 for range
		if m := regexp.MustCompile(`^for\s+(?:_\s*,\s*)?(\w+)\s*:=\s*range\s+([^{]+)\{(.*)$`).FindStringSubmatch(s); m != nil {
			declared[m[1]] = true
			s = "for " + m[1] + " in " + strings.TrimSpace(m[2]) + " {" + m[3]
			out = append(out, indent+s)
			continue
		}
		if s == "for {" {
			s = "while true {"
			out = append(out, indent+s)
			continue
		}
		if m := regexp.MustCompile(`^for\s+(.+)\s*\{$`).FindStringSubmatch(s); m != nil && !strings.Contains(m[1], ";") {
			s = "while " + m[1] + " {"
			out = append(out, indent+s)
			continue
		}
		// 💡 var 宣言
		if m := regexp.MustCompile(`^var\s+(\w+)(?:\s+[\w\[\]]+)?\s*=\s*(.+)$`).FindStringSubmatch(s); m != nil {
			declared[m[1]] = true
			s = "let " + m[1] + " = " + m[2]
			out = append(out, indent+s)
			continue
		}
		// 💡 := 宣言
		if m := regexp.MustCompile(`^(\w+)\s*:=\s*(.+)$`).FindStringSubmatch(s); m != nil {
			if declared[m[1]] {
				s = m[1] + " = " + m[2]
			} else {
				declared[m[1]] = true
				s = "let " + m[1] + " = " + m[2]
			}
			out = append(out, indent+s)
			continue
		}
		// 💡 複合代入
		if m := regexp.MustCompile(`^([\w.\[\]]+)\s*(\+|-|\*|/)=\s*(.+)$`).FindStringSubmatch(s); m != nil {
			s = m[1] + " = " + m[1] + " " + m[2] + " " + m[3]
		}
		out = append(out, indent+s)
	}
	return strings.Join(out, "\n") + "\n", nil
}
