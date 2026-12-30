// 📌 YAML/TOML 逆変換（部分集合パーサ）
package main

import (
	"fmt"
	"strconv"
	"strings"
)

// 💡 uniLiteralOrdered は順序保持マップ含む値を UniLang リテラルにする
func uniLiteralOrdered(v interface{}) string {
	switch x := v.(type) {
	case *OrderedMap:
		parts := make([]string, len(x.Keys))
		for i, k := range x.Keys {
			parts[i] = strconv.Quote(k) + ": " + uniLiteralOrdered(x.Vals[k])
		}
		return "{" + strings.Join(parts, ", ") + "}"
	case []interface{}:
		parts := make([]string, len(x))
		for i, e := range x {
			parts[i] = uniLiteralOrdered(e)
		}
		return "[" + strings.Join(parts, ", ") + "]"
	}
	return uniLiteral(v)
}

func orderedToUni(m *OrderedMap) string {
	var sb strings.Builder
	for _, k := range m.Keys {
		sb.WriteString("let " + k + " = " + uniLiteralOrdered(m.Vals[k]) + "\n")
	}
	return sb.String()
}

func newOrdered() *OrderedMap {
	return &OrderedMap{Vals: map[string]interface{}{}}
}

func (m *OrderedMap) set(k string, v interface{}) {
	if _, ok := m.Vals[k]; !ok {
		m.Keys = append(m.Keys, k)
	}
	m.Vals[k] = v
}

// 📌 YAML 部分集合パーサ
type yamlLine struct {
	indent int
	text   string
	no     int
}

func parseYAML(src string) (string, error) {
	var lines []yamlLine
	for i, raw := range strings.Split(src, "\n") {
		trimmed := strings.TrimRight(raw, " \t\r")
		content := strings.TrimSpace(trimmed)
		if content == "" || strings.HasPrefix(content, "#") || content == "---" {
			continue
		}
		if strings.HasPrefix(content, "...") {
			return "", fmt.Errorf("YAML逆変換では複数ドキュメントは未対応です")
		}
		indent := len(trimmed) - len(strings.TrimLeft(trimmed, " "))
		if strings.ContainsRune(strings.TrimLeft(trimmed, " ")[:0], '\t') {
			return "", fmt.Errorf("%d行目: YAMLのインデントにタブは使えません", i+1)
		}
		lines = append(lines, yamlLine{indent, content, i + 1})
	}
	if len(lines) == 0 {
		return "", nil
	}
	pos := 0
	v, err := yamlBlock(lines, &pos, lines[0].indent)
	if err != nil {
		return "", err
	}
	if pos < len(lines) {
		return "", fmt.Errorf("%d行目: YAMLの構造が不正です", lines[pos].no)
	}
	if m, ok := v.(*OrderedMap); ok {
		return orderedToUni(m), nil
	}
	return "let data = " + uniLiteralOrdered(v) + "\n", nil
}

