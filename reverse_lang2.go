// 📌 各言語→UniLang 逆変換（第四段階: TypeScript/Ruby/PHP/Rust/Java/C#/Kotlin/Swift/C/C++）
//
// 対応範囲は UniLang コア（変数・制御・関数・クラス・例外・print相当・
// 真偽/null・複合代入）に収まる部分集合のみ。範囲外の構文は明示エラーで
// 停止し、黙って意味を変えない。変換結果は fromLanguage 側で UniLang と
// して再パースして検証する。
//
// 生成コード（generate 出力）の逆変換も対象にする。TypeScript/Ruby/PHP
// 生成物は通常の部分集合として読める。Rust/Java/C#/Kotlin/Swift/C/C++
// 生成物はランタイム前置部（ヘルパー関数群）を検出して読み飛ばし、
// ヘルパー呼び出し（add/printv/uniPrint/V::Num 等）を UniLang の演算・
// 組み込みへ戻す。クラスは lowering 済み関数（Point/Point_sum）と
// ディスパッチ表からメソッド呼び出しを復元する。
package main

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"
)

// 📌 共通ヘルパー

// 💡 revLines はソースを行に分け、ブロックコメントを空白へ置換する
func revLines(src string, ruby bool) []string {
	src = strings.ReplaceAll(src, "\r\n", "\n")
	lines := strings.Split(src, "\n")
	inBlock := false
	inRubyBlock := false
	for i, line := range lines {
		if ruby {
			if strings.HasPrefix(strings.TrimSpace(line), "=begin") {
				inRubyBlock = true
			}
			if inRubyBlock {
				lines[i] = ""
				if strings.HasPrefix(strings.TrimSpace(line), "=end") {
					inRubyBlock = false
				}
				continue
			}
		}
		var sb strings.Builder
		j := 0
		for j < len(line) {
			if inBlock {
				if j+1 < len(line) && line[j] == '*' && line[j+1] == '/' {
					inBlock = false
					j += 2
				} else {
					j++
				}
				continue
			}
			c := line[j]
			if c == '"' || c == '\'' || c == '`' {
				k := j + 1
				for k < len(line) && line[k] != c {
					if line[k] == '\\' {
						k++
					}
					k++
				}
				if k < len(line) {
					k++
				}
				sb.WriteString(line[j:k])
				j = k
				continue
			}
			if c == '/' && j+1 < len(line) && line[j+1] == '*' {
				inBlock = true
				j += 2
				continue
			}
			sb.WriteByte(c)
			j++
		}
		lines[i] = sb.String()
	}
	return lines
}

// 💡 stripLineComment は行コメント（// または #）を文字列外で取り除く
func stripLineComment(s string, markers ...string) string {
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' || c == '`' {
			i++
			for i < len(s) && s[i] != c {
				if s[i] == '\\' {
					i++
				}
				i++
			}
			continue
		}
		for _, m := range markers {
			if strings.HasPrefix(s[i:], m) {
				return strings.TrimRight(s[:i], " \t")
			}
		}
	}
	return s
}

// 💡 braceDelta は文字列外の { } の差分を返す
func braceDelta(s string) int {
	d := 0
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' || c == '`' {
			i++
			for i < len(s) && s[i] != c {
				if s[i] == '\\' {
					i++
				}
				i++
			}
			continue
		}
		if c == '{' {
			d++
		}
		if c == '}' {
			d--
		}
	}
	return d
}

// 💡 splitTop は括弧・文字列を考慮して区切り文字で分ける
func splitTop(s string, sep byte) []string {
	var parts []string
	depth := 0
	start := 0
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' || c == '`' {
			i++
			for i < len(s) && s[i] != c {
				if s[i] == '\\' {
					i++
				}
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
			if c == sep && depth == 0 {
				parts = append(parts, strings.TrimSpace(s[start:i]))
				start = i + 1
			}
		}
	}
	parts = append(parts, strings.TrimSpace(s[start:]))
	return parts
}

// 💡 matchingClose は s[open] の開き括弧に対応する閉じ括弧の位置を返す
func matchingClose(s string, open int) int {
	pairs := map[byte]byte{'(': ')', '[': ']', '{': '}'}
	closeCh, ok := pairs[s[open]]
	if !ok {
		return -1
	}
	depth := 0
	for i := open; i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' || c == '`' {
			i++
			for i < len(s) && s[i] != c {
				if s[i] == '\\' {
					i++
				}
				i++
			}
			continue
		}
		if c == s[open] {
			depth++
		}
		if c == closeCh {
			depth--
			if depth == 0 {
				return i
			}
		}
	}
	return -1
}

// 💡 unwrapOuter は全体を包む括弧を外す
func unwrapOuter(s string) string {
	s = strings.TrimSpace(s)
	for len(s) >= 2 && s[0] == '(' && matchingClose(s, 0) == len(s)-1 {
		s = strings.TrimSpace(s[1 : len(s)-1])
	}
	return s
}

func stripSemi(s string) string {
	return strings.TrimSpace(strings.TrimSuffix(strings.TrimSpace(s), ";"))
}

var identRe = regexp.MustCompile(`^[A-Za-z_]\w*$`)

