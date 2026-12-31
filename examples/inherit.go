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

func uniCallMethod(obj any, name string, args ...any) any {
    m, _ := obj.(map[string]any)
    switch fmt.Sprintf("%v.%s", m["__class"], name) {
    case "Animal.speak":
        return Animal_speak(obj)
    case "Dog.speak":
        return Dog_speak(obj)
    case "Box.get":
        return Box_get(obj)
    }
    panic("未定義のメソッド: " + name)
}

func Animal(name any) any {
    var _this any = map[string]any{"__class": "Animal"}
    uniSetIndex(_this, "name", name)
    return _this
}
func Animal_speak(_this any) any {
    return uniAdd(uniIndex(_this, "name"), " speaks")
}
func Dog(name any) any {
    var _this any = map[string]any{"__class": "Dog"}
    uniSetIndex(_this, "name", name)
    return _this
}
func Dog_speak(_this any) any {
    return uniAdd(Animal_speak(_this), " (wan)")
}
func Box(v any) any {
    var _this any = map[string]any{"__class": "Box"}
    uniSetIndex(_this, "v", v)
    return _this
}
func Box_get(_this any) any {
    return uniIndex(_this, "v")
}
func identity(x any) any {
    return x
}
func main() {
    var d any = Dog("Pochi")
    uniPrint(uniCallMethod(d, "speak"))
    uniPrint(identity(42))
    uniPrint(uniCallMethod(Box("hi"), "get"))
}
