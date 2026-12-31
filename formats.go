// 📌 データ形式への変換と逆変換
package main

import (
	"encoding/csv"
	"encoding/json"
	"fmt"
	"html"
	"sort"
	"strconv"
	"strings"
)

func envData(env *Env) *OrderedMap {
	m := &OrderedMap{Vals: map[string]interface{}{}}
	for _, k := range env.order {
		m.Keys = append(m.Keys, k)
		m.Vals[k] = env.vars[k]
	}
	return m
}

func toJSONValue(v interface{}) interface{} {
	switch x := v.(type) {
	case *OrderedMap:
		// 💡 順序保持のため手書きJSONを使う
		return x
	case []interface{}:
		out := make([]interface{}, len(x))
		for i, e := range x {
			out[i] = toJSONValue(e)
		}
		return out
	}
	return v
}

func writeJSON(sb *strings.Builder, v interface{}, indent string) {
	switch x := v.(type) {
	case *OrderedMap:
		if len(x.Keys) == 0 {
			sb.WriteString("{}")
			return
		}
		sb.WriteString("{\n")
		for i, k := range x.Keys {
			sb.WriteString(indent + "  " + strconv.Quote(k) + ": ")
			writeJSON(sb, x.Vals[k], indent+"  ")
			if i < len(x.Keys)-1 {
				sb.WriteString(",")
			}
			sb.WriteString("\n")
		}
		sb.WriteString(indent + "}")
	case []interface{}:
		if len(x) == 0 {
			sb.WriteString("[]")
			return
		}
		sb.WriteString("[\n")
		for i, e := range x {
			sb.WriteString(indent + "  ")
			writeJSON(sb, e, indent+"  ")
			if i < len(x)-1 {
				sb.WriteString(",")
			}
			sb.WriteString("\n")
		}
		sb.WriteString(indent + "]")
	case string:
		sb.WriteString(strconv.Quote(x))
	case float64:
		sb.WriteString(stringify(x))
	case bool:
		sb.WriteString(stringify(x))
	case nil:
		sb.WriteString("null")
	default:
		sb.WriteString(strconv.Quote(stringify(v)))
	}
}

func scalarYAML(v interface{}) string {
	switch x := v.(type) {
	case string:
		return strconv.Quote(x)
	case nil:
		return "null"
	}
	return stringify(v)
}

func writeYAML(sb *strings.Builder, v interface{}, indent string) {
	switch x := v.(type) {
	case *OrderedMap:
		for _, k := range x.Keys {
			switch x.Vals[k].(type) {
			case *OrderedMap, []interface{}:
				sb.WriteString(indent + k + ":\n")
				writeYAML(sb, x.Vals[k], indent+"  ")
			default:
				sb.WriteString(indent + k + ": " + scalarYAML(x.Vals[k]) + "\n")
			}
		}
	case []interface{}:
		for _, e := range x {
			switch e.(type) {
			case *OrderedMap, []interface{}:
				sb.WriteString(indent + "-\n")
				writeYAML(sb, e, indent+"  ")
			default:
				sb.WriteString(indent + "- " + scalarYAML(e) + "\n")
			}
		}
	default:
		sb.WriteString(indent + scalarYAML(v) + "\n")
	}
}

func writeTOML(sb *strings.Builder, m *OrderedMap) error {
	writeTOMLTable(sb, m, "")
	return nil
}

// 💡 writeTOMLTable は入れ子テーブルを [a.b.c] 形式で再帰的に出す。
// 各階層で通常キーをテーブルより先に出す（後続キーが配下になるのを防ぐ）。
func writeTOMLTable(sb *strings.Builder, m *OrderedMap, prefix string) {
	keys := append([]string{}, m.Keys...)
	sort.SliceStable(keys, func(i, j int) bool {
		_, iTable := m.Vals[keys[i]].(*OrderedMap)
		_, jTable := m.Vals[keys[j]].(*OrderedMap)
		return !iTable && jTable
	})
	for _, k := range keys {
		if _, isTable := m.Vals[k].(*OrderedMap); !isTable {
			sb.WriteString(k + " = " + tomlValue(m.Vals[k]) + "\n")
		}
	}
	for _, k := range keys {
		if x, isTable := m.Vals[k].(*OrderedMap); isTable {
			path := k
			if prefix != "" {
				path = prefix + "." + k
			}
			sb.WriteString("\n[" + path + "]\n")
			writeTOMLTable(sb, x, path)
		}
	}
}

func tomlValue(v interface{}) string {
	switch x := v.(type) {
	case string:
		return strconv.Quote(x)
	case []interface{}:
		parts := make([]string, len(x))
		for i, e := range x {
			parts[i] = tomlValue(e)
		}
		return "[" + strings.Join(parts, ", ") + "]"
	case *OrderedMap:
		parts := make([]string, len(x.Keys))
		for i, k := range x.Keys {
			parts[i] = k + " = " + tomlValue(x.Vals[k])
		}
		return "{" + strings.Join(parts, ", ") + "}"
	case nil:
		return `""`
	}
	return stringify(v)
}

