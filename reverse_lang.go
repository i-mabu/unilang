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

// 💡 rewriteUniAdd は生成ヘルパー uni_add(a, b) / uniAdd(a, b) を (a + b) へ戻す
func rewriteUniAdd(s, name string) string {
	for {
		idx := -1
		// 💡 文字列リテラル外の name( を探す
		for i := 0; i+len(name) < len(s); i++ {
			if s[i] == '"' || s[i] == '\'' {
				q := s[i]
				i++
				for i < len(s) && s[i] != q {
					if s[i] == '\\' {
						i++
					}
					i++
				}
				continue
			}
			if strings.HasPrefix(s[i:], name+"(") && (i == 0 || !(s[i-1] == '_' || s[i-1] >= 'a' && s[i-1] <= 'z' || s[i-1] >= 'A' && s[i-1] <= 'Z' || s[i-1] >= '0' && s[i-1] <= '9')) {
				idx = i
				break
			}
		}
		if idx < 0 {
			return s
		}
		open := idx + len(name)
		close := matchingClose(s, open)
		if close < 0 {
			return s
		}
		args := splitTop(s[open+1:close], ',')
		if len(args) != 2 {
			return s
		}
		s = s[:idx] + "(" + args[0] + " + " + args[1] + ")" + s[close+1:]
	}
}

// 💡 renameUniCalls は生成ヘルパー呼び出し名を UniLang 組み込み名へ戻す
func renameUniCalls(s string, pairs [][2]string) string {
	for _, pair := range pairs {
		s = replaceOutsideStrings(s, regexp.MustCompile(`\b`+pair[0]+`\(`), pair[1]+"(")
	}
	return s
}

// 💡 stripPythonUniHelpers は生成 Python の uni_* ヘルパー定義を取り除き、
// 呼び出しを print/str/len/+ へ戻す（生成コード検出時のみ）
func stripPythonUniHelpers(src string) string {
	if !strings.Contains(src, "def uni_str(") {
		return src
	}
	var out []string
	skipping := false
	for _, line := range strings.Split(src, "\n") {
		trimmed := strings.TrimSpace(line)
		if regexp.MustCompile(`^def uni_(?:str|print|len|add)\(`).MatchString(trimmed) {
			skipping = true
			continue
		}
		if skipping {
			if trimmed == "" || strings.HasPrefix(line, " ") || strings.HasPrefix(line, "\t") {
				continue
			}
			skipping = false
		}
		line = rewriteUniAdd(line, "uni_add")
		line = renameUniCalls(line, [][2]string{{"uni_print", "print"}, {"uni_str", "str"}, {"uni_len", "len"}})
		out = append(out, line)
	}
	return strings.Join(out, "\n")
}

// 💡 stripJsUniHelpers は生成 JavaScript の uni* ヘルパー定義を取り除き、
// 呼び出しを print/str/len/+ へ戻す（生成コード検出時のみ）
func stripJsUniHelpers(src string) string {
	if !strings.Contains(src, "function uniStr(") {
		return src
	}
	var out []string
	skipDepth := -1
	for _, line := range strings.Split(src, "\n") {
		trimmed := strings.TrimSpace(line)
		if skipDepth >= 0 {
			skipDepth += braceDelta(line)
			if skipDepth <= 0 {
				skipDepth = -1
			}
			continue
		}
		if regexp.MustCompile(`^function uni(?:Str|Print|Len|Add)\(`).MatchString(trimmed) {
			skipDepth = braceDelta(line)
			if skipDepth <= 0 {
				skipDepth = -1
			}
			continue
		}
		line = rewriteUniAdd(line, "uniAdd")
		line = renameUniCalls(line, [][2]string{{"uniPrint", "print"}, {"uniStr", "str"}, {"uniLen", "len"}})
		out = append(out, line)
	}
	return strings.Join(out, "\n")
}

