// 📌 各言語→UniLang 逆変換（部分集合パーサ）
//
// 対応範囲は UniLang コア（変数・制御・関数・クラス・例外・非同期）に
// 収まる部分集合のみ。範囲外の構文は明示エラーで停止し、黙って
// 意味を変えない。変換結果は UniLang として再パースして検証する。
package main

import (
	"fmt"
	"regexp"
	"strconv"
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
	// 💡 生成コードの asyncio 外枠を外す
	{
		lines := strings.Split(src, "\n")
		var kept []string
		inMain := false
		for _, l := range lines {
			t := strings.TrimSpace(l)
			if t == "import asyncio" || t == "asyncio.run(__uni_main())" {
				continue
			}
			if t == "async def __uni_main():" {
				inMain = true
				continue
			}
			if inMain {
				if strings.HasPrefix(l, "    ") {
					kept = append(kept, l[4:])
					continue
				}
				if t == "" {
					kept = append(kept, l)
					continue
				}
				inMain = false
			}
			kept = append(kept, l)
		}
		src = strings.Join(kept, "\n")
	}
	unsupported := []string{"yield", "with ", "global ", "nonlocal ", "assert ", "del "}
	pendingStatic := false
	compSeq := 0
	declared := map[string]bool{}
	type frame struct {
		indent, parent int
		kind           string
		name           string
		outIdx         int
	}
	pyStaticFields := map[string]map[string]bool{}
	pyNullFields := map[string]bool{}
	pyInserted := map[int]int{}
	var stack []frame
	var out []string
	lines := strings.Split(src, "\n")
	skipIndent := -1
	for idx, raw := range lines {
		lineNo := idx + 1
		trimmedRight := strings.TrimRight(raw, " \t\r")
		content := strings.TrimSpace(trimmedRight)
		if content == "" || strings.HasPrefix(content, "#") {
			continue
		}
		indent0 := len(trimmedRight) - len(strings.TrimLeft(trimmedRight, " "))
		if skipIndent >= 0 {
			if indent0 > skipIndent {
				continue
			}
			skipIndent = -1
		}
		if m := pyDefRe.FindStringSubmatch(content); m != nil {
			switch m[2] {
			case "uni_str", "uniCheckType", "uni_type_parts", "uni_actual_type", "uni_type_name_compatible", "uni_await":
				skipIndent = indent0
				continue
			}
		}
		if strings.HasPrefix(content, "class UniTask") {
			skipIndent = indent0
			continue
		}
		for _, u := range unsupported {
			if strings.HasPrefix(content, u) {
				return "", fmt.Errorf("python逆変換: %d行目: %q は未対応です（UniLangに対応する機構がありません）", lineNo, strings.TrimSpace(u))
			}
		}
		// 💡 デコレータ
		if strings.HasPrefix(content, "@") {
			switch content {
			case "@staticmethod", "@classmethod":
				pendingStatic = true
				continue
			default:
				return "", fmt.Errorf("python逆変換: %d行目: デコレータ %s は未対応です（staticmethod/classmethod のみ対応）", lineNo, content)
			}
		}
		// 💡 import: 未使用・型注釈用は落とし、使用されるものは明示エラー
		if strings.HasPrefix(content, "import ") || strings.HasPrefix(content, "from ") {
			if err := checkPythonImport(content, src, lineNo); err != nil {
				return "", err
			}
			continue
		}
		// 💡 f文字列の書式指定は明示エラー
		if regexp.MustCompile(`(?:^|[\s(=,])f['"][^'"]*\{[^{}]*[:!][^{}]*\}`).MatchString(content) {
			return "", fmt.Errorf("python逆変換: %d行目: 書式指定付き f文字列は未対応です", lineNo)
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
		// 💡 内包表記（代入・return・print 形）をループへ展開する
		if lines2, ok, err := expandPythonComprehension(content, declared, &compSeq); err != nil {
			return "", fmt.Errorf("python逆変換: %d行目: %v", lineNo, err)
		} else if ok {
			for _, l := range lines2 {
				out = append(out, strings.Repeat(" ", indent)+l)
			}
			pendingStatic = false
			continue
		}
		conv, opens, err := pythonLine(content, declared, lineNo)
		if err != nil {
			return "", err
		}
		if pendingStatic && strings.HasPrefix(conv, "fn ") {
			conv = "static " + conv
		}
		pendingStatic = false
		// 💡 クラス直下の代入は静的フィールドとして扱う
		if len(stack) > 0 && stack[len(stack)-1].kind == "class" && indent == stack[len(stack)-1].parent+4 &&
			strings.HasPrefix(conv, "let ") {
			conv = "static " + conv
			if m := regexp.MustCompile(`^static let\s+(\w+)`).FindStringSubmatch(conv); m != nil {
				cls := stack[len(stack)-1].name
				if pyStaticFields[cls] == nil {
					pyStaticFields[cls] = map[string]bool{}
				}
				pyStaticFields[cls][m[1]] = true
			}
		}
		// 💡 __init__ 内の this.x = null はクラス直下の let x へ寄せる
		// （null 代入でフィールド型が null に固定されるのを防ぐ）
		if m := regexp.MustCompile(`^this\.(\w+) = null$`).FindStringSubmatch(conv); m != nil {
			for fi := len(stack) - 1; fi >= 0; fi-- {
				if stack[fi].kind == "def" && stack[fi].name != "init" {
					break
				}
				if stack[fi].kind == "class" {
					key := stack[fi].name + "." + m[1]
					if !pyNullFields[key] {
						pyNullFields[key] = true
						pos := stack[fi].outIdx + 1 + pyInserted[stack[fi].outIdx]
						pyInserted[stack[fi].outIdx]++
						line := strings.Repeat(" ", stack[fi].parent+4) + "let " + m[1]
						out = append(out, "")
						copy(out[pos+1:], out[pos:])
						out[pos] = line
					}
					conv = ""
					break
				}
			}
		}
		if conv != "" {
			out = append(out, strings.Repeat(" ", indent)+conv)
		}
		if opens {
			kind := ""
			className := ""
			if strings.HasPrefix(conv, "class ") {
				kind = "class"
				if m := regexp.MustCompile(`^class\s+(\w+)`).FindStringSubmatch(conv); m != nil {
					className = m[1]
				}
			} else if m := regexp.MustCompile(`^(?:static\s+|async\s+)*fn\s+(\w+)`).FindStringSubmatch(conv); m != nil {
				kind = "def"
				className = m[1]
			}
			stack = append(stack, frame{indent: indent + 1, parent: indent, kind: kind, name: className, outIdx: len(out) - 1})
			// 💡 次行のインデントがこの値より大きい間ブロック内とみなすため
			// 実際の子インデントで上書きする
			stack[len(stack)-1].indent = indent + 4
		}
	}
	for len(stack) > 0 {
		stack = stack[:len(stack)-1]
		out = append(out, "}")
	}
	// 💡 this.<静的フィールド> は Class.<フィールド> へ寄せる
	for cls, fields := range pyStaticFields {
		for field := range fields {
			for i, line := range out {
				out[i] = replaceOutsideStrings(line, regexp.MustCompile(`\bthis\.`+field+`\b`), cls+"."+field)
			}
		}
	}
	// 💡 クラス外の静的フィールド代入 Counter.make = v を
	// グローバル変数 Counter_make へ寄せ、参照も置き換える
	staticAssign := regexp.MustCompile(`^([A-Z]\w*)\.(\w+) = (.+)$`)
	var statics [][2]string
	for i, line := range out {
		if m := staticAssign.FindStringSubmatch(line); m != nil {
			statics = append(statics, [2]string{m[1], m[2]})
			out[i] = "let " + m[1] + "_" + m[2] + " = " + m[3]
		}
	}
	for _, st := range statics {
		for i, line := range out {
			out[i] = replaceOutsideStrings(line, regexp.MustCompile(`\b`+st[0]+`\.`+st[1]+`\b`), st[0]+"_"+st[1])
		}
	}
	return strings.Join(out, "\n") + "\n", nil
}

// 💡 checkPythonImport は import を判定する。型注釈用のみ落とし、
// それ以外は UniLang にモジュール機構がないため明示エラーにする
func checkPythonImport(content, src string, lineNo int) error {
	if strings.HasPrefix(content, "from typing import") || strings.HasPrefix(content, "import typing") ||
		strings.HasPrefix(content, "from __future__ import") {
		return nil
	}
	return fmt.Errorf("python逆変換: %d行目: %s は未対応です（UniLangにモジュール機構がなく、対応する組み込みもありません）", lineNo, content)
}

// 💡 expandPythonComprehension は [expr for v in iter if cond] 等を展開する
func expandPythonComprehension(content string, declared map[string]bool, seq *int) ([]string, bool, error) {
	// 💡 対象形: name = [.. for ..] / name = {.. for ..} / return [..] / print([..]) / name = sum(.. for ..)
	var target, rhs, prefix string
	if m := regexp.MustCompile(`^(\w+)\s*=\s*(.+)$`).FindStringSubmatch(content); m != nil {
		target, rhs = m[1], strings.TrimSpace(m[2])
	} else if strings.HasPrefix(content, "return ") {
		rhs = strings.TrimSpace(strings.TrimPrefix(content, "return "))
		prefix = "return "
	} else if m := regexp.MustCompile(`^print\((.+)\)$`).FindStringSubmatch(content); m != nil {
		rhs = strings.TrimSpace(m[1])
		prefix = "print"
	} else {
		return nil, false, nil
	}
	isSum := false
	inner := ""
	kind := ""
	if strings.HasPrefix(rhs, "sum(") && strings.HasSuffix(rhs, ")") {
		isSum = true
		inner = strings.TrimSpace(rhs[4 : len(rhs)-1])
		kind = "sum"
	} else if strings.HasPrefix(rhs, "[") && strings.HasSuffix(rhs, "]") {
		inner = strings.TrimSpace(rhs[1 : len(rhs)-1])
		kind = "list"
	} else if strings.HasPrefix(rhs, "{") && strings.HasSuffix(rhs, "}") {
		inner = strings.TrimSpace(rhs[1 : len(rhs)-1])
		kind = "dict"
	} else {
		return nil, false, nil
	}
	// 💡 最上位の " for " で分ける
	forIdx := -1
	depth := 0
	for i := 0; i+5 <= len(inner); i++ {
		c := inner[i]
		if c == '"' || c == '\'' {
			i++
			for i < len(inner) && inner[i] != c {
				i++
			}
			continue
		}
		switch c {
		case '(', '[', '{':
			depth++
		case ')', ']', '}':
			depth--
		default:
			if depth == 0 && strings.HasPrefix(inner[i:], " for ") {
				forIdx = i
			}
		}
		if forIdx >= 0 {
			break
		}
	}
	if forIdx < 0 {
		return nil, false, nil
	}
	elemExpr := strings.TrimSpace(inner[:forIdx])
	rest := strings.TrimSpace(inner[forIdx+5:])
	m := regexp.MustCompile(`^(\w+)\s+in\s+(.+)$`).FindStringSubmatch(rest)
	if m == nil {
		return nil, false, fmt.Errorf("内包表記の形式が未対応です: %s", content)
	}
	varName, iterCond := m[1], strings.TrimSpace(m[2])
	iter, cond := iterCond, ""
	// 💡 最上位の " if " で条件を分ける
	depth = 0
	for i := 0; i+4 <= len(iterCond); i++ {
		c := iterCond[i]
		if c == '"' || c == '\'' {
			i++
			for i < len(iterCond) && iterCond[i] != c {
				i++
			}
			continue
		}
		switch c {
		case '(', '[', '{':
			depth++
		case ')', ']', '}':
			depth--
		default:
			if depth == 0 && strings.HasPrefix(iterCond[i:], " if ") {
				iter = strings.TrimSpace(iterCond[:i])
				cond = strings.TrimSpace(iterCond[i+4:])
				i = len(iterCond)
			}
		}
	}
	if strings.Contains(iter, " for ") || strings.Contains(cond, " for ") {
		return nil, false, fmt.Errorf("多重の内包表記は未対応です: %s", content)
	}
	*seq++
	tmp := target
	var lines []string
	if prefix != "" {
		tmp = fmt.Sprintf("__comp%d", *seq)
	}
	declared[varName] = true
	switch kind {
	case "list":
		if target != "" && declared[target] {
			lines = append(lines, tmp+" = []")
		} else {
			lines = append(lines, "let "+tmp+" = []")
			declared[tmp] = true
		}
	case "dict":
		if target != "" && declared[target] {
			lines = append(lines, tmp+" = {}")
		} else {
			lines = append(lines, "let "+tmp+" = {}")
			declared[tmp] = true
		}
	case "sum":
		if target != "" && declared[target] {
			lines = append(lines, tmp+" = 0")
		} else {
			lines = append(lines, "let "+tmp+" = 0")
			declared[tmp] = true
		}
	}
	lines = append(lines, "for "+varName+" in "+pythonExpr(iter)+" {")
	bodyIndent := "    "
	if cond != "" {
		lines = append(lines, bodyIndent+"if "+pythonExpr(cond)+" {")
		bodyIndent = "        "
	}
	switch kind {
	case "list":
		lines = append(lines, bodyIndent+tmp+" = push("+tmp+", "+pythonExpr(elemExpr)+")")
	case "dict":
		kv := strings.SplitN(elemExpr, ":", 2)
		if len(kv) != 2 {
			return nil, false, fmt.Errorf("辞書内包表記の形式が未対応です: %s", content)
		}
		lines = append(lines, bodyIndent+tmp+"["+pythonExpr(strings.TrimSpace(kv[0]))+"] = "+pythonExpr(strings.TrimSpace(kv[1])))
	case "sum":
		lines = append(lines, bodyIndent+tmp+" = "+tmp+" + "+pythonExpr(elemExpr))
	}
	if cond != "" {
		lines = append(lines, "    }")
	}
	lines = append(lines, "}")
	_ = isSum
	if prefix == "return " {
		lines = append(lines, "return "+tmp)
	} else if prefix == "print" {
		lines = append(lines, "print("+tmp+")")
	}
	return lines, true, nil
}

// 💡 pythonPushExpr は fs + [x] 形式を push(fs, x) へ戻す
func pythonPushExpr(s string) string {
	t := strings.TrimSpace(s)
	if strings.HasPrefix(t, "(") && strings.HasSuffix(t, ")") {
		t = strings.TrimSpace(t[1 : len(t)-1])
	}
	if m := regexp.MustCompile(`^(.+?)\s*\+\s*\[(.*)\]$`).FindStringSubmatch(t); m != nil && strings.TrimSpace(m[2]) != "" {
		elems := splitTop(m[2], ',')
		res := strings.TrimSpace(m[1])
		for _, e := range elems {
			if strings.TrimSpace(e) != "" {
				res = "push(" + res + ", " + pythonExpr(strings.TrimSpace(e)) + ")"
			}
		}
		return res
	}
	return s
}

// 💡 convertPythonFStrings は f'hi {n}' 形式を連結式へ変換する。
// 書式指定付きは呼び出し側で明示エラーにする
func convertPythonFStrings(s string) string {
	var out strings.Builder
	i := 0
	for i < len(s) {
		if (s[i] == 'f' || s[i] == 'F') && i+1 < len(s) && (s[i+1] == '\'' || s[i+1] == '"') &&
			(i == 0 || !(isIdentStart(s[i-1]) || (s[i-1] >= '0' && s[i-1] <= '9'))) {
			quote := s[i+1]
			j := i + 2
			var parts []string
			litStart := j
			flush := func(upto int) {
				if upto > litStart {
					lit := strings.ReplaceAll(strings.ReplaceAll(s[litStart:upto], "{{", "{"), "}}", "}")
					parts = append(parts, strconv.Quote(lit))
				}
			}
			ok := true
			for j < len(s) && s[j] != quote {
				if s[j] == '\\' {
					j += 2
					continue
				}
				if s[j] == '{' {
					if j+1 < len(s) && s[j+1] == '{' {
						j += 2
						continue
					}
					flush(j)
					end := matchingClose(s, j)
					if end < 0 {
						ok = false
						break
					}
					inner := s[j+1 : end]
					// 💡 変換指定 !r / 書式指定 :... は呼び出し側で弾く
					parts = append(parts, "str("+pythonExpr(inner)+")")
					j = end + 1
					litStart = j
					continue
				}
				if s[j] == '}' && j+1 < len(s) && s[j+1] == '}' {
					j += 2
					continue
				}
				j++
			}
			if !ok || j >= len(s) {
				out.WriteString(s[i:])
				return out.String()
			}
			flush(j)
			if len(parts) == 0 {
				out.WriteString(strconv.Quote(""))
			} else if len(parts) == 1 {
				out.WriteString(parts[0])
			} else {
				out.WriteString("(" + strings.Join(parts, " + ") + ")")
			}
			i = j + 1
			continue
		}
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
		out.WriteByte(s[i])
		i++
	}
	return out.String()
}

func pythonExpr(s string) string {
	s = convertPythonFStrings(s)
	s = pythonPushExpr(s)
	// 💡 list(range(n)) → range(n)
	for {
		idx := strings.Index(s, "list(range(")
		if idx < 0 {
			break
		}
		open := idx + len("list")
		end := matchingClose(s, open)
		if end < 0 {
			break
		}
		s = s[:idx] + s[open+1:end] + s[end+1:]
	}
	s = replaceOutsideStrings(s, regexp.MustCompile(`\basyncio\.run\(`), "await (")
	s = replaceOutsideStrings(s, wordRe("True"), "true")
	s = replaceOutsideStrings(s, wordRe("False"), "false")
	s = replaceOutsideStrings(s, wordRe("None"), "null")
	s = replaceOutsideStrings(s, wordRe("and"), "&&")
	s = replaceOutsideStrings(s, wordRe("or"), "||")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\bnot\s+`), "!")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\bself\b`), "this")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\bsuper\(\)\.__init__\(`), "super.init(")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\bsuper\(\)\.`), "super.")
	s = replaceOutsideStrings(s, regexp.MustCompile(`\buni_str\(`), "str(")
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