func writeXML(sb *strings.Builder, name string, v interface{}, indent string) {
	switch x := v.(type) {
	case *OrderedMap:
		sb.WriteString(indent + "<" + name + ">\n")
		for _, k := range x.Keys {
			writeXML(sb, k, x.Vals[k], indent+"  ")
		}
		sb.WriteString(indent + "</" + name + ">\n")
	case []interface{}:
		for _, e := range x {
			writeXML(sb, name, e, indent)
		}
	default:
		sb.WriteString(indent + "<" + name + ">" + html.EscapeString(stringify(v)) + "</" + name + ">\n")
	}
}

func convertFormat(env *Env, format string) (string, error) {
	data := envData(env)
	var sb strings.Builder
	switch format {
	case "json":
		writeJSON(&sb, data, "")
		sb.WriteString("\n")
	case "yaml":
		writeYAML(&sb, data, "")
	case "toml":
		if err := writeTOML(&sb, data); err != nil {
			return "", err
		}
	case "xml":
		sb.WriteString("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n")
		writeXML(&sb, "root", data, "")
	case "csv":
		// 💡 リスト型変数のうち最初のものを表として出す
		var rows []interface{}
		for _, k := range data.Keys {
			if list, ok := data.Vals[k].([]interface{}); ok && len(list) > 0 {
				if _, isMap := list[0].(*OrderedMap); isMap {
					rows = list
					break
				}
			}
		}
		if rows == nil {
			return "", fmt.Errorf("CSV変換には辞書のリスト変数が必要です")
		}
		cols := rows[0].(*OrderedMap).Keys
		w := csv.NewWriter(&sb)
		w.Write(cols)
		for _, r := range rows {
			m := r.(*OrderedMap)
			rec := make([]string, len(cols))
			for i, c := range cols {
				rec[i] = stringify(m.Vals[c])
			}
			w.Write(rec)
		}
		w.Flush()
	case "markdown":
		sb.WriteString("# Data\n\n")
		for _, k := range data.Keys {
			sb.WriteString("- **" + k + "**: " + stringify(data.Vals[k]) + "\n")
		}
	case "html":
		sb.WriteString("<!DOCTYPE html>\n<html lang=\"ja\"><head><meta charset=\"utf-8\"><title>Data</title></head><body>\n<dl>\n")
		for _, k := range data.Keys {
			sb.WriteString("<dt>" + html.EscapeString(k) + "</dt><dd>" + html.EscapeString(stringify(data.Vals[k])) + "</dd>\n")
		}
		sb.WriteString("</dl>\n</body></html>\n")
	default:
		return "", fmt.Errorf("未対応の形式です: %s", format)
	}
	return sb.String(), nil
}

// 📌 逆変換: JSON/CSV → UniLang
func uniLiteral(v interface{}) string {
	switch x := v.(type) {
	case map[string]interface{}:
		keys := make([]string, 0, len(x))
		for k := range x {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		parts := make([]string, len(keys))
		for i, k := range keys {
			parts[i] = strconv.Quote(k) + ": " + uniLiteral(x[k])
		}
		return "{" + strings.Join(parts, ", ") + "}"
	case []interface{}:
		parts := make([]string, len(x))
		for i, e := range x {
			parts[i] = uniLiteral(e)
		}
		return "[" + strings.Join(parts, ", ") + "]"
	case string:
		return strconv.Quote(x)
	case float64:
		return stringify(x)
	case bool:
		return stringify(x)
	case nil:
		return "null"
	}
	return strconv.Quote(stringify(v))
}

func fromFormat(format, src string) (string, error) {
	switch format {
	case "json":
		var v interface{}
		if err := json.Unmarshal([]byte(src), &v); err != nil {
			return "", err
		}
		if m, ok := v.(map[string]interface{}); ok {
			keys := make([]string, 0, len(m))
			for k := range m {
				keys = append(keys, k)
			}
			sort.Strings(keys)
			var sb strings.Builder
			for _, k := range keys {
				sb.WriteString("let " + k + " = " + uniLiteral(m[k]) + "\n")
			}
			return sb.String(), nil
		}
		return "let data = " + uniLiteral(v) + "\n", nil
	case "csv":
		r := csv.NewReader(strings.NewReader(src))
		records, err := r.ReadAll()
		if err != nil {
			return "", err
		}
		if len(records) == 0 {
			return "let rows = []\n", nil
		}
		cols := records[0]
		var sb strings.Builder
		sb.WriteString("let rows = [\n")
		for _, rec := range records[1:] {
			parts := make([]string, len(cols))
			for i, c := range cols {
				val := ""
				if i < len(rec) {
					val = rec[i]
				}
				if f, err := strconv.ParseFloat(val, 64); err == nil {
					parts[i] = strconv.Quote(c) + ": " + stringify(f)
				} else {
					parts[i] = strconv.Quote(c) + ": " + strconv.Quote(val)
				}
			}
			sb.WriteString("  {" + strings.Join(parts, ", ") + "},\n")
		}
		sb.WriteString("]\n")
		return sb.String(), nil
	case "yaml", "yml":
		return parseYAML(src)
	case "toml":
		return parseTOML(src)
	case "python", "py", "javascript", "js", "typescript", "ts", "go", "golang",
		"ruby", "rb", "php", "rust", "rs", "java", "csharp", "cs", "c#",
		"kotlin", "kt", "swift", "c", "cpp", "c++", "cxx":
		return fromLanguage(format, src)
	}
	return "", fmt.Errorf("逆変換未対応の形式です: %s（対応: json, csv, yaml, toml, 全13言語の部分集合）", format)
}