func yamlBlock(lines []yamlLine, pos *int, indent int) (interface{}, error) {
	if *pos >= len(lines) {
		return nil, nil
	}
	if strings.HasPrefix(lines[*pos].text, "- ") || lines[*pos].text == "-" {
		var out []interface{}
		for *pos < len(lines) && lines[*pos].indent == indent &&
			(strings.HasPrefix(lines[*pos].text, "- ") || lines[*pos].text == "-") {
			rest := strings.TrimSpace(strings.TrimPrefix(lines[*pos].text, "-"))
			if rest == "" {
				(*pos)++
				if *pos < len(lines) && lines[*pos].indent > indent {
					v, err := yamlBlock(lines, pos, lines[*pos].indent)
					if err != nil {
						return nil, err
					}
					out = append(out, v)
				} else {
					out = append(out, nil)
				}
				continue
			}
			// 💡 "- key: value" 形式は同一行からマップが始まる
			if k, _, ok := yamlSplitKey(rest); ok && !strings.HasPrefix(rest, "[") && !strings.HasPrefix(rest, "{") {
				_ = k
				lines[*pos].text = rest
				lines[*pos].indent = indent + 2
				v, err := yamlBlock(lines, pos, indent+2)
				if err != nil {
					return nil, err
				}
				out = append(out, v)
				continue
			}
			v, err := yamlScalar(rest, lines[*pos].no)
			if err != nil {
				return nil, err
			}
			out = append(out, v)
			(*pos)++
		}
		return out, nil
	}
	if _, _, ok := yamlSplitKey(lines[*pos].text); ok {
		m := newOrdered()
		for *pos < len(lines) && lines[*pos].indent == indent {
			k, rest, ok := yamlSplitKey(lines[*pos].text)
			if !ok {
				break
			}
			no := lines[*pos].no
			(*pos)++
			if rest != "" {
				v, err := yamlScalar(rest, no)
				if err != nil {
					return nil, err
				}
				m.set(k, v)
				continue
			}
			if *pos < len(lines) && lines[*pos].indent > indent {
				v, err := yamlBlock(lines, pos, lines[*pos].indent)
				if err != nil {
					return nil, err
				}
				m.set(k, v)
			} else if *pos < len(lines) && lines[*pos].indent == indent &&
				(strings.HasPrefix(lines[*pos].text, "- ") || lines[*pos].text == "-") {
				// 💡 値のリストがキーと同じインデントで続く形
				v, err := yamlBlock(lines, pos, indent)
				if err != nil {
					return nil, err
				}
				m.set(k, v)
			} else {
				m.set(k, nil)
			}
		}
		return m, nil
	}
	v, err := yamlScalar(lines[*pos].text, lines[*pos].no)
	(*pos)++
	return v, err
}

// 💡 yamlSplitKey は "key: value" / "key:" を分ける
func yamlSplitKey(s string) (string, string, bool) {
	if strings.HasPrefix(s, "\"") || strings.HasPrefix(s, "'") {
		q := s[0]
		end := strings.IndexByte(s[1:], q)
		if end < 0 {
			return "", "", false
		}
		rest := strings.TrimSpace(s[end+2:])
		if !strings.HasPrefix(rest, ":") {
			return "", "", false
		}
		key, err := strconv.Unquote(s[:end+2])
		if q == '\'' {
			key = s[1 : end+1]
			err = nil
		}
		if err != nil {
			return "", "", false
		}
		return key, strings.TrimSpace(rest[1:]), true
	}
	idx := strings.Index(s, ":")
	if idx < 0 {
		return "", "", false
	}
	rest := s[idx+1:]
	if rest != "" && !strings.HasPrefix(rest, " ") {
		return "", "", false
	}
	key := strings.TrimSpace(s[:idx])
	if key == "" || strings.ContainsAny(key, "[]{}#,") {
		return "", "", false
	}
	return key, strings.TrimSpace(rest), true
}

func yamlScalar(s string, no int) (interface{}, error) {
	s = strings.TrimSpace(s)
	// 💡 コメント除去（引用符外の " #" 以降）
	if !strings.HasPrefix(s, "\"") && !strings.HasPrefix(s, "'") {
		if idx := strings.Index(s, " #"); idx >= 0 {
			s = strings.TrimSpace(s[:idx])
		}
	}
	switch {
	case s == "" || s == "null" || s == "~" || s == "Null" || s == "NULL":
		return nil, nil
	case s == "true" || s == "True":
		return true, nil
	case s == "false" || s == "False":
		return false, nil
	case strings.HasPrefix(s, "&") || strings.HasPrefix(s, "*") || strings.HasPrefix(s, "!") ||
		strings.HasPrefix(s, "|") || strings.HasPrefix(s, ">"):
		return nil, fmt.Errorf("%d行目: YAMLのアンカー・タグ・複数行文字列は未対応です", no)
	case strings.HasPrefix(s, "\""):
		v, err := strconv.Unquote(s)
		if err != nil {
			return nil, fmt.Errorf("%d行目: 文字列が不正です: %s", no, s)
		}
		return v, nil
	case strings.HasPrefix(s, "'"):
		if len(s) < 2 || !strings.HasSuffix(s, "'") {
			return nil, fmt.Errorf("%d行目: 文字列が不正です: %s", no, s)
		}
		return strings.ReplaceAll(s[1:len(s)-1], "''", "'"), nil
	case strings.HasPrefix(s, "["):
		if !strings.HasSuffix(s, "]") {
			return nil, fmt.Errorf("%d行目: フローリストが閉じていません", no)
		}
		inner := strings.TrimSpace(s[1 : len(s)-1])
		if inner == "" {
			return []interface{}{}, nil
		}
		var out []interface{}
		for _, part := range splitFlow(inner) {
			v, err := yamlScalar(part, no)
			if err != nil {
				return nil, err
			}
			out = append(out, v)
		}
		return out, nil
	case strings.HasPrefix(s, "{"):
		if !strings.HasSuffix(s, "}") {
			return nil, fmt.Errorf("%d行目: フローマップが閉じていません", no)
		}
		inner := strings.TrimSpace(s[1 : len(s)-1])
		m := newOrdered()
		if inner == "" {
			return m, nil
		}
		for _, part := range splitFlow(inner) {
			k, rest, ok := yamlSplitKey(strings.TrimSpace(part))
			if !ok {
				return nil, fmt.Errorf("%d行目: フローマップの要素が不正です: %s", no, part)
			}
			v, err := yamlScalar(rest, no)
			if err != nil {
				return nil, err
			}
			m.set(k, v)
		}
		return m, nil
	}
	if f, err := strconv.ParseFloat(strings.ReplaceAll(s, "_", ""), 64); err == nil {
		return f, nil
	}
	return s, nil
}