// 💡 convertJSMathTrunc は Math.trunc(Number(x)) / Math.trunc(x) を int(x) へ変換する
func convertJSMathTrunc(s string) string {
	for _, needle := range []string{"Math.trunc(", "Math.floor("} {
		for {
			idx := strings.Index(s, needle)
			if idx < 0 {
				break
			}
			open := idx + len(needle) - 1
			end := matchingClose(s, open)
			if end < 0 {
				break
			}
			inner := strings.TrimSpace(s[open+1 : end])
			if strings.HasPrefix(inner, "Number(") && strings.HasSuffix(inner, ")") &&
				matchingClose(inner, len("Number")) == len(inner)-1 {
				inner = inner[len("Number(") : len(inner)-1]
			}
			s = s[:idx] + "int(" + inner + ")" + s[end+1:]
		}
	}
	return s
}

// 💡 convertJSTemplates は `hi ${n}` 形式を連結式へ変換する
func convertJSTemplates(s string) (string, error) {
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
		if s[i] == '`' {
			j := i + 1
			var parts []string
			litStart := j
			flush := func(upto int) {
				if upto > litStart {
					lit := s[litStart:upto]
					lit = strings.ReplaceAll(lit, "\\`", "`")
					lit = strings.ReplaceAll(lit, "\\$", "$")
					parts = append(parts, strconv.Quote(lit))
				}
			}
			for j < len(s) && s[j] != '`' {
				if s[j] == '\\' {
					j += 2
					continue
				}
				if s[j] == '$' && j+1 < len(s) && s[j+1] == '{' {
					flush(j)
					end := matchingClose(s, j+1)
					if end < 0 {
						return "", fmt.Errorf("javascript逆変換: テンプレートリテラルが閉じていません")
					}
					inner, err := convertJSTemplates(s[j+2 : end])
					if err != nil {
						return "", err
					}
					parts = append(parts, "str("+inner+")")
					j = end + 1
					litStart = j
					continue
				}
				j++
			}
			if j >= len(s) {
				return "", fmt.Errorf("javascript逆変換: テンプレートリテラルが閉じていません")
			}
			flush(j)
			if len(parts) == 0 {
				out.WriteString(strconv.Quote(""))
			} else if len(parts) == 1 {
				out.WriteString(parts[0])
			} else {
				out.WriteString("(" + strings.Join(parts, " + ") + ")")
			}
			i = j + 1
			continue
		}
		out.WriteByte(s[i])
		i++
	}
	return out.String(), nil
}