// 📌 Python 部分集合
func pythonToUni(src string) (string, error) {
	src = stripPythonUniHelpers(src)
	unsupported := []string{"import ", "from ", "yield", "with ", "global ", "nonlocal ", "assert ", "del ", "@"}
	declared := map[string]bool{}
	type frame struct{ indent, parent int }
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
		isBranch := strings.HasPrefix(content, "else:") || strings.HasPrefix(content, "elif ") ||
			strings.HasPrefix(content, "except") || strings.HasPrefix(content, "finally") ||
			strings.HasPrefix(content, "case ")
		if isBranch {
			// 💡 対応するブロックだけ閉じる（外側は残す）
			for len(stack) > 0 && stack[len(stack)-1].parent > indent {
				stack = stack[:len(stack)-1]
				out = append(out, strings.Repeat(" ", indent)+"}")
			}
			if len(stack) > 0 && stack[len(stack)-1].parent == indent {
				stack = stack[:len(stack)-1]
				out = append(out, strings.Repeat(" ", indent)+"}")
			}
		} else {
			for len(stack) > 0 && indent < stack[len(stack)-1].indent {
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
			stack = append(stack, frame{indent: indent + 1, parent: indent})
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
	case content == "finally:":
		return "finally {", true, nil
	case strings.HasPrefix(content, "match ") && strings.HasSuffix(content, ":"):
		return "switch " + pythonExpr(strings.TrimSpace(content[6:len(content)-1])) + " {", true, nil
	case strings.HasPrefix(content, "case ") && strings.HasSuffix(content, ":"):
		pat := strings.TrimSpace(content[5 : len(content)-1])
		if pat == "_" {
			return "default {", true, nil
		}
		var vals []string
		for _, v := range strings.Split(pat, "|") {
			vals = append(vals, pythonExpr(strings.TrimSpace(v)))
		}
		return "case " + strings.Join(vals, ", ") + " {", true, nil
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
		if strings.Contains(m[3], ".args[0] if ") {
			return m[1] + " = _ex", false, nil
		}
		if strings.HasPrefix(strings.TrimSpace(m[3]), "lambda") {
			rest := strings.TrimSpace(strings.TrimPrefix(strings.TrimSpace(m[3]), "lambda"))
			ci := strings.Index(rest, ":")
			if ci < 0 {
				return "", false, fmt.Errorf("python逆変換: %d行目: lambda の形式が未対応です", lineNo)
			}
			params := strings.TrimSpace(rest[:ci])
			body := pythonExpr(strings.TrimSpace(rest[ci+1:]))
			return "fn " + m[1] + "(" + params + ") { return " + body + " }", false, nil
		}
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
	src = stripJsUniHelpers(src)
	if strings.Contains(src, "`") {
		return "", fmt.Errorf("javascript逆変換: テンプレートリテラルは未対応です")
	}

	var out []string
	inClass := 0
	switchDepth := -1
	armOpen := false
	classDepth := 0
	for idx, raw := range strings.Split(src, "\n") {
		lineNo := idx + 1
		content := strings.TrimSpace(raw)
		if content == "" || strings.HasPrefix(content, "//") {
			continue
		}
		for _, u := range []string{"import ", "export ", "do {"} {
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
		// 💡 クラス内フィールド宣言 name = value;
		if inClass > 0 && classDepth == 1 {
			if m := regexp.MustCompile(`^(?:static\s+)?(\w+)\s*=\s*(.+);$`).FindStringSubmatch(content); m != nil {
				out = append(out, indent+"let "+m[1]+" = "+m[2])
				continue
			}
			if m := regexp.MustCompile(`^(?:static\s+)?(\w+);$`).FindStringSubmatch(content); m != nil {
				out = append(out, indent+"let "+m[1])
				continue
			}
		}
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
		// 💡 アロー関数代入 → 名前付き関数
		if m := regexp.MustCompile(`^(?:let|const|var)\s+(\w+)\s*=\s*(?:async\s*)?\(([^)]*)\)\s*=>\s*(.+)$`).FindStringSubmatch(content); m != nil {
			body := strings.TrimSuffix(strings.TrimSpace(m[3]), ";")
			if strings.HasPrefix(body, "{") {
				s = "fn " + m[1] + "(" + m[2] + ") " + body
			} else {
				s = "fn " + m[1] + "(" + m[2] + ") { return " + body + " }"
			}
			out = append(out, indent+s)
			continue
		}
		// 💡 switch/case/default
		if m := regexp.MustCompile(`^switch\s*\((.+)\)\s*\{$`).FindStringSubmatch(s); m != nil {
			switchDepth = 0
			s = "switch " + m[1] + " {"
		} else if switchDepth >= 0 {
			if m := regexp.MustCompile(`^case\s+(.+):$`).FindStringSubmatch(s); m != nil {
				if armOpen {
					out = append(out, indent+"}")
				}
				s = "case " + m[1] + " {"
				armOpen = true
			} else if s == "default:" {
				if armOpen {
					out = append(out, indent+"}")
				}
				s = "default {"
				armOpen = true
			} else if s == "}" && switchDepth == 0 {
				if armOpen {
					out = append(out, indent+"}")
					armOpen = false
				}
				switchDepth = -1
			} else {
				switchDepth += strings.Count(s, "{") - strings.Count(s, "}")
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
	src = goPrescanGenerated(src)
	var out []string
	declared := map[string]bool{}
	inImport := false
	mainDepth := -1
	switchDepth := -1
	armOpen := false
	inStruct := false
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
		for _, u := range []string{"go ", "defer ", "select", "chan "} {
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
		// 💡 type X struct { ... } → class X { let field }
		if m := regexp.MustCompile(`^type\s+(\w+)\s+struct\s*\{$`).FindStringSubmatch(s); m != nil {
			inStruct = true
			out = append(out, indent+"class "+m[1]+" {")
			continue
		}
		if inStruct {
			if s == "}" {
				inStruct = false
				out = append(out, indent+"}")
				continue
			}
			fields := strings.Fields(s)
			if len(fields) >= 1 {
				out = append(out, indent+"let "+fields[0])
			}
			continue
		}
		// 💡 メソッド func (p Point) M(...) → class Point { fn M(...) }
		if m := regexp.MustCompile(`^func\s*\(\s*\w+\s+\*?(\w+)\)\s+(\w+)\s*\(([^)]*)\)\s*(?:[\w\[\]]+\s*)?\{$`).FindStringSubmatch(s); m != nil {
			var params []string
			if strings.TrimSpace(m[3]) != "" {
				for _, pp := range strings.Split(m[3], ",") {
					f := strings.Fields(strings.TrimSpace(pp))
					if len(f) > 0 {
						params = append(params, f[0])
					}
				}
			}
			out = append(out, indent+"class "+m[1]+" {")
			out = append(out, indent+"fn "+m[2]+"("+strings.Join(params, ", ")+") {")
			// 💡 メソッド終了で class も閉じる印として depth を使う代わりに
			// 次の } 行で二重に閉じるため、ここでは開いたままにする
			continue
		}
		// 💡 switch/case/default
		if m := regexp.MustCompile(`^switch\s+(.+)\s*\{$`).FindStringSubmatch(s); m != nil {
			switchDepth = 0
			out = append(out, indent+"switch "+m[1]+" {")
			continue
		}
		if switchDepth >= 0 {
			if m := regexp.MustCompile(`^case\s+(.+):$`).FindStringSubmatch(s); m != nil {
				if armOpen {
					out = append(out, indent+"}")
				}
				armOpen = true
				out = append(out, indent+"case "+m[1]+" {")
				continue
			}
			if s == "default:" {
				if armOpen {
					out = append(out, indent+"}")
				}
				armOpen = true
				out = append(out, indent+"default {")
				continue
			}
			if s == "}" && switchDepth == 0 {
				if armOpen {
					out = append(out, indent+"}")
					armOpen = false
				}
				switchDepth = -1
				out = append(out, indent+"}")
				continue
			}
			switchDepth += strings.Count(s, "{") - strings.Count(s, "}")
		}
		// 💡 関数リテラル代入 f := func(x int) int { → fn f(x) {
		if m := regexp.MustCompile(`^(\w+)\s*:=\s*func\s*\(([^)]*)\)\s*(?:[\w\[\]]+\s*)?\{$`).FindStringSubmatch(s); m != nil {
			var params []string
			if strings.TrimSpace(m[2]) != "" {
				for _, pp := range strings.Split(m[2], ",") {
					f := strings.Fields(strings.TrimSpace(pp))
					if len(f) > 0 {
						params = append(params, f[0])
					}
				}
			}
			declared[m[1]] = true
			out = append(out, indent+"fn "+m[1]+"("+strings.Join(params, ", ")+") {")
			continue
		}
		s = regexp.MustCompile(`(?m)^(\s*)panic\((.*)\)$`).ReplaceAllString(s, "${1}throw $2")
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
		if m := regexp.MustCompile(`^func\s+(\w+)(?:\[[^\]]*\])?\s*\(([^)]*)\)\s*(?:[\w\[\]<>., ]+?\s*)?\{$`).FindStringSubmatch(s); m != nil {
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
		if m := regexp.MustCompile(`^var\s+(\w+)(?:\s+[\w\[\]<>., ]+?)?\s*=\s*(.+)$`).FindStringSubmatch(s); m != nil {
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

// 💡 goPrescanGenerated は生成Goコードのヘルパー除去と try 形への並べ替えを行う
func goPrescanGenerated(src string) string {
	lines := strings.Split(src, "\n")
	trimmed := make([]string, len(lines))
	for i, l := range lines {
		trimmed[i] = strings.TrimSpace(l)
	}
	skip := map[int]bool{}
	rewrite := map[int]string{}
	blockEnd := func(start int) int {
		depth := 0
		started := false
		for i := start; i < len(lines); i++ {
			d := strings.Count(lines[i], "{") - strings.Count(lines[i], "}")
			if d > 0 {
				started = true
			}
			depth += d
			if started && depth <= 0 {
				return i
			}
		}
		return len(lines) - 1
	}
	dispatch := map[string]string{}
	for _, t := range trimmed {
		if m := regexp.MustCompile(`^case\s+"(\w+)\.(\w+)":`).FindStringSubmatch(t); m != nil {
			dispatch[m[2]] = m[1] + "_" + m[2]
		}
	}
	for i, t := range trimmed {
		if m := regexp.MustCompile(`^func\s+(uni\w+)\s*\(`).FindStringSubmatch(t); m != nil {
			end := blockEnd(i)
			for x := i; x <= end; x++ {
				skip[x] = true
			}
			continue
		}
		if t == "func() {" {
			end := blockEnd(i)
			var fin, catch, body []string
			catchVar := "_e"
			j := i + 1
			ok := false
			for j < end && strings.HasPrefix(trimmed[j], "defer func() {") {
				dend := blockEnd(j)
				seg := lines[j+1 : dend]
				if strings.Contains(strings.Join(seg, "\n"), "recover()") {
					for _, l := range seg {
						lt := strings.TrimSpace(l)
						if m := regexp.MustCompile(`^var\s+(\w+)\s+any\s*=\s*_r`).FindStringSubmatch(lt); m != nil {
							catchVar = m[1]
							continue
						}
						if strings.HasPrefix(lt, "if _r :=") || lt == "}" {
							continue
						}
						catch = append(catch, l)
					}
				} else {
					fin = seg
				}
				j = dend + 1
				ok = true
			}
			if ok {
				body = lines[j:end]
				var out []string
				out = append(out, "try {")
				out = append(out, body...)
				if catch != nil {
					out = append(out, "} catch "+catchVar+" {")
					out = append(out, catch...)
				}
				if fin != nil {
					out = append(out, "} finally {")
					out = append(out, fin...)
				}
				out = append(out, "}")
				rewrite[i] = strings.Join(out, "\n")
				for x := i + 1; x <= end; x++ {
					skip[x] = true
				}
			}
		}
	}
	var out []string
	for i, l := range lines {
		if skip[i] {
			continue
		}
		if r, ok := rewrite[i]; ok {
			l = r
		}
		// 💡 生成ヘルパー呼び出しの書き戻し（行単位・単純形）
		for {
			prev := l
			l = regexp.MustCompile(`uniCheckType\(([^,()]+(?:\([^)]*\))?),\s*"[^"]*",\s*"[^"]*"\)`).ReplaceAllString(l, "$1")
			l = regexp.MustCompile(`uniCallMethod\((\w+),\s*"(\w+)"\)`).ReplaceAllStringFunc(l, func(m string) string {
				mm := regexp.MustCompile(`uniCallMethod\((\w+),\s*"(\w+)"\)`).FindStringSubmatch(m)
				if fn, ok := dispatch[mm[2]]; ok {
					return fn + "(" + mm[1] + ")"
				}
				return mm[1] + "." + mm[2] + "()"
			})
			l = regexp.MustCompile(`uniTruthy\(([^()]*(?:\([^()]*\))?[^()]*)\)`).ReplaceAllString(l, "$1")
			l = regexp.MustCompile(`uniEq\(([^,()]+),\s*([^()]*)\)`).ReplaceAllString(l, "($1 == $2)")
			l = strings.ReplaceAll(l, "uniPrint(", "print(")
			l = regexp.MustCompile(`uniSetIndex\((\w+),\s*("[^"]*"),\s*([^()]*)\)`).ReplaceAllString(l, "$1[$2] = $3")
			l = regexp.MustCompile(`uniIndex\((\w+),\s*("[^"]*")\)`).ReplaceAllString(l, "$1[$2]")
			l = regexp.MustCompile(`\.\([A-Z]\)`).ReplaceAllString(l, "")
			l = regexp.MustCompile(`\.\((?:map\[string\]any|float64|string|bool|\[\]any)\)`).ReplaceAllString(l, "")
			l = regexp.MustCompile(`(?m)^(\s*)panic\((.*)\)$`).ReplaceAllString(l, "${1}throw $2")
			if l == prev {
				break
			}
		}
		out = append(out, l)
	}
	return strings.Join(out, "\n")
}