// 💡 splitFlow は引用符と入れ子を考慮してカンマで分ける
func splitFlow(s string) []string {
	var parts []string
	depth := 0
	var quote byte
	start := 0
	for i := 0; i < len(s); i++ {
		c := s[i]
		if quote != 0 {
			if c == quote && (i == 0 || s[i-1] != '\\') {
				quote = 0
			}
			continue
		}
		switch c {
		case '"', '\'':
			quote = c
		case '[', '{':
			depth++
		case ']', '}':
			depth--
		case ',':
			if depth == 0 {
				parts = append(parts, strings.TrimSpace(s[start:i]))
				start = i + 1
			}
		}
	}
	parts = append(parts, strings.TrimSpace(s[start:]))
	return parts
}

// 📌 TOML 部分集合パーサ
func parseTOML(src string) (string, error) {
	root := newOrdered()
	current := root
	for i, raw := range strings.Split(src, "\n") {
		no := i + 1
		line := strings.TrimSpace(stripTOMLComment(raw))
		if line == "" {
			continue
		}
		if strings.HasPrefix(line, "[[") {
			if !strings.HasSuffix(line, "]]") {
				return "", fmt.Errorf("%d行目: 配列テーブルが不正です", no)
			}
			path := strings.Split(strings.TrimSpace(line[2:len(line)-2]), ".")
			parent := tomlTable(root, path[:len(path)-1])
			key := strings.TrimSpace(path[len(path)-1])
			var arr []interface{}
			if existing, ok := parent.Vals[key].([]interface{}); ok {
				arr = existing
			}
			item := newOrdered()
			arr = append(arr, item)
			parent.set(key, arr)
			current = item
			continue
		}
		if strings.HasPrefix(line, "[") {
			if !strings.HasSuffix(line, "]") {
				return "", fmt.Errorf("%d行目: テーブルが不正です", no)
			}
			path := strings.Split(strings.TrimSpace(line[1:len(line)-1]), ".")
			current = tomlTable(root, path)
			continue
		}
		eq := tomlEqIndex(line)
		if eq < 0 {
			return "", fmt.Errorf("%d行目: TOMLの行が不正です: %s", no, line)
		}
		keyPart := strings.TrimSpace(line[:eq])
		valPart := strings.TrimSpace(line[eq+1:])
		v, err := tomlValueParse(valPart, no)
		if err != nil {
			return "", err
		}
		keys := strings.Split(keyPart, ".")
		target := current
		for _, k := range keys[:len(keys)-1] {
			target = tomlTable(target, []string{strings.TrimSpace(k)})
		}
		target.set(tomlKey(strings.TrimSpace(keys[len(keys)-1])), v)
	}
	return orderedToUni(root), nil
}