// 📌 JavaScript 部分集合
func jsToUni(src string) (string, error) {
	src = stripJsUniHelpers(src)
	// 💡 生成コードの async IIFE 外枠を外す
	{
		var kept []string
		for _, l := range strings.Split(src, "\n") {
			t := strings.TrimSpace(l)
			if t == "(async () => {" || t == "})();" {
				continue
			}
			kept = append(kept, l)
		}
		src = strings.Join(kept, "\n")
	}
	// 💡 テンプレートリテラルを連結式へ変換する
	{
		converted, err := convertJSTemplates(src)
		if err != nil {
			return "", err
		}
		src = converted
	}

	var out []string
	skipDepth := -1
	depth := 0
	inClass := 0
	switchDepth := -1
	armOpen := false
	armHasBody := false
	armVals := ""
	classDepth := 0
	for idx, raw := range strings.Split(src, "\n") {
		lineNo := idx + 1
		content := strings.TrimSpace(raw)
		if content == "" || strings.HasPrefix(content, "//") {
			continue
		}
		if strings.HasPrefix(content, "import ") || strings.HasPrefix(content, "export ") {
			// 💡 型のみの import/export は落とす
			if strings.HasPrefix(content, "import type ") || strings.HasPrefix(content, "export type ") {
				continue
			}
			return "", fmt.Errorf("javascript逆変換: %d行目: %s は未対応です（UniLangにモジュール機構がありません）", lineNo, content)
		}
		if strings.Contains(content, "require(") {
			return "", fmt.Errorf("javascript逆変換: %d行目: require は未対応です（UniLangにモジュール機構がありません）: %s", lineNo, content)
		}
		if strings.HasPrefix(content, "do {") {
			return "", fmt.Errorf("javascript逆変換: %d行目: do-while は未対応です", lineNo)
		}
		indent := raw[:len(raw)-len(strings.TrimLeft(raw, " \t"))]
		if skipDepth >= 0 {
			depth += strings.Count(content, "{") - strings.Count(content, "}")
			if depth <= skipDepth {
				skipDepth = -1
			}
			continue
		}
		if m := regexp.MustCompile(`^(?:async\s+)?function\s+(uni_str|uniCheckType|uniTypeParts|uniActualType|uniTypeNameCompatible)\s*\(`).FindStringSubmatch(content); m != nil {
			skipDepth = depth
			depth += strings.Count(content, "{") - strings.Count(content, "}")
			if depth <= skipDepth {
				skipDepth = -1
			}
			continue
		}
		depth += strings.Count(content, "{") - strings.Count(content, "}")
		s := content
		// 💡 spread push を戻す
		if m := regexp.MustCompile(`^(.+?)\s*=\s*\(\[\.\.\.\(([^()]+)\),\s*(.+)\]\);?$`).FindStringSubmatch(s); m != nil {
			s = m[1] + " = push(" + m[2] + ", " + m[3] + ")"
		}
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bconsole\.log\(`), "print(")
		s = replaceOutsideStrings(s, regexp.MustCompile(`\buni_str\(`), "str(")
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bString\(`), "str(")
		s = convertJSMathTrunc(s)
		s = replaceOutsideStrings(s, regexp.MustCompile(`\((\w+)\)\.length\b`), "len($1)")
		s = replaceOutsideStrings(s, regexp.MustCompile(`(\w+)\.length\b`), "len($1)")
		s = replaceOutsideStrings(s, regexp.MustCompile(`===`), "==")
		s = replaceOutsideStrings(s, regexp.MustCompile(`!==`), "!=")
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bnew\s+(\w+)\(`), "$1(")
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bsuper\(`), "super.init(")
		// 💡 宣言・関数
		s = regexp.MustCompile(`^(?:let|const|var)\s+`).ReplaceAllString(s, "let ")
		s = regexp.MustCompile(`^async\s+function\s+`).ReplaceAllString(s, "async fn ")
		s = regexp.MustCompile(`^function\s+`).ReplaceAllString(s, "fn ")
		// 💡 for-of
		if m := regexp.MustCompile(`^for\s*\(\s*(?:let|const|var)\s+(\w+)\s+of\s+(.+)\)\s*\{(.*)$`).FindStringSubmatch(s); m != nil {
			iter := strings.TrimSpace(m[2])
			if am := regexp.MustCompile(`^Array\.from\(\{length:\s*(.+)\},\s*\(_.*,\s*\w+\)\s*=>\s*\w+\)$`).FindStringSubmatch(iter); am != nil {
				iter = "range(" + strings.TrimSpace(am[1]) + ")"
			}
			s = "for " + m[1] + " in " + iter + " {" + m[3]
		}
		// 💡 catch (e) → catch e
		s = regexp.MustCompile(`catch\s*\(\s*(\w+)\s*\)`).ReplaceAllString(s, "catch $1")
		// 💡 クラス内フィールド宣言 name = value;
		if inClass > 0 && classDepth == 1 {
			if m := regexp.MustCompile(`^(static\s+)?(#?\w+)\s*=\s*(.+);$`).FindStringSubmatch(content); m != nil {
				prefix := "let "
				if m[1] != "" {
					prefix = "static let "
				}
				name := m[2]
				if strings.HasPrefix(name, "#") {
					prefix = "private " + prefix
					name = name[1:]
				}
				val := strings.TrimSpace(m[3])
				if val == "null" || val == "undefined" {
					if m[1] != "" {
						out = append(out, indent+prefix+name+" = null")
					} else {
						out = append(out, indent+prefix+name)
					}
				} else {
					out = append(out, indent+prefix+name+" = "+val)
				}
				continue
			}
			if m := regexp.MustCompile(`^(static\s+)?(#?\w+);$`).FindStringSubmatch(content); m != nil {
				prefix := "let "
				if m[1] != "" {
					prefix = "static let "
				}
				name := m[2]
				if strings.HasPrefix(name, "#") {
					prefix = "private " + prefix
					name = name[1:]
				}
				if m[1] != "" {
					out = append(out, indent+prefix+name+" = null")
				} else {
					out = append(out, indent+prefix+name)
				}
				continue
			}
		}
		// 💡 クラス内メソッド
		if inClass > 0 {
			if m := regexp.MustCompile(`^(static\s+)?(async\s+)?(?:get\s+|set\s+)?(#?\w+)\s*\(([^)]*)\)\s*\{(.*)\}$`).FindStringSubmatch(s); m != nil && strings.TrimSpace(m[5]) != "" {
				name := m[3]
				if name == "constructor" {
					name = "init"
				}
				prefix := "fn "
				if m[2] != "" {
					prefix = "async fn "
				}
				if m[1] != "" {
					prefix = "static " + prefix
				}
				if strings.HasPrefix(name, "#") {
					prefix = "private " + prefix
					name = name[1:]
				}
				body := strings.TrimSpace(strings.TrimSuffix(strings.TrimSpace(m[5]), ";"))
				s = prefix + name + "(" + m[4] + ") { " + body + " }"
			} else if m := regexp.MustCompile(`^(static\s+)?(async\s+)?(?:get\s+|set\s+)?(#?\w+)\s*\(([^)]*)\)\s*\{$`).FindStringSubmatch(s); m != nil {
				name := m[3]
				if name == "constructor" {
					name = "init"
				}
				prefix := "fn "
				if m[2] != "" {
					prefix = "async fn "
				}
				if m[1] != "" {
					prefix = "static " + prefix
				}
				if strings.HasPrefix(name, "#") {
					prefix = "private " + prefix
					name = name[1:]
				}
				s = prefix + name + "(" + m[4] + ") {"
			}
		}
		// 💡 this.#field → this.field
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bthis\.#(\w+)`), "this.$1")
		// 💡 map/filter 代入をループへ展開する
		if m := regexp.MustCompile(`^(?:let|const|var)\s+(\w+)\s*=\s*(.+?)\.(map|filter)\s*\(\s*(?:\((\w+)\)|(\w+))\s*=>\s*(.+)\)\s*;?$`).FindStringSubmatch(content); m != nil {
			param := m[4]
			if param == "" {
				param = m[5]
			}
			body := strings.TrimSuffix(strings.TrimSpace(m[6]), ";")
			recv := strings.TrimSpace(m[2])
			// 💡 レシーバ側の簡易変換
			recv = replaceOutsideStrings(recv, regexp.MustCompile(`\bString\(`), "str(")
			out = append(out, indent+"let "+m[1]+" = []")
			out = append(out, indent+"for "+param+" in "+recv+" {")
			if m[3] == "map" {
				out = append(out, indent+"    "+m[1]+" = push("+m[1]+", "+body+")")
			} else {
				out = append(out, indent+"    if "+body+" {")
				out = append(out, indent+"        "+m[1]+" = push("+m[1]+", "+param+")")
				out = append(out, indent+"    }")
			}
			out = append(out, indent+"}")
			continue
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
		// 💡 switch/case/default（fallthrough は複数値 case へ寄せる）
		if m := regexp.MustCompile(`^switch\s*\((.+)\)\s*\{$`).FindStringSubmatch(s); m != nil {
			switchDepth = 0
			armOpen = false
			armHasBody = false
			s = "switch " + m[1] + " {"
		} else if switchDepth >= 0 {
			if m := regexp.MustCompile(`^case\s+(.+):$`).FindStringSubmatch(s); m != nil {
				if armOpen && !armHasBody && armVals != "" {
					// 💡 空の fallthrough arm を統合する
					armVals = armVals + ", " + strings.TrimSpace(m[1])
					out[len(out)-1] = indent + "case " + armVals + " {"
					continue
				}
				if armOpen {
					out = append(out, indent+"}")
				}
				armVals = strings.TrimSpace(m[1])
				s = "case " + armVals + " {"
				armOpen = true
				armHasBody = false
			} else if s == "default:" {
				if armOpen {
					out = append(out, indent+"}")
				}
				armVals = ""
				s = "default {"
				armOpen = true
				armHasBody = false
			} else if s == "}" && switchDepth == 0 {
				if armOpen {
					out = append(out, indent+"}")
					armOpen = false
				}
				switchDepth = -1
			} else if (s == "break;" || s == "break") && switchDepth == 0 && armOpen {
				// 💡 switch を抜けるだけの break は落とす
				continue
			} else {
				if armOpen {
					armHasBody = true
				}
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
	// 💡 クラス外の静的フィールド代入をグローバル変数へ寄せる
	staticAssign := regexp.MustCompile(`^([A-Z]\w*)\.(\w+) = (.+)$`)
	var statics [][2]string
	for i, line := range out {
		if m := staticAssign.FindStringSubmatch(line); m != nil {
			statics = append(statics, [2]string{m[1], m[2]})
			out[i] = "let " + m[1] + "_" + m[2] + " = " + m[3]
		}
	}
	for _, st := range statics {
		for i, line := range out {
			out[i] = replaceOutsideStrings(line, regexp.MustCompile(`\b`+st[0]+`\.`+st[1]+`\b`), st[0]+"_"+st[1])
		}
	}
	return strings.Join(out, "\n") + "\n", nil
}

// 📌 Go 部分集合

// 💡 convertGoCompositeLiterals は []any{...} / map[string]any{...} を UniLang リテラルへ戻す
func convertGoCompositeLiterals(s string) string {
	var out strings.Builder
	for i := 0; i < len(s); {
		if s[i] == '"' || s[i] == '\'' || s[i] == '`' {
			q := s[i]
			j := i + 1
			for j < len(s) && s[j] != q {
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
		if strings.HasPrefix(s[i:], "[]any{") || strings.HasPrefix(s[i:], "map[string]any{") {
			isList := strings.HasPrefix(s[i:], "[]any{")
			open := i + len("[]any")
			if !isList {
				open = i + len("map[string]any")
			}
			depth := 0
			end := -1
			for j := open; j < len(s); j++ {
				if s[j] == '"' || s[j] == '\'' || s[j] == '`' {
					q := s[j]
					j++
					for j < len(s) && s[j] != q {
						if s[j] == '\\' {
							j++
						}
						j++
					}
					continue
				}
				if s[j] == '{' {
					depth++
				}
				if s[j] == '}' {
					depth--
					if depth == 0 {
						end = j
						break
					}
				}
			}
			if end < 0 {
				out.WriteString(s[i:])
				break
			}
			inner := convertGoCompositeLiterals(s[open+1 : end])
			if isList {
				out.WriteString("[" + inner + "]")
			} else {
				out.WriteString("{" + inner + "}")
			}
			i = end + 1
			continue
		}
		out.WriteByte(s[i])
		i++
	}
	return out.String()
}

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
			// 💡 fmt 以外の import は、使用されていれば明示エラー
			if m := regexp.MustCompile(`^import\s+(?:(\w+)\s+)?"([\w./]+)"`).FindStringSubmatch(content); m != nil {
				pkg := m[1]
				if pkg == "" {
					parts := strings.Split(m[2], "/")
					pkg = parts[len(parts)-1]
				}
				if pkg != "fmt" && regexp.MustCompile(`\b`+regexp.QuoteMeta(pkg)+`\.`).MatchString(src) {
					return "", fmt.Errorf("go逆変換: %d行目: import %q は未対応です（UniLangにモジュール機構がなく、%s に対応する組み込みもありません）", lineNo, m[2], pkg)
				}
			}
			continue
		}
		for _, u := range []string{"go ", "defer ", "select", "chan "} {
			if strings.HasPrefix(content, u) {
				return "", fmt.Errorf("go逆変換: %d行目: %q は未対応です（UniLangに goroutine/channel 相当の並行実行機構がありません）", lineNo, strings.TrimSpace(u))
			}
		}
		if strings.Contains(content, "make(chan") || strings.Contains(content, "<-") {
			return "", fmt.Errorf("go逆変換: %d行目: channel は未対応です（UniLangに goroutine/channel 相当の並行実行機構がありません）: %s", lineNo, content)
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
		s = convertGoCompositeLiterals(s)
		// 💡 型付き nil 変換と型アサーションは UniLang に対応物がないため外す
		s = replaceOutsideStrings(s, regexp.MustCompile(`\bmap\[string\]any\(null\)`), "null")
		s = replaceOutsideStrings(s, regexp.MustCompile(`\[\]any\(null\)`), "null")
		s = replaceOutsideStrings(s, regexp.MustCompile(`\.\((?:map\[string\]any|\[\]any|float64|string|bool|int|any)\)`), "")
		// 💡 関数宣言（型を落とす）
		if m := regexp.MustCompile(`^(async\s+)?func\s+(\w+)(?:\[[^\]]*\])?\s*\(([^)]*)\)\s*(?:[\w\[\]<>., ]+?\s*)?\{$`).FindStringSubmatch(s); m != nil {
			var params []string
			if strings.TrimSpace(m[3]) != "" {
				for _, p := range strings.Split(m[3], ",") {
					fields := strings.Fields(strings.TrimSpace(p))
					if len(fields) > 0 {
						params = append(params, fields[0])
						declared[fields[0]] = true
					}
				}
			}
			prefix := "fn "
			if m[1] != "" {
				prefix = "async fn "
			}
			s = prefix + m[2] + "(" + strings.Join(params, ", ") + ") {"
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
		// 💡 var 宣言（初期化子なし）
		if m := regexp.MustCompile(`^var\s+(\w+)(?:\s+[\w\[\]<>., ]+)?$`).FindStringSubmatch(s); m != nil && !strings.Contains(s, "=") {
			declared[m[1]] = true
			out = append(out, indent+"let "+m[1]+" = null")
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

// 💡 rewriteGoHelperCalls は生成Goヘルパー呼び出しを UniLang 式へ戻す
type goRevCtx struct {
	dispatch map[string]string
	varClass map[string]string
	curClass string
}

func rewriteGoHelperCalls(s string) string {
	return rewriteGoHelperCallsCtx(s, &goRevCtx{dispatch: map[string]string{}, varClass: map[string]string{}})
}

func rewriteGoHelperCallsCtx(s string, ctx *goRevCtx) string {
	ops := map[string]string{
		"uniAdd": "+", "uniSub": "-", "uniMul": "*", "uniDiv": "/", "uniMod": "%",
		"uniEq": "==", "uniNe": "!=", "uniLt": "<", "uniLe": "<=", "uniGt": ">", "uniGe": ">=",
		"uniAnd": "&&", "uniOr": "||",
	}
	var out strings.Builder
	for i := 0; i < len(s); {
		if s[i] == '"' || s[i] == '\'' || s[i] == '`' {
			q := s[i]
			j := i + 1
			for j < len(s) && s[j] != q {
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
		matched := false
		for _, name := range []string{"uniCheckType", "uniAwait", "uniSetIndex", "uniCallMember", "uniCallMethod", "uniTruthy", "uniIndex", "uniPrint", "uniList", "uniRange", "uniPush", "uniNeg", "uniLen", "uniStr", "uniInt", "uniNot", "uniAdd", "uniSub", "uniMul", "uniDiv", "uniMod", "uniEq", "uniNe", "uniLt", "uniLe", "uniGt", "uniGe", "uniAnd", "uniOr", "append"} {
			if !strings.HasPrefix(s[i:], name+"(") {
				continue
			}
			if i > 0 && (s[i-1] == '_' || ('a' <= s[i-1] && s[i-1] <= 'z') || ('A' <= s[i-1] && s[i-1] <= 'Z') || ('0' <= s[i-1] && s[i-1] <= '9')) {
				continue
			}
			open := i + len(name)
			depth := 0
			end := -1
			for j := open; j < len(s); j++ {
				if s[j] == '"' || s[j] == '\'' || s[j] == '`' {
					q := s[j]
					j++
					for j < len(s) && s[j] != q {
						if s[j] == '\\' {
							j++
						}
						j++
					}
					continue
				}
				if s[j] == '(' || s[j] == '[' || s[j] == '{' {
					depth++
				}
				if s[j] == ')' || s[j] == ']' || s[j] == '}' {
					depth--
					if depth == 0 {
						end = j
						break
					}
				}
			}
			if end < 0 {
				continue
			}
			inner := s[open+1 : end]
			var args []string
			if strings.TrimSpace(inner) != "" {
				for _, a := range splitTop(inner, ',') {
					args = append(args, rewriteGoHelperCallsCtx(strings.TrimSpace(a), ctx))
				}
			}
			switch {
			case ops[name] != "" && len(args) == 2:
				out.WriteString("(" + args[0] + " " + ops[name] + " " + args[1] + ")")
			case name == "uniAwait" && len(args) == 1:
				out.WriteString("(await " + args[0] + ")")
			case name == "uniCheckType" && len(args) >= 1:
				// 💡 lowering 先のクラス型検査は辞書表現では通らないため外す
				stripped := false
				if len(args) >= 2 {
					want := strings.Trim(strings.TrimSpace(args[1]), "\"")
					base := want
					if i := strings.Index(base, "<"); i >= 0 {
						base = base[:i]
					}
					switch base {
					case "", "unknown", "any", "int", "float", "string", "bool", "null", "void", "list", "dict":
					default:
						for key := range ctx.dispatch {
							if strings.HasPrefix(key, base+".") {
								stripped = true
							}
						}
					}
				}
				if stripped {
					out.WriteString(args[0])
				} else {
					out.WriteString("uniCheckType(" + strings.Join(args, ", ") + ")")
				}
			case (name == "uniCallMethod" || name == "uniCallMember") && len(args) >= 2:
				obj := strings.TrimSpace(args[0])
				method := strings.Trim(strings.TrimSpace(args[1]), "\"")
				rest := args[2:]
				if name == "uniCallMember" && len(rest) == 1 {
					a := strings.TrimSpace(rest[0])
					a = strings.TrimPrefix(a, "[]any")
					if strings.HasPrefix(a, "{") && strings.HasSuffix(a, "}") {
						inner := strings.TrimSpace(a[1 : len(a)-1])
						if inner == "" {
							rest = nil
						} else {
							rest = splitTop(inner, ',')
						}
					} else if strings.HasPrefix(a, "[") && strings.HasSuffix(a, "]") {
						inner := strings.TrimSpace(a[1 : len(a)-1])
						if inner == "" {
							rest = nil
						} else {
							rest = splitTop(inner, ',')
						}
					}
				}
				fnName := ""
				if m := regexp.MustCompile(`^([A-Z]\w*)\s*\(`).FindStringSubmatch(obj); m != nil {
					fnName = ctx.dispatch[m[1]+"."+method]
				}
				if fnName == "" {
					if cls, ok := ctx.varClass[obj]; ok {
						fnName = ctx.dispatch[cls+"."+method]
					}
				}
				if fnName == "" && (obj == "_this" || obj == "this" || obj == "__uniObj") && ctx.curClass != "" {
					fnName = ctx.dispatch[ctx.curClass+"."+method]
				}
				if fnName == "" {
					// 💡 一意な候補があれば使う
					var cands []string
					for key, fn := range ctx.dispatch {
						if strings.HasSuffix(key, "."+method) {
							cands = append(cands, fn)
						}
					}
					if len(cands) == 1 {
						fnName = cands[0]
					}
				}
				if fnName != "" {
					all := append([]string{obj}, rest...)
					out.WriteString(fnName + "(" + strings.Join(all, ", ") + ")")
				} else if obj == "__uniObj" {
					out.WriteString(obj + "." + method + "(" + strings.Join(rest, ", ") + ")")
				} else {
					out.WriteString("uniCallMember(" + obj + ", \"" + method + "\", []any{" + strings.Join(rest, ", ") + "})")
				}
			case name == "uniNeg" && len(args) == 1:
				out.WriteString("(-" + args[0] + ")")
			case name == "uniRange" && len(args) == 1:
				out.WriteString("range(" + args[0] + ")")
			case name == "uniPush" && len(args) == 2:
				out.WriteString("push(" + args[0] + ", " + args[1] + ")")
			case name == "uniTruthy" && len(args) == 1:
				out.WriteString(args[0])
			case name == "uniNot" && len(args) == 1:
				out.WriteString("(!" + args[0] + ")")
			case name == "uniIndex" && len(args) == 2:
				out.WriteString(args[0] + "[" + args[1] + "]")
			case name == "uniSetIndex" && len(args) == 3:
				out.WriteString(args[0] + "[" + args[1] + "] = " + args[2])
			case name == "uniLen" && len(args) == 1:
				out.WriteString("len(" + args[0] + ")")
			case name == "uniPrint":
				out.WriteString("print(" + strings.Join(args, ", ") + ")")
			case name == "uniStr" && len(args) == 1:
				out.WriteString("str(" + args[0] + ")")
			case name == "uniInt" && len(args) == 1:
				out.WriteString("int(" + args[0] + ")")
			case name == "uniList" && len(args) == 1:
				out.WriteString(args[0])
			case name == "append" && len(args) == 2:
				out.WriteString("push(" + args[0] + ", " + args[1] + ")")
			default:
				out.WriteString(name + "(" + strings.Join(args, ", ") + ")")
			}
			i = end + 1
			matched = true
			break
		}
		if matched {
			continue
		}
		out.WriteByte(s[i])
		i++
	}
	return out.String()
}

func goPrescanGenerated(src string) string {
	for i := 0; i < 4; i++ {
		next := goPrescanGeneratedOnce(src)
		if next == src {
			break
		}
		src = next
	}
	return src
}

func goPrescanGeneratedOnce(src string) string {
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
			dispatch[m[1]+"."+m[2]] = m[1] + "_" + m[2]
		}
	}
	// 💡 変数のクラスと静的変数の初期化子を集める
	varClass := map[string]string{}
	declNullLine := map[string]int{}
	for i, t := range trimmed {
		if m := regexp.MustCompile(`^(?:var\s+)?(\w+)(?:\s+[\w\[\]<>., ]+?)?\s*(?::=|=)\s*(?:uniCheckType\()?([A-Z]\w*)\s*\(`).FindStringSubmatch(t); m != nil {
			varClass[m[1]] = m[2]
		}
		if m := regexp.MustCompile(`^var\s+(\w+)(?:\s+[\w\[\]<>., ]+)?$`).FindStringSubmatch(t); m != nil && !strings.Contains(t, "=") {
			declNullLine[m[1]] = i
		}
	}
	// 💡 var X any + main 内 X = リテラル を初期化子へ寄せる
	{
		depth := 0
		inMain := false
		mainDepth := -1
		literal := regexp.MustCompile(`^(-?\d+(?:\.\d+)?|"(?:[^"\\]|\\.)*"|true|false|nil)$`)
		for i, t := range trimmed {
			if regexp.MustCompile(`^func\s+main\s*\(\s*\)\s*\{$`).MatchString(t) {
				inMain = true
				mainDepth = depth
			}
			if inMain && depth == mainDepth+1 {
				if m := regexp.MustCompile(`^(\w+)\s*=\s*(.+)$`).FindStringSubmatch(t); m != nil {
					if declIdx, ok := declNullLine[m[1]]; ok && literal.MatchString(strings.TrimSpace(m[2])) {
						rewrite[declIdx] = strings.TrimSpace(lines[declIdx]) + " = " + strings.TrimSpace(m[2])
						skip[i] = true
						delete(declNullLine, m[1])
					}
				}
			}
			depth += strings.Count(t, "{") - strings.Count(t, "}")
			if inMain && depth <= mainDepth {
				inMain = false
			}
		}
	}
	for i, t := range trimmed {
		if skip[i] {
			continue
		}
		if m := regexp.MustCompile(`^func\s+(\w+)(\[[^\]]*\])?\s*\((.*)\)\s+chan any\s*\{$`).FindStringSubmatch(t); m != nil {
			end := blockEnd(i)
			if end > i+4 && strings.Contains(trimmed[i+1], "make(chan any") && strings.HasPrefix(trimmed[i+2], "go func()") {
				rewrite[i] = "async func " + m[1] + m[2] + "(" + m[3] + ") {"
				skip[i+1] = true
				skip[i+2] = true
				skip[end-2] = true
				skip[end-1] = true
				continue
			}
		}
		if m := regexp.MustCompile(`^func\s+(uni\w+)\s*\(`).FindStringSubmatch(t); m != nil {
			switch m[1] {
			case "uniCallValue", "uniCallMember", "uniDisplayValue", "uniLenValue", "uniCallValueTyped", "uniSubstType":
				continue
			}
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
					droppedRecover := false
					for idx, l := range seg {
						lt := strings.TrimSpace(l)
						if m := regexp.MustCompile(`^var\s+(\w+)\s+any\s*=\s*_r`).FindStringSubmatch(lt); m != nil {
							if catchVar == "_e" {
								catchVar = m[1]
								continue
							}
						}
						if strings.HasPrefix(lt, "if _r :=") && !droppedRecover {
							droppedRecover = true
							continue
						}
						if (lt == "}" && idx == len(seg)-1) || lt == "_ = "+catchVar {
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
	curClass := ""
	for i, l := range lines {
		if skip[i] {
			continue
		}
		if m := regexp.MustCompile(`^func\s+(\w+)\s*\(`).FindStringSubmatch(trimmed[i]); m != nil {
			curClass = ""
			if j := strings.Index(m[1], "_"); j > 0 {
				if _, ok := dispatch[m[1][:j]+"."+m[1][j+1:]]; ok {
					curClass = m[1][:j]
				}
			}
		}
		if r, ok := rewrite[i]; ok {
			l = r
		}
		if !regexp.MustCompile(`^func\s+uni\w+\s*\(`).MatchString(trimmed[i]) {
			l = rewriteGoHelperCallsCtx(l, &goRevCtx{dispatch: dispatch, varClass: varClass, curClass: curClass})
		}
		// 💡 生成ヘルパー呼び出しの書き戻し（行単位・単純形）
		for {
			prev := l
			l = regexp.MustCompile(`uniCallMethod\((\w+),\s*"(\w+)"\)`).ReplaceAllStringFunc(l, func(m string) string {
				mm := regexp.MustCompile(`uniCallMethod\((\w+),\s*"(\w+)"\)`).FindStringSubmatch(m)
				if cls, ok := varClass[mm[1]]; ok {
					if fn, ok := dispatch[cls+"."+mm[2]]; ok {
						return fn + "(" + mm[1] + ")"
					}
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
