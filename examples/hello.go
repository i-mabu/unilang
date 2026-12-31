package main

import (
	"fmt"
	"math"
	"sort"
	"strconv"
	"strings"
)

func uniStr(v any) string {
	switch x := v.(type) {
	case nil:
		return "null"
	case bool:
		if x {
			return "true"
		}
		return "false"
	case float64:
		if x == math.Trunc(x) {
			return strconv.FormatInt(int64(x), 10)
		}
		return strconv.FormatFloat(x, 'g', -1, 64)
	case int:
		return strconv.Itoa(x)
	case string:
		return x
	case []any:
		parts := make([]string, len(x))
		for i, e := range x {
			parts[i] = uniStr(e)
		}
		return "[" + strings.Join(parts, ", ") + "]"
	case map[string]any:
		keys := make([]string, 0, len(x))
		for k := range x {
			if !strings.HasPrefix(k, "_uni_priv_") {
				keys = append(keys, k)
			}
		}
		sort.Strings(keys)
		parts := make([]string, len(keys))
		for i, k := range keys {
			parts[i] = k + ": " + uniStr(x[k])
		}
		return "{" + strings.Join(parts, ", ") + "}"
	}
	return fmt.Sprintf("%v", v)
}
func uniNum(v any) float64 {
	switch x := v.(type) {
	case float64:
		return x
	case int:
		return float64(x)
	case string:
		f, _ := strconv.ParseFloat(x, 64)
		return f
	}
	return 0
}
func uniTruthy(v any) bool {
	switch x := v.(type) {
	case nil:
		return false
	case bool:
		return x
	case float64:
		return x != 0
	case string:
		return x != ""
	}
	return true
}
func uniAwait(v any) any {
	if ch, ok := v.(chan any); ok {
		return <-ch
	}
	return v
}
func uniPrint(args ...any) {
	parts := make([]string, len(args))
	for i, a := range args {
		parts[i] = uniStr(a)
	}
	fmt.Println(strings.Join(parts, " "))
}
func uniAdd(a, b any) any {
	if _, ok := a.(string); ok {
		return uniStr(a) + uniStr(b)
	}
	if _, ok := b.(string); ok {
		return uniStr(a) + uniStr(b)
	}
	return uniNum(a) + uniNum(b)
}
func uniSub(a, b any) any { return uniNum(a) - uniNum(b) }
func uniMul(a, b any) any { return uniNum(a) * uniNum(b) }
func uniDiv(a, b any) any { return uniNum(a) / uniNum(b) }
func uniMod(a, b any) any { return math.Mod(uniNum(a), uniNum(b)) }
func uniNeg(a any) any    { return -uniNum(a) }
func uniEq(a, b any) bool { return uniStr(a) == uniStr(b) }
func uniNe(a, b any) bool { return uniStr(a) != uniStr(b) }
func uniLt(a, b any) bool { return uniNum(a) < uniNum(b) }
func uniLe(a, b any) bool { return uniNum(a) <= uniNum(b) }
func uniGt(a, b any) bool { return uniNum(a) > uniNum(b) }
func uniGe(a, b any) bool { return uniNum(a) >= uniNum(b) }
func uniLen(a any) any {
	switch x := a.(type) {
	case []any:
		return float64(len(x))
	case string:
		return float64(len([]rune(x)))
	case map[string]any:
		return float64(len(x))
	}
	return float64(0)
}
func uniRange(a any) []any {
	out := []any{}
	for i := 0; i < int(uniNum(a)); i++ {
		out = append(out, float64(i))
	}
	return out
}
func uniList(a any) []any {
	if x, ok := a.([]any); ok {
		return x
	}
	return []any{}
}
func uniIndex(a, idx any) any {
	switch x := a.(type) {
	case []any:
		return x[int(uniNum(idx))]
	case string:
		return string([]rune(x)[int(uniNum(idx))])
	case map[string]any:
		return x[uniStr(idx)]
	}
	return nil
}
func uniInt(a any) any { return math.Trunc(uniNum(a)) }
func uniSetIndex(a, idx, v any) {
	switch x := a.(type) {
	case []any:
		x[int(uniNum(idx))] = v
	case map[string]any:
		x[uniStr(idx)] = v
	}
}

func total(xs any) any {
    var sum any = 0
    for _, x := range uniList(xs) {
        sum = uniAdd(sum, x)
    }
    return sum
}
func main() {
    var name any = "UniLang"
    var scores any = []any{80, 90, 100}
    uniPrint(uniAdd("Hello, ", name))
    uniPrint(total(scores))
    uniPrint(uniLen(scores))
    if (uniTruthy(uniGe(total(scores), 270))) {
        uniPrint("excellent")
    } else {
        uniPrint("keep going")
    }
    var i any = 0
    for uniTruthy(uniLt(i, 3)) {
        uniPrint(i)
        i = uniAdd(i, 1)
    }
}