func tomlTable(root *OrderedMap, path []string) *OrderedMap {
	cur := root
	for _, p := range path {
		k := tomlKey(strings.TrimSpace(p))
		if next, ok := cur.Vals[k].(*OrderedMap); ok {
			cur = next
			continue
		}
		if arr, ok := cur.Vals[k].([]interface{}); ok && len(arr) > 0 {
			if last, ok := arr[len(arr)-1].(*OrderedMap); ok {
				cur = last
				continue
			}
		}
		next := newOrdered()
		cur.set(k, next)
		cur = next
	}
	return cur
}

func tomlKey(s string) string {
	if strings.HasPrefix(s, "\"") {
		if v, err := strconv.Unquote(s); err == nil {
			return v
		}
	}
	if strings.HasPrefix(s, "'") && strings.HasSuffix(s, "'") && len(s) >= 2 {
		return s[1 : len(s)-1]
	}
	return s
}

func stripTOMLComment(s string) string {
	var quote byte
	for i := 0; i < len(s); i++ {
		c := s[i]
		if quote != 0 {
			if c == quote && (quote == '\'' || i == 0 || s[i-1] != '\\') {
				quote = 0
			}
			continue
		}
		if c == '"' || c == '\'' {
			quote = c
		}
		if c == '#' {
			return s[:i]
		}
	}
	return s
}

func tomlEqIndex(s string) int {
	var quote byte
	for i := 0; i < len(s); i++ {
		c := s[i]
		if quote != 0 {
			if c == quote && (quote == '\'' || i == 0 || s[i-1] != '\\') {
				quote = 0
			}
			continue
		}
		if c == '"' || c == '\'' {
			quote = c
		}
		if c == '=' {
			return i
		}
	}
	return -1
}

func tomlValueParse(s string, no int) (interface{}, error) {
	s = strings.TrimSpace(s)
	switch {
	case strings.HasPrefix(s, "\"\"\"") || strings.HasPrefix(s, "'''"):
		return nil, fmt.Errorf("%d行目: TOMLの複数行文字列は未対応です", no)
	case strings.HasPrefix(s, "\""):
		v, err := strconv.Unquote(s)
		if err != nil {
			return nil, fmt.Errorf("%d行目: 文字列が不正です: %s", no, s)
		}
		return v, nil
	case strings.HasPrefix(s, "'"):
		if len(s) < 2 || !strings.HasSuffix(s, "'") {
			return nil, fmt.Errorf("%d行目: 文字列が不正です: %s", no, s)
		}
		return s[1 : len(s)-1], nil
	case s == "true":
		return true, nil
	case s == "false":
		return false, nil
	case strings.HasPrefix(s, "["):
		if !strings.HasSuffix(s, "]") {
			return nil, fmt.Errorf("%d行目: 配列が閉じていません（複数行配列は未対応）", no)
		}
		inner := strings.TrimSpace(s[1 : len(s)-1])
		if inner == "" {
			return []interface{}{}, nil
		}
		var out []interface{}
		for _, part := range splitFlow(inner) {
			if strings.TrimSpace(part) == "" {
				continue
			}
			v, err := tomlValueParse(part, no)
			if err != nil {
				return nil, err
			}
			out = append(out, v)
		}
		return out, nil
	case strings.HasPrefix(s, "{"):
		if !strings.HasSuffix(s, "}") {
			return nil, fmt.Errorf("%d行目: インラインテーブルが閉じていません", no)
		}
		inner := strings.TrimSpace(s[1 : len(s)-1])
		m := newOrdered()
		if inner == "" {
			return m, nil
		}
		for _, part := range splitFlow(inner) {
			eq := tomlEqIndex(part)
			if eq < 0 {
				return nil, fmt.Errorf("%d行目: インラインテーブルの要素が不正です: %s", no, part)
			}
			v, err := tomlValueParse(strings.TrimSpace(part[eq+1:]), no)
			if err != nil {
				return nil, err
			}
			m.set(tomlKey(strings.TrimSpace(part[:eq])), v)
		}
		return m, nil
	}
	clean := strings.ReplaceAll(s, "_", "")
	if f, err := strconv.ParseFloat(clean, 64); err == nil {
		return f, nil
	}
	// 💡 日時等は文字列として取り込む
	return s, nil
}