// 💡 replaceOutside は文字列リテラル外だけ正規表現置換する（バッククォート含む）
func replaceOutside(s string, re *regexp.Regexp, repl string) string {
	var out strings.Builder
	i := 0
	for i < len(s) {
		if s[i] == '"' || s[i] == '\'' || s[i] == '`' {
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
		for j < len(s) && s[j] != '"' && s[j] != '\'' && s[j] != '`' {
			j++
		}
		out.WriteString(re.ReplaceAllString(s[i:j], repl))
		i = j
	}
	return out.String()
}

// 💡 containsOutside は文字列外に部分文字列があるか調べる
func containsOutside(s, sub string) bool {
	for i := 0; i < len(s); i++ {
		if s[i] == '"' || s[i] == '\'' || s[i] == '`' {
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
		if strings.HasPrefix(s[i:], sub) {
			return true
		}
	}
	return false
}

// 📌 文字列補間の変換

// 💡 convertInterpolation は各言語の文字列補間を連結式へ変換する
func (c *revCtx) convertInterpolation(s string) (string, error) {
	var out strings.Builder
	i := 0
	for i < len(s) {
		// 💡 C# の $"..." と TypeScript のテンプレートリテラル
		isDollar := s[i] == '$' && i+1 < len(s) && s[i+1] == '"'
		if s[i] == '`' || isDollar {
			quote := byte('`')
			start := i
			if isDollar {
				quote = '"'
				i++
			}
			j := i + 1
			var parts []string
			litStart := j
			for j < len(s) && s[j] != quote {
				if s[j] == '\\' {
					j += 2
					continue
				}
				if s[j] == '$' && j+1 < len(s) && s[j+1] == '{' {
					if j > litStart {
						parts = append(parts, strconv.Quote(s[litStart:j]))
					}
					end := matchingClose(s, j+1)
					if end < 0 {
						return "", fmt.Errorf("文字列補間が閉じていません")
					}
					parts = append(parts, "str("+s[j+2:end]+")")
					j = end + 1
					litStart = j
					continue
				}
				if isDollar && s[j] == '{' {
					if j+1 < len(s) && s[j+1] == '{' {
						j += 2
						continue
					}
					if j > litStart {
						parts = append(parts, strconv.Quote(s[litStart:j]))
					}
					end := matchingClose(s, j)
					if end < 0 {
						return "", fmt.Errorf("文字列補間が閉じていません")
					}
					inner := s[j+1 : end]
					if k := strings.IndexAny(inner, ":,"); k >= 0 {
						return "", fmt.Errorf("書式指定付き文字列補間は未対応です")
					}
					parts = append(parts, "str("+inner+")")
					j = end + 1
					litStart = j
					continue
				}
				j++
			}
			if j >= len(s) {
				return "", fmt.Errorf("文字列が閉じていません")
			}
			if len(parts) == 0 {
				out.WriteString(strconv.Quote(s[i+1 : j]))
			} else {
				if j > litStart {
					parts = append(parts, strconv.Quote(s[litStart:j]))
				}
				out.WriteString("(" + strings.Join(parts, " + ") + ")")
			}
			_ = start
			i = j + 1
			continue
		}
		if s[i] == '"' {
			j := i + 1
			var parts []string
			litStart := j
			flush := func(upto int) {
				if upto > litStart {
					parts = append(parts, strconv.Quote(unescapeBasic(s[litStart:upto])))
				}
			}
			for j < len(s) && s[j] != '"' {
				if s[j] == '\\' {
					// 💡 Swift の \(expr) 補間
					if c.lang == "swift" && j+1 < len(s) && s[j+1] == '(' {
						flush(j)
						end := matchingClose(s, j+1)
						if end < 0 {
							return "", fmt.Errorf("文字列補間が閉じていません")
						}
						parts = append(parts, "str("+s[j+2:end]+")")
						j = end + 1
						litStart = j
						continue
					}
					j += 2
					continue
				}
				// 💡 Ruby の #{expr} / PHP の {$expr}
				if (c.lang == "ruby" && s[j] == '#' && j+1 < len(s) && s[j+1] == '{') ||
					(c.lang == "php" && s[j] == '{' && j+1 < len(s) && s[j+1] == '$') {
					flush(j)
					open := j + 1
					if c.lang == "php" {
						open = j
					}
					end := matchingClose(s, open)
					if end < 0 {
						return "", fmt.Errorf("文字列補間が閉じていません")
					}
					parts = append(parts, "str("+s[open+1:end]+")")
					j = end + 1
					litStart = j
					continue
				}
				// 💡 Kotlin/PHP の $name / ${expr}
				if (c.lang == "kotlin" || c.lang == "php") && s[j] == '$' && j+1 < len(s) {
					if s[j+1] == '{' {
						flush(j)
						end := matchingClose(s, j+1)
						if end < 0 {
							return "", fmt.Errorf("文字列補間が閉じていません")
						}
						parts = append(parts, "str("+s[j+2:end]+")")
						j = end + 1
						litStart = j
						continue
					}
					if isIdentStart(s[j+1]) {
						flush(j)
						k := j + 1
						for k < len(s) && (isIdentStart(s[k]) || (s[k] >= '0' && s[k] <= '9')) {
							k++
						}
						parts = append(parts, "str("+s[j+1:k]+")")
						j = k
						litStart = j
						continue
					}
				}
				j++
			}
			if j >= len(s) {
				out.WriteString(s[i:])
				break
			}
			if len(parts) == 0 {
				out.WriteString(s[i : j+1])
			} else {
				flush(j)
				out.WriteString("(" + strings.Join(parts, " + ") + ")")
			}
			i = j + 1
			continue
		}
		if s[i] == '\'' {
			j := i + 1
			for j < len(s) && s[j] != '\'' {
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
	return out.String(), nil
}

func isIdentStart(b byte) bool {
	return b == '_' || (b >= 'A' && b <= 'Z') || (b >= 'a' && b <= 'z') || b >= 0x80
}

// 💡 unescapeBasic は補間分割時にリテラル部分のエスケープを戻す
func unescapeBasic(s string) string {
	r := strings.NewReplacer(`\n`, "\n", `\t`, "\t", `\"`, `"`, `\\`, `\`, `\$`, "$")
	return r.Replace(s)
}

// 📌 呼び出しの書き換え

// 💡 callHandler は呼び出し名と引数（変換済み）から置換文字列を返す
type callHandler func(name string, args []string) (string, bool, error)

// 💡 rewriteCalls は文字列外の関数呼び出しを内側から書き換える
func (c *revCtx) rewriteCalls(s string, handler callHandler) (string, error) {
	var out strings.Builder
	i := 0
	for i < len(s) {
		ch := s[i]
		if ch == '"' || ch == '\'' || ch == '`' {
			j := i + 1
			for j < len(s) && s[j] != ch {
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
		if isIdentStart(ch) {
			j := i
			for j < len(s) && (isIdentStart(s[j]) || (s[j] >= '0' && s[j] <= '9')) {
				j++
			}
			// 💡 a.b.c / a::b::c 形式の修飾名を取り込む
			for {
				if j+1 < len(s) && s[j] == ':' && s[j+1] == ':' && isIdentStart(s[j+2]) {
					j += 2
					for j < len(s) && (isIdentStart(s[j]) || (s[j] >= '0' && s[j] <= '9')) {
						j++
					}
					continue
				}
				if j+1 < len(s) && s[j] == '.' && isIdentStart(s[j+1]) {
					// 💡 メソッド呼び出しは後段で扱うため、既知の修飾名だけ取り込む
					rest := s[j+1:]
					known := false
					for _, p := range []string{"out.println", "out.print", "Console.WriteLine", "Console.Write", "WriteLine", "Write", "trunc", "valueOf", "parseInt", "parseDouble", "to_string", "stoi", "stod", "floor", "log", "println", "print", "ToString"} {
						if strings.HasPrefix(rest, p) {
							known = true
						}
					}
					if !known {
						break
					}
					j++
					for j < len(s) && (isIdentStart(s[j]) || (s[j] >= '0' && s[j] <= '9')) {
						j++
					}
					continue
				}
				break
			}
			name := s[i:j]
			k := j
			for k < len(s) && s[k] == ' ' {
				k++
			}
			// 💡 Rust マクロ vec![...] / println!(...)
			if k+1 < len(s) && s[k] == '!' && (s[k+1] == '(' || s[k+1] == '[') {
				end := matchingClose(s, k+1)
				if end < 0 {
					return "", fmt.Errorf("マクロ呼び出しが閉じていません: %s", name)
				}
				inner, err := c.rewriteCalls(s[k+2:end], handler)
				if err != nil {
					return "", err
				}
				args := splitTop(inner, ',')
				if strings.TrimSpace(inner) == "" {
					args = nil
				}
				repl, ok, err := handler(name+"!", args)
				if err != nil {
					return "", err
				}
				if ok {
					out.WriteString(repl)
				} else {
					out.WriteString(s[i : end+1])
				}
				i = end + 1
				continue
			}
			if k < len(s) && s[k] == '(' {
				end := matchingClose(s, k)
				if end < 0 {
					return "", fmt.Errorf("呼び出しが閉じていません: %s", name)
				}
				inner, err := c.rewriteCalls(s[k+1:end], handler)
				if err != nil {
					return "", err
				}
				var args []string
				if strings.TrimSpace(inner) != "" {
					args = splitTop(inner, ',')
				}
				args = c.stripArgLabels(args)
				repl, ok, err := handler(name, args)
				if err != nil {
					return "", err
				}
				if ok {
					out.WriteString(repl)
				} else {
					out.WriteString(name + "(" + strings.Join(args, ", ") + ")")
				}
				i = end + 1
				continue
			}
			out.WriteString(name)
			i = j
			continue
		}
		out.WriteByte(ch)
		i++
	}
	return out.String(), nil
}

// 💡 stripArgLabels は Swift/Kotlin/C# の引数ラベルを取り除く
func (c *revCtx) stripArgLabels(args []string) []string {
	switch c.lang {
	case "swift", "csharp":
		for i, a := range args {
			if m := regexp.MustCompile(`^[A-Za-z_]\w*:\s*(.+)$`).FindStringSubmatch(strings.TrimSpace(a)); m != nil {
				args[i] = m[1]
			}
		}
	case "kotlin":
		for i, a := range args {
			if m := regexp.MustCompile(`^[A-Za-z_]\w*\s*=\s*(.+)$`).FindStringSubmatch(strings.TrimSpace(a)); m != nil {
				args[i] = m[1]
			}
		}
	}
	return args
}

// 💡 receiverStart は .method の直前にあるレシーバ式の開始位置を探す
func receiverStart(s string, dot int) int {
	i := dot - 1
	for i >= 0 && s[i] == ' ' {
		i--
	}
	for i >= 0 {
		c := s[i]
		if c == '"' || c == '\'' {
			// 💡 文字列リテラルの開始位置まで戻る
			i--
			for i >= 0 && s[i] != c {
				if i > 0 && s[i-1] == '\\' {
					i--
				}
				i--
			}
			return i
		}
		if c == ')' || c == ']' {
			open := byte('(')
			if c == ']' {
				open = '['
			}
			depth := 0
			for i >= 0 {
				if s[i] == c {
					depth++
				}
				if s[i] == open {
					depth--
					if depth == 0 {
						break
					}
				}
				i--
			}
			i--
			continue
		}
		if isIdentStart(c) || (c >= '0' && c <= '9') || c == '.' {
			i--
			continue
		}
		break
	}
	return i + 1
}

var methodCallRe = regexp.MustCompile(`\.(\w+)\s*\(`)

// 💡 rewriteMethodCalls は .len()/.push(x) 等のメソッド呼び出しを書き換える
func (c *revCtx) rewriteMethodCalls(s string) (string, error) {
	for iter := 0; iter < 64; iter++ {
		loc := methodCallRe.FindStringSubmatchIndex(s)
		found := false
		for loc != nil {
			// 💡 文字列内の一致は飛ばす
			if insideString(s, loc[0]) {
				next := methodCallRe.FindStringSubmatchIndex(s[loc[1]:])
				if next == nil {
					loc = nil
					break
				}
				loc = []int{next[0] + loc[1], next[1] + loc[1], next[2] + loc[1], next[3] + loc[1]}
				continue
			}
			break
		}
		if loc == nil {
			return strings.ReplaceAll(s, "\x00", "."), nil
		}
		method := s[loc[2]:loc[3]]
		open := loc[1] - 1
		end := matchingClose(s, open)
		if end < 0 {
			return strings.ReplaceAll(s, "\x00", "."), nil
		}
		inner := s[open+1 : end]
		var args []string
		if strings.TrimSpace(inner) != "" {
			args = splitTop(inner, ',')
		}
		start := receiverStart(s, loc[0])
		recv := strings.TrimSpace(s[start:loc[0]])
		var repl string
		switch method {
		case "len", "length", "size", "count":
			if len(args) == 0 {
				repl = "len(" + recv + ")"
			}
		case "toString", "to_string", "to_s":
			if len(args) == 0 {
				repl = "str(" + recv + ")"
			}
		case "toInt", "to_i":
			if len(args) == 0 {
				repl = "int(" + recv + ")"
			}
		case "clone", "to_owned", "unwrap", "message", "iter", "into_iter", "to_vec", "as_str":
			if len(args) == 0 && method != "message" {
				repl = recv
			}
		case "get":
			if len(args) == 1 {
				repl = recv + "[" + args[0] + "]"
			}
		case "push", "add", "append", "push_back":
			// 💡 文としての push は代入へ戻す（式中では push() として扱う）
			if len(args) == 1 {
				repl = "push(" + recv + ", " + args[0] + ")"
			}
		case "put", "insert":
			if len(args) == 2 {
				repl = recv + "[" + args[0] + "] = " + args[1]
			}
		case "await":
			if len(args) == 0 {
				repl = "await " + recv
			}
		}
		if repl == "" {
			// 💡 書き換え対象でないメソッドはそのまま残し、次を探すため印を付ける
			s = s[:loc[0]] + "\x00" + s[loc[0]+1:]
			continue
		}
		found = true
		s = s[:start] + repl + s[end+1:]
		_ = found
	}
	return strings.ReplaceAll(s, "\x00", "."), nil
}

var propertyCallRe = regexp.MustCompile(`\.(to_s|to_i)\b`)

// 💡 rewritePropertyCalls は括弧なしの .to_s/.to_i を変換する（Ruby）
func (c *revCtx) rewritePropertyCalls(s string) string {
	if c.lang != "ruby" {
		return s
	}
	for iter := 0; iter < 32; iter++ {
		loc := propertyCallRe.FindStringSubmatchIndex(s)
		if loc == nil || insideString(s, loc[0]) {
			break
		}
		// 💡 .to_s(...) 形式はメソッド書き換え側で処理済み
		if loc[1] < len(s) && s[loc[1]] == '(' {
			return s
		}
		start := receiverStart(s, loc[0])
		recv := strings.TrimSpace(s[start:loc[0]])
		if recv == "" {
			return s
		}
		fn := "str"
		if s[loc[2]:loc[3]] == "to_i" {
			fn = "int"
		}
		s = s[:start] + fn + "(" + recv + ")" + s[loc[1]:]
	}
	// 💡 既知メソッドの括弧なし呼び出し p.sum -> p.sum()
	methodRe := regexp.MustCompile(`\.(\w+)\b`)
	for iter := 0; iter < 32; iter++ {
		loc := methodRe.FindStringSubmatchIndex(s)
		if loc == nil || insideString(s, loc[0]) {
			return strings.ReplaceAll(s, "\x00", ".")
		}
		name := s[loc[2]:loc[3]]
		if loc[1] < len(s) && s[loc[1]] == '(' {
			// 💡 括弧付きは対象外として印を付けて次へ
			s = s[:loc[0]] + "\x00" + s[loc[0]+1:]
			continue
		}
		known := false
		for _, methods := range c.classMethods {
			if methods[name] {
				known = true
			}
		}
		if !known {
			s = s[:loc[0]] + "\x00" + s[loc[0]+1:]
			continue
		}
		s = s[:loc[1]] + "()" + s[loc[1]:]
	}
	return strings.ReplaceAll(s, "\x00", ".")
}

// 💡 insideString は位置 pos が文字列リテラル内か調べる
func insideString(s string, pos int) bool {
	for i := 0; i < pos && i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' || c == '`' {
			i++
			for i < len(s) && s[i] != c {
				if s[i] == '\\' {
					i++
				}
				i++
			}
			if i >= pos {
				return true
			}
		}
	}
	return false
}

// 📌 式の変換

type revCtx struct {
	lang             string
	src              string
	generated        bool
	out              []string
	depth            int
	declared         map[string]bool
	varClass         map[string]string
	dispatch         map[string]string
	dispatchByMethod map[string][]string
	classStack       []revClass
	classFields      map[string]map[string]bool
	classMethods     map[string]map[string]bool
	fnScopes         []revScope
	loops            []revLoop
	switches         []revSwitch
	staticInits      map[string]string
	staticInitSkip   map[int]bool
	staticFields     map[string]string
	staticVars       map[string]bool
	staticVarEmitted map[string]bool
	curFn            string
	rubyClassOutIdx  int
	rubyInserted     map[int]int
	skipLines        map[int]bool
	skipDepth        int // 💡 >=0 の間、この深さ以下へ戻るまで読み飛ばす
	inForIter        bool
	lineNo           int
}

type revClass struct {
	name        string
	depthBefore int
}

type revScope struct {
	depthBefore int
	names       map[string]bool
	className   string
}

type revSwitch struct {
	depthBefore int
	started     bool
}

type revLoop struct {
	depthBefore int
	inc         string // 💡 古典的 for の増分（continue 前に挿入）
}

func (c *revCtx) errf(format string, args ...interface{}) error {
	return fmt.Errorf("%s逆変換: %d行目: %s", c.lang, c.lineNo, fmt.Sprintf(format, args...))
}

func (c *revCtx) emit(s string) {
	c.out = append(c.out, strings.Repeat("    ", c.depth)+s)
}

// 💡 expr は各言語の式を UniLang 式へ変換する
func (c *revCtx) expr(s string) (string, error) {
	s = strings.TrimSpace(s)
	s = stripSemi(s)
	if s == "" {
		return "", c.errf("式が空です")
	}
	// 💡 生成コード特有の形を先に処理する
	if c.lang == "typescript" {
		if m := regexp.MustCompile(`^Array\.from\(\{length:\s*(.+)\},\s*\(_,\s*\w+\)\s*=>\s*\w+\)$`).FindStringSubmatch(unwrapOuter(s)); m != nil {
			inner, err := c.expr(m[1])
			if err != nil {
				return "", err
			}
			return "range(" + inner + ")", nil
		}
	}
	var err error
	s, err = c.convertInterpolation(s)
	if err != nil {
		return "", c.errf("%v", err)
	}
	// 💡 言語別の字句置換
	switch c.lang {
	case "php":
		if regexp.MustCompile(`\bfn\s*\(`).MatchString(s) && strings.Contains(s, "=>") {
			return "", c.errf("アロー関数は未対応です: %s", s)
		}
		s = replaceOutside(s, regexp.MustCompile(`=>`), ":")
		s = phpConcat(s)
		s = replaceOutside(s, regexp.MustCompile(`\$this->`), "this.")
		s = replaceOutside(s, regexp.MustCompile(`parent::__construct\(`), "super.init(")
		s = replaceOutside(s, regexp.MustCompile(`parent::(\w+)\(`), "super.$1(")
		s = replaceOutside(s, regexp.MustCompile(`\$(\w+)`), "$1")
		s = replaceOutside(s, regexp.MustCompile(`->`), ".")
		s = replaceOutside(s, wordRe("null"), "null")
		s = replaceOutside(s, regexp.MustCompile(`(?i)\btrue\b`), "true")
		s = replaceOutside(s, regexp.MustCompile(`(?i)\bfalse\b`), "false")
		s = replaceOutside(s, regexp.MustCompile(`(?i)\bnull\b`), "null")
		s = replaceOutside(s, wordRe("nil"), "null")
	case "ruby":
		s = replaceOutside(s, regexp.MustCompile(`@(\w+)`), "this.$1")
		s = replaceOutside(s, wordRe("nil"), "null")
		s = replaceOutside(s, wordRe("self"), "this")
		s = replaceOutside(s, regexp.MustCompile(`\bsuper\(`), "super.init(")
		s = replaceOutside(s, wordRe("and"), "&&")
		s = replaceOutside(s, wordRe("or"), "||")
		s = replaceOutside(s, regexp.MustCompile(`\bnot\s+`), "!")
		// 💡 ハッシュロケットとシンボルキー
		s = replaceOutside(s, regexp.MustCompile(`=>`), ":")
		s = replaceOutside(s, regexp.MustCompile(`([{\[,]\s*)(\w+):`), `$1"$2":`)
		s = replaceOutside(s, regexp.MustCompile(`([\s\(\[,=]):([A-Za-z_]\w*)`), `$1"$2"`)
	case "rust", "kotlin", "swift":
		s = replaceOutside(s, wordRe("nil"), "null")
		s = replaceOutside(s, wordRe("None"), "null")
		s = replaceOutside(s, wordRe("self"), "this")
	case "c", "cpp":
		if c.lang == "cpp" {
			// 💡 基底クラスのメソッド呼び出し Animal::speak() -> super.speak()
			s = replaceOutside(s, regexp.MustCompile(`\b[A-Z]\w*::(\w+)\(`), "super.$1(")
		}
		s = replaceOutside(s, wordRe("NULL"), "null")
		s = replaceOutside(s, wordRe("nullptr"), "null")
		s = replaceOutside(s, regexp.MustCompile(`this->`), "this.")
		s = replaceOutside(s, regexp.MustCompile(`(\w+)->(\w+)`), "$1.$2")
	}
	if c.lang == "swift" {
		s = replaceOutside(s, regexp.MustCompile(`\btry[!?]?\s+`), "")
	}
	if c.generated && c.lang == "rust" {
		s = replaceOutside(s, regexp.MustCompile(`\bV::Null\b`), "null")
		s = replaceOutside(s, regexp.MustCompile(`\.to_string\(\)`), "")
		s = replaceOutside(s, regexp.MustCompile(`\.clone\(\)`), "")
	}
	if c.lang == "php" {
		s = replaceOutside(s, regexp.MustCompile(`\bnew\s+ArrayObject\(`), "(")
	}
	if c.lang == "swift" {
		s = replaceOutside(s, regexp.MustCompile(`\[:\]`), "{}")
	}
	s = replaceOutside(s, regexp.MustCompile(`\b(mutableListOf|mutableMapOf|listOf|mapOf|hashMapOf|arrayListOf|ArrayList|HashMap|LinkedHashMap|List|Map|Dictionary)<[^>]*>\(`), "$1(")
	s = replaceOutside(s, regexp.MustCompile(`===`), "==")
	s = replaceOutside(s, regexp.MustCompile(`!==`), "!=")
	s = replaceOutside(s, regexp.MustCompile(`\bnew\s+(\w+)\s*\(`), "$1(")
	if c.lang == "ruby" {
		s = replaceOutside(s, regexp.MustCompile(`\b([A-Z]\w*)\.new\s*\(`), "$1(")
	}
	if c.lang == "typescript" || c.lang == "java" || c.lang == "csharp" {
		s = replaceOutside(s, regexp.MustCompile(`\bsuper\(`), "super.init(")
		s = replaceOutside(s, regexp.MustCompile(`\bbase\(`), "super.init(")
		s = replaceOutside(s, regexp.MustCompile(`\bbase\.(\w+)\(`), "super.$1(")
	}
	if c.lang == "php" {
		// 💡 C::make() / C::$count / self::make() を通常のメンバー参照へ戻す
		s = replaceOutside(s, regexp.MustCompile(`\bself::(\w+)\(`), "this.$1(")
		s = replaceOutside(s, regexp.MustCompile(`\bstatic::(\w+)\(`), "this.$1(")
		s = replaceOutside(s, regexp.MustCompile(`\b([A-Z]\w*)::(\w+)\(`), "$1.$2(")
		s = replaceOutside(s, regexp.MustCompile(`\b([A-Z]\w*)::\$(\w+)`), "$1.$2")
		for flat, dotted := range c.staticFields {
			s = replaceOutside(s, wordRe(flat), dotted)
		}
	}
	if c.lang == "ruby" {
		// 💡 Animal.instance_method("speak").bind_call(this, a) → super.speak(a)
		s = regexp.MustCompile(`\b[A-Z]\w*\.instance_method\("(\w+)"\)\.bind_call\(this(?:,\s*)?`).ReplaceAllStringFunc(s, func(m string) string {
			mm := regexp.MustCompile(`instance_method\("(\w+)"\)`).FindStringSubmatch(m)
			name := mm[1]
			if name == "initialize" {
				name = "init"
			}
			return "super." + name + "("
		})
		// 💡 this.send("name", a) / send(:name) → this.name(a)
		s = regexp.MustCompile(`\bthis\.send\("(\w+)"(?:,\s*)?`).ReplaceAllString(s, "this.$1(")
		s = regexp.MustCompile(`\bthis\.send\(:(\w+)(?:,\s*)?`).ReplaceAllString(s, "this.$1(")
		s = regexp.MustCompile(`\bsend\("(\w+)"(?:,\s*)?`).ReplaceAllString(s, "this.$1(")
		s = regexp.MustCompile(`\bsend\(:(\w+)(?:,\s*)?`).ReplaceAllString(s, "this.$1(")
		// 💡 A.new（括弧なし）→ A()
		s = replaceOutsideFunc(s, regexp.MustCompile(`\b([A-Z]\w*)\.new\b(\s*\()?`), func(m string) string {
			mm := regexp.MustCompile(`^([A-Z]\w*)\.new\b(\s*\()?`).FindStringSubmatch(m)
			if mm[2] != "" {
				return m
			}
			return mm[1] + "()"
		})
	}
	// 💡 呼び出しの書き換え（組み込み相当・生成ヘルパー）
	s, err = c.rewriteCalls(s, c.callHandler)
	if err != nil {
		if strings.Contains(err.Error(), "逆変換:") {
			return "", err
		}
		return "", c.errf("%v", err)
	}
	s, err = c.rewriteMethodCalls(s)
	if err != nil {
		return "", c.errf("%v", err)
	}
	s = c.rewritePropertyCalls(s)
	// 💡 プロパティ形式の長さ（クラス名・既知フィールドの count 等は除く）
	s = c.rewriteLengthProperty(s)
	// 💡 キャスト・型注釈の除去
	s = c.stripCasts(s)
	// 💡 数値リテラルの正規化
	s = normalizeNumbers(s)
	// 💡 辞書リテラルの括弧変換（PHP/Swift の [k: v] / [k => v]）
	s = convertDictBrackets(s)
	// 💡 push 相当のイディオム
	if c.lang == "ruby" {
		if m := regexp.MustCompile(`^(.+?)\s*\+\s*\[(.*)\]$`).FindStringSubmatch(unwrapOuter(s)); m != nil && strings.TrimSpace(m[2]) != "" {
			elems := splitTop(m[2], ',')
			res := strings.TrimSpace(m[1])
			for _, e := range elems {
				res = "push(" + res + ", " + e + ")"
			}
			s = res
		}
	}
	if c.lang == "typescript" {
		if m := regexp.MustCompile(`^\[\.\.\.\((.+)\),\s*(.+)\]$`).FindStringSubmatch(unwrapOuter(s)); m != nil {
			s = "push(" + m[1] + ", " + m[2] + ")"
		}
	}
	s = c.rewriteBareFields(s)
	// 💡 範囲外構文の明示エラー
	if err := c.checkExprUnsupported(s); err != nil {
		return "", err
	}
	return s, nil
}

// 💡 phpConcat は PHP の文字列連結 . を + へ変換する
func phpConcat(s string) string {
	var out strings.Builder
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' {
			j := i + 1
			for j < len(s) && s[j] != c {
				if s[j] == '\\' {
					j++
				}
				j++
			}
			if j < len(s) {
				j++
			}
			out.WriteString(s[i:j])
			i = j - 1
			continue
		}
		if c == '.' {
			prev := byte(0)
			if out.Len() > 0 {
				t := out.String()
				prev = t[len(t)-1]
			}
			next := byte(0)
			if i+1 < len(s) {
				next = s[i+1]
			}
			isFloat := prev >= '0' && prev <= '9' && next >= '0' && next <= '9'
			if !isFloat && next != '.' && prev != '.' {
				out.WriteString(" + ")
				continue
			}
		}
		out.WriteByte(c)
	}
	return out.String()
}

// 💡 stripCasts はキャストと型注釈を取り除く
// 💡 rewriteLengthProperty は xs.length 等を len(xs) へ戻す。A.count のような
// 静的フィールドや既知フィールド名は長さとして扱わない
func (c *revCtx) rewriteLengthProperty(s string) string {
	re := regexp.MustCompile(`(\([^()]*\)|[\w]+(?:\.[\w]+)*)\.(length|size|count|Count|Length)\b`)
	return replaceOutsideFunc(s, re, func(m string) string {
		mm := re.FindStringSubmatch(m)
		recv, prop := mm[1], mm[2]
		if prop == "length" || prop == "Length" {
			// 💡 length はフィールド名としても使われ得るが、生成コードでは長さが主
			for _, fields := range c.classFields {
				if fields[prop] && !strings.HasPrefix(recv, "(") {
					parts := strings.Split(recv, ".")
					if len(parts) == 1 && len(parts[0]) > 0 && parts[0][0] >= 'A' && parts[0][0] <= 'Z' {
						return m
					}
				}
			}
			return "len(" + recv + ")"
		}
		parts := strings.Split(recv, ".")
		last := parts[len(parts)-1]
		if len(last) > 0 && last[0] >= 'A' && last[0] <= 'Z' {
			return m
		}
		if recv == "this" || recv == "super" {
			return m
		}
		for _, fields := range c.classFields {
			if fields[prop] {
				return m
			}
		}
		return "len(" + recv + ")"
	})
}

// 💡 stripPhpCasts は (string)(expr) / (int)(expr) 等のキャストを変換する
func stripPhpCasts(s string) string {
	for _, cast := range []struct{ name, fn string }{
		{"string", "str"}, {"int", "int"}, {"integer", "int"},
	} {
		needle := "(" + cast.name + ")"
		for {
			idx := -1
			for i := 0; i+len(needle) <= len(s); i++ {
				if strings.HasPrefix(s[i:], needle) && !insideString(s, i) {
					idx = i
					break
				}
			}
			if idx < 0 {
				break
			}
			j := idx + len(needle)
			for j < len(s) && s[j] == ' ' {
				j++
			}
			if j < len(s) && s[j] == '(' {
				end := matchingClose(s, j)
				if end < 0 {
					break
				}
				s = s[:idx] + cast.fn + "(" + s[j+1:end] + ")" + s[end+1:]
			} else {
				k := j
				for k < len(s) && (isIdentStart(s[k]) || (s[k] >= '0' && s[k] <= '9') || s[k] == '.' || s[k] == '$') {
					k++
				}
				if k == j {
					break
				}
				s = s[:idx] + cast.fn + "(" + s[j:k] + ")" + s[k:]
			}
		}
	}
	// 💡 float/double/bool/array キャストは値そのものとして扱う
	s = replaceOutside(s, regexp.MustCompile(`\((?:float|double|bool|boolean|array|object)\)\s*`), "")
	return s
}

func (c *revCtx) stripCasts(s string) string {
	switch c.lang {
	case "php":
		s = stripPhpCasts(s)
	case "java", "csharp", "c", "cpp":
		s = replaceOutside(s, regexp.MustCompile(`\((?:int|long|double|float|bool|boolean|char|String|string|object|Object|auto|size_t|unsigned|short|byte)\)\s*`), "")
	case "rust", "kotlin", "swift":
		s = replaceOutside(s, regexp.MustCompile(`\s+as\s+[\w:<>\[\], ?&]+?([,\)\]\}]|$)`), "$1")
		s = replaceOutside(s, regexp.MustCompile(`!!`), "")
	case "typescript":
		s = replaceOutside(s, regexp.MustCompile(`\s+as\s+[\w<>\[\]| ]+?([,\)\]\};]|$)`), "$1")
	}
	// 💡 Rust の参照・借用は部分集合では値そのものとして扱う
	if c.lang == "rust" {
		s = replaceOutside(s, regexp.MustCompile(`&mut\s+`), "")
		s = replaceOutside(s, regexp.MustCompile(`&(\w+)`), "$1")
		s = replaceOutside(s, regexp.MustCompile(`&(\()`), "$1")
	}
	return s
}

var (
	hexNumRe    = regexp.MustCompile(`\b0[xX]([0-9a-fA-F_]+)\b`)
	binNumRe    = regexp.MustCompile(`\b0[bB]([01_]+)\b`)
	expNumRe    = regexp.MustCompile(`\b(\d+(?:\.\d+)?)[eE]([+-]?\d+)\b`)
	suffixNumRe = regexp.MustCompile(`\b(\d+(?:\.\d+)?)(?:f|F|l|L|u|U|ul|UL|ll|LL)\b`)
	underNumRe  = regexp.MustCompile(`\b(\d[\d_]*\d|\d)_(\d)`)
)

// 💡 normalizeNumbers は UniLang が読めない数値リテラルを通常形へ直す
func normalizeNumbers(s string) string {
	s = replaceOutsideFunc(s, hexNumRe, func(m string) string {
		parts := hexNumRe.FindStringSubmatch(m)
		v, err := strconv.ParseInt(strings.ReplaceAll(parts[1], "_", ""), 16, 64)
		if err != nil {
			return m
		}
		return strconv.FormatInt(v, 10)
	})
	s = replaceOutsideFunc(s, binNumRe, func(m string) string {
		parts := binNumRe.FindStringSubmatch(m)
		v, err := strconv.ParseInt(strings.ReplaceAll(parts[1], "_", ""), 2, 64)
		if err != nil {
			return m
		}
		return strconv.FormatInt(v, 10)
	})
	s = replaceOutsideFunc(s, expNumRe, func(m string) string {
		v, err := strconv.ParseFloat(m, 64)
		if err != nil {
			return m
		}
		return strconv.FormatFloat(v, 'f', -1, 64)
	})
	s = replaceOutside(s, suffixNumRe, "$1")
	for underNumRe.MatchString(s) {
		s = replaceOutside(s, underNumRe, "$1$2")
	}
	return s
}

// 💡 replaceOutsideFunc は文字列外で関数置換する
func replaceOutsideFunc(s string, re *regexp.Regexp, fn func(string) string) string {
	var out strings.Builder
	i := 0
	for i < len(s) {
		if s[i] == '"' || s[i] == '\'' || s[i] == '`' {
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
		for j < len(s) && s[j] != '"' && s[j] != '\'' && s[j] != '`' {
			j++
		}
		out.WriteString(re.ReplaceAllStringFunc(s[i:j], fn))
		i = j
	}
	return out.String()
}

// 💡 convertDictBrackets は ["k": v] / ["k" => v] 形式を辞書リテラルへ直す
func convertDictBrackets(s string) string {
	for iter := 0; iter < 16; iter++ {
		changed := false
		for i := 0; i < len(s); i++ {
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
			if s[i] != '[' {
				continue
			}
			end := matchingClose(s, i)
			if end < 0 {
				return s
			}
			inner := s[i+1 : end]
			// 💡 添字参照 xs[0] や空リストは対象外
			trimmed := strings.TrimSpace(inner)
			if trimmed == "" || !(strings.HasPrefix(trimmed, "\"") || strings.HasPrefix(trimmed, "'")) {
				continue
			}
			parts := splitTop(inner, ',')
			isDict := len(parts) > 0
			var pairs []string
			for _, p := range parts {
				k, v, ok := splitDictPair(p)
				if !ok {
					isDict = false
					break
				}
				pairs = append(pairs, k+": "+v)
			}
			if !isDict {
				continue
			}
			s = s[:i] + "{" + strings.Join(pairs, ", ") + "}" + s[end+1:]
			changed = true
			break
		}
		if !changed {
			return s
		}
	}
	return s
}

// 💡 splitDictPair は "k": v / "k" => v を分ける
func splitDictPair(p string) (string, string, bool) {
	depth := 0
	for i := 0; i < len(p); i++ {
		c := p[i]
		if c == '"' || c == '\'' {
			i++
			for i < len(p) && p[i] != c {
				if p[i] == '\\' {
					i++
				}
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
			if depth == 0 && c == ':' && (i+1 >= len(p) || p[i+1] != ':') {
				return strings.TrimSpace(p[:i]), strings.TrimSpace(p[i+1:]), true
			}
			if depth == 0 && strings.HasPrefix(p[i:], "=>") {
				return strings.TrimSpace(p[:i]), strings.TrimSpace(p[i+2:]), true
			}
		}
	}
	return "", "", false
}

// 💡 rewriteBareFields はクラス内の暗黙 this 参照（フィールド・メソッド）を補う
func (c *revCtx) rewriteBareFields(s string) string {
	switch c.lang {
	case "java", "csharp", "kotlin", "swift", "cpp":
	default:
		return s
	}
	if len(c.classStack) == 0 {
		return s
	}
	cls := c.classStack[len(c.classStack)-1]
	// 💡 メソッド本体内（クラス直下より深い）でのみ対象にする
	if c.depth <= cls.depthBefore+1 {
		return s
	}
	fields := c.classFields[cls.name]
	methods := c.classMethods[cls.name]
	if len(fields) == 0 && len(methods) == 0 {
		return s
	}
	var locals map[string]bool
	if len(c.fnScopes) > 0 {
		locals = c.fnScopes[len(c.fnScopes)-1].names
	}
	var out strings.Builder
	i := 0
	for i < len(s) {
		ch := s[i]
		if ch == '"' || ch == '\'' {
			j := i + 1
			for j < len(s) && s[j] != ch {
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
		if isIdentStart(ch) {
			j := i
			for j < len(s) && (isIdentStart(s[j]) || (s[j] >= '0' && s[j] <= '9')) {
				j++
			}
			name := s[i:j]
			// 💡 直前が . の場合はメンバー参照として扱わない
			prev := byte(0)
			if out.Len() > 0 {
				t := out.String()
				for k := len(t) - 1; k >= 0; k-- {
					if t[k] != ' ' {
						prev = t[k]
						break
					}
				}
			}
			next := byte(0)
			for k := j; k < len(s); k++ {
				if s[k] != ' ' {
					next = s[k]
					break
				}
			}
			isLocal := locals != nil && locals[name]
			if prev != '.' && !isLocal && name != "this" && name != "super" {
				if next == '(' && methods[name] {
					out.WriteString("this.")
				} else if next != '(' && next != ':' && fields[name] {
					out.WriteString("this.")
				}
			}
			out.WriteString(name)
			i = j
			continue
		}
		out.WriteByte(ch)
		i++
	}
	return out.String()
}

// 💡 checkExprUnsupported は範囲外の式構文を明示エラーにする
func (c *revCtx) checkExprUnsupported(s string) error {
	checks := []struct{ sub, msg string }{
		{"=>", "アロー関数・ラムダ"},
		{"?.", "オプショナルチェーン"},
		{"??", "null合体演算子"},
		{"?:", "エルビス演算子"},
		{"...", "スプレッド・可変長"},
		{"::", "スコープ解決（::）"},
		{"->", "アロー演算子"},
		{"<<", "シフト演算子"},
		{">>", "シフト演算子"},
		{"**", "べき乗演算子"},
		{"instanceof", "instanceof"},
		{"typeof", "typeof"},
	}
	for _, ch := range checks {
		if containsOutside(s, ch.sub) {
			// 💡 >> はジェネリクスの閉じ括弧の連続があり得るため単独では弾かない
			if ch.sub == ">>" {
				continue
			}
			return c.errf("%s は未対応です: %s", ch.msg, s)
		}
	}
	// 💡 三項演算子（? を含み、辞書の ? ではないもの）
	if containsOutside(s, "?") {
		return c.errf("三項演算子・オプショナル型は未対応です: %s", s)
	}
	if containsOutside(s, "`") {
		return c.errf("テンプレートリテラルは未対応です: %s", s)
	}
	return nil
}

// 💡 formatCall は printf/println! 形式の書式文字列を print 引数へ変換する
func formatCall(args []string) (string, bool) {
	if len(args) == 0 {
		return "print(\"\")", true
	}
	fmtStr := strings.TrimSpace(args[0])
	if len(fmtStr) < 2 || fmtStr[0] != '"' {
		return "", false
	}
	unq, err := strconv.Unquote(fmtStr)
	if err != nil {
		return "", false
	}
	rest := args[1:]
	// 💡 書式指定子を順に引数へ割り当てる
	var parts []string
	argIdx := 0
	lit := ""
	flush := func() {
		if lit != "" {
			parts = append(parts, strconv.Quote(lit))
			lit = ""
		}
	}
	for i := 0; i < len(unq); i++ {
		if unq[i] == '%' && i+1 < len(unq) {
			j := i + 1
			for j < len(unq) && strings.ContainsRune("-+ #0123456789.*", rune(unq[j])) {
				j++
			}
			if j < len(unq) && strings.ContainsRune("difsgcuxXoeEgGp", rune(unq[j])) {
				if unq[j] == '%' {
					lit += "%"
					i = j
					continue
				}
				if argIdx >= len(rest) {
					return "", false
				}
				flush()
				parts = append(parts, "str("+rest[argIdx]+")")
				argIdx++
				i = j
				continue
			}
			if unq[i+1] == '%' {
				lit += "%"
				i++
				continue
			}
		}
		if unq[i] == '{' && i+1 < len(unq) && unq[i+1] == '}' {
			if argIdx >= len(rest) {
				return "", false
			}
			flush()
			parts = append(parts, "str("+rest[argIdx]+")")
			argIdx++
			i++
			continue
		}
		lit += string(unq[i])
	}
	flush()
	// 💡 末尾の改行は print が付けるため落とす
	if len(parts) > 0 {
		last := parts[len(parts)-1]
		if strings.HasPrefix(last, "\"") {
			if v, err := strconv.Unquote(last); err == nil {
				v = strings.TrimSuffix(v, "\n")
				if v == "" {
					parts = parts[:len(parts)-1]
				} else {
					parts[len(parts)-1] = strconv.Quote(v)
				}
			}
		}
	}
	if len(parts) == 0 {
		return "print(\"\")", true
	}
	if len(parts) == 1 {
		// 💡 str(x) 単独は print(x) と同じ表示になる
		if strings.HasPrefix(parts[0], "str(") && strings.HasSuffix(parts[0], ")") {
			return "print(" + parts[0][4:len(parts[0])-1] + ")", true
		}
		return "print(" + parts[0] + ")", true
	}
	return "print(" + strings.Join(parts, " + ") + ")", true
}

// 💡 dictFromPairs はキー・値の交互引数から辞書リテラルを作る
func dictFromPairs(args []string) (string, bool) {
	if len(args)%2 != 0 {
		return "", false
	}
	var pairs []string
	for i := 0; i < len(args); i += 2 {
		k := strings.TrimSpace(args[i])
		k = strings.TrimSuffix(k, ".to_string()")
		if m := regexp.MustCompile(`^str\((".*")\)$`).FindStringSubmatch(k); m != nil {
			k = m[1]
		}
		pairs = append(pairs, k+": "+args[i+1])
	}
	return "{" + strings.Join(pairs, ", ") + "}", true
}

// 💡 callHandler は組み込み相当と生成ヘルパーの呼び出しを UniLang へ戻す
func (c *revCtx) callHandler(name string, args []string) (string, bool, error) {
	join := func() string { return strings.Join(args, ", ") }
	// 💡 生成コードのヘルパー（前置部検出時のみ）
	if c.generated {
		binOps := map[string]string{
			"add": "+", "Add": "+", "uniAdd": "+", "uni_add": "+",
			"sub": "-", "Sub": "-", "uniSub": "-",
			"mul": "*", "Mul": "*", "uniMul": "*",
			"div": "/", "Div": "/", "uniDiv": "/",
			"modv": "%", "Mod": "%", "uniMod": "%",
			"eq": "==", "Eq": "==", "uniEq": "==",
			"ne": "!=", "Ne": "!=", "uniNe": "!=",
			"lt": "<", "Lt": "<", "uniLt": "<",
			"le": "<=", "Le": "<=", "uniLe": "<=",
			"gt": ">", "Gt": ">", "uniGt": ">",
			"ge": ">=", "Ge": ">=", "uniGe": ">=",
		}
		if op, ok := binOps[name]; ok && len(args) == 2 {
			return "(" + args[0] + " " + op + " " + args[1] + ")", true, nil
		}
		switch name {
		case "uniCheckType", "UniCheckType", "uni_check_type":
			if len(args) >= 1 {
				// 💡 lowering 先のクラス型検査は辞書表現では通らないため外す。
				// 実クラス（TS/PHP 等）の検査は残す
				if len(args) >= 2 {
					want := strings.Trim(strings.TrimSpace(args[1]), "\"")
					base := want
					if i := strings.Index(base, "<"); i >= 0 {
						base = base[:i]
					}
					switch base {
					case "", "unknown", "any", "int", "float", "string", "bool", "null", "void", "list", "dict":
					default:
						for key := range c.dispatch {
							if strings.HasPrefix(key, base+".") {
								return args[0], true, nil
							}
						}
					}
				}
				return "uniCheckType(" + join() + ")", true, nil
			}
		case "uniCallMember":
			if len(args) >= 3 {
				rest := args[2:]
				// 💡 第3引数のリスト包みを外す
				if len(rest) == 1 {
					a := strings.TrimSpace(rest[0])
					if (strings.HasPrefix(a, "[") && strings.HasSuffix(a, "]")) ||
						(strings.HasPrefix(a, "{") && strings.HasSuffix(a, "}")) {
						inner := strings.TrimSpace(a[1 : len(a)-1])
						if inner == "" {
							rest = nil
						} else {
							rest = splitTop(inner, ',')
						}
					}
				}
				dargs := append([]string{args[0], args[1]}, rest...)
				return c.resolveDispatch(dargs)
			}
		case "neg", "Neg", "uniNeg":
			if len(args) == 1 {
				return "(-" + args[0] + ")", true, nil
			}
		case "printv", "uniPrint", "uni_print", "Print":
			// 💡 C 生成は uniPrint(個数, ...)、Rust は printv(vec![...])、
			// C++ は uniPrint({ ... }) 形式
			if c.lang == "c" && len(args) >= 1 {
				args = args[1:]
			}
			if len(args) == 1 && (name == "printv" || c.lang == "cpp") {
				// 💡 リスト引数を包んだ形は Rust printv / C++ uniPrint({ ... }) のみ。
				// uni_print([1, 2]) のリストは値そのものなので展開しない
				a := strings.TrimSpace(args[0])
				if strings.HasPrefix(a, "[") && strings.HasSuffix(a, "]") {
					inner := strings.TrimSpace(a[1 : len(a)-1])
					if inner == "" {
						return "print(\"\")", true, nil
					}
					return "print(" + inner + ")", true, nil
				}
				if strings.HasPrefix(a, "{") && strings.HasSuffix(a, "}") {
					return "print(" + strings.TrimSpace(a[1:len(a)-1]) + ")", true, nil
				}
			}
			return "print(" + join() + ")", true, nil
		case "lenv", "Len", "uniLen", "uni_len":
			if len(args) == 1 {
				return "len(" + args[0] + ")", true, nil
			}
		case "rangev", "Range", "uniRange":
			if len(args) == 1 {
				return "range(" + args[0] + ")", true, nil
			}
		case "strv", "Str", "uniStrV", "s", "S", "uniStr", "uniToStr", "uni_str":
			if len(args) == 1 {
				a := strings.TrimSuffix(strings.TrimPrefix(strings.TrimSpace(args[0]), "&"), ".to_string()")
				if strings.HasPrefix(a, "V::Str(") {
					a = strings.TrimSuffix(strings.TrimPrefix(a, "V::Str("), ")")
					a = strings.TrimSuffix(a, ".to_string()")
				}
				if strings.HasPrefix(a, "\"") {
					return a, true, nil
				}
				return "str(" + a + ")", true, nil
			}
		case "uni_task_str", "uniTaskStr", "UniTaskStr":
			if len(args) == 1 {
				return args[0], true, nil
			}
		case "uniAwait", "UniAwait", "uni_await":
			if len(args) == 1 {
				return "await " + args[0], true, nil
			}
		case "intv", "Int", "uniInt":
			if len(args) == 1 {
				return "int(" + args[0] + ")", true, nil
			}
		case "pushv", "Push", "uniPush":
			if len(args) == 2 {
				return "push(" + args[0] + ", " + args[1] + ")", true, nil
			}
		case "index", "Index", "uniGet":
			if len(args) == 2 {
				return args[0] + "[" + args[1] + "]", true, nil
			}
		case "setindex", "SetIndex", "uniSet":
			if len(args) == 3 {
				return args[0] + "[" + args[1] + "] = " + args[2], true, nil
			}
		case "truthy", "Truthy", "uniTruthy", "num", "Num", "uniNum",
			"list", "uniList", "vnum", "vstr", "vbool",
			"V::Num", "V::Str", "V::Bool", "V::List", "V::Dict",
			"std::rc::Rc::new", "std::cell::RefCell::new",
			"String::from", "UniList", "UniDict":
			if len(args) == 1 {
				return strings.TrimPrefix(strings.TrimSpace(args[0]), "&"), true, nil
			}
		case "vnull", "V::Null", "V":
			return "null", true, nil
		case "vec!":
			return "[" + join() + "]", true, nil
		case "ListLit":
			return "[" + join() + "]", true, nil
		case "dictOf", "DictOf":
			if d, ok := dictFromPairs(args); ok {
				return d, true, nil
			}
		case "vdict":
			// 💡 C: vdict(個数, "k", v, ...) / C++: vdict({{"k", v}, ...})
			if c.lang == "c" && len(args) >= 1 {
				if d, ok := dictFromPairs(args[1:]); ok {
					return d, true, nil
				}
			}
			if len(args) == 1 {
				a := strings.TrimSpace(args[0])
				if strings.HasPrefix(a, "{") && strings.HasSuffix(a, "}") {
					inner := strings.TrimSpace(a[1 : len(a)-1])
					if inner == "" {
						return "{}", true, nil
					}
					var pairs []string
					for _, p := range splitTop(inner, ',') {
						p = strings.TrimSpace(p)
						if strings.HasPrefix(p, "{") && strings.HasSuffix(p, "}") {
							kv := splitTop(p[1:len(p)-1], ',')
							if len(kv) == 2 {
								pairs = append(pairs, kv[0]+": "+kv[1])
								continue
							}
						}
						return "", false, nil
					}
					return "{" + strings.Join(pairs, ", ") + "}", true, nil
				}
			}
		case "vlist":
			if c.lang == "c" && len(args) >= 1 {
				return "[" + strings.Join(args[1:], ", ") + "]", true, nil
			}
			if len(args) == 1 {
				a := strings.TrimSpace(args[0])
				if strings.HasPrefix(a, "{") && strings.HasSuffix(a, "}") {
					return "[" + strings.TrimSpace(a[1:len(a)-1]) + "]", true, nil
				}
			}
			return "[" + join() + "]", true, nil
		case "std::collections::BTreeMap::from":
			// 💡 [("k", v), ...] 形式のタプル列を辞書へ戻す
			if len(args) == 1 {
				a := strings.TrimSpace(args[0])
				if strings.HasPrefix(a, "[") && strings.HasSuffix(a, "]") {
					inner := strings.TrimSpace(a[1 : len(a)-1])
					if inner == "" {
						return "{}", true, nil
					}
					var flat []string
					for _, p := range splitTop(inner, ',') {
						p = strings.TrimSpace(p)
						if strings.HasPrefix(p, "(") && strings.HasSuffix(p, ")") {
							kv := splitTop(p[1:len(p)-1], ',')
							if len(kv) == 2 {
								flat = append(flat, kv[0], kv[1])
								continue
							}
						}
						return "", false, nil
					}
					if d, ok := dictFromPairs(flat); ok {
						return d, true, nil
					}
				}
			}
		case "uni_call_method", "callMethod", "CallMethod", "uniCallMethod":
			return c.resolveDispatch(args)
		case "uniThrow":
			if len(args) == 1 {
				return "throw " + args[0], true, nil
			}
		case "panic!":
			// 💡 文としての panic! は throw へ（式中でも throw 文として出す）
			if len(args) >= 1 {
				// 💡 panic!("{}", s(&x)) 形式は x を投げる
				if len(args) == 2 {
					return "throw " + unwrapStrCall(args[1]), true, nil
				}
				return "throw " + args[0], true, nil
			}
		case "format!":
			if v, ok := formatCall(args); ok {
				// 💡 print(...) を連結式へ戻す
				inner := v[len("print(") : len(v)-1]
				return inner, true, nil
			}
		}
	}
	// 💡 各言語の組み込み相当
	switch name {
	case "console.log", "System.out.println", "System.out.print",
		"Console.WriteLine", "Console.Write", "System.Console.WriteLine", "System.Console.Write", "println", "print":
		if c.lang == "c" || c.lang == "cpp" {
			break
		}
		return "print(" + join() + ")", true, nil
	case "println!", "print!":
		if v, ok := formatCall(args); ok {
			return v, true, nil
		}
		return "", false, c.errf("println! の書式が未対応です")
	case "printf", "sprintf":
		if name == "sprintf" {
			return "", false, c.errf("sprintf は未対応です")
		}
		if v, ok := formatCall(args); ok {
			return v, true, nil
		}
		return "", false, c.errf("printf の書式が未対応です")
	case "puts":
		if len(args) == 1 {
			return "print(" + args[0] + ")", true, nil
		}
		return "print(" + join() + ")", true, nil
	case "count", "strlen", "len":
		if len(args) == 1 && c.lang != "rust" {
			return "len(" + args[0] + ")", true, nil
		}
	case "String", "str", "String.valueOf", "std::to_string", "Convert.ToString":
		if len(args) == 1 {
			return "str(" + args[0] + ")", true, nil
		}
	case "Number":
		if len(args) == 1 {
			return args[0], true, nil
		}
	case "Math.trunc", "Math.floor", "int", "Int", "Integer.parseInt",
		"Double.parseDouble", "int.Parse", "double.Parse", "std::stoi":
		if len(args) == 1 {
			return "int(" + args[0] + ")", true, nil
		}
	case "std::stod":
		return "", false, c.errf("std::stod は未対応です（数値化の組み込みがありません）")
	case "listOf", "mutableListOf", "arrayOf", "vec!", "List.of", "Arrays.asList":
		return "[" + join() + "]", true, nil
	case "ListOf":
		// 💡 C# 生成の ListOf はリテラルと反復用ラップの両方に使われる
		if c.inForIter && len(args) == 1 {
			return args[0], true, nil
		}
		return "[" + join() + "]", true, nil
	case "mapOf", "mutableMapOf", "hashMapOf":
		var pairs []string
		for _, a := range args {
			kv := splitTopWord(a, "to")
			if len(kv) != 2 {
				return "", false, c.errf("mapOf の要素が未対応です: %s", a)
			}
			pairs = append(pairs, kv[0]+": "+kv[1])
		}
		return "{" + strings.Join(pairs, ", ") + "}", true, nil
	case "array":
		// 💡 PHP array(...) はリスト/辞書リテラルへ
		if len(args) > 0 {
			if _, _, ok := splitDictPair(args[0]); ok {
				var pairs []string
				for _, a := range args {
					k, v, ok := splitDictPair(a)
					if !ok {
						return "", false, c.errf("array() の要素が未対応です: %s", a)
					}
					pairs = append(pairs, k+": "+v)
				}
				return "{" + strings.Join(pairs, ", ") + "}", true, nil
			}
		}
		return "[" + join() + "]", true, nil
	case "array_merge":
		if len(args) == 2 {
			b := strings.TrimSpace(args[1])
			if strings.HasPrefix(b, "[") && strings.HasSuffix(b, "]") {
				elems := splitTop(b[1:len(b)-1], ',')
				res := args[0]
				for _, e := range elems {
					if strings.TrimSpace(e) != "" {
						res = "push(" + res + ", " + e + ")"
					}
				}
				return res, true, nil
			}
		}
	case "range":
		if c.lang == "php" && len(args) == 2 && strings.TrimSpace(args[0]) == "0" {
			// 💡 foreach (range(0, n - 1) as $i) 生成形
			hi := strings.TrimSpace(args[1])
			if m := regexp.MustCompile(`^(.+?)\s*-\s*1$`).FindStringSubmatch(hi); m != nil {
				return "range(" + strings.TrimSpace(m[1]) + ")", true, nil
			}
			return "", false, c.errf("range(0, %s) は未対応です", hi)
		}
		if len(args) == 1 {
			return "range(" + args[0] + ")", true, nil
		}
	case "Some":
		if len(args) == 1 {
			return args[0], true, nil
		}
	case "String::from":
		if len(args) == 1 {
			return args[0], true, nil
		}
	case "String::new":
		return `""`, true, nil
	case "Vec::new", "ArrayList", "HashMap", "LinkedHashMap":
		return "", false, nil
	}
	return "", false, nil
}

// 💡 unwrapStrCall は str(x) の外側を外す
func unwrapStrCall(s string) string {
	s = strings.TrimSpace(s)
	s = strings.TrimPrefix(s, "&")
	if strings.HasPrefix(s, "str(") && matchingClose(s, 3) == len(s)-1 {
		return s[4 : len(s)-1]
	}
	return s
}

// 💡 splitTopWord は単語区切り（to 等）で最上位分割する
func splitTopWord(s, word string) []string {
	depth := 0
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' {
			i++
			for i < len(s) && s[i] != c {
				if s[i] == '\\' {
					i++
				}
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
			if depth == 0 && strings.HasPrefix(s[i:], " "+word+" ") {
				return []string{strings.TrimSpace(s[:i]), strings.TrimSpace(s[i+len(word)+2:])}
			}
		}
	}
	return []string{s}
}

// 💡 resolveDispatch は生成コードのメソッドディスパッチ呼び出しを復元する
func (c *revCtx) resolveDispatch(args []string) (string, bool, error) {
	if len(args) < 2 {
		return "", false, c.errf("メソッドディスパッチ呼び出しが不正です")
	}
	obj := unwrapOuter(strings.TrimSpace(args[0]))
	obj = strings.TrimSuffix(obj, ".clone()")
	methodArg := strings.TrimSpace(args[1])
	methodArg = strings.TrimSuffix(methodArg, ".to_string()")
	methodArg = unwrapStrCall(methodArg)
	method, err := strconv.Unquote(methodArg)
	if err != nil {
		return "", false, c.errf("メソッド名が文字列リテラルでないディスパッチは未対応です")
	}
	rest := args[2:]
	// 💡 言語ごとの追加引数の包みを外す
	if c.lang == "c" && len(rest) >= 1 && regexp.MustCompile(`^\d+$`).MatchString(strings.TrimSpace(rest[0])) {
		rest = rest[1:] // 💡 個数
	} else if len(rest) == 1 {
		a := strings.TrimSpace(rest[0])
		if (strings.HasPrefix(a, "{") && strings.HasSuffix(a, "}")) ||
			(strings.HasPrefix(a, "[") && strings.HasSuffix(a, "]")) {
			inner := strings.TrimSpace(a[1 : len(a)-1])
			if inner == "" {
				rest = nil
			} else {
				rest = splitTop(inner, ',')
			}
		}
	}
	// 💡 クラスを特定する: コンストラクタ呼び出し / 変数のクラス / 一意なメソッド
	fnName := ""
	if m := regexp.MustCompile(`^([A-Z]\w*)\s*\(`).FindStringSubmatch(obj); m != nil {
		fnName = c.dispatch[m[1]+"."+method]
	}
	if fnName == "" && identRe.MatchString(obj) {
		if cls, ok := c.varClass[obj]; ok {
			fnName = c.dispatch[cls+"."+method]
		}
	}
	// 💡 _this / this は囲む lowering 関数（C_both 等）のクラスで特定する
	if fnName == "" && (obj == "_this" || obj == "this" || obj == "__uniObj") {
		if len(c.fnScopes) > 0 {
			if cls := c.fnScopes[len(c.fnScopes)-1].className; cls != "" {
				fnName = c.dispatch[cls+"."+method]
			}
		}
		if fnName == "" && len(c.classStack) > 0 {
			cls := c.classStack[len(c.classStack)-1].name
			fnName = c.dispatch[cls+"."+method]
		}
	}
	if fnName == "" {
		if cands := c.dispatchByMethod[method]; len(cands) == 1 {
			fnName = cands[0]
		}
	}
	if fnName == "" {
		// 💡 ヘルパー定義内（__uniObj）は通常のメンバー呼び出しへ。
		// ラムダフィールド等は uniCallMember のまま残し、ヘルパーに委ねる
		if obj == "__uniObj" {
			return obj + "." + method + "(" + strings.Join(rest, ", ") + ")", true, nil
		}
		if len(c.dispatchByMethod[method]) == 0 {
			return "uniCallMember(" + obj + ", \"" + method + "\", [" + strings.Join(rest, ", ") + "])", true, nil
		}
		return "", false, c.errf("メソッド %s のクラスを特定できないため逆変換できません", method)
	}
	all := append([]string{obj}, rest...)
	return fnName + "(" + strings.Join(all, ", ") + ")", true, nil
}

// 📌 引数・宣言の解析

// 💡 parseParams は各言語の引数列から引数名だけを取り出す
func (c *revCtx) parseParams(s string) ([]string, error) {
	s = strings.TrimSpace(s)
	if s == "" || s == "void" {
		return nil, nil
	}
	var out []string
	for _, p := range splitTop(s, ',') {
		p = strings.TrimSpace(p)
		if p == "" {
			continue
		}
		name, err := c.parseParam(p)
		if err != nil {
			return nil, err
		}
		if name != "" {
			out = append(out, name)
			c.declared[name] = true
		}
	}
	return out, nil
}

func (c *revCtx) parseParam(p string) (string, error) {
	orig := p
	// 💡 既定値は UniLang に無いため明示エラー（生成コードには現れない）
	if idx := topLevelIndex(p, '='); idx >= 0 && c.lang != "c" {
		// 💡 C の関数ポインタ等は別途弾く
		return "", c.errf("引数の既定値は未対応です: %s", orig)
	}
	switch c.lang {
	case "typescript":
		// 💡 name: Type / name?: Type
		if strings.HasPrefix(p, "...") {
			return "", c.errf("可変長引数は未対応です: %s", orig)
		}
		name := strings.TrimSpace(strings.SplitN(p, ":", 2)[0])
		name = strings.TrimSuffix(name, "?")
		name = strings.TrimPrefix(name, "public ")
		name = strings.TrimPrefix(name, "private ")
		name = strings.TrimPrefix(name, "readonly ")
		if !identRe.MatchString(name) {
			return "", c.errf("引数が未対応です: %s", orig)
		}
		return name, nil
	case "php":
		// 💡 Type $name / $name
		m := regexp.MustCompile(`\$(\w+)$`).FindStringSubmatch(p)
		if m == nil {
			return "", c.errf("引数が未対応です: %s", orig)
		}
		if strings.Contains(p, "&$") || strings.Contains(p, "...$") {
			return "", c.errf("参照・可変長引数は未対応です: %s", orig)
		}
		return m[1], nil
	case "rust":
		if p == "self" || p == "&self" || p == "&mut self" || p == "mut self" {
			// 💡 impl メソッドの self は UniLang の this に対応し引数から除く
			return "", nil
		}
		name := strings.TrimSpace(strings.SplitN(p, ":", 2)[0])
		name = strings.TrimPrefix(name, "mut ")
		if !identRe.MatchString(name) {
			return "", c.errf("引数が未対応です: %s", orig)
		}
		return name, nil
	case "kotlin":
		if strings.HasPrefix(p, "vararg ") {
			return "", c.errf("可変長引数は未対応です: %s", orig)
		}
		name := strings.TrimSpace(strings.SplitN(p, ":", 2)[0])
		name = strings.TrimPrefix(name, "val ")
		name = strings.TrimPrefix(name, "var ")
		if !identRe.MatchString(name) {
			return "", c.errf("引数が未対応です: %s", orig)
		}
		return name, nil
	case "swift":
		// 💡 label name: Type / _ name: Type / name: Type
		head := strings.TrimSpace(strings.SplitN(p, ":", 2)[0])
		fields := strings.Fields(head)
		if len(fields) == 0 {
			return "", c.errf("引数が未対応です: %s", orig)
		}
		name := fields[len(fields)-1]
		if strings.Contains(p, "...") || strings.Contains(p, "inout") {
			return "", c.errf("可変長・inout 引数は未対応です: %s", orig)
		}
		if !identRe.MatchString(name) {
			return "", c.errf("引数が未対応です: %s", orig)
		}
		return name, nil
	default:
		// 💡 Java/C#/C/C++: Type name 形式
		if strings.Contains(p, "...") && !c.generated {
			return "", c.errf("可変長引数は未対応です: %s", orig)
		}
		if strings.Contains(p, "*") {
			return "", c.errf("ポインタ引数は未対応です: %s", orig)
		}
		p = strings.ReplaceAll(p, "[]", "")
		fields := strings.Fields(p)
		// 💡 修飾子を取り除く
		var kept []string
		for _, f := range fields {
			switch f {
			case "final", "const", "ref", "out", "in", "params", "unsigned", "signed", "long", "short":
				if f == "ref" || f == "out" {
					return "", c.errf("参照引数は未対応です: %s", orig)
				}
				continue
			}
			kept = append(kept, f)
		}
		if len(kept) == 0 {
			return "", c.errf("引数が未対応です: %s", orig)
		}
		name := kept[len(kept)-1]
		name = strings.TrimPrefix(name, "&")
		name = strings.TrimSuffix(name, "[]")
		if !identRe.MatchString(name) {
			return "", c.errf("引数が未対応です: %s", orig)
		}
		return name, nil
	}
}

// 💡 topLevelIndex は最上位の文字位置を返す
func topLevelIndex(s string, target byte) int {
	depth := 0
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' {
			i++
			for i < len(s) && s[i] != c {
				if s[i] == '\\' {
					i++
				}
				i++
			}
			continue
		}
		switch c {
		case '(', '[', '{', '<':
			depth++
		case ')', ']', '}', '>':
			depth--
		default:
			if c == target && depth == 0 {
				// 💡 ==, <=, >=, != は対象外
				if target == '=' && i+1 < len(s) && s[i+1] == '=' {
					continue
				}
				return i
			}
		}
	}
	return -1
}

// 💡 trackVarClass は代入右辺のコンストラクタ呼び出しから変数のクラスを覚える
func (c *revCtx) trackVarClass(name, rhs string) {
	rhs = unwrapOuter(strings.TrimSpace(rhs))
	rhs = strings.TrimPrefix(rhs, "try ")
	if m := regexp.MustCompile(`^([A-Z]\w*)\s*\(`).FindStringSubmatch(rhs); m != nil {
		c.varClass[name] = m[1]
	}
}

// 📌 生成コードの検出と前置部・ラッパーの読み飛ばし

var helperNames = map[string]map[string]bool{
	"typescript": {"uniTypeParts": true, "uniTypeNameCompatible": true, "uniCheckType": true, "uni_str": true, "uniActualType": true, "uniStr": true, "uniPrint": true, "uniLen": true, "uniAdd": true},
	"javascript": {"uniTypeParts": true, "uniTypeNameCompatible": true, "uniCheckType": true, "uni_str": true, "uniActualType": true, "uniStr": true, "uniPrint": true, "uniLen": true, "uniAdd": true},
	"go":         {"uniTypeParts": true, "uniTypeNameCompatible": true, "uniCheckType": true, "uniPrint": true, "uniStr": true, "uniNum": true, "uniTruthy": true, "uniAdd": true, "uniSub": true, "uniMul": true, "uniDiv": true, "uniMod": true, "uniNeg": true, "uniEq": true, "uniNe": true, "uniLt": true, "uniLe": true, "uniGt": true, "uniGe": true, "uniLen": true, "uniRange": true, "uniList": true, "uniIndex": true, "uniSetIndex": true, "uniStrV": true, "uniInt": true, "uniPush": true, "uniDict": true, "uniCallMethod": true, "uniAwait": true},
	"rust":       {"s": true, "num": true, "truthy": true, "printv": true, "add": true, "sub": true, "mul": true, "div": true, "modv": true, "neg": true, "eq": true, "ne": true, "lt": true, "le": true, "gt": true, "ge": true, "lenv": true, "rangev": true, "list": true, "index": true, "setindex": true, "strv": true, "intv": true, "pushv": true, "uni_call_method": true, "uniCheckType": true, "uni_type_parts": true, "uni_actual_type": true, "uni_type_name_compatible": true, "uni_as_num": true, "uni_as_string": true, "uni_as_bool": true, "uni_make_task": true, "uni_task_id": true, "uni_task_str": true, "uni_await": true},
	"java":       {"s": true, "num": true, "truthy": true, "printv": true, "add": true, "sub": true, "mul": true, "div": true, "modv": true, "neg": true, "eq": true, "ne": true, "lt": true, "le": true, "gt": true, "ge": true, "lenv": true, "rangev": true, "list": true, "listOf": true, "index": true, "strv": true, "intv": true, "pushv": true, "dictOf": true, "setindex": true, "callMethod": true, "uniAwait": true, "uniTaskStr": true, "uniMakeTask": true, "uniIsTask": true, "uniTasks": true},
	"csharp":     {"S": true, "Num": true, "Truthy": true, "Print": true, "Add": true, "Sub": true, "Mul": true, "Div": true, "Mod": true, "Neg": true, "Eq": true, "Ne": true, "Lt": true, "Le": true, "Gt": true, "Ge": true, "Len": true, "Range": true, "ListOf": true, "ListLit": true, "Index": true, "Str": true, "Int": true, "Push": true, "DictOf": true, "SetIndex": true, "CallMethod": true, "UniAwait": true, "UniTaskStr": true},
	"kotlin":     {"uniStr": true, "uniNum": true, "uniTruthy": true, "uniPrint": true, "uniAdd": true, "uniSub": true, "uniMul": true, "uniDiv": true, "uniMod": true, "uniNeg": true, "uniEq": true, "uniNe": true, "uniLt": true, "uniLe": true, "uniGt": true, "uniGe": true, "uniLen": true, "uniRange": true, "uniList": true, "uniGet": true, "uniSet": true, "uniStrV": true, "uniInt": true, "uniPush": true, "uniCallMethod": true, "uniAwait": true, "uniTaskStr": true},
	"swift":      {"uniStr": true, "uniNum": true, "uniTruthy": true, "uniPrint": true, "uniAdd": true, "uniSub": true, "uniMul": true, "uniDiv": true, "uniMod": true, "uniNeg": true, "uniEq": true, "uniNe": true, "uniLt": true, "uniLe": true, "uniGt": true, "uniGe": true, "uniLen": true, "uniRange": true, "uniList": true, "uniGet": true, "uniSet": true, "uniStrV": true, "uniInt": true, "uniPush": true, "uniCallMethod": true, "uniAwait": true, "uniTaskStr": true},
	"c":          {"vmake": true, "vnull": true, "vbool": true, "vnum": true, "vstr": true, "vlist": true, "vdict": true, "uniToStr": true, "uniJoin": true, "uniNum": true, "uniTruthy": true, "uniPrint": true, "uniAdd": true, "uniSub": true, "uniMul": true, "uniDiv": true, "uniMod": true, "uniNeg": true, "uniEq": true, "uniNe": true, "uniLt": true, "uniLe": true, "uniGt": true, "uniGe": true, "uniLen": true, "uniRange": true, "uniListLen": true, "uniIndexNum": true, "uniGet": true, "uniSet": true, "uniStrV": true, "uniInt": true, "uniPush": true, "uniThrow": true, "uniCallMethod": true, "uniAwait": true, "uniTaskStr": true, "uniMakeTask": true, "uniIsTask": true, "uniTasks": true},
	"php":        {"uni_str": true, "uni_add": true, "uni_print": true, "uni_len": true, "uniCheckType": true, "uni_type_parts": true, "uni_actual_type": true, "uni_type_name_compatible": true},
	"python":     {"uni_str": true, "uni_add": true, "uni_print": true, "uni_len": true},
	"ruby":       {"uni_str": true, "uni_add": true, "uni_print": true, "uni_len": true},
	"cpp":        {"vnull": true, "vbool": true, "vnum": true, "vstr": true, "vlist": true, "vdict": true, "uniToStr": true, "uniNum": true, "uniTruthy": true, "uniPrint": true, "uniAdd": true, "uniSub": true, "uniMul": true, "uniDiv": true, "uniMod": true, "uniNeg": true, "uniEq": true, "uniNe": true, "uniLt": true, "uniLe": true, "uniGt": true, "uniGe": true, "uniLen": true, "uniRange": true, "uniList": true, "uniGet": true, "uniSet": true, "uniStrV": true, "uniInt": true, "uniPush": true, "uniCallMethod": true},
}

// 💡 detectGenerated は generate 出力のランタイム前置部を検出する
func detectGenerated(lang, src string) bool {
	markers := map[string][]string{
		"rust":       {"enum V {", "fn printv("},
		"java":       {"static Object printv", "static String s(Object"},
		"csharp":     {"static object Print(params", "static string S(object"},
		"kotlin":     {"fun uniPrint("},
		"swift":      {"func uniPrint(", "typealias V = Any?"},
		"c":          {"static V uniPrint(", "typedef struct V"},
		"cpp":        {"static V uniPrint(", "struct V {"},
		"php":        {"function uni_str(", "function uniCheckType("},
		"typescript": {"function uniCheckType(", "function uniStr(", "function uni_str("},
		"javascript": {"function uniStr("},
		"python":     {"def uni_str("},
		"ruby":       {"def uni_str("},
		"go":         {"func uniCheckType(", "func uniPrint("},
	}
	for _, m := range markers[lang] {
		if strings.Contains(src, m) {
			return true
		}
	}
	return false
}

// 💡 blockEnd は start 行の { に対応する閉じ行の番号を返す
func blockEnd(lines []string, start int) int {
	depth := 0
	started := false
	for i := start; i < len(lines); i++ {
		d := braceDelta(lines[i])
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

var dispatchRe = regexp.MustCompile(`"(\w+)\.(\w+)"\s*(?:=>|->|:|\)\s*return).*?(\w+)\(obj`)
var dispatchCRe = regexp.MustCompile(`strcmp\(cls, "(\w+)"\) == 0 && strcmp\(name, "(\w+)"\) == 0\) return (\w+)\(obj`)

// 💡 prescanDispatch は生成コードのメソッドディスパッチ表を読み取る
func (c *revCtx) prescanDispatch(lines []string) {
	for _, line := range lines {
		for _, re := range []*regexp.Regexp{dispatchRe, dispatchCRe} {
			if m := re.FindStringSubmatch(line); m != nil {
				key := m[1] + "." + m[2]
				c.dispatch[key] = m[3]
				c.dispatchByMethod[m[2]] = append(c.dispatchByMethod[m[2]], m[3])
			}
		}
	}
}

var mainRes = map[string]*regexp.Regexp{
	"rust":   regexp.MustCompile(`^fn\s+main\s*\(\s*\)\s*\{`),
	"java":   regexp.MustCompile(`^(?:public\s+)?static\s+void\s+main\s*\(`),
	"csharp": regexp.MustCompile(`^(?:public\s+|private\s+)?static\s+(?:void|int|Task)\s+Main\s*\(`),
	"kotlin": regexp.MustCompile(`^fun\s+main\s*\(`),
	"c":      regexp.MustCompile(`^(?:int|void)\s+main\s*\(`),
	"cpp":    regexp.MustCompile(`^(?:int|void)\s+main\s*\(`),
}

// 💡 prescanWrappers は main・ラッパークラス・namespace・Swift外枠do を読み飛ばし対象にする
func (c *revCtx) prescanWrappers(lines []string) map[int]string {
	rewrite := map[int]string{}
	trimmed := make([]string, len(lines))
	for i, l := range lines {
		trimmed[i] = strings.TrimSpace(stripLineComment(l, "//"))
	}
	if c.lang == "typescript" {
		// 💡 生成コードの (async () => { ... })(); 外枠を外す
		for i, t := range trimmed {
			if t == "(async () => {" || t == "})();" {
				c.skipLines[i] = true
			}
		}
	}
	mainIdx := -1
	if re, ok := mainRes[c.lang]; ok {
		for i, t := range trimmed {
			if re.MatchString(t) && strings.Contains(t, "{") {
				mainIdx = i
				break
			}
		}
	}
	if mainIdx >= 0 {
		end := blockEnd(lines, mainIdx)
		header := trimmed[mainIdx]
		rest := strings.TrimSpace(header[strings.Index(header, "{")+1:])
		if rest != "" && rest != "}" {
			// 💡 一行 main は中身だけを残す
			rewrite[mainIdx] = strings.TrimSuffix(rest, "}")
			if end != mainIdx {
				c.skipLines[end] = true
			}
		} else {
			c.skipLines[mainIdx] = true
			c.skipLines[end] = true
			// 💡 main 末尾の return 0; / return; は落とす
			for i := end - 1; i > mainIdx; i-- {
				if trimmed[i] == "" {
					continue
				}
				if trimmed[i] == "return 0;" || trimmed[i] == "return;" || trimmed[i] == "return 0" {
					c.skipLines[i] = true
				}
				break
			}
		}
		// 💡 main を含むクラス（Java/C#）と namespace は外枠として外す
		if c.lang == "java" || c.lang == "csharp" || c.lang == "cpp" {
			for i, t := range trimmed {
				if i >= mainIdx {
					break
				}
				isWrapper := regexp.MustCompile(`^(?:public\s+|private\s+|internal\s+|final\s+|sealed\s+|abstract\s+)*class\s+(?:Main|Program)\b`).MatchString(t) ||
					regexp.MustCompile(`^namespace\s+[\w.]+\s*\{`).MatchString(t)
				isClass := regexp.MustCompile(`^(?:public\s+|private\s+|internal\s+|final\s+|sealed\s+|abstract\s+)*class\s+\w+`).MatchString(t)
				if strings.Contains(t, "{") {
					end := blockEnd(lines, i)
					if end > mainIdx && isWrapper {
						c.skipLines[i] = true
						c.skipLines[end] = true
					} else if end > mainIdx && isClass {
						// 💡 通常クラス内の main はクラスを閉じて本体を外へ出す
						if prev, ok := rewrite[mainIdx]; ok && strings.TrimSpace(prev) != "" {
							rewrite[mainIdx] = "}\n" + prev
						} else {
							rewrite[mainIdx] = "}"
						}
						delete(c.skipLines, mainIdx)
						c.skipLines[end] = true
					}
				}
			}
		}
	}
	if c.lang == "swift" {
		// 💡 未捕捉例外を表示する外枠 do-catch を外す
		depthBefore := make([]int, len(lines))
		d := 0
		for i, l := range lines {
			depthBefore[i] = d
			d += braceDelta(l)
		}
		for i, t := range trimmed {
			if t != "do {" || depthBefore[i] != 0 {
				continue
			}
			end := blockEnd(lines, i)
			uncaught := false
			for x := i; x <= end && x < len(lines); x++ {
				if strings.Contains(lines[x], "未捕捉の例外") {
					uncaught = true
				}
			}
			if !uncaught {
				continue
			}
			// 💡 本体は残し、do 行と外枠 catch 以降を落とす
			c.skipLines[i] = true
			for x := i + 1; x <= end && x < len(lines); x++ {
				if depthBefore[x] == 1 && strings.HasPrefix(trimmed[x], "} catch") {
					for y := x; y <= end && y < len(lines); y++ {
						c.skipLines[y] = true
					}
					break
				}
			}
		}
	}
	return rewrite
}

// 💡 prescanGeneratedTry は生成コードの例外機構を try/catch 形へ書き換える
func (c *revCtx) prescanGeneratedTry(lines []string, rewrite map[int]string) {
	trimmed := make([]string, len(lines))
	for i, l := range lines {
		trimmed[i] = strings.TrimSpace(stripLineComment(l, "//"))
	}
	nextMeaningful := func(i int) int {
		for j := i + 1; j < len(lines); j++ {
			if trimmed[j] != "" {
				return j
			}
		}
		return -1
	}
	for i, t := range trimmed {
		// 💡 Go: func(){ defer finally; defer recover catch; body }()
		if c.lang == "go" && t == "func() {" {
			end := blockEnd(lines, i)
			var fin, catch, body []string
			catchVar := "_e"
			j := i + 1
			ok := false
			for j < end && strings.HasPrefix(trimmed[j], "defer func() {") {
				dend := blockEnd(lines, j)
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
					c.skipLines[x] = true
				}
				continue
			}
		}
		// 💡 Swift: do { defer { fin } do { body } catch ... }
		if c.lang == "swift" && t == "do {" && i+1 < len(lines) && trimmed[i+1] == "defer {" {
			end := blockEnd(lines, i)
			dend := blockEnd(lines, i+1)
			fin := lines[i+2 : dend]
			inner := dend + 1
			if inner < end && trimmed[inner] == "do {" {
				iend := blockEnd(lines, inner)
				var body, catch []string
				catchVar := "_e"
				mode := "body"
				for x := inner + 1; x < iend; x++ {
					lt := trimmed[x]
					if strings.Contains(lt, "catch let _ex as UniThrow") {
						mode = "catch"
						continue
					}
					if lt == "} catch {" {
						mode = "skip"
						continue
					}
					if m := regexp.MustCompile(`^var\s+(\w+)\s*:\s*V\s*=\s*_ex\.value`).FindStringSubmatch(lt); m != nil {
						catchVar = m[1]
						continue
					}
					if strings.HasPrefix(lt, "var ") && strings.Contains(lt, "\\(error)") {
						continue
					}
					switch mode {
					case "body":
						body = append(body, lines[x])
					case "catch":
						catch = append(catch, lines[x])
					}
				}
				var out []string
				out = append(out, "try {")
				out = append(out, body...)
				if catch != nil {
					out = append(out, "} catch "+catchVar+" {")
					out = append(out, catch...)
				}
				out = append(out, "} finally {")
				out = append(out, fin...)
				out = append(out, "}")
				rewrite[i] = strings.Join(out, "\n")
				for x := i + 1; x <= end; x++ {
					c.skipLines[x] = true
				}
				continue
			}
		}
		// 💡 Rust/C/C++: try/catch 直後の { ... } ブロックは finally
		if (c.lang == "rust" || c.lang == "c" || c.lang == "cpp") && t == "{" && i > 0 {
			// 💡 直前の意味のある行が catch ブロックの閉じである場合のみ
			prev := ""
			for x := i - 1; x >= 0; x-- {
				if trimmed[x] != "" {
					prev = trimmed[x]
					break
				}
			}
			if prev == "}" {
				// 💡 生成コードでは finally ブロックとして扱う（手書きの裸ブロックも同様）
				if c.generated {
					rewrite[i] = "finally {"
					continue
				}
			}
		}
		// 💡 Rust: catch_unwind 形式
		if c.lang == "rust" && strings.Contains(t, "catch_unwind") {
			rewrite[i] = "try {"
			end := blockEnd(lines, i)
			catchVar := "_e"
			depth := 0
			depthBefore := map[int]int{}
			for j := i; j <= end && j < len(lines); j++ {
				depthBefore[j] = depth
				depth += braceDelta(lines[j])
			}
			for j := i + 1; j <= end && j < len(lines); j++ {
				if depthBefore[j] == 1 && strings.HasPrefix(trimmed[j], "Err(_ex) =>") {
					for k := j + 1; k <= end && k < len(lines); k++ {
						if m := regexp.MustCompile(`let\s+mut\s+(\w+)\s*:`).FindStringSubmatch(trimmed[k]); m != nil && strings.Contains(trimmed[k], "_ex") {
							catchVar = m[1]
							c.skipLines[k] = true
						}
						break
					}
					break
				}
			}
			for j := i + 1; j <= end && j < len(lines); j++ {
				if depthBefore[j] != 1 {
					continue
				}
				if strings.HasPrefix(trimmed[j], "}))") {
					rewrite[j] = "} catch " + catchVar + " {"
				}
				if strings.HasPrefix(trimmed[j], "Ok(_) =>") || strings.HasPrefix(trimmed[j], "Err(_ex) =>") {
					c.skipLines[j] = true
				}
			}
			// 💡 Err ブロックの閉じが catch の閉じになり、match の閉じは落とす
			c.skipLines[end] = true
			continue
		}
		// 💡 C: setjmp 形式
		if c.lang == "c" && strings.HasPrefix(t, "uniJmpTop++") {
			c.skipLines[i] = true
			continue
		}
		if c.lang == "c" && strings.Contains(t, "setjmp(") {
			rewrite[i] = "try {"
			continue
		}
		if c.lang == "c" && strings.HasPrefix(t, "uniJmpTop--") {
			c.skipLines[i] = true
			continue
		}
		if c.lang == "c" && t == "} else {" {
			// 💡 直後が V e = uniThrown; なら catch へ変換する
			n := nextMeaningful(i)
			if n >= 0 {
				if m := regexp.MustCompile(`^V\s+(\w+)\s*=\s*uniThrown;`).FindStringSubmatch(trimmed[n]); m != nil {
					rewrite[i] = "} catch " + m[1] + " {"
					c.skipLines[n] = true
					continue
				}
			}
		}
		// 💡 Swift: do / catch let _ex as UniThrow 形式
		if c.lang == "swift" && strings.Contains(t, "catch let _ex as UniThrow") && !c.skipLines[i] {
			catchVar := "_e"
			n := nextMeaningful(i)
			if n >= 0 {
				if m := regexp.MustCompile(`^var\s+(\w+)\s*:\s*V\s*=\s*_ex\.value`).FindStringSubmatch(trimmed[n]); m != nil {
					catchVar = m[1]
					c.skipLines[n] = true
				}
			}
			if strings.HasPrefix(t, "}") {
				rewrite[i] = "} catch " + catchVar + " {"
			} else {
				rewrite[i] = "catch " + catchVar + " {"
			}
			// 💡 続く汎用 catch ブロックは重複するため落とす
			depth := 1
			for j := i + 1; j < len(lines); j++ {
				if depth == 1 && trimmed[j] == "} catch {" {
					// 💡 汎用 catch の開始から閉じの直前まで落とし、閉じは残す
					d2 := 1
					end := j
					for k := j + 1; k < len(lines); k++ {
						d2 += braceDelta(lines[k])
						if d2 <= 0 {
							end = k
							break
						}
					}
					for x := j; x < end; x++ {
						c.skipLines[x] = true
					}
					rewrite[end] = "}"
					break
				}
				depth += braceDelta(lines[j])
				if depth <= 0 {
					break
				}
			}
			continue
		}
		// 💡 Java/C#/Kotlin/C++/PHP: catch (... _ex) + 次行のメッセージ取り出し
		if strings.Contains(t, "catch") && strings.Contains(t, "_ex") {
			n := nextMeaningful(i)
			if n >= 0 {
				patterns := []*regexp.Regexp{
					regexp.MustCompile(`^(?:Object|object|var|V|String|string)\s+(\w+)\s*=\s*_ex\d*\.(?:getMessage\(\)|Message|message);?$`),
					regexp.MustCompile(`^var\s+(\w+)\s*:\s*Any\?\s*=\s*_ex\d*\.message;?$`),
					regexp.MustCompile(`^V\s+(\w+)\s*=\s*_ex\d*;?$`),
					regexp.MustCompile(`^\$(\w+)\s*=\s*\$_ex->getMessage\(\);?$`),
				}
				for _, re := range patterns {
					if m := re.FindStringSubmatch(trimmed[n]); m != nil {
						if strings.HasPrefix(t, "}") {
							rewrite[i] = "} catch " + m[1] + " {"
						} else {
							rewrite[i] = "catch " + m[1] + " {"
						}
						c.skipLines[n] = true
						break
					}
				}
			}
		}
	}
}

// 💡 prescanGeneratedFor は生成コードの反復形式（_item 経由・C の裸ブロック）を吸収する
func (c *revCtx) prescanGeneratedFor(lines []string, rewrite map[int]string) {
	trimmed := make([]string, len(lines))
	for i, l := range lines {
		trimmed[i] = strings.TrimSpace(stripLineComment(l, "//"))
	}
	nextMeaningful := func(i int) int {
		for j := i + 1; j < len(lines); j++ {
			if trimmed[j] != "" {
				return j
			}
		}
		return -1
	}
	for i, t := range trimmed {
		// 💡 Kotlin/Swift/C++: for (_itemN in ...) { var x = _itemN
		if m := regexp.MustCompile(`_item(\d+)`).FindStringSubmatch(t); m != nil && strings.HasPrefix(t, "for") {
			n := nextMeaningful(i)
			if n >= 0 {
				declRe := regexp.MustCompile(`^(?:var|let|val|V|auto|Object|object)\s+(\w+)(?:\s*:[^=]+)?\s*=\s*_item` + m[1] + `;?$`)
				if dm := declRe.FindStringSubmatch(trimmed[n]); dm != nil {
					rewrite[i] = strings.Replace(t, "_item"+m[1], dm[1], 1)
					c.skipLines[n] = true
					continue
				}
			}
		}
		// 💡 C: { V _iterN = xs; for (int _iN = 0; ... uniListLen(_iterN) ...) { V x = uniIndexNum(_iterN, _iN);
		if c.lang == "c" {
			if m := regexp.MustCompile(`^\{\s*V\s+(_iter\d+)\s*=\s*(.+);$`).FindStringSubmatch(t); m != nil {
				n1 := nextMeaningful(i)
				if n1 < 0 || !strings.Contains(trimmed[n1], "uniListLen("+m[1]+")") {
					continue
				}
				n2 := nextMeaningful(n1)
				if n2 < 0 {
					continue
				}
				dm := regexp.MustCompile(`^V\s+(\w+)\s*=\s*uniIndexNum\(` + m[1] + `,`).FindStringSubmatch(trimmed[n2])
				if dm == nil {
					continue
				}
				rewrite[i] = "for (" + dm[1] + " in " + strings.TrimSpace(m[2]) + ") {"
				c.skipLines[n1] = true
				c.skipLines[n2] = true
				// 💡 裸ブロックの閉じ括弧を落とす（for の閉じは残す）
				end := blockEnd(lines, i)
				c.skipLines[end] = true
			}
		}
	}
}

// 📌 波括弧言語の変換本体

func newRevCtx(lang, src string) *revCtx {
	return &revCtx{
		lang:             lang,
		src:              src,
		generated:        detectGenerated(lang, src),
		declared:         map[string]bool{},
		varClass:         map[string]string{},
		dispatch:         map[string]string{},
		dispatchByMethod: map[string][]string{},
		skipLines:        map[int]bool{},
		staticInits:      map[string]string{},
		staticInitSkip:   map[int]bool{},
		staticFields:     map[string]string{},
		staticVars:       map[string]bool{},
		staticVarEmitted: map[string]bool{},
		rubyInserted:     map[int]int{},
		skipDepth:        -1,
		classFields:      map[string]map[string]bool{},
		classMethods:     map[string]map[string]bool{},
	}
}

// 💡 prescanStaticInits は null/無初期化で宣言された静的・グローバル変数へ、
// 後続のリテラル代入（A.count = 0 等）を初期化子として寄せる。
// 型検査で null と数値の加算にならないようにするため
func (c *revCtx) prescanStaticInits(lines []string) {
	declNull := map[string]bool{}
	classFieldNull := map[string]bool{}
	literal := regexp.MustCompile(`^(-?\d+(?:\.\d+)?|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|true|false|null|nil|None|\[.*\]|\{.*\}|V::Num\(-?[\d.]+\)|vnum\(-?[\d.]+\))$`)
	depth := 0
	curClass := ""
	classDepth := -1
	for i, raw := range lines {
		t := strings.TrimSpace(stripLineComment(raw, "//"))
		if t == "" {
			continue
		}
		if m := regexp.MustCompile(`^(?:public\s+|private\s+|internal\s+|final\s+|open\s+|abstract\s+|sealed\s+|data\s+)*(?:class|struct|interface|trait)\s+(\w+)`).FindStringSubmatch(t); m != nil && strings.Contains(t, "{") {
			curClass = m[1]
			classDepth = depth
		}
		// 💡 宣言（null / 無初期化）
		if m := regexp.MustCompile(`^thread_local!\s*\{\s*static\s+UNI_STATIC_(\w+)\s*:`).FindStringSubmatch(t); m != nil {
			declNull[m[1]] = true
		} else if m := regexp.MustCompile(`^(?:var|let|val)\s+(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(null|nil|None))?;?$`).FindStringSubmatch(t); m != nil {
			// 💡 初期化子なし、または null 初期化の宣言
			if !strings.Contains(t, "=") || m[2] != "" {
				declNull[m[1]] = true
			}
		} else if m := regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+|readonly\s+)*static\s+(\w+)[?!]?(?:\s*:\s*[^=]+)?(?:\s*=\s*(null|nil|undefined))?;?$`).FindStringSubmatch(t); m != nil && c.lang == "typescript" {
			name := m[1]
			if curClass != "" {
				classFieldNull[curClass+"."+name] = true
				declNull[curClass+"_"+name] = true
				if c.lang == "php" {
					c.staticFields[curClass+"_"+name] = curClass + "." + name
				}
			}
			declNull[name] = true
		} else if m := regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+|internal\s+)*(?:static\s+)(?:[\w:<>\[\], ?*&]+\s+)?\$?(\w+)\s*(?:=\s*(null|nil))?;?$`).FindStringSubmatch(t); m != nil && !strings.Contains(t, "(") {
			// 💡 static フィールド宣言（TS: static count: any; / PHP: public static $count; 等）
			name := m[1]
			if curClass != "" {
				classFieldNull[curClass+"."+name] = true
				declNull[curClass+"_"+name] = true
				if c.lang == "php" {
					c.staticFields[curClass+"_"+name] = curClass + "." + name
				}
			}
			declNull[name] = true
		} else if m := regexp.MustCompile(`^V\s+(\w+)\s*;$`).FindStringSubmatch(t); m != nil {
			declNull[m[1]] = true
		} else if m := regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+|internal\s+|final\s+|const\s+)*[\w:]+(?:<[^>]*>)?(?:\[\])?\s+(\w+)\s*(?:=\s*(null|nil))?;?$`).FindStringSubmatch(t); m != nil && !strings.Contains(t, "(") {
			if !strings.Contains(t, "=") || m[2] != "" {
				declNull[m[1]] = true
			}
		}
		// 💡 代入（最上位 / main 直下のみ、リテラルのみ寄せる）
		if depth <= 1 {
			if m := regexp.MustCompile(`^([A-Z]\w*)\.(\w+)\s*=\s*(.+?);?$`).FindStringSubmatch(t); m != nil {
				key := m[1] + "." + m[2]
				if classFieldNull[key] && c.staticInits[key] == "" && literal.MatchString(strings.TrimSpace(m[3])) {
					c.staticInits[key] = strings.TrimSpace(m[3])
					c.staticInitSkip[i] = true
				}
			} else if m := regexp.MustCompile(`^(\w+)\s*=\s*(.+?);?$`).FindStringSubmatch(t); m != nil {
				if declNull[m[1]] && c.staticInits[m[1]] == "" && literal.MatchString(strings.TrimSpace(m[2])) {
					c.staticInits[m[1]] = strings.TrimSpace(m[2])
					c.staticInitSkip[i] = true
				}
			}
		}
		depth += braceDelta(t)
		if curClass != "" && depth <= classDepth {
			curClass = ""
			classDepth = -1
		}
	}
}

// 💡 braceToUni は TypeScript/PHP/Rust/Java/C#/Kotlin/Swift/C/C++ の部分集合を変換する
func braceToUni(lang, src string) (string, error) {
	if lang == "php" {
		// 💡 Counter::$make 形式をグローバル変数へ寄せる
		src = regexp.MustCompile(`([A-Z]\w*)::\$(\w+)`).ReplaceAllString(src, "${1}_$2")
		// 💡 async 本体の UniTask 外枠を外す
		lines := strings.Split(src, "\n")
		var out []string
		for i := 0; i < len(lines); i++ {
			if i+1 < len(lines) && strings.Contains(lines[i], "function ") && strings.HasPrefix(strings.TrimSpace(lines[i+1]), "return new UniTask(function() use (") {
				out = append(out, "async "+strings.TrimSpace(lines[i]))
				i++
				for i+1 < len(lines) && strings.TrimSpace(lines[i+1]) != "});" {
					i++
					out = append(out, lines[i])
				}
				i++
				continue
			}
			out = append(out, lines[i])
		}
		src = strings.Join(out, "\n")
	}
	if lang == "rust" {
		// 💡 thread_local 静的フィールドの読み書きをグローバル変数へ寄せる
		lines := strings.Split(src, "\n")
		for i, l := range lines {
			if m := regexp.MustCompile(`^(\s*)\{ let _uni_v = (.+); UNI_STATIC_(\w+)\.with\(\|c\| \*c\.borrow_mut\(\) = _uni_v\); \}$`).FindStringSubmatch(l); m != nil {
				lines[i] = m[1] + m[3] + " = " + m[2] + ";"
			}
		}
		src = strings.Join(lines, "\n")
		// 💡 async 本体の __uni_impl を async fn へ戻し、wrapper を落とす
		{
			lines := strings.Split(src, "\n")
			var out []string
			for i := 0; i < len(lines); i++ {
				t := strings.TrimSpace(lines[i])
				if m := regexp.MustCompile(`^fn\s+(\w+)__uni_impl\((.*)\)\s*->\s*V\s*\{$`).FindStringSubmatch(t); m != nil {
					params := strings.ReplaceAll(m[2], "__uni_arg", "")
					out = append(out, "async fn "+m[1]+"("+params+") -> V {")
					continue
				}
				if m := regexp.MustCompile(`^fn\s+(\w+)\((.*)\)\s*->\s*V\s*\{$`).FindStringSubmatch(t); m != nil && i+2 < len(lines) && strings.Contains(lines[i+1], "uni_make_task(Box::new(move || "+m[1]+"__uni_impl(") {
					i += 2
					continue
				}
				if m := regexp.MustCompile(`^let mut (\w+): V = (\w+)__uni_arg;$`).FindStringSubmatch(t); m != nil && m[1] == m[2] {
					continue
				}
				out = append(out, lines[i])
			}
			src = strings.Join(out, "\n")
		}
		src = regexp.MustCompile(`UNI_STATIC_(\w+)\.with\(\|c\| c\.borrow\(\)(?:\.clone\(\))?\)`).ReplaceAllString(src, "$1")
	}
	if lang == "csharp" {
		// 💡 予約語エスケープ @base を戻す
		src = replaceOutsideStrings(src, regexp.MustCompile(`@(\w+)`), "$1")
	}
	// 💡 async 本体の __uni_impl を async 関数へ戻し、wrapper/thunk を落とす
	if lang == "java" || lang == "csharp" || lang == "kotlin" || lang == "swift" || lang == "c" || lang == "cpp" {
		lines := strings.Split(src, "\n")
		var out []string
		for i := 0; i < len(lines); i++ {
			t := strings.TrimSpace(lines[i])
			// 💡 C thunk 定義とプロトタイプ
			if strings.Contains(t, "__uni_thunk(") {
				if strings.HasSuffix(t, ";") {
					continue
				}
				if strings.HasSuffix(t, "{") {
					depth := 1
					for i+1 < len(lines) && depth > 0 {
						i++
						depth += braceDelta(lines[i])
					}
					continue
				}
			}
			// 💡 wrapper 定義（次行が UniTask/uniMakeTask を返す）
			if i+1 < len(lines) && (strings.Contains(lines[i+1], "return new UniTask(") || strings.Contains(lines[i+1], "return UniTask {") || strings.Contains(lines[i+1], "return uniMakeTask(")) && strings.Contains(t, "(") && strings.HasSuffix(t, "{") {
				depth := 1
				i++
				for i+1 < len(lines) && depth > 0 {
					i++
					depth += braceDelta(lines[i])
				}
				continue
			}
			if lang == "c" && i+2 < len(lines) && strings.Contains(lines[i+2], "return uniMakeTask(") && strings.HasSuffix(t, "{") {
				depth := 1
				i++
				for i+1 < len(lines) && depth > 0 {
					i++
					depth += braceDelta(lines[i])
				}
				continue
			}
			// 💡 impl プロトタイプ
			if strings.Contains(t, "__uni_impl(") && strings.HasSuffix(t, ";") {
				continue
			}
			if strings.Contains(t, "__uni_impl(") && strings.HasSuffix(t, "{") {
				h := strings.Replace(t, "__uni_impl", "", 1)
				h = strings.ReplaceAll(h, "__uni_arg", "")
				switch lang {
				case "java", "csharp":
					h = strings.Replace(h, "static ", "static async ", 1)
				case "kotlin":
					h = "suspend " + h
				case "swift":
					h = strings.Replace(h, ") throws", ") async throws", 1)
				case "c", "cpp":
					h = "async " + h
				}
				out = append(out, h)
				continue
			}
			if m := regexp.MustCompile(`^(?:var|let) (\w+)(?:: [^=]+)? = (\w+)__uni_arg$`).FindStringSubmatch(t); m != nil && m[1] == m[2] {
				continue
			}
			out = append(out, lines[i])
		}
		src = strings.Join(out, "\n")
	}
	c := newRevCtx(lang, src)
	lines := revLines(src, false)
	c.prescanDispatch(lines)
	c.prescanStaticInits(lines)
	rewrite := c.prescanWrappers(lines)
	c.prescanGeneratedTry(lines, rewrite)
	c.prescanGeneratedFor(lines, rewrite)
	for i, raw := range lines {
		c.lineNo = i + 1
		if c.staticInitSkip[i] {
			continue
		}
		if c.skipLines[i] {
			if c.skipDepth >= 0 {
				c.depth += braceDelta(raw)
				if c.depth <= c.skipDepth {
					c.skipDepth = -1
				}
			}
			continue
		}
		content := raw
		if r, ok := rewrite[i]; ok {
			content = r
		}
		markers := []string{"//"}
		if lang == "php" {
			markers = append(markers, "#")
		}
		content = strings.TrimSpace(stripLineComment(content, markers...))
		if content == "" {
			continue
		}
		if strings.Contains(content, "\n") {
			for _, part := range strings.Split(content, "\n") {
				part = strings.TrimSpace(part)
				if part == "" {
					continue
				}
				if err := c.processLine(part); err != nil {
					return "", err
				}
			}
			continue
		}
		if c.skipDepth >= 0 {
			c.depth += braceDelta(content)
			if c.depth <= c.skipDepth {
				c.skipDepth = -1
			}
			continue
		}
		if m := regexp.MustCompile(`^thread_local!\s*\{\s*static\s+UNI_STATIC_(\w+)\s*:`).FindStringSubmatch(content); m != nil {
			// 💡 Rust の静的フィールド宣言をグローバル変数として出す
			init := c.staticInits[m[1]]
			if init == "" {
				init = "null"
			} else {
				v, err := c.expr(init)
				if err != nil {
					return "", err
				}
				init = v
			}
			c.declared[m[1]] = true
			c.emit("let " + m[1] + " = " + init)
			continue
		}
		if c.isPreludeLine(content) {
			if braceDelta(content) > 0 {
				c.skipDepth = c.depth
				c.depth += braceDelta(content)
				if c.depth <= c.skipDepth {
					c.skipDepth = -1
				}
			}
			continue
		}
		// 💡 一行に複数文がある場合は最上位の ; で分ける
		parts := splitTop(content, ';')
		if len(parts) > 1 {
			nonEmpty := 0
			for _, p := range parts {
				if strings.TrimSpace(p) != "" {
					nonEmpty++
				}
			}
			if nonEmpty > 1 && !strings.HasPrefix(content, "for") {
				for _, p := range parts {
					p = strings.TrimSpace(p)
					if p == "" {
						continue
					}
					if err := c.processLine(p); err != nil {
						return "", err
					}
				}
				continue
			}
		}
		if err := c.processLine(content); err != nil {
			return "", err
		}
	}
	if c.depth != 0 {
		return "", fmt.Errorf("%s逆変換: ブロックが閉じていません（深さ %d）", lang, c.depth)
	}
	return strings.Join(c.out, "\n") + "\n", nil
}

// 💡 inClassDirect はクラス直下にいるか調べる
func (c *revCtx) inClassDirect() bool {
	return len(c.classStack) > 0 && c.depth == c.classStack[len(c.classStack)-1].depthBefore+1
}

// 💡 openBlock はブロック開始行を出す
func (c *revCtx) openBlock(line string, loopInc *string) {
	c.emit(line)
	if loopInc != nil {
		c.loops = append(c.loops, revLoop{depthBefore: c.depth, inc: *loopInc})
	}
	c.depth++
}

// 💡 closeBlock はブロック終了行を出す（古典的 for の増分を前に挿入）
func (c *revCtx) closeBlock() {
	if len(c.loops) > 0 && c.loops[len(c.loops)-1].depthBefore == c.depth-1 {
		loop := c.loops[len(c.loops)-1]
		c.loops = c.loops[:len(c.loops)-1]
		if loop.inc != "" {
			c.emit(loop.inc)
		}
	}
	if len(c.classStack) > 0 && c.classStack[len(c.classStack)-1].depthBefore == c.depth-1 {
		c.classStack = c.classStack[:len(c.classStack)-1]
	}
	if len(c.fnScopes) > 0 && c.fnScopes[len(c.fnScopes)-1].depthBefore == c.depth-1 {
		c.fnScopes = c.fnScopes[:len(c.fnScopes)-1]
		c.curFn = ""
	}
	c.depth--
	c.emit("}")
}

// 💡 processRest は { の後ろに続く同一行の文を処理してブロックを閉じる
func (c *revCtx) processRest(rest string) error {
	rest = strings.TrimSpace(rest)
	if rest == "" {
		return nil
	}
	if rest == "}" {
		c.closeBlock()
		return nil
	}
	closeAfter := strings.HasSuffix(rest, "}")
	if closeAfter {
		rest = strings.TrimSpace(rest[:len(rest)-1])
	}
	// 💡 try { A } catch e { B } のような一行形式を分ける
	for _, sep := range []string{"} catch", "} else"} {
		if idx := strings.Index(rest, sep); idx >= 0 && !insideString(rest, idx) {
			left := strings.TrimSpace(rest[:idx])
			right := strings.TrimSpace(rest[idx:])
			if left != "" {
				for _, part := range splitTop(left, ';') {
					part = strings.TrimSpace(part)
					if part == "" {
						continue
					}
					if err := c.processLine(part); err != nil {
						return err
					}
				}
			}
			if err := c.processLine(right); err != nil {
				return err
			}
			if closeAfter {
				c.closeBlock()
			}
			return nil
		}
	}
	for _, p := range splitTop(rest, ';') {
		p = strings.TrimSpace(p)
		if p == "" {
			continue
		}
		if err := c.processLine(p); err != nil {
			return err
		}
	}
	if closeAfter {
		c.closeBlock()
	}
	return nil
}

var (
	directiveRes = []*regexp.Regexp{
		regexp.MustCompile(`^#(include|pragma|define|undef|ifdef|ifndef|endif|else|error)\b`),
		regexp.MustCompile(`^(using|import|package)\s+[\w.*]+;?$`),
		regexp.MustCompile(`^using\s+namespace\s+\w+;?$`),
		regexp.MustCompile(`^declare\s*\(.*\);?$`),
		regexp.MustCompile(`^<\?php$`),
		regexp.MustCompile(`^\?>$`),
		regexp.MustCompile(`^(public|private|protected):$`),
		regexp.MustCompile(`^@\w+(\(.*\))?$`),
		regexp.MustCompile(`^#\[.*\]$`),
	}
	unsupportedStmtRe = regexp.MustCompile(`^(goto|enum|protocol|extension|union|typedef|template|defer|guard|yield|synchronized|namespace|companion|sealed|abstract\s+class|data\s+class|record|event|delegate|operator|friend|asm|volatile|register|extern)\b`)
)

// 💡 isPreludeLine は生成コードの前置部（ヘルパー定義等）か調べる
func (c *revCtx) isPreludeLine(content string) bool {
	if !c.generated {
		return false
	}
	if strings.Contains(content, "std::panic::set_hook") {
		return true
	}
	if regexp.MustCompile(`^(typedef|typealias|struct UniThrow|final class Uni(List|Dict)|enum V\b|static jmp_buf|static int uniJmpTop|static V uniThrown)`).MatchString(content) {
		return true
	}
	if c.lang == "c" || c.lang == "cpp" {
		// 💡 struct V / typedef struct Impl 等の型定義ブロック
		if regexp.MustCompile(`^(typedef\s+)?struct\s+\w*\s*\{?$`).MatchString(content) {
			return true
		}
		if content == "} Impl;" || content == "struct V { Impl* p; };" {
			return true
		}
		// 💡 プロトタイプ宣言
		if regexp.MustCompile(`^(?:static\s+)?V\s+\w+\s*\(.*\);$`).MatchString(content) {
			return true
		}
		if regexp.MustCompile(`^static\s+(?:char\*|double|bool|int|void|V)\s+\w+\s*\(`).MatchString(content) {
			// 💡 ヘルパー名で判定する
		}
	}
	if strings.HasPrefix(content, "struct UniTaskState") || strings.HasPrefix(content, "static class UniTask") ||
		strings.HasPrefix(content, "final class UniTask") || strings.HasPrefix(content, "typedef V (*UniTaskRun)") ||
		strings.HasPrefix(content, "typedef struct UniTaskState") || strings.HasPrefix(content, "static UniTaskState** uniTasks") ||
		strings.HasPrefix(content, "static int uniTaskCount") || strings.HasPrefix(content, "static int uniTaskCap") {
		return true
	}
	if strings.HasPrefix(content, "thread_local!") || strings.HasPrefix(content, "typealias ") ||
		strings.HasPrefix(content, "struct UniThrow") || strings.HasPrefix(content, "final class UniList") ||
		strings.HasPrefix(content, "final class UniDict") || strings.HasPrefix(content, "class UniTask") ||
		strings.HasPrefix(content, "import Foundation") {
		return true
	}
	name := ""
	patterns := []*regexp.Regexp{
		regexp.MustCompile(`^(?:pub\s+)?fn\s+(\w+)`),
		regexp.MustCompile(`^function\s+(\w+)`),
		regexp.MustCompile(`^fun\s+(\w+)`),
		regexp.MustCompile(`^func\s+(\w+)`),
		regexp.MustCompile(`^(?:public\s+|private\s+)?static\s+[\w:<>\[\], ?*&]+\s+(\w+)\s*\(`),
		regexp.MustCompile(`^(?:static\s+)?(?:V|void|char\*|double|bool|int)\s+(\w+)\s*\(`),
	}
	for _, re := range patterns {
		if m := re.FindStringSubmatch(content); m != nil {
			name = m[1]
			break
		}
	}
	switch name {
	case "uniCallValue", "uniCallMember", "uniDisplayValue", "uniLenValue", "uniCallValueTyped", "uniSubstType":
		return false
	}
	if name != "" && (helperNames[c.lang][name] || name == "uniTypeParts" || name == "uniTypeNameCompatible" || name == "uniCheckType" || name == "UniTypeParts" || name == "UniTypeNameCompatible" || name == "UniCheckType" || name == "uni_type_parts" || name == "uni_type_name_compatible" || name == "uni_check_type" || name == "uniActualType" || name == "uni_actual_type" || strings.HasPrefix(name, "uni_") || strings.HasPrefix(name, "uni") || strings.HasPrefix(name, "Uni")) {
		return true
	}
	return false
}

// 💡 isImportLine は import/using/use/package 行か調べる
func (c *revCtx) isImportLine(content string) bool {
	return regexp.MustCompile(`^(import|using|use|package)\s+`).MatchString(content)
}

// 💡 checkImportLine は import 行を判定する
func (c *revCtx) checkImportLine(content string) error {
	if !c.isImportLine(content) {
		return nil
	}
	switch c.lang {
	case "typescript":
		if strings.HasPrefix(content, "import type ") {
			return nil
		}
		return c.errf("%s は未対応です（UniLangにモジュール機構がありません）", content)
	case "php":
		return c.errf("%s は未対応です（UniLangにモジュール機構がありません）", content)
	case "rust":
		return c.errf("%s は未対応です（UniLangにモジュール機構がなく、対応する組み込みもありません）", content)
	case "kotlin":
		// 💡 import kotlin.math.sqrt 等、使われる名前に対応する組み込みがなければ明示エラー
		if m := regexp.MustCompile(`^import\s+[\w.]+\.(\w+)$`).FindStringSubmatch(content); m != nil {
			rest := strings.Replace(c.src, content, "", 1)
			if regexp.MustCompile(`\b` + regexp.QuoteMeta(m[1]) + `\b`).MatchString(rest) {
				return c.errf("%s は未対応です（UniLangにモジュール機構がなく、%s に対応する組み込みもありません）", content, m[1])
			}
		}
		if strings.HasSuffix(content, ".*") {
			return c.errf("%s は未対応です（UniLangにモジュール機構がありません）", content)
		}
		return nil
	default:
		// 💡 Java/C#/Swift/C/C++ の生成コード import は既知の組み込みへ寄せ済み
		return nil
	}
}

// 💡 processLine は波括弧言語の1行（論理行）を変換する
func (c *revCtx) processLine(content string) error {
	content = strings.TrimSpace(content)
	if content == "" {
		return nil
	}
	// 💡 import 系: 型のみ・生成コードの既知 import は落とし、それ以外は明示エラー
	if err := c.checkImportLine(content); err != nil {
		return err
	}
	if c.isImportLine(content) {
		return nil
	}
	// 💡 ディレクティブ・前置部
	for _, re := range directiveRes {
		if re.MatchString(content) {
			if strings.HasPrefix(content, "#define") && strings.Contains(content, "(") {
				return c.errf("関数形式マクロは未対応です: %s", content)
			}
			return nil
		}
	}
	if c.isPreludeLine(content) {
		if braceDelta(content) > 0 {
			c.skipDepth = c.depth
			c.depth += braceDelta(content)
			if c.depth <= c.skipDepth {
				c.skipDepth = -1
			}
		}
		return nil
	}
	// 💡 Swift の _ = 形式
	if c.lang == "swift" && strings.HasPrefix(content, "_ = ") {
		content = "_uniDiscard = " + strings.TrimSpace(content[4:])
	}
	// 💡 ブロック終了・else・catch
	if content == "}" || content == "};" {
		if c.depth <= 0 {
			return c.errf("余分な } があります")
		}
		if len(c.switches) > 0 {
			sw := c.switches[len(c.switches)-1]
			if sw.started && c.depth == sw.depthBefore+2 {
				c.closeBlock() // arm
				c.switches[len(c.switches)-1].started = false
				return nil
			}
			if c.depth == sw.depthBefore+1 {
				c.switches = c.switches[:len(c.switches)-1]
				c.closeBlock() // switch
				return nil
			}
		}
		c.closeBlock()
		return nil
	}
	if strings.HasPrefix(content, "} else") || strings.HasPrefix(content, "else") {
		return c.processElse(content)
	}
	if strings.HasPrefix(content, "} catch") || strings.HasPrefix(content, "catch") {
		return c.processCatch(content)
	}
	if strings.Contains(content, "finally") && (strings.HasPrefix(content, "}") || strings.HasPrefix(content, "finally")) {
		return c.processFinally(content)
	}
	if ok, err := c.processSwitch(content); ok || err != nil {
		return err
	}
	if strings.HasPrefix(content, "} while") {
		return c.errf("do-while は未対応です")
	}
	if c.lang == "typescript" && (regexp.MustCompile(`^(?:export\s+)?interface\s+\w+`).MatchString(content) ||
		regexp.MustCompile(`^(?:export\s+)?type\s+\w+(<[^>]*>)?\s*=`).MatchString(content)) {
		if braceDelta(content) > 0 {
			c.skipDepth = c.depth
			c.depth += braceDelta(content)
			if c.depth <= c.skipDepth {
				c.skipDepth = -1
			}
		}
		return nil
	}
	// 💡 範囲外の文
	if m := unsupportedStmtRe.FindStringSubmatch(content); m != nil {
		// 💡 生成コードの struct 等は前置部として処理済み
		if !(c.lang == "cpp" && strings.HasPrefix(content, "struct") && c.generated) {
			return c.errf("%s は未対応です: %s", strings.TrimSpace(m[1]), content)
		}
	}
	if c.lang == "kotlin" && regexp.MustCompile(`^object\s+\w+\s*(\{|:)`).MatchString(content) {
		return c.errf("object 宣言は未対応です: %s", content)
	}
	if strings.HasPrefix(content, "do {") || content == "do{" {
		if c.lang == "swift" {
			c.openBlock("try {", nil)
			return c.processRest(strings.TrimSpace(content[strings.Index(content, "{")+1:]))
		}
		return c.errf("do-while は未対応です")
	}
	// 💡 クラス宣言
	if ok, err := c.processClass(content); ok || err != nil {
		return err
	}
	// 💡 関数・メソッド宣言
	if ok, err := c.processFn(content); ok || err != nil {
		return err
	}
	// 💡 制御構文
	if ok, err := c.processControl(content); ok || err != nil {
		return err
	}
	// 💡 クラス直下のフィールド宣言
	if c.inClassDirect() {
		if ok, err := c.processField(content); ok || err != nil {
			return err
		}
	}
	// 💡 宣言
	if ok, err := c.processDecl(content); ok || err != nil {
		return err
	}
	return c.processStmt(content)
}

// 💡 processFinally は } finally { / finally { を UniLang finally へ変換する
func (c *revCtx) processFinally(content string) error {
	rest := content
	closed := false
	if strings.HasPrefix(rest, "}") {
		c.depth--
		rest = strings.TrimSpace(rest[1:])
		closed = true
	}
	if !strings.HasPrefix(rest, "finally") {
		return c.errf("finally の形式が未対応です: %s", content)
	}
	tail := strings.TrimSpace(rest[len("finally"):])
	if !strings.HasPrefix(tail, "{") {
		return c.errf("finally の形式が未対応です: %s", content)
	}
	if closed {
		c.emit("} finally {")
	} else {
		c.emit("finally {")
	}
	c.depth++
	return c.processRest(strings.TrimSpace(tail[1:]))
}

// 💡 processSwitch は switch/match/when と case/default/arm を変換する
func (c *revCtx) processSwitch(content string) (bool, error) {
	// 💡 arm（switch 直下）
	if len(c.switches) > 0 && c.depth == c.switches[len(c.switches)-1].depthBefore+1 {
		if ok, err := c.processArm(content); ok || err != nil {
			return ok, err
		}
	}
	for _, kw := range []string{"switch", "match", "when"} {
		if content == kw || strings.HasPrefix(content, kw+" ") || strings.HasPrefix(content, kw+"(") {
			tail := strings.TrimSpace(content[len(kw):])
			cond, body, err := c.splitCondBody(tail)
			if err != nil {
				return true, err
			}
			condUni, err := c.expr(cond)
			if err != nil {
				return true, err
			}
			c.switches = append(c.switches, revSwitch{depthBefore: c.depth})
			c.emit("switch " + condUni + " {")
			c.depth++
			if strings.HasPrefix(body, "\x01") {
				return true, c.errf("switch 本体がありません: %s", content)
			}
			return true, c.processRest(body)
		}
	}
	// 💡 struct/impl/trait/interface は class として変換する
	if m := regexp.MustCompile(`^(?:pub\s+|public\s+|private\s+|internal\s+|final\s+|open\s+|abstract\s+|data\s+|sealed\s+)*(?:struct|trait|interface)\s+(\w+)(<[^>]*>)?(?:\s*:\s*([\w,\s<>]+))?\s*\{(.*)$`).FindStringSubmatch(content); m != nil {
		name := m[1]
		header := "class " + name + m[2]
		if m[3] != "" {
			first := strings.TrimSpace(strings.Split(m[3], ",")[0])
			first = regexp.MustCompile(`<.*>$`).ReplaceAllString(first, "")
			if identRe.MatchString(first) {
				header += " extends " + first
			}
		}
		header += " {"
		c.classStack = append(c.classStack, revClass{name: name, depthBefore: c.depth})
		if c.classFields[name] == nil {
			c.classFields[name] = map[string]bool{}
		}
		if c.classMethods[name] == nil {
			c.classMethods[name] = map[string]bool{}
		}
		c.emit(header)
		c.depth++
		return true, c.processRest(m[4])
	}
	if m := regexp.MustCompile(`^impl(?:<[^>]*>)?\s+(?:[\w<>]+\s+for\s+)?(\w+)(?:<[^>]*>)?\s*\{(.*)$`).FindStringSubmatch(content); m != nil {
		name := m[1]
		c.classStack = append(c.classStack, revClass{name: name, depthBefore: c.depth})
		if c.classFields[name] == nil {
			c.classFields[name] = map[string]bool{}
		}
		if c.classMethods[name] == nil {
			c.classMethods[name] = map[string]bool{}
		}
		c.emit("class " + name + " {")
		c.depth++
		return true, c.processRest(m[2])
	}
	return false, nil
}

// 💡 processArm は case/default/match arm を変換する
func (c *revCtx) processArm(content string) (bool, error) {
	var vals []string
	def := false
	rest := ""
	if m := regexp.MustCompile(`^(?:case|when)\s+(.+?)\s*(?::|=>|->)?\s*(\{.*)?$`).FindStringSubmatch(content); m != nil && !strings.Contains(m[1], "=") {
		rest = m[2]
		for _, v := range splitTop(m[1], ',') {
			v = strings.TrimSpace(strings.TrimSuffix(strings.TrimSpace(v), ":"))
			if v == "_" || v == "else" || v == "default" {
				def = true
				continue
			}
			uv, err := c.expr(v)
			if err != nil {
				return true, err
			}
			vals = append(vals, uv)
		}
	} else if m := regexp.MustCompile(`^(?:default|else|_)\s*(?::|=>|->)?\s*(\{.*)?$`).FindStringSubmatch(content); m != nil {
		def = true
		rest = m[1]
	} else if idx := strings.Index(content, "=>"); idx > 0 {
		pat := strings.TrimSpace(content[:idx])
		rest = strings.TrimSpace(content[idx+2:])
		for _, v := range splitTop(pat, '|') {
			v = strings.TrimSpace(v)
			if v == "_" {
				def = true
				continue
			}
			uv, err := c.expr(v)
			if err != nil {
				return true, err
			}
			vals = append(vals, uv)
		}
		if !strings.HasPrefix(rest, "{") {
			// 💡 arm 本体が単一式
			stmt := strings.TrimSuffix(rest, ",")
			rest = "{ " + stmt + " }"
		}
	} else if idx := strings.Index(content, "->"); idx > 0 && c.lang == "kotlin" {
		pat := strings.TrimSpace(content[:idx])
		rest = strings.TrimSpace(content[idx+2:])
		if pat == "else" {
			def = true
		} else {
			for _, v := range splitTop(pat, ',') {
				uv, err := c.expr(strings.TrimSpace(v))
				if err != nil {
					return true, err
				}
				vals = append(vals, uv)
			}
		}
		if !strings.HasPrefix(rest, "{") {
			rest = "{ " + strings.TrimSuffix(rest, ",") + " }"
		}
	} else {
		return false, nil
	}
	sw := &c.switches[len(c.switches)-1]
	if sw.started {
		c.closeBlock()
		sw = &c.switches[len(c.switches)-1]
	}
	if def && len(vals) == 0 {
		c.emit("default {")
	} else {
		c.emit("case " + strings.Join(vals, ", ") + " {")
	}
	c.depth++
	sw.started = true
	rest = strings.TrimSpace(rest)
	if strings.HasPrefix(rest, "{") {
		return true, c.processRest(strings.TrimSpace(rest[1:]))
	}
	if rest != "" {
		return true, c.processLine(rest)
	}
	return true, nil
}

// 💡 processElse は else / else if を処理する
func (c *revCtx) processElse(content string) error {
	rest := content
	prefix := ""
	if strings.HasPrefix(rest, "}") {
		// 💡 古典的 for の増分があれば else 前に挿入する（通常は無い）
		if len(c.loops) > 0 && c.loops[len(c.loops)-1].depthBefore == c.depth-1 {
			c.loops = c.loops[:len(c.loops)-1]
		}
		c.depth--
		prefix = "} "
		rest = strings.TrimSpace(rest[1:])
	}
	// 💡 else if / elseif
	for _, kw := range []string{"else if", "elseif", "else"} {
		if rest == kw || strings.HasPrefix(rest, kw+" ") || strings.HasPrefix(rest, kw+"(") || strings.HasPrefix(rest, kw+" {") {
			tail := strings.TrimSpace(rest[len(kw):])
			if kw == "else" {
				if !strings.HasPrefix(tail, "{") {
					// 💡 else 文; 形式
					c.emit(prefix + "else {")
					c.depth++
					if err := c.processLine(stripSemi(tail)); err != nil {
						return err
					}
					c.closeBlock()
					return nil
				}
				c.emit(prefix + "else {")
				c.depth++
				return c.processRest(strings.TrimSpace(tail[1:]))
			}
			cond, body, err := c.splitCondBody(tail)
			if err != nil {
				return err
			}
			condUni, err := c.expr(cond)
			if err != nil {
				return err
			}
			c.emit(prefix + "else if " + condUni + " {")
			c.depth++
			if strings.HasPrefix(body, "\x01") {
				stmt := strings.TrimSpace(body[1:])
				if stmt != "" {
					if err := c.processLine(stripSemi(stmt)); err != nil {
						return err
					}
				}
				c.closeBlock()
				return nil
			}
			return c.processRest(body)
		}
	}
	return c.errf("else の形式が未対応です: %s", content)
}

// 💡 processCatch は catch 節を処理する
func (c *revCtx) processCatch(content string) error {
	rest := content
	closed := false
	if strings.HasPrefix(rest, "}") {
		c.depth--
		rest = strings.TrimSpace(rest[1:])
		closed = true
	}
	if !strings.HasPrefix(rest, "catch") {
		return c.errf("catch の形式が未対応です: %s", content)
	}
	tail := strings.TrimSpace(rest[len("catch"):])
	varName := "_e"
	body := ""
	if strings.HasPrefix(tail, "(") {
		end := matchingClose(tail, 0)
		if end < 0 {
			return c.errf("catch の括弧が閉じていません")
		}
		inner := strings.TrimSpace(tail[1:end])
		body = strings.TrimSpace(tail[end+1:])
		varName = catchVarName(inner)
	} else if strings.HasPrefix(tail, "let ") {
		// 💡 Swift: catch let e { / catch let e as SomeError {
		fields := strings.Fields(tail)
		if len(fields) >= 2 {
			varName = fields[1]
		}
		if idx := strings.Index(tail, "{"); idx >= 0 {
			body = strings.TrimSpace(tail[idx:])
		}
	} else if strings.HasPrefix(tail, "{") {
		body = tail
	} else {
		// 💡 catch e { 形式（書き換え済み生成コード）
		fields := strings.Fields(tail)
		if len(fields) >= 1 && identRe.MatchString(fields[0]) {
			varName = fields[0]
		}
		if idx := strings.Index(tail, "{"); idx >= 0 {
			body = strings.TrimSpace(tail[idx:])
		}
	}
	if !strings.HasPrefix(body, "{") {
		return c.errf("catch の形式が未対応です: %s", content)
	}
	c.declared[varName] = true
	if closed {
		c.emit("} catch " + varName + " {")
	} else {
		c.emit("catch " + varName + " {")
	}
	c.depth++
	return c.processRest(strings.TrimSpace(body[1:]))
}

// 💡 catchVarName は catch 括弧内から変数名を取り出す
func catchVarName(inner string) string {
	inner = strings.TrimSpace(inner)
	if inner == "" || inner == "..." {
		return "_e"
	}
	// 💡 Kotlin: e: Exception
	if idx := strings.Index(inner, ":"); idx >= 0 {
		name := strings.TrimSpace(inner[:idx])
		if identRe.MatchString(name) {
			return name
		}
	}
	inner = strings.TrimPrefix(inner, "$")
	fields := strings.Fields(strings.ReplaceAll(inner, "&", " "))
	if len(fields) == 1 {
		if identRe.MatchString(fields[0]) {
			return fields[0]
		}
		return "_e"
	}
	last := strings.TrimPrefix(fields[len(fields)-1], "$")
	if identRe.MatchString(last) {
		return last
	}
	return "_e"
}

// 💡 splitCondBody は条件部と { 以降の本体を分ける
func (c *revCtx) splitCondBody(tail string) (string, string, error) {
	tail = strings.TrimSpace(tail)
	if strings.HasPrefix(tail, "(") {
		end := matchingClose(tail, 0)
		if end < 0 {
			return "", "", c.errf("条件の括弧が閉じていません")
		}
		cond := tail[1:end]
		rest := strings.TrimSpace(tail[end+1:])
		if strings.HasPrefix(rest, "{") {
			return cond, strings.TrimSpace(rest[1:]), nil
		}
		// 💡 括弧なし本体は呼び出し側で扱うため印を付ける
		return cond, "\x01" + rest, nil
	}
	idx := strings.Index(tail, "{")
	if idx < 0 {
		return tail, "\x01", nil
	}
	return strings.TrimSpace(tail[:idx]), strings.TrimSpace(tail[idx+1:]), nil
}

// 📌 クラス・関数宣言

var classRes = map[string]*regexp.Regexp{
	"typescript": regexp.MustCompile(`^(?:export\s+|abstract\s+|declare\s+)*class\s+(\w+)(<[^>]*>)?(?:\s+extends\s+(\w+)(?:<[^>]*>)?)?(?:\s+implements\s+[\w,\s<>]+)?\s*\{(.*)$`),
	"java":       regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+|final\s+|abstract\s+|static\s+)*class\s+(\w+)(<[^>]*>)?(?:\s+extends\s+(\w+)(?:<[^>]*>)?)?(?:\s+implements\s+[\w,\s<>]+)?\s*\{(.*)$`),
	"csharp":     regexp.MustCompile(`^(?:public\s+|private\s+|internal\s+|sealed\s+|abstract\s+|static\s+|partial\s+)*class\s+(\w+)(<[^>]*>)?(?:\s*:\s*([\w<>, ]+))?\s*\{(.*)$`),
	"kotlin":     regexp.MustCompile(`^(?:open\s+|abstract\s+|final\s+|internal\s+|public\s+|private\s+)*class\s+(\w+)(<[^>]*>)?\s*(\(([^)]*)\))?\s*(?::\s*(\w+)(?:<[^>]*>)?\s*(\(([^)]*)\))?)?\s*(\{(.*))?$`),
	"swift":      regexp.MustCompile(`^(?:final\s+|public\s+|private\s+|internal\s+|open\s+)*class\s+(\w+)(<[^>]*>)?(?:\s*:\s*([\w,\s]+))?\s*\{(.*)$`),
	"php":        regexp.MustCompile(`^(?:abstract\s+|final\s+)*class\s+(\w+)(?:\s+extends\s+(\w+))?(?:\s+implements\s+[\w,\s]+)?\s*\{(.*)$`),
	"cpp":        regexp.MustCompile(`^class\s+(\w+)(?:\s*:\s*(?:public|private|protected)\s+(\w+))?\s*\{(.*)$`),
}

// 💡 processClass はクラス宣言を処理する
func (c *revCtx) processClass(content string) (bool, error) {
	re, ok := classRes[c.lang]
	if !ok {
		if strings.HasPrefix(content, "class ") {
			return true, c.errf("class は未対応です（%s）", c.lang)
		}
		return false, nil
	}
	m := re.FindStringSubmatch(content)
	if m == nil {
		if regexp.MustCompile(`\bclass\s+\w+`).MatchString(content) && !strings.Contains(content, "=") {
			return true, c.errf("クラス宣言の形式が未対応です: %s", content)
		}
		return false, nil
	}
	name := m[1]
	parent := ""
	rest := ""
	var injectInit string
	switch c.lang {
	case "typescript", "java":
		parent = m[3]
		rest = m[4]
	case "csharp":
		if m[3] != "" {
			// 💡 基底クラスとインターフェースの区別は先頭を親とみなす
			first := strings.TrimSpace(strings.Split(m[3], ",")[0])
			first = regexp.MustCompile(`<.*>$`).ReplaceAllString(first, "")
			if identRe.MatchString(first) {
				parent = first
			}
		}
		rest = m[4]
	case "kotlin":
		parent = m[5]
		rest = m[9]
		// 💡 主コンストラクタの引数はフィールドとして初期化する
		if m[4] != "" {
			params, err := c.parseParams(m[4])
			if err != nil {
				return true, err
			}
			var assigns []string
			for _, p := range params {
				assigns = append(assigns, "this."+p+" = "+p)
				if c.classFields[name] == nil {
					c.classFields[name] = map[string]bool{}
				}
				c.classFields[name][p] = true
			}
			superCall := ""
			if parent != "" && m[7] != "" {
				args, err := c.exprList(m[7])
				if err != nil {
					return true, err
				}
				superCall = "super.init(" + args + "); "
			}
			injectInit = "fn init(" + strings.Join(params, ", ") + ") { " + superCall + strings.Join(assigns, "; ") + " }"
		}
	case "swift":
		if m[3] != "" {
			first := strings.TrimSpace(strings.Split(m[3], ",")[0])
			if identRe.MatchString(first) {
				parent = first
			}
		}
		rest = m[4]
	case "php":
		parent = m[2]
		rest = m[3]
	case "cpp":
		parent = m[2]
		rest = m[3]
	}
	typeParams := ""
	if c.lang != "php" && c.lang != "cpp" && len(m) > 2 {
		typeParams = m[2]
	}
	header := "class " + name + typeParams
	if parent != "" {
		header += " extends " + parent
	}
	header += " {"
	c.classStack = append(c.classStack, revClass{name: name, depthBefore: c.depth})
	if c.classFields[name] == nil {
		c.classFields[name] = map[string]bool{}
	}
	if c.classMethods[name] == nil {
		c.classMethods[name] = map[string]bool{}
	}
	c.emit(header)
	c.rubyClassOutIdx = len(c.out) - 1
	c.depth++
	if injectInit != "" {
		c.emit(injectInit)
	}
	if c.lang == "kotlin" && !strings.Contains(content, "{") {
		// 💡 本体なしクラス
		c.closeBlock()
		return true, nil
	}
	return true, c.processRest(rest)
}

// 💡 exprList は引数列を変換する
func (c *revCtx) exprList(s string) (string, error) {
	s = strings.TrimSpace(s)
	if s == "" {
		return "", nil
	}
	var out []string
	for _, a := range splitTop(s, ',') {
		v, err := c.expr(a)
		if err != nil {
			return "", err
		}
		out = append(out, v)
	}
	return strings.Join(out, ", "), nil
}

type fnHeader struct {
	name       string
	params     string
	typeParams string
	async      bool
	rest       string
	singleExpr string
	inject     string // 💡 本体先頭へ挿入する文（super.init 等）
	isStatic   bool
}

// 💡 processFn は関数・メソッド宣言を処理する
func (c *revCtx) processFn(content string) (bool, error) {
	h, ok, err := c.parseFnHeader(content)
	if err != nil {
		return true, err
	}
	if !ok {
		return false, nil
	}

	if h.name == "_proto" {
		return true, nil
	}
	params, err := c.parseParams(h.params)
	if err != nil {
		return true, err
	}
	name := h.name
	if c.inClassDirect() {
		cls := c.classStack[len(c.classStack)-1].name
		if name == cls || name == "constructor" || name == "__construct" || name == "init" {
			name = "init"
		}
	}
	if c.inClassDirect() {
		cls := c.classStack[len(c.classStack)-1].name
		if c.classMethods[cls] == nil {
			c.classMethods[cls] = map[string]bool{}
		}
		c.classMethods[cls][name] = true
	}
	prefix := "fn "
	if h.async {
		prefix = "async fn "
	}
	if h.isStatic && c.inClassDirect() {
		prefix = "static " + prefix
	}
	header := prefix + name + h.typeParams + "(" + strings.Join(params, ", ") + ") {"
	if h.singleExpr != "" {
		v, err := c.expr(h.singleExpr)
		if err != nil {
			return true, err
		}
		c.emit(prefix + name + h.typeParams + "(" + strings.Join(params, ", ") + ") { return " + v + " }")
		return true, nil
	}
	scope := revScope{depthBefore: c.depth, names: map[string]bool{}}
	// 💡 lowering 関数 C_both 等はクラス C の文脈として覚える
	if i := strings.Index(name, "_"); i > 0 {
		if _, ok := c.dispatch[name[:i]+"."+name[i+1:]]; ok {
			scope.className = name[:i]
		}
	}
	if c.inClassDirect() {
		scope.className = c.classStack[len(c.classStack)-1].name
	}
	for _, p := range params {
		scope.names[p] = true
	}
	c.fnScopes = append(c.fnScopes, scope)
	c.curFn = name
	c.openBlock(header, nil)
	if h.inject != "" {
		c.emit(h.inject)
	}
	return true, c.processRest(h.rest)
}

// 💡 parseFnHeader は各言語の関数ヘッダを解析する
func (c *revCtx) parseFnHeader(content string) (*fnHeader, bool, error) {
	switch c.lang {
	case "typescript":
		if m := regexp.MustCompile(`^(?:export\s+)?(async\s+)?function\s+(\w+)(<[^>]*>)?\s*\((.*)\)\s*(?::\s*[\w<>\[\]| ]+)?\s*\{(.*)$`).FindStringSubmatch(content); m != nil {
			return &fnHeader{name: m[2], params: m[4], typeParams: m[3], async: m[1] != "", rest: m[5]}, true, nil
		}
		if strings.Contains(content, "function") && strings.Contains(content, "(") {
			return nil, true, c.errf("関数宣言の形式が未対応です: %s", content)
		}
		if c.inClassDirect() {
			if m := regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+|readonly\s+|override\s+|abstract\s+)*(static\s+)?(async\s+)?(\w+)(<[^>]*>)?\s*\((.*)\)\s*(?::\s*[\w<>\[\]| ]+)?\s*\{(.*)$`).FindStringSubmatch(content); m != nil {
				if isControlKeyword(m[3]) {
					return nil, false, nil
				}
				h := &fnHeader{name: m[3], params: m[5], typeParams: m[4], async: m[2] != "", rest: m[6], isStatic: m[1] != ""}
				// 💡 コンストラクタ引数プロパティはフィールド初期化へ
				if m[3] == "constructor" {
					var assigns []string
					for _, p := range splitTop(m[5], ',') {
						p = strings.TrimSpace(p)
						for _, mod := range []string{"public ", "private ", "protected ", "readonly "} {
							if strings.HasPrefix(p, mod) {
								nm := strings.TrimSpace(strings.SplitN(strings.TrimPrefix(p, mod), ":", 2)[0])
								assigns = append(assigns, "this."+nm+" = "+nm)
							}
						}
					}
					h.inject = strings.Join(assigns, "; ")
					if h.inject != "" {
						h.inject += ";"
						// 💡 注入文は1行で出すため末尾の ; を落とす
						h.inject = strings.TrimSuffix(h.inject, ";")
					}
				}
				return h, true, nil
			}
		}
	case "php":
		if m := regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+)?(static\s+)?(?:abstract\s+|final\s+)?(async\s+)?function\s+(\w+)\s*\((.*)\)\s*(?::\s*\??[\w|]+)?\s*\{(.*)$`).FindStringSubmatch(content); m != nil {
			return &fnHeader{name: m[3], params: m[4], rest: m[5], isStatic: m[1] != "", async: m[2] != ""}, true, nil
		}
		if strings.Contains(content, "function") {
			return nil, true, c.errf("無名関数・クロージャは未対応です: %s", content)
		}
	case "rust":
		if m := regexp.MustCompile(`^(?:pub(?:\([^)]*\))?\s+)?(async\s+)?fn\s+(\w+)(<[^>]*>)?\s*\((.*)\)\s*(?:->\s*[^{]+)?\s*\{(.*)$`).FindStringSubmatch(content); m != nil {
			return &fnHeader{name: m[2], params: m[4], typeParams: m[3], async: m[1] != "", rest: m[5]}, true, nil
		}
		if strings.HasPrefix(content, "fn ") || strings.HasPrefix(content, "pub fn") {
			return nil, true, c.errf("関数宣言の形式が未対応です: %s", content)
		}
	case "kotlin":
		if m := regexp.MustCompile(`^(?:override\s+|open\s+|private\s+|public\s+|internal\s+|protected\s+|final\s+|abstract\s+)*(suspend\s+)?fun\s+(<[^>]*>)?\s*(\w+)\s*\((.*)\)\s*(?::\s*[\w<>\[\], ?]+)?\s*(?:\{(.*)|=\s*(.+))$`).FindStringSubmatch(content); m != nil {
			return &fnHeader{name: m[3], params: m[4], typeParams: m[2], async: m[1] != "", rest: m[5], singleExpr: m[6]}, true, nil
		}
		if m := regexp.MustCompile(`^constructor\s*\((.*)\)\s*(?::\s*super\((.*)\))?\s*\{(.*)$`).FindStringSubmatch(content); m != nil && c.inClassDirect() {
			h := &fnHeader{name: "init", params: m[1], rest: m[3]}
			if m[2] != "" {
				args, err := c.exprList(m[2])
				if err != nil {
					return nil, true, err
				}
				h.inject = "super.init(" + args + ")"
			}
			return h, true, nil
		}
		if strings.HasPrefix(content, "fun ") {
			return nil, true, c.errf("関数宣言の形式が未対応です: %s", content)
		}
	case "swift":
		if m := regexp.MustCompile(`^(?:override\s+|final\s+|public\s+|private\s+|internal\s+|fileprivate\s+|open\s+|class\s+|static\s+)*func\s+(\w+)(<[^>]*>)?\s*\((.*)\)\s*(async\s*)?(?:throws\s*)?(?:->\s*[^{]+)?\s*\{(.*)$`).FindStringSubmatch(content); m != nil {
			isStatic := strings.Contains(content, "static func") || strings.Contains(content, "class func")
			return &fnHeader{name: m[1], params: m[3], typeParams: m[2], async: m[4] != "", rest: m[5], isStatic: isStatic}, true, nil
		}
		if m := regexp.MustCompile(`^(?:public\s+|private\s+|internal\s+|override\s+|convenience\s+|required\s+)*init\??\s*\((.*)\)\s*\{(.*)$`).FindStringSubmatch(content); m != nil && c.inClassDirect() {
			return &fnHeader{name: "init", params: m[1], rest: m[2]}, true, nil
		}
		if strings.HasPrefix(content, "func ") || strings.HasPrefix(content, "deinit") {
			return nil, true, c.errf("関数宣言の形式が未対応です: %s", content)
		}
	case "java", "csharp", "c", "cpp":
		return c.parseCFamilyFn(content)
	}
	return nil, false, nil
}

func isControlKeyword(s string) bool {
	switch s {
	case "if", "for", "while", "switch", "catch", "return", "throw", "new":
		return true
	}
	return false
}

// 💡 parseCFamilyFn は Java/C#/C/C++ の関数ヘッダを解析する
func (c *revCtx) parseCFamilyFn(content string) (*fnHeader, bool, error) {
	// 💡 コンストラクタ（戻り値型なし、クラス直下）
	if c.inClassDirect() {
		cls := c.classStack[len(c.classStack)-1].name
		re := regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+|internal\s+)*` + regexp.QuoteMeta(cls) + `\s*\(([^)]*)\)\s*(?::\s*(?:base|super)\(([^)]*)\))?\s*(?::\s*([^{]+))?\s*\{(.*)$`)
		if m := re.FindStringSubmatch(content); m != nil {
			h := &fnHeader{name: "init", params: m[1], rest: m[4]}
			var injects []string
			if m[2] != "" {
				args, err := c.exprList(m[2])
				if err != nil {
					return nil, true, err
				}
				injects = append(injects, "super.init("+args+")")
			}
			if m[3] != "" && c.lang == "cpp" {
				// 💡 メンバ初期化子リスト
				for _, init := range splitTop(m[3], ',') {
					init = strings.TrimSpace(init)
					if mm := regexp.MustCompile(`^(\w+)\s*\((.*)\)$`).FindStringSubmatch(init); mm != nil {
						if mm[1] == cls {
							continue
						}
						v, err := c.expr(mm[2])
						if err != nil {
							return nil, true, err
						}
						// 💡 親クラス名の初期化子は super.init として扱う
						if len(mm[1]) > 0 && mm[1][0] >= 'A' && mm[1][0] <= 'Z' {
							args, err := c.exprList(mm[2])
							if err != nil {
								return nil, true, err
							}
							injects = append(injects, "super.init("+args+")")
						} else {
							injects = append(injects, "this."+mm[1]+" = "+v)
						}
					}
				}
			}
			h.inject = strings.Join(injects, "; ")
			return h, true, nil
		}
		if strings.HasPrefix(content, "~") {
			return nil, true, c.errf("デストラクタは未対応です: %s", content)
		}
	}
	// 💡 通常の関数: 修飾子 戻り値型 名前(引数) { / 一行本体
	re := regexp.MustCompile(`^((?:public|private|protected|internal|static|final|virtual|override|sealed|abstract|async|extern|inline|constexpr|friend)\s+)*(?:<([^>]*)>\s+)?([\w:]+(?:<[^;{}]*>)?(?:\[\])?\*?\s*&?)\s+(\w+)\s*\((.*)\)\s*(?:const\s*)?(?:override\s*)?(?:throws\s+[\w,\s]+)?\s*\{(.*)$`)
	m := re.FindStringSubmatch(content)
	if m == nil {
		// 💡 プロトタイプ宣言（C/C++）は読み飛ばす
		if c.lang == "c" || c.lang == "cpp" {
			if m := regexp.MustCompile(`^(?:static\s+|extern\s+)?(?:void|int|long|double|float|bool|char|size_t|unsigned|std::[\w:<>]+|[A-Z]\w*)\s*\*?\s+(\w+)\s*\((.*)\);$`).FindStringSubmatch(content); m != nil && !isControlKeyword(m[1]) && looksLikePrototypeParams(m[2]) {
				return &fnHeader{name: "_proto", params: "", singleExpr: "null", rest: ""}, true, nil
			}
		}
		return nil, false, nil
	}
	mods := m[1]
	retType := strings.TrimSpace(m[3])
	name := m[4]
	if isControlKeyword(name) || isControlKeyword(retType) {
		return nil, false, nil
	}
	// 💡 宣言文（Type name = ...）や代入を関数と誤認しない
	if !strings.Contains(content, "{") {
		return nil, false, nil
	}
	h := &fnHeader{
		name:     name,
		params:   m[5],
		rest:     m[6],
		isStatic: strings.Contains(mods, "static"),
		async:    strings.Contains(mods, "async"),
	}
	if m[2] != "" {
		h.typeParams = "<" + m[2] + ">"
	}
	if strings.Contains(retType, "*") && !c.generated {
		return nil, true, c.errf("ポインタ戻り値は未対応です: %s", content)
	}
	return h, true, nil
}

// 💡 looksLikePrototypeParams は引数列が宣言らしく見えるか調べる
func looksLikePrototypeParams(params string) bool {
	params = strings.TrimSpace(params)
	if params == "" || params == "void" {
		return true
	}
	if strings.ContainsAny(params, "\"'") {
		return false
	}
	for _, p := range splitTop(params, ',') {
		p = strings.TrimSpace(p)
		if p == "..." {
			continue
		}
		fields := strings.Fields(p)
		if len(fields) >= 2 {
			continue
		}
		// 💡 型のみの引数 int / V / std::string 等
		if regexp.MustCompile(`^(?:void|int|long|double|float|bool|char|size_t|unsigned|std::[\w:<>]+|[A-Z]\w*|\w+\*|\w+&)$`).MatchString(p) {
			continue
		}
		return false
	}
	return true
}

// 📌 制御構文

// 💡 rangeExpr は 0..n / 0 until n 等を range() へ変換する
func (c *revCtx) rangeExpr(iter string) (string, bool, error) {
	iter = strings.TrimSpace(unwrapOuter(iter))
	if m := regexp.MustCompile(`^0\s*(\.\.<|\.\.|until)\s*(.+)$`).FindStringSubmatch(iter); m != nil {
		v, err := c.expr(m[2])
		if err != nil {
			return "", true, err
		}
		// 💡 Kotlin の .. は終端を含む
		if c.lang == "kotlin" && m[1] == ".." {
			return "range((" + v + ") + 1)", true, nil
		}
		return "range(" + v + ")", true, nil
	}
	if m := regexp.MustCompile(`^0\s*(?:\.\.=|\.\.\.)\s*(\d+)$`).FindStringSubmatch(iter); m != nil {
		n, _ := strconv.Atoi(m[1])
		return fmt.Sprintf("range(%d)", n+1), true, nil
	}
	if m := regexp.MustCompile(`^(.+)\.indices$`).FindStringSubmatch(iter); m != nil {
		v, err := c.expr(m[1])
		return "range(len(" + v + "))", true, err
	}
	if strings.Contains(iter, "..") || strings.Contains(iter, "until") {
		return "", true, c.errf("0 始まり以外の範囲式は未対応です: %s", iter)
	}
	return "", false, nil
}

// 💡 processControl は if/while/for/foreach/try を処理する
func (c *revCtx) processControl(content string) (bool, error) {
	// 💡 try
	if m := regexp.MustCompile(`^try\s*\{(.*)$`).FindStringSubmatch(content); m != nil {
		c.openBlock("try {", nil)
		return true, c.processRest(m[1])
	}
	if strings.HasPrefix(content, "try ") || strings.HasPrefix(content, "try(") {
		return true, c.errf("try-with-resources 等は未対応です: %s", content)
	}
	// 💡 if / while
	for _, kw := range []string{"if", "while"} {
		if content == kw || strings.HasPrefix(content, kw+" ") || strings.HasPrefix(content, kw+"(") {
			tail := strings.TrimSpace(content[len(kw):])
			cond, body, err := c.splitCondBody(tail)
			if err != nil {
				return true, err
			}
			condUni, err := c.expr(cond)
			if err != nil {
				return true, err
			}
			if strings.HasPrefix(body, "\x01") {
				// 💡 括弧なし本体（単文）
				stmt := strings.TrimSpace(body[1:])
				inc := ""
				if kw == "while" {
					c.openBlock("while "+condUni+" {", &inc)
				} else {
					c.openBlock("if "+condUni+" {", nil)
				}
				if stmt != "" {
					if err := c.processLine(stripSemi(stmt)); err != nil {
						return true, err
					}
				}
				c.closeBlock()
				return true, nil
			}
			if kw == "while" {
				inc := ""
				c.openBlock("while "+condUni+" {", &inc)
			} else {
				c.openBlock("if "+condUni+" {", nil)
			}
			return true, c.processRest(body)
		}
	}
	// 💡 for / foreach
	if strings.HasPrefix(content, "for ") || strings.HasPrefix(content, "for(") ||
		strings.HasPrefix(content, "foreach ") || strings.HasPrefix(content, "foreach(") {
		return true, c.processFor(content)
	}
	return false, nil
}

// 💡 processFor は各種 for を処理する
func (c *revCtx) processFor(content string) error {
	kw := "for"
	if strings.HasPrefix(content, "foreach") {
		kw = "foreach"
	}
	tail := strings.TrimSpace(content[len(kw):])
	var header, body string
	noBrace := false
	if strings.HasPrefix(tail, "(") {
		end := matchingClose(tail, 0)
		if end < 0 {
			return c.errf("for の括弧が閉じていません")
		}
		header = strings.TrimSpace(tail[1:end])
		rest := strings.TrimSpace(tail[end+1:])
		if strings.HasPrefix(rest, "{") {
			body = strings.TrimSpace(rest[1:])
		} else {
			body = rest
			noBrace = true
		}
	} else {
		idx := strings.Index(tail, "{")
		if idx < 0 {
			return c.errf("for の形式が未対応です: %s", content)
		}
		header = strings.TrimSpace(tail[:idx])
		body = strings.TrimSpace(tail[idx+1:])
	}
	emitBody := func() error {
		if noBrace {
			if body != "" {
				if err := c.processLine(stripSemi(body)); err != nil {
					return err
				}
			}
			c.closeBlock()
			return nil
		}
		return c.processRest(body)
	}
	// 💡 古典的 for (init; cond; inc)
	if parts := splitTop(header, ';'); len(parts) == 3 {
		init := strings.TrimSpace(parts[0])
		cond := strings.TrimSpace(parts[1])
		incRaw := strings.TrimSpace(parts[2])
		if init != "" {
			if err := c.processLine(init); err != nil {
				return err
			}
		}
		condUni := "true"
		if cond != "" {
			v, err := c.expr(cond)
			if err != nil {
				return err
			}
			condUni = v
		}
		inc, err := c.stmtString(incRaw)
		if err != nil {
			return err
		}
		c.openBlock("while "+condUni+" {", &inc)
		return emitBody()
	}
	// 💡 要素反復の形式を言語別に読む
	var varName, iter string
	switch c.lang {
	case "typescript":
		m := regexp.MustCompile(`^(?:let|const|var)\s+(\w+)\s+of\s+(.+)$`).FindStringSubmatch(header)
		if m == nil {
			if strings.Contains(header, " in ") {
				return c.errf("for-in（キー反復）は未対応です: %s", content)
			}
			return c.errf("for の形式が未対応です: %s", content)
		}
		varName, iter = m[1], m[2]
	case "php":
		m := regexp.MustCompile(`^(.+?)\s+as\s+\$(\w+)$`).FindStringSubmatch(header)
		if m == nil {
			if strings.Contains(header, "=>") {
				return c.errf("キー付き foreach は未対応です: %s", content)
			}
			return c.errf("foreach の形式が未対応です: %s", content)
		}
		iter, varName = m[1], m[2]
	case "java":
		m := regexp.MustCompile(`^[\w<>\[\], ?]+\s+(\w+)\s*:\s*(.+)$`).FindStringSubmatch(header)
		if m == nil {
			return c.errf("for の形式が未対応です: %s", content)
		}
		varName, iter = m[1], m[2]
	case "csharp":
		m := regexp.MustCompile(`^(?:var|[\w<>\[\]]+)\s+(\w+)\s+in\s+(.+)$`).FindStringSubmatch(header)
		if m == nil {
			return c.errf("foreach の形式が未対応です: %s", content)
		}
		varName, iter = m[1], m[2]
	case "cpp":
		m := regexp.MustCompile(`^(?:auto|[\w:<>]+)\s*&?\s*(\w+)\s*:\s*(.+)$`).FindStringSubmatch(header)
		if m == nil {
			return c.errf("for の形式が未対応です: %s", content)
		}
		varName, iter = m[1], m[2]
	default:
		// 💡 Rust/Kotlin/Swift: for x in xs
		m := regexp.MustCompile(`^(?:let\s+|var\s+)?(\w+)\s+in\s+(.+)$`).FindStringSubmatch(header)
		if m == nil {
			if strings.Contains(header, "(") {
				return c.errf("タプル分解の for は未対応です: %s", content)
			}
			return c.errf("for の形式が未対応です: %s", content)
		}
		varName, iter = m[1], m[2]
	}
	c.declared[varName] = true
	// 💡 生成コードの _itemN 経由の反復は本体先頭の代入で変数名が決まる
	iterUni := ""
	if r, ok, err := c.rangeExpr(iter); err != nil {
		return err
	} else if ok {
		iterUni = r
	} else {
		c.inForIter = true
		v, err := c.expr(iter)
		c.inForIter = false
		if err != nil {
			return err
		}
		iterUni = v
		// 💡 list(xs) 等のラップは expr 側で外れている
		iterUni = strings.TrimPrefix(iterUni, "list(")
	}
	inc := ""
	c.openBlock("for "+varName+" in "+iterUni+" {", &inc)
	return emitBody()
}

// 📌 フィールド・宣言

// 💡 processField はクラス直下のフィールド宣言を処理する。
// 初期化子は保持し、null 初期化は無初期化宣言へ戻す（型検査で
// null 型に固定されないようにするため）
func (c *revCtx) processField(content string) (bool, error) {
	s := stripSemi(content)
	// 💡 プロパティ形式 C#: public int X { get; set; }
	if m := regexp.MustCompile(`^(?:public|private|protected|internal)\s+[\w<>\[\]?]+\s+(\w+)\s*\{\s*(?:get|set)\b`).FindStringSubmatch(content); m != nil {
		if len(c.classStack) > 0 {
			cls := c.classStack[len(c.classStack)-1].name
			if c.classFields[cls] == nil {
				c.classFields[cls] = map[string]bool{}
			}
			c.classFields[cls][m[1]] = true
		}
		return true, nil
	}
	var fname, init string
	hasInit := false
	isField := false
	switch c.lang {
	case "typescript":
		if m := regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+|readonly\s+|static\s+|declare\s+)*(\w+)[?!]?(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$`).FindStringSubmatch(s); m != nil {
			fname, init, isField = m[1], m[2], true
			hasInit = m[2] != ""
		}
	case "php":
		if m := regexp.MustCompile(`^(?:public|private|protected|var)(?:\s+static)?(?:\s+\??[\w|]+)?\s+\$(\w+)(?:\s*=\s*(.+))?$`).FindStringSubmatch(s); m != nil {
			fname, init, isField = m[1], m[2], true
			hasInit = m[2] != ""
		} else if m := regexp.MustCompile(`^static\s+(?:public|private|protected)?(?:\s+\??[\w|]+)?\s+\$(\w+)(?:\s*=\s*(.+))?$`).FindStringSubmatch(s); m != nil {
			fname, init, isField = m[1], m[2], true
			hasInit = m[2] != ""
		}
	case "kotlin":
		if m := regexp.MustCompile(`^(?:private\s+|public\s+|protected\s+|internal\s+|lateinit\s+|const\s+|open\s+|final\s+|override\s+)*(?:var|val)\s+(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$`).FindStringSubmatch(s); m != nil {
			fname, init, isField = m[1], m[2], true
			hasInit = m[2] != ""
		}
	case "swift":
		if m := regexp.MustCompile(`^(?:public\s+|private\s+|internal\s+|fileprivate\s+|final\s+|lazy\s+|static\s+|class\s+|weak\s+|unowned\s+)*(?:var|let)\s+(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$`).FindStringSubmatch(s); m != nil {
			fname, init, isField = m[1], m[2], true
			hasInit = m[2] != ""
		}
	case "java", "csharp", "c", "cpp":
		if m := regexp.MustCompile(`^(?:public\s+|private\s+|protected\s+|internal\s+|static\s+|final\s+|const\s+|volatile\s+|transient\s+|readonly\s+|sealed\s+|new\s+)*[\w:]+(?:<[^>]*>)?(?:\[\])?\s*\*?\s*&?\s*(\w+)(?:\[\d*\])?(?:\s*=\s*(.+))?$`).FindStringSubmatch(s); m != nil {
			fname, init, isField = m[1], m[2], true
			hasInit = m[2] != ""
		}
	case "rust":
		if m := regexp.MustCompile(`^(?:pub(?:\([^)]*\))?\s+)?(\w+)\s*:\s*[\w<>\[\], &]+$`).FindStringSubmatch(s); m != nil {
			fname, isField = m[1], true
		}
	}
	if !isField || fname == "" {
		if topLevelIndex(s, '=') >= 0 && regexp.MustCompile(`^(?:public|private|protected|internal|var|let|val|readonly|final|const|static)\b`).MatchString(s) && !strings.Contains(s, "(") {
			return true, c.errf("フィールド初期化子の形式が未対応です: %s", content)
		}
		return false, nil
	}
	cls := ""
	if len(c.classStack) > 0 {
		cls = c.classStack[len(c.classStack)-1].name
		if c.classFields[cls] == nil {
			c.classFields[cls] = map[string]bool{}
		}
		c.classFields[cls][fname] = true
	}
	isStatic := regexp.MustCompile(`\bstatic\b`).MatchString(s) || (c.lang == "swift" && regexp.MustCompile(`\bclass\s+(?:var|let)\b`).MatchString(s))
	if isStatic && c.lang == "php" && cls != "" {
		c.staticFields[cls+"_"+fname] = cls + "." + fname
	}
	isPrivate := regexp.MustCompile(`\bprivate\b`).MatchString(s) && !strings.HasPrefix(fname, "_uni_priv")
	prefix := ""
	if isPrivate {
		prefix += "private "
	}
	if isStatic {
		prefix += "static "
	}
	prefix += "let "
	initTrim := strings.TrimSpace(init)
	nullInit := !hasInit || initTrim == "null" || initTrim == "nil" || initTrim == "None" || initTrim == "undefined"
	if nullInit {
		if isStatic {
			// 💡 後続の静的代入を初期化子として寄せる
			raw := ""
			for _, key := range []string{cls + "." + fname, cls + "_" + fname, fname} {
				if c.staticInits[key] != "" {
					raw = c.staticInits[key]
					break
				}
			}
			if raw != "" {
				v, err := c.expr(raw)
				if err != nil {
					return true, err
				}
				c.emit(prefix + fname + " = " + v)
			} else {
				// 💡 static let（private 含む）は初期化子必須のため null を補う
				c.emit(prefix + fname + " = null")
			}
		} else {
			c.emit(prefix + fname)
		}
		return true, nil
	}
	v, err := c.declRHS(initTrim)
	if err != nil {
		return true, err
	}
	c.emit(prefix + fname + " = " + v)
	return true, nil
}

// 💡 extractFieldName はフィールド宣言から名前を取り出す
func extractFieldName(s string) string {
	if m := regexp.MustCompile(`\$(\w+)$`).FindStringSubmatch(s); m != nil {
		return m[1]
	}
	if m := regexp.MustCompile(`\b(?:var|let|val)\s+(\w+)`).FindStringSubmatch(s); m != nil {
		return m[1]
	}
	if idx := strings.Index(s, ":"); idx >= 0 {
		fields := strings.Fields(s[:idx])
		if len(fields) > 0 {
			return strings.TrimRight(fields[len(fields)-1], "!?")
		}
	}
	fields := strings.Fields(s)
	if len(fields) > 0 {
		return fields[len(fields)-1]
	}
	return ""
}

var typeDeclRe = regexp.MustCompile(`^(?:final\s+|const\s+|static\s+|unsigned\s+|signed\s+|long\s+|short\s+)*(int|long|double|float|boolean|bool|char|byte|short|String|string|object|Object|var|auto|dynamic|size_t|void|std::string|std::vector<[^>]*>|std::map<[^>]*>|std::unordered_map<[^>]*>|List<[^>]*>|Map<[^>]*>|Dictionary<[^>]*>|HashMap<[^>]*>|ArrayList<[^>]*>|vector<[^>]*>|map<[^>]*>|[A-Z]\w*(?:<[^>]*>)?)(?:\[\])?\s+(\w+)(\[\d*\])?\s*(?:=\s*(.+))?$`)

// 💡 processDecl は変数宣言を処理する
func (c *revCtx) processDecl(content string) (bool, error) {
	s := stripSemi(content)
	switch c.lang {
	case "typescript":
		m := regexp.MustCompile(`^(?:let|const|var)\s+(.+)$`).FindStringSubmatch(s)
		if m == nil {
			return false, nil
		}
		parts := splitTop(m[1], ',')
		if strings.Contains(m[1], "Record<") || strings.Contains(m[1], "Array<") || strings.Contains(m[1], "Map<") {
			parts = []string{m[1]}
		}
		for _, part := range parts {
			part = strings.TrimSpace(part)
			dm := regexp.MustCompile(`^(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$`).FindStringSubmatch(part)
			if dm == nil {
				return true, c.errf("変数宣言が未対応です: %s", content)
			}
			if err := c.emitDecl(dm[1], dm[2]); err != nil {
				return true, err
			}
		}
		return true, nil
	case "rust":
		m := regexp.MustCompile(`^let\s+(?:mut\s+)?(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$`).FindStringSubmatch(s)
		if m == nil {
			if strings.HasPrefix(s, "let ") {
				return true, c.errf("変数宣言が未対応です（分割代入等）: %s", content)
			}
			return false, nil
		}
		if m[1] == "_" {
			if m[2] != "" {
				v, err := c.expr(m[2])
				if err != nil {
					return true, err
				}
				c.emit(v)
			}
			return true, nil
		}
		return true, c.emitDecl(m[1], m[2])
	case "kotlin", "swift":
		m := regexp.MustCompile(`^(?:var|let|val)\s+(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$`).FindStringSubmatch(s)
		if m == nil {
			if regexp.MustCompile(`^(?:var|let|val)\s`).MatchString(s) {
				return true, c.errf("変数宣言が未対応です（分割代入等）: %s", content)
			}
			return false, nil
		}
		return true, c.emitDecl(m[1], m[2])
	case "php":
		return false, nil
	default:
		// 💡 Java/C#/C/C++
		// 💡 C++ のスタックオブジェクト宣言 Dog dog("Pochi"); / Dog dog;
		if c.lang == "cpp" {
			if m := regexp.MustCompile(`^([A-Z]\w*)\s+(\w+)(?:\((.*)\))?$`).FindStringSubmatch(s); m != nil && m[1] != "V" {
				args := ""
				if m[3] != "" {
					v, err := c.exprList(m[3])
					if err != nil {
						return true, err
					}
					args = v
				}
				return true, c.emitDecl(m[2], m[1]+"("+args+")")
			}
		}
		if m := typeDeclRe.FindStringSubmatch(s); m != nil {
			// 💡 関数呼び出しや代入との誤認を避ける
			if strings.Contains(m[2], "(") {
				return false, nil
			}
			return true, c.emitDecl(m[2], m[4])
		}
		// 💡 ポインタ宣言
		if regexp.MustCompile(`^\w+\s*\*\s*\w+`).MatchString(s) {
			if strings.HasPrefix(s, "char*") || strings.HasPrefix(s, "const char*") {
				m := regexp.MustCompile(`^(?:const\s+)?char\*\s+(\w+)(?:\s*=\s*(.+))?$`).FindStringSubmatch(s)
				if m != nil {
					return true, c.emitDecl(m[1], m[2])
				}
			}
			return true, c.errf("ポインタ宣言は未対応です: %s", content)
		}
		return false, nil
	}
}

// 💡 emitDecl は let 宣言を出す
func (c *revCtx) emitDecl(name, rhs string) error {
	c.declared[name] = true
	if len(c.fnScopes) > 0 {
		c.fnScopes[len(c.fnScopes)-1].names[name] = true
	}
	if strings.TrimSpace(rhs) == "" || strings.TrimSpace(rhs) == "null" || strings.TrimSpace(rhs) == "nil" || strings.TrimSpace(rhs) == "None" {
		if raw := c.staticInits[name]; raw != "" {
			v, err := c.expr(raw)
			if err != nil {
				return err
			}
			c.emit("let " + name + " = " + v)
			return nil
		}
		c.emit("let " + name + " = null")
		return nil
	}
	// 💡 Rust struct リテラル Point { x: 3 } → Point() + フィールド代入
	if c.lang == "rust" {
		if m := regexp.MustCompile(`^(\w+)\s*\{(.*)\}$`).FindStringSubmatch(strings.TrimSpace(rhs)); m != nil && strings.Contains(m[2], ":") {
			c.trackVarClass(name, m[1]+"()")
			c.emit("let " + name + " = " + m[1] + "()")
			for _, part := range splitTop(m[2], ',') {
				part = strings.TrimSpace(part)
				if part == "" {
					continue
				}
				kv := strings.SplitN(part, ":", 2)
				if len(kv) != 2 {
					return c.errf("struct リテラルの形式が未対応です: %s", rhs)
				}
				v, err := c.expr(strings.TrimSpace(kv[1]))
				if err != nil {
					return err
				}
				c.emit(name + "." + strings.TrimSpace(kv[0]) + " = " + v)
			}
			return nil
		}
	}
	v, err := c.declRHS(rhs)
	if err != nil {
		return err
	}
	c.trackVarClass(name, v)
	c.emit("let " + name + " = " + v)
	return nil
}

// 💡 declRHS は宣言右辺（初期化子リスト等）を変換する
func (c *revCtx) declRHS(rhs string) (string, error) {
	rhs = strings.TrimSpace(rhs)
	// 💡 {1, 2, 3} / {{"k", v}} 形式の初期化子（Java/C#/C/C++ のみ。他言語の {} は辞書）
	if (c.lang == "java" || c.lang == "csharp" || c.lang == "c" || c.lang == "cpp") &&
		strings.HasPrefix(rhs, "{") && strings.HasSuffix(rhs, "}") && matchingClose(rhs, 0) == len(rhs)-1 {
		inner := strings.TrimSpace(rhs[1 : len(rhs)-1])
		if inner == "" {
			return "[]", nil
		}
		parts := splitTop(inner, ',')
		// 💡 {{"k", v}, ...} は辞書
		if strings.HasPrefix(strings.TrimSpace(parts[0]), "{") {
			var pairs []string
			for _, p := range parts {
				p = strings.TrimSpace(p)
				if strings.HasPrefix(p, "{") && strings.HasSuffix(p, "}") {
					kv := splitTop(p[1:len(p)-1], ',')
					if len(kv) == 2 {
						k, err := c.expr(kv[0])
						if err != nil {
							return "", err
						}
						v, err := c.expr(kv[1])
						if err != nil {
							return "", err
						}
						pairs = append(pairs, k+": "+v)
						continue
					}
				}
				return "", c.errf("初期化子の形式が未対応です: %s", rhs)
			}
			return "{" + strings.Join(pairs, ", ") + "}", nil
		}
		var elems []string
		for _, p := range parts {
			v, err := c.expr(p)
			if err != nil {
				return "", err
			}
			elems = append(elems, v)
		}
		return "[" + strings.Join(elems, ", ") + "]", nil
	}
	// 💡 new int[]{1, 2} / new List<object>{1, 2} / new ArrayList<>() 等
	if m := regexp.MustCompile(`^new\s+[\w:]+(?:<[^>]*>)?(?:\[\])?\s*(\{.*\})?$`).FindStringSubmatch(rhs); m != nil {
		if m[1] != "" {
			return c.declRHS(m[1])
		}
		if strings.Contains(rhs, "Map") || strings.Contains(rhs, "Dictionary") {
			return "{}", nil
		}
		if strings.Contains(rhs, "List") || strings.Contains(rhs, "Array") || strings.Contains(rhs, "Vector") || strings.Contains(rhs, "HashSet") {
			return "[]", nil
		}
	}
	if rhs == "[:]" {
		return "{}", nil
	}
	return c.expr(rhs)
}

// 📌 文の処理

// 💡 stmtString は単文を UniLang 文の文字列へ変換する（古典的 for の増分用）
func (c *revCtx) stmtString(s string) (string, error) {
	s = strings.TrimSpace(s)
	if s == "" {
		return "", nil
	}
	// 💡 一時的に out へ出して取り出す
	saved := c.out
	c.out = nil
	err := c.processLine(s)
	out := c.out
	c.out = saved
	if err != nil {
		return "", err
	}
	var parts []string
	for _, l := range out {
		parts = append(parts, strings.TrimSpace(l))
	}
	return strings.Join(parts, "; "), nil
}

var (
	compoundAssignRe = regexp.MustCompile(`^(.+?)\s*(\+|-|\*|/|%|\.)=\s*(.+)$`)
	plainAssignRe    = regexp.MustCompile(`^(.+?)\s*=([^=].*)$`)
	incDecRe         = regexp.MustCompile(`^(\$?\w+(?:\.\w+|->\w+|\[[^\]]*\])?)\s*(\+\+|--)$`)
	preIncDecRe      = regexp.MustCompile(`^(\+\+|--)\s*(\$?\w+(?:\.\w+|->\w+|\[[^\]]*\])?)$`)
	pushStmtRe       = regexp.MustCompile(`^(.+)\.(push|add|append|push_back)\s*\((.*)\)$`)
	targetRe         = regexp.MustCompile(`^(?:this|super|\w+)(?:\.\w+|\[[^\]]*\])*$`)
)

// 💡 validTarget は代入先として妥当か調べる
func (c *revCtx) validTarget(t string) bool {
	t = strings.TrimSpace(t)
	switch c.lang {
	case "php":
		t = strings.ReplaceAll(t, "->", ".")
		t = strings.ReplaceAll(t, "$", "")
	case "cpp", "c":
		t = strings.ReplaceAll(t, "->", ".")
	}
	return targetRe.MatchString(t)
}

// 💡 processStmt は宣言・制御以外の文を処理する
func (c *revCtx) processStmt(content string) error {
	s := stripSemi(content)
	// 💡 return
	if s == "return" || strings.HasPrefix(s, "return ") {
		rest := strings.TrimSpace(strings.TrimPrefix(s, "return"))
		if rest == "" {
			c.emit("return null")
			return nil
		}
		v, err := c.expr(rest)
		if err != nil {
			return err
		}
		c.emit("return " + v)
		return nil
	}
	// 💡 break / continue
	if s == "break" || s == "continue" {
		if s == "continue" && len(c.loops) > 0 && c.loops[len(c.loops)-1].inc != "" {
			c.emit(c.loops[len(c.loops)-1].inc)
		}
		c.emit(s)
		return nil
	}
	if strings.HasPrefix(s, "break ") || strings.HasPrefix(s, "continue ") {
		return c.errf("ラベル付き break/continue は未対応です: %s", content)
	}
	// 💡 throw
	if strings.HasPrefix(s, "throw ") || s == "throw" {
		rest := strings.TrimSpace(strings.TrimPrefix(s, "throw"))
		if rest == "" {
			return c.errf("再 throw は未対応です")
		}
		// 💡 throw new Exception("msg") / throw Exception("msg") 等
		if m := regexp.MustCompile(`^(?:new\s+)?(?:[\w:]+\.)?(?:Exception|RuntimeException|runtime_error|Error|UniThrow)\s*\((.*)\)$`).FindStringSubmatch(rest); m != nil {
			inner := strings.TrimSpace(m[1])
			inner = strings.TrimPrefix(inner, "value:")
			inner = strings.TrimSpace(inner)
			// 💡 生成コードの throw new RuntimeException(s("boom")) 等
			v, err := c.expr(inner)
			if err != nil {
				return err
			}
			c.emit("throw " + unwrapStrCall(v))
			return nil
		}
		v, err := c.expr(rest)
		if err != nil {
			return err
		}
		c.emit("throw " + v)
		return nil
	}
	// 💡 PHP echo / print
	if c.lang == "php" && (strings.HasPrefix(s, "echo ") || strings.HasPrefix(s, "print ")) {
		rest := strings.TrimSpace(s[strings.Index(s, " ")+1:])
		// 💡 echo expr . "\n"; 生成形
		rest = regexp.MustCompile(`\s*\.\s*"\\n"$`).ReplaceAllString(rest, "")
		// 💡 echo "caught\n"; 形式の末尾改行も落とす
		if m := regexp.MustCompile(`^"(.*)\\n"$`).FindStringSubmatch(rest); m != nil {
			rest = strconv.Quote(m[1])
		}
		v, err := c.expr(rest)
		if err != nil {
			return err
		}
		c.emit("print(" + v + ")")
		return nil
	}
	// 💡 C++ cout
	if c.lang == "cpp" && regexp.MustCompile(`^(?:std::)?cout\s*<<`).MatchString(s) {
		rest := regexp.MustCompile(`^(?:std::)?cout\s*<<\s*`).ReplaceAllString(s, "")
		var parts []string
		for _, p := range splitShift(rest) {
			p = strings.TrimSpace(p)
			if p == "std::endl" || p == "endl" || p == `"\n"` || p == `'\\n'` {
				continue
			}
			v, err := c.expr(p)
			if err != nil {
				return err
			}
			parts = append(parts, v)
		}
		if len(parts) == 0 {
			c.emit("print(\"\")")
		} else if len(parts) == 1 {
			c.emit("print(" + parts[0] + ")")
		} else {
			var strs []string
			for _, p := range parts {
				strs = append(strs, "str("+p+")")
			}
			c.emit("print(" + strings.Join(strs, " + ") + ")")
		}
		return nil
	}
	// 💡 増減
	if m := incDecRe.FindStringSubmatch(s); m != nil {
		op := "+"
		if m[2] == "--" {
			op = "-"
		}
		t, err := c.expr(m[1])
		if err != nil {
			return err
		}
		c.emit(t + " = " + t + " " + op + " 1")
		return nil
	}
	if m := preIncDecRe.FindStringSubmatch(s); m != nil {
		op := "+"
		if m[1] == "--" {
			op = "-"
		}
		t, err := c.expr(m[2])
		if err != nil {
			return err
		}
		c.emit(t + " = " + t + " " + op + " 1")
		return nil
	}
	// 💡 push 系メソッド文は代入へ戻す
	if m := pushStmtRe.FindStringSubmatch(s); m != nil && matchingClose(s, strings.Index(s, "(")) >= 0 {
		recvRaw := strings.TrimSpace(m[1])
		// 💡 レシーバが単純な形のときだけ対象にする
		if targetRe.MatchString(strings.ReplaceAll(strings.ReplaceAll(recvRaw, "->", "."), "$", "")) {
			recv, err := c.expr(recvRaw)
			if err != nil {
				return err
			}
			arg, err := c.expr(m[3])
			if err != nil {
				return err
			}
			c.emit(recv + " = push(" + recv + ", " + arg + ")")
			return nil
		}
	}
	// 💡 複合代入
	if m := compoundAssignRe.FindStringSubmatch(s); m != nil && c.validTarget(m[1]) {
		op := m[2]
		if op == "." {
			op = "+"
		}
		t, err := c.expr(m[1])
		if err != nil {
			return err
		}
		v, err := c.expr(m[3])
		if err != nil {
			return err
		}
		c.emit(t + " = " + t + " " + op + " (" + v + ")")
		return nil
	}
	// 💡 通常の代入
	if m := plainAssignRe.FindStringSubmatch(s); m != nil && c.validTarget(m[1]) {
		tRaw := strings.TrimSpace(m[1])
		t, err := c.expr(tRaw)
		if err != nil {
			return err
		}
		v, err := c.declRHS(m[2])
		if err != nil {
			return err
		}
		// 💡 init 内の this.x = null は let x へ寄せる（型固定防止）
		if c.curFn == "init" && v == "null" && len(c.classStack) > 0 {
			if m := regexp.MustCompile(`^this\.(\w+)$`).FindStringSubmatch(t); m != nil {
				cls := c.classStack[len(c.classStack)-1].name
				if c.classFields[cls] == nil {
					c.classFields[cls] = map[string]bool{}
				}
				if !c.classFields[cls][m[1]] {
					c.classFields[cls][m[1]] = true
					pos := c.rubyClassOutIdx + 1 + c.rubyInserted[c.rubyClassOutIdx]
					c.rubyInserted[c.rubyClassOutIdx]++
					line := strings.Repeat("    ", c.classStack[len(c.classStack)-1].depthBefore+1) + "let " + m[1]
					c.out = append(c.out, "")
					copy(c.out[pos+1:], c.out[pos:])
					c.out[pos] = line
				}
				return nil
			}
		}
		// 💡 PHP/Ruby 的な初出代入は宣言として扱う（PHP）
		if c.lang == "php" && identRe.MatchString(t) && !c.declared[t] {
			c.declared[t] = true
			c.trackVarClass(t, v)
			c.emit("let " + t + " = " + v)
			return nil
		}
		if identRe.MatchString(t) {
			c.trackVarClass(t, v)
		}
		c.emit(t + " = " + v)
		return nil
	}
	// 💡 式文
	v, err := c.expr(s)
	if err != nil {
		return err
	}
	c.emit(v)
	return nil
}

// 💡 splitShift は << で最上位分割する
func splitShift(s string) []string {
	var parts []string
	depth := 0
	start := 0
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c == '"' || c == '\'' {
			i++
			for i < len(s) && s[i] != c {
				if s[i] == '\\' {
					i++
				}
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
			if depth == 0 && strings.HasPrefix(s[i:], "<<") {
				parts = append(parts, s[start:i])
				i++
				start = i + 1
			}
		}
	}
	parts = append(parts, s[start:])
	return parts
}

// 📌 Ruby 部分集合

// 💡 rubyToUni は Ruby の部分集合を変換する（end ブロック形式）
func rubyToUni(src string) (string, error) {
	// 💡 前処理でヘルパー定義を落とす前に生成コード検出を保持する
	wasGenerated := detectGenerated("ruby", src)
	// 💡 生成ヘルパー定義を読み飛ばし、instance_variable 形式を戻す
	{
		var kept []string
		skipDepth := 0
		for _, line := range strings.Split(src, "\n") {
			trimmed := strings.TrimSpace(line)
			if skipDepth == 0 && (regexp.MustCompile(`^def\s+(uni_str|uni_print|uni_len|uni_add|uniCheckType|uni_type_parts|uni_actual_type|uni_type_name_compatible|uni_await)\b`).MatchString(trimmed) || strings.HasPrefix(trimmed, "class UniTask")) {
				skipDepth = 1
				continue
			}
			if skipDepth > 0 {
				if regexp.MustCompile(`^(?:def|class|module|if|unless|case|begin|while|until|for)\b`).MatchString(trimmed) || strings.Contains(trimmed, " do |") || strings.HasSuffix(trimmed, " do") {
					skipDepth++
				}
				if trimmed == "end" {
					skipDepth--
				}
				continue
			}
			kept = append(kept, line)
		}
		src = strings.Join(kept, "\n")
		// 💡 async 本体の UniTask 外枠を外し、def へ印を付ける
		{
			lines := strings.Split(src, "\n")
			var out []string
			for i := 0; i < len(lines); i++ {
				if i+1 < len(lines) && strings.HasPrefix(strings.TrimSpace(lines[i]), "def ") && strings.TrimSpace(lines[i+1]) == "return UniTask.new(-> {" {
					out = append(out, "async "+strings.TrimSpace(lines[i]))
					i++
					for i+1 < len(lines) && strings.TrimSpace(lines[i+1]) != "})" {
						i++
						out = append(out, lines[i])
					}
					i++
					continue
				}
				out = append(out, lines[i])
			}
			src = strings.Join(out, "\n")
		}
		src = replaceOutsideStrings(src, regexp.MustCompile(`\buni_str\(`), "str(")
		src = replaceOutsideStrings(src, regexp.MustCompile(`\buni_await\(`), "await (")
		// 💡 Counter.instance_variable_set(:@make, v) → Counter_make = v
		src = regexp.MustCompile(`(?m)^(\s*)([A-Z]\w*)\.instance_variable_set\(:@(\w+),\s*(.+)\)$`).ReplaceAllString(src, "$1${2}_$3 = $4")
		src = regexp.MustCompile(`([A-Z]\w*)\.instance_variable_get\(:@(\w+)\)`).ReplaceAllString(src, "${1}_$2")
		// 💡 obj.instance_variable_get(:@field) → obj.field
		src = regexp.MustCompile(`([\w\]]+)\.instance_variable_get\(:@(\w+)\)`).ReplaceAllString(src, "$1.$2")
		src = regexp.MustCompile(`(?m)^(\s*)([\w\]]+)\.instance_variable_set\(:@(\w+),\s*(.+)\)$`).ReplaceAllString(src, "$1$2.$3 = $4")
	}
	c := newRevCtx("ruby", src)
	c.generated = c.generated || wasGenerated
	// 💡 instance_variable 由来の静的変数はグローバルとして先に宣言扱いにする
	for _, line := range strings.Split(src, "\n") {
		if m := regexp.MustCompile(`^([A-Z]\w*_\w+)\s*=`).FindStringSubmatch(strings.TrimSpace(line)); m != nil {
			c.staticVars[m[1]] = true
		}
	}
	lines := revLines(src, true)
	type frame struct{ kind string }
	var stack []frame
	// 💡 生成コードのヘルパー定義（uni_str 等・UniTask）を読み飛ばす深さ
	skipRuby := 0
	rubyOpener := regexp.MustCompile(`^(?:def|class|module|if|unless|while|until|for|case|begin)\b`)
	for i, raw := range lines {
		c.lineNo = i + 1
		content := strings.TrimSpace(stripLineComment(raw, "#"))
		if content == "" {
			continue
		}
		if skipRuby > 0 {
			if content == "end" {
				skipRuby--
			} else if rubyOpener.MatchString(content) || strings.Contains(content, " do |") || strings.HasSuffix(content, " do") {
				skipRuby++
			}
			continue
		}
		if c.generated && (regexp.MustCompile(`^def uni_(?:str|print|len|add|await)\b`).MatchString(content) || content == "class UniTask") {
			skipRuby = 1
			continue
		}
		for _, u := range []string{"require", "require_relative", "include ", "extend ", "module ", "lambda", "proc", "yield", "attr_reader", "attr_writer", "private", "protected", "public", "alias ", "undef ", "BEGIN", "END"} {
			if strings.HasPrefix(content, u) {
				if u == "attr_reader" || u == "attr_writer" || u == "private" || u == "protected" || u == "public" {
					break
				}
				if u == "require" || u == "require_relative" {
					return "", c.errf("%s は未対応です（UniLangにモジュール機構がありません）: %s", strings.TrimSpace(u), content)
				}
				return "", c.errf("%s は未対応です", strings.TrimSpace(u))
			}
		}
		if regexp.MustCompile(`^(?:private|protected|public)\s*:`).MatchString(content) || content == "private" || content == "protected" || content == "public" {
			continue
		}
		if strings.HasPrefix(content, "attr_accessor") || strings.HasPrefix(content, "attr_reader") || strings.HasPrefix(content, "attr_writer") {
			// 💡 attr_accessor :x, :y はフィールド宣言として出す
			rest := strings.TrimSpace(content[strings.Index(content, " ")+1:])
			for _, part := range strings.Split(rest, ",") {
				name := strings.TrimSpace(strings.TrimPrefix(strings.TrimSpace(part), ":"))
				if identRe.MatchString(name) && len(c.classStack) > 0 {
					cls := c.classStack[len(c.classStack)-1].name
					if c.classFields[cls] == nil {
						c.classFields[cls] = map[string]bool{}
					}
					if !c.classFields[cls][name] {
						c.classFields[cls][name] = true
						c.emit("let " + name)
					}
				}
			}
			continue
		}
		// 💡 xs = recv.map { |x| expr } / select をループへ展開する
		if m := regexp.MustCompile(`^(\w+)\s*=\s*(.+)\.(map|select|filter)\s*\{\s*\|(\w+)\|\s*(.+)\}$`).FindStringSubmatch(content); m != nil {
			recv, err := c.expr(strings.TrimSpace(m[2]))
			if err != nil {
				return "", err
			}
			body, err := c.expr(strings.TrimSpace(m[5]))
			if err != nil {
				return "", err
			}
			c.declared[m[4]] = true
			if !c.declared[m[1]] {
				c.declared[m[1]] = true
				c.emit("let " + m[1] + " = []")
			} else {
				c.emit(m[1] + " = []")
			}
			inc := ""
			c.openBlock("for "+m[4]+" in "+recv+" {", &inc)
			if m[3] == "map" {
				c.emit(m[1] + " = push(" + m[1] + ", " + body + ")")
			} else {
				c.openBlock("if "+body+" {", nil)
				c.emit(m[1] + " = push(" + m[1] + ", " + m[4] + ")")
				c.closeBlock()
			}
			c.closeBlock()
			continue
		}
		if strings.Contains(content, " do |") || strings.HasSuffix(content, " do") {
			// 💡 xs.each do |x| 形式
			if m := regexp.MustCompile(`^(.+)\.each\s+do\s*\|(\w+)\|$`).FindStringSubmatch(content); m != nil {
				iter, err := c.expr(m[1])
				if err != nil {
					return "", err
				}
				c.declared[m[2]] = true
				inc := ""
				c.openBlock("for "+m[2]+" in "+iter+" {", &inc)
				stack = append(stack, frame{"for"})
				continue
			}
			return "", c.errf("ブロック付きメソッド呼び出しは未対応です: %s", content)
		}
		switch {
		case content == "end":
			if len(stack) == 0 {
				return "", c.errf("余分な end があります")
			}
			if stack[len(stack)-1].kind == "when" {
				stack = stack[:len(stack)-1]
				c.closeBlock()
			}
			// 💡 Ruby の暗黙 return: def 直下の最後の式文へ return を補う
			if stack[len(stack)-1].kind == "def" && len(c.out) > 0 {
				last := c.out[len(c.out)-1]
				trimmedLast := strings.TrimSpace(last)
				indent := last[:len(last)-len(strings.TrimLeft(last, " "))]
				if len(indent) == c.depth*4 && trimmedLast != "}" &&
					!strings.HasPrefix(trimmedLast, "return") &&
					!strings.HasPrefix(trimmedLast, "print(") &&
					!strings.HasPrefix(trimmedLast, "let ") &&
					!strings.HasPrefix(trimmedLast, "if ") &&
					!strings.HasPrefix(trimmedLast, "for ") &&
					!strings.HasPrefix(trimmedLast, "while ") &&
					!strings.HasPrefix(trimmedLast, "throw") &&
					trimmedLast != "break" && trimmedLast != "continue" &&
					!strings.Contains(trimmedLast, " = ") {
					c.out[len(c.out)-1] = indent + "return " + trimmedLast
				}
			}
			if stack[len(stack)-1].kind == "def" {
				c.curFn = ""
			}
			stack = stack[:len(stack)-1]
			c.closeBlock()
		case regexp.MustCompile(`^class\s+(\w+)(?:\s*<\s*(\w+))?$`).MatchString(content):
			m := regexp.MustCompile(`^class\s+(\w+)(?:\s*<\s*(\w+))?$`).FindStringSubmatch(content)
			header := "class " + m[1]
			if m[2] != "" {
				header += " extends " + m[2]
			}
			c.classStack = append(c.classStack, revClass{name: m[1], depthBefore: c.depth})
			c.emit(header + " {")
			c.rubyClassOutIdx = len(c.out) - 1
			c.depth++
			stack = append(stack, frame{"class"})
		case regexp.MustCompile(`^(async\s+)?def\s+(?:self\.)?(\w+)(?:\((.*)\))?$`).MatchString(content):
			m := regexp.MustCompile(`^(async\s+)?def\s+(self\.)?(\w+)(?:\((.*)\))?$`).FindStringSubmatch(content)
			name := m[3]
			if name == "initialize" {
				name = "init"
			}
			params, err := c.parseParamsRuby(m[4])
			if err != nil {
				return "", err
			}
			if len(c.classStack) > 0 {
				cls := c.classStack[len(c.classStack)-1].name
				if c.classMethods[cls] == nil {
					c.classMethods[cls] = map[string]bool{}
				}
				c.classMethods[cls][name] = true
			}
			prefix := "fn "
			if m[1] != "" {
				prefix = "async fn "
			}
			if m[2] != "" && len(c.classStack) > 0 {
				prefix = "static " + prefix
			}
			c.curFn = name
			c.openBlock(prefix+name+"("+strings.Join(params, ", ")+") {", nil)
			stack = append(stack, frame{"def"})
		case strings.HasPrefix(content, "def "):
			return "", c.errf("メソッド定義の形式が未対応です: %s", content)
		case regexp.MustCompile(`^if\s+(.+)$`).MatchString(content) && !strings.Contains(content, " then "):
			cond := regexp.MustCompile(`^if\s+(.+)$`).FindStringSubmatch(content)[1]
			v, err := c.expr(cond)
			if err != nil {
				return "", err
			}
			c.openBlock("if "+v+" {", nil)
			stack = append(stack, frame{"if"})
		case regexp.MustCompile(`^unless\s+(.+)$`).MatchString(content):
			cond := regexp.MustCompile(`^unless\s+(.+)$`).FindStringSubmatch(content)[1]
			v, err := c.expr(cond)
			if err != nil {
				return "", err
			}
			c.openBlock("if !("+v+") {", nil)
			stack = append(stack, frame{"if"})
		case regexp.MustCompile(`^elsif\s+(.+)$`).MatchString(content):
			cond := regexp.MustCompile(`^elsif\s+(.+)$`).FindStringSubmatch(content)[1]
			v, err := c.expr(cond)
			if err != nil {
				return "", err
			}
			c.depth--
			c.emit("} else if " + v + " {")
			c.depth++
		case content == "else":
			if len(stack) > 0 && (stack[len(stack)-1].kind == "when" || stack[len(stack)-1].kind == "case") {
				if stack[len(stack)-1].kind == "when" {
					c.depth--
					c.emit("}")
					stack = stack[:len(stack)-1]
				}
				c.openBlock("default {", nil)
				stack = append(stack, frame{"when"})
			} else {
				c.depth--
				c.emit("} else {")
				c.depth++
			}
		case regexp.MustCompile(`^while\s+(.+)$`).MatchString(content):
			cond := regexp.MustCompile(`^while\s+(.+)$`).FindStringSubmatch(content)[1]
			v, err := c.expr(cond)
			if err != nil {
				return "", err
			}
			inc := ""
			c.openBlock("while "+v+" {", &inc)
			stack = append(stack, frame{"while"})
		case regexp.MustCompile(`^until\s+(.+)$`).MatchString(content):
			cond := regexp.MustCompile(`^until\s+(.+)$`).FindStringSubmatch(content)[1]
			v, err := c.expr(cond)
			if err != nil {
				return "", err
			}
			inc := ""
			c.openBlock("while !("+v+") {", &inc)
			stack = append(stack, frame{"while"})
		case regexp.MustCompile(`^for\s+(\w+)\s+in\s+(.+)$`).MatchString(content):
			m := regexp.MustCompile(`^for\s+(\w+)\s+in\s+(.+)$`).FindStringSubmatch(content)
			iter := strings.TrimSpace(m[2])
			iter = strings.TrimSuffix(iter, ".to_a")
			var iterUni string
			if r, ok, err := c.rangeExprRuby(iter); err != nil {
				return "", err
			} else if ok {
				iterUni = r
			} else {
				v, err := c.expr(iter)
				if err != nil {
					return "", err
				}
				iterUni = v
			}
			c.declared[m[1]] = true
			inc := ""
			c.openBlock("for "+m[1]+" in "+iterUni+" {", &inc)
			stack = append(stack, frame{"for"})
		case content == "begin":
			c.openBlock("try {", nil)
			stack = append(stack, frame{"begin"})
		case strings.HasPrefix(content, "rescue"):
			m := regexp.MustCompile(`^rescue(?:\s+[\w:]+)?(?:\s*=>\s*(\w+))?$`).FindStringSubmatch(content)
			if m == nil {
				return "", c.errf("rescue の形式が未対応です: %s", content)
			}
			varName := m[1]
			if varName == "" {
				varName = "_e"
			}
			// 💡 生成形 rescue => _ex + 次行 e = _ex.message は呼び出し側で吸収する
			c.depth--
			c.emit("} catch " + varName + " {")
			c.depth++
			c.declared[varName] = true
		case content == "ensure":
			c.depth--
			c.emit("} finally {")
			c.depth++
		case strings.HasPrefix(content, "case "):
			subj := strings.TrimSpace(strings.TrimPrefix(content, "case "))
			v, err := c.expr(subj)
			if err != nil {
				return "", err
			}
			c.openBlock("switch "+v+" {", nil)
			stack = append(stack, frame{"case"})
		case strings.HasPrefix(content, "when "):
			vals := strings.TrimSpace(strings.TrimPrefix(content, "when "))
			var out []string
			for _, part := range splitTop(vals, ',') {
				v, err := c.expr(strings.TrimSpace(part))
				if err != nil {
					return "", err
				}
				out = append(out, v)
			}
			if len(stack) > 0 && stack[len(stack)-1].kind == "when" {
				c.depth--
				c.emit("}")
				stack = stack[:len(stack)-1]
			}
			c.openBlock("case "+strings.Join(out, ", ")+" {", nil)
			stack = append(stack, frame{"when"})
		case strings.HasPrefix(content, "raise"):
			rest := strings.TrimSpace(strings.TrimPrefix(content, "raise"))
			if rest == "" {
				return "", c.errf("再 raise は未対応です")
			}
			if m := regexp.MustCompile(`^(?:Exception|RuntimeError|StandardError)\s*,\s*(.+)$`).FindStringSubmatch(rest); m != nil {
				rest = m[1]
			} else if m := regexp.MustCompile(`^(?:Exception|RuntimeError|StandardError)(?:\.new)?\((.*)\)$`).FindStringSubmatch(rest); m != nil {
				rest = m[1]
			}
			v, err := c.expr(rest)
			if err != nil {
				return "", err
			}
			c.emit("throw " + v)
		default:
			if err := c.rubyStmt(content, lines, i); err != nil {
				return "", err
			}
		}
	}
	if len(stack) > 0 || c.depth != 0 {
		return "", fmt.Errorf("ruby逆変換: end が不足しています")
	}
	return strings.Join(c.out, "\n") + "\n", nil
}

// 💡 parseParamsRuby は Ruby の引数列を読む
func (c *revCtx) parseParamsRuby(s string) ([]string, error) {
	s = strings.TrimSpace(s)
	if s == "" {
		return nil, nil
	}
	var out []string
	for _, p := range splitTop(s, ',') {
		p = strings.TrimSpace(p)
		if strings.ContainsAny(p, "*&") || strings.Contains(p, "=") || strings.Contains(p, ":") {
			return nil, c.errf("引数が未対応です（既定値・可変長・キーワード）: %s", p)
		}
		if !identRe.MatchString(p) {
			return nil, c.errf("引数が未対応です: %s", p)
		}
		out = append(out, p)
		c.declared[p] = true
	}
	return out, nil
}

// 💡 rangeExprRuby は (0...n) / 0..n 形式を range() へ変換する
func (c *revCtx) rangeExprRuby(iter string) (string, bool, error) {
	iter = strings.TrimSpace(unwrapOuter(iter))
	if m := regexp.MustCompile(`^0\.\.\.(.+)$`).FindStringSubmatch(iter); m != nil {
		v, err := c.expr(m[1])
		return "range(" + v + ")", true, err
	}
	if m := regexp.MustCompile(`^0\.\.(\d+)$`).FindStringSubmatch(iter); m != nil {
		n, _ := strconv.Atoi(m[1])
		return fmt.Sprintf("range(%d)", n+1), true, nil
	}
	if strings.Contains(iter, "..") {
		return "", true, c.errf("0 始まり以外の範囲式は未対応です: %s", iter)
	}
	return "", false, nil
}

// 💡 rubyStmt は Ruby の単文を処理する
func (c *revCtx) rubyStmt(content string, lines []string, idx int) error {
	s := content
	if len(c.classStack) > 0 {
		if m := regexp.MustCompile(`^(_uni_\w+)\((.*)\)$`).FindStringSubmatch(s); m != nil {
			s = "this." + m[1] + "(" + m[2] + ")"
		}
	}
	// 💡 生成形 e = _ex.message は catch 変数へ吸収済みとして落とす
	if m := regexp.MustCompile(`^(\w+)\s*=\s*_ex\.message$`).FindStringSubmatch(s); m != nil {
		// 💡 直前の catch _ex を catch e へ書き換える
		for j := len(c.out) - 1; j >= 0; j-- {
			if strings.Contains(c.out[j], "catch _ex") {
				c.out[j] = strings.Replace(c.out[j], "catch _ex", "catch "+m[1], 1)
				c.declared[m[1]] = true
				return nil
			}
		}
		return nil
	}
	// 💡 修飾子 if/unless
	if m := regexp.MustCompile(`^(.+?)\s+(if|unless)\s+(.+)$`).FindStringSubmatch(s); m != nil &&
		!strings.Contains(m[1], "=") {
		cond, err := c.expr(m[3])
		if err != nil {
			return err
		}
		if m[2] == "unless" {
			cond = "!(" + cond + ")"
		}
		c.openBlock("if "+cond+" {", nil)
		if err := c.rubyStmt(m[1], lines, idx); err != nil {
			return err
		}
		c.closeBlock()
		return nil
	}
	// 💡 puts / print / p
	if m := regexp.MustCompile(`^(?:puts|print|p)\s+(.+)$`).FindStringSubmatch(s); m != nil && !strings.HasPrefix(strings.TrimSpace(m[1]), "=") {
		v, err := c.expr(m[1])
		if err != nil {
			return err
		}
		c.emit("print(" + v + ")")
		return nil
	}
	if s == "puts" || s == "print" {
		c.emit("print(\"\")")
		return nil
	}
	// 💡 return / break / continue / next
	if s == "return" || strings.HasPrefix(s, "return ") {
		rest := strings.TrimSpace(strings.TrimPrefix(s, "return"))
		if rest == "" {
			c.emit("return null")
			return nil
		}
		v, err := c.expr(rest)
		if err != nil {
			return err
		}
		c.emit("return " + v)
		return nil
	}
	if s == "break" {
		c.emit("break")
		return nil
	}
	if s == "next" || s == "continue" {
		c.emit("continue")
		return nil
	}
	// 💡 複合代入
	if m := compoundAssignRe.FindStringSubmatch(s); m != nil && c.validTargetRuby(m[1]) {
		t, err := c.expr(m[1])
		if err != nil {
			return err
		}
		v, err := c.expr(m[3])
		if err != nil {
			return err
		}
		c.emit(t + " = " + t + " " + m[2] + " (" + v + ")")
		return nil
	}
	// 💡 代入（初出は let）
	if m := plainAssignRe.FindStringSubmatch(s); m != nil && c.validTargetRuby(m[1]) {
		tRaw := strings.TrimSpace(m[1])
		t, err := c.expr(tRaw)
		if err != nil {
			return err
		}
		v, err := c.expr(m[2])
		if err != nil {
			return err
		}
		// 💡 initialize 内の this.x = null は let x へ寄せる（型固定防止）
		if c.curFn == "init" && v == "null" && len(c.classStack) > 0 {
			if m := regexp.MustCompile(`^this\.(\w+)$`).FindStringSubmatch(t); m != nil {
				cls := c.classStack[len(c.classStack)-1].name
				if c.classFields[cls] == nil {
					c.classFields[cls] = map[string]bool{}
				}
				if !c.classFields[cls][m[1]] {
					c.classFields[cls][m[1]] = true
					pos := c.rubyClassOutIdx + 1 + c.rubyInserted[c.rubyClassOutIdx]
					c.rubyInserted[c.rubyClassOutIdx]++
					line := strings.Repeat("    ", c.depth-1) + "let " + m[1]
					c.out = append(c.out, "")
					copy(c.out[pos+1:], c.out[pos:])
					c.out[pos] = line
				}
				return nil
			}
		}
		if identRe.MatchString(t) && c.staticVars[t] && c.depth == 0 && !c.staticVarEmitted[t] {
			c.staticVarEmitted[t] = true
			c.declared[t] = true
			c.trackVarClass(t, v)
			c.emit("let " + t + " = " + v)
			return nil
		}
		if identRe.MatchString(t) && !c.declared[t] && !c.staticVars[t] {
			c.declared[t] = true
			c.trackVarClass(t, v)
			c.emit("let " + t + " = " + v)
			return nil
		}
		if identRe.MatchString(t) {
			c.trackVarClass(t, v)
		}
		c.emit(t + " = " + v)
		return nil
	}
	// 💡 push 系
	if m := pushStmtRe.FindStringSubmatch(s); m != nil {
		recv, err := c.expr(m[1])
		if err != nil {
			return err
		}
		arg, err := c.expr(m[3])
		if err != nil {
			return err
		}
		c.emit(recv + " = push(" + recv + ", " + arg + ")")
		return nil
	}
	// 💡 式文
	v, err := c.expr(s)
	if err != nil {
		return err
	}
	c.emit(v)
	return nil
}

// 💡 validTargetRuby は Ruby の代入先として妥当か調べる
func (c *revCtx) validTargetRuby(t string) bool {
	t = strings.TrimSpace(t)
	if strings.HasPrefix(t, "@@") || strings.HasPrefix(t, "$") {
		return false
	}
	t = regexp.MustCompile(`@(\w+)`).ReplaceAllString(t, "this.$1")
	return targetRe.MatchString(t)
}

// 📌 各言語の入口

func typescriptToUni(src string) (string, error) { return braceToUni("typescript", src) }
func phpToUni(src string) (string, error)        { return braceToUni("php", src) }
func rustToUni(src string) (string, error)       { return braceToUni("rust", src) }
func javaToUni(src string) (string, error)       { return braceToUni("java", src) }
func csharpToUni(src string) (string, error)     { return braceToUni("csharp", src) }
func kotlinToUni(src string) (string, error)     { return braceToUni("kotlin", src) }
func swiftToUni(src string) (string, error)      { return braceToUni("swift", src) }
func cToUni(src string) (string, error)          { return braceToUni("c", src) }
func cppToUni(src string) (string, error)        { return braceToUni("cpp", src) }
