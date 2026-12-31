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
		if _, isLambda := x["__uni_lambda"]; isLambda {
			if _, hasEnv := x["__uni_env"]; hasEnv {
				return "<lambda>"
			}
		}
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

func uniTypeParts(t string) (string, []string) {
	i := strings.Index(t, "<")
	if i < 0 || !strings.HasSuffix(t, ">") {
		return t, nil
	}
	inner := t[i+1 : len(t)-1]
	var args []string
	depth := 0
	start := 0
	for j, r := range inner {
		switch r {
		case '<':
			depth++
		case '>':
			depth--
		case ',':
			if depth == 0 {
				args = append(args, strings.TrimSpace(inner[start:j]))
				start = j + 1
			}
		}
	}
	args = append(args, strings.TrimSpace(inner[start:]))
	return t[:i], args
}
func uniActualType(v any) string {
	switch x := v.(type) {
	case nil:
		return "null"
	case bool:
		return "bool"
	case float64:
		if x == math.Trunc(x) {
			return "int"
		}
		return "float"
	case int:
		return "int"
	case string:
		return "string"
	case []any:
		return "list"
	case map[string]any:
		if cls, ok := x["__class"].(string); ok {
			if tags, ok := x["__typeArgs"].([]any); ok && len(tags) > 0 {
				parts := make([]string, len(tags))
				for i, tag := range tags {
					parts[i] = uniStr(tag)
				}
				return cls + "<" + strings.Join(parts, ",") + ">"
			}
			return cls
		}
		return "dict"
	}
	return fmt.Sprintf("%T", v)
}
func uniTypeNameCompatible(want, got string) bool {
	if want == got || want == "unknown" || got == "unknown" || want == "any" || got == "any" {
		return true
	}
	if want == "float" && got == "int" {
		return true
	}
	wb, wa := uniTypeParts(want)
	gb, ga := uniTypeParts(got)
	if wb != gb || len(wa) != len(ga) {
		return false
	}
	for i := range wa {
		if !uniTypeNameCompatible(wa[i], ga[i]) {
			return false
		}
	}
	return true
}
func uniCheckType(v any, want string, allowed string) any {
	base, args := uniTypeParts(want)
	ok := true
	switch base {
	case "any", "unknown":
		return v
	case "int":
		f, isNum := v.(float64)
		if iv, isInt := v.(int); isInt {
			f, isNum = float64(iv), true
		}
		ok = isNum && f == math.Trunc(f)
	case "float":
		_, ok = v.(float64)
		if _, isInt := v.(int); isInt {
			ok = true
		}
	case "string":
		_, ok = v.(string)
	case "bool":
		_, ok = v.(bool)
	case "null", "void":
		ok = v == nil
	case "list":
		xs, isList := v.([]any)
		ok = isList
		if ok && len(args) > 0 {
			for _, e := range xs {
				uniCheckType(e, args[0], "")
			}
		}
	case "dict":
		m, isDict := v.(map[string]any)
		ok = isDict
		if ok && len(args) > 1 {
			for k, e := range m {
				if k == "__class" || k == "__typeArgs" {
					continue
				}
				uniCheckType(e, args[1], "")
			}
		}
	default:
		if allowed == "" {
			return v
		}
		m, isDict := v.(map[string]any)
		ok = isDict
		if ok {
			cls, _ := m["__class"].(string)
			ok = false
			for _, name := range strings.Split(allowed, ",") {
				if cls == name {
					ok = true
				}
			}
			if ok && len(args) > 0 {
				if tags, has := m["__typeArgs"].([]any); has {
					if len(tags) != len(args) {
						ok = false
					} else {
						for i, tag := range tags {
							if !uniTypeNameCompatible(args[i], uniStr(tag)) {
								ok = false
							}
						}
					}
				} else {
					tags := make([]any, len(args))
					for i, a := range args {
						tags[i] = a
					}
					m["__typeArgs"] = tags
				}
			}
		}
	}
	if !ok {
		panic("型検査エラー: 期待 " + want + "、実際 " + uniActualType(v))
	}
	return v
}

func uniCallMethod(obj any, name string, args ...any) any {
    m, _ := obj.(map[string]any)
    switch fmt.Sprintf("%v.%s", m["__class"], name) {
    case "Animal.speak":
        return Animal_speak(obj.(map[string]any))
    case "Dog.speak":
        return Dog_speak(obj.(map[string]any))
    case "Box.get":
        return Box_get[any](obj.(map[string]any))
    }
    panic("未定義のメソッド: " + name)
}

func Animal(name any) map[string]any {
    var _this map[string]any = map[string]any{"__class": "Animal"}
    _ = _this
    uniSetIndex(_this, "name", name)
    return _this
}
func Animal_speak(_this map[string]any) any {
    return uniAdd(uniIndex(_this, "name"), " speaks")
}
func Dog(name any) map[string]any {
    var _this map[string]any = map[string]any{"__class": "Dog"}
    _ = _this
    uniSetIndex(_this, "name", name)
    return _this
}
func Dog_speak(_this map[string]any) any {
    return uniAdd(Animal_speak(_this), " (wan)")
}
func Box[T any](v any) map[string]any {
    var _this map[string]any = map[string]any{"__class": "Box"}
    _ = _this
    uniSetIndex(_this, "v", v)
    return _this
}
func Box_get[T any](_this map[string]any) any {
    return uniIndex(_this, "v")
}
func uniCallValue(__uniF any, __uniArgs []any) any {
    var __uniId any = nil
    _ = __uniId
    func() {
        defer func() {
            if _r := recover(); _r != nil {
                var __uniCallErr any = _r
                _ = __uniCallErr
                    __uniId = nil
            }
        }()
            __uniId = uniIndex(__uniF, "__uni_lambda")
    }()
    if (uniTruthy(uniEq(__uniId, "Animal"))) {
        if (uniTruthy(uniNe(uniLen(__uniArgs), 1.0))) {
            panic(uniAdd("引数の数が一致しません: ", __uniId))
        }
        var __uniCallResult map[string]any = Animal(uniIndex(__uniArgs, 0.0))
        _ = __uniCallResult
        uniCheckType(__uniCallResult, "Animal", "Animal,Dog")
        return __uniCallResult
    }
    if (uniTruthy(uniEq(__uniId, "Dog"))) {
        if (uniTruthy(uniNe(uniLen(__uniArgs), 1.0))) {
            panic(uniAdd("引数の数が一致しません: ", __uniId))
        }
        var __uniCallResult1 map[string]any = Dog(uniIndex(__uniArgs, 0.0))
        _ = __uniCallResult1
        uniCheckType(__uniCallResult1, "Dog", "Dog")
        return __uniCallResult1
    }
    if (uniTruthy(uniEq(__uniId, "identity"))) {
        if (uniTruthy(uniNe(uniLen(__uniArgs), 1.0))) {
            panic(uniAdd("引数の数が一致しません: ", __uniId))
        }
        return identity(uniIndex(__uniArgs, 0.0))
    }
    if (uniTruthy(uniEq(__uniId, "Box"))) {
        if (uniTruthy(uniNe(uniLen(__uniArgs), 1.0))) {
            panic(uniAdd("引数の数が一致しません: ", __uniId))
        }
        var __uniCallResult2 map[string]any = Box(uniIndex(__uniArgs, 0.0))
        _ = __uniCallResult2
        uniCheckType(__uniCallResult2, "Box<T>", "Box")
        return __uniCallResult2
    }
    panic("呼び出せない値です")
    return nil
}
func uniCallMember(__uniObj map[string]any, __uniMemberName string, __uniMemberArgs []any) any {
    var __uniMemberV any = nil
    _ = __uniMemberV
    __uniMemberV = nil
    func() {
        defer func() {
            if _r := recover(); _r != nil {
                var __uniMemberErr any = _r
                _ = __uniMemberErr
                    __uniMemberV = nil
            }
        }()
            __uniMemberV = uniIndex(__uniObj, __uniMemberName)
    }()
    var __uniMemberId any = nil
    _ = __uniMemberId
    func() {
        defer func() {
            if _r := recover(); _r != nil {
                var __uniMemberErr any = _r
                _ = __uniMemberErr
                    __uniMemberId = nil
            }
        }()
            __uniMemberId = uniIndex(__uniMemberV, "__uni_lambda")
    }()
    if (uniTruthy((uniTruthy((uniTruthy((uniTruthy(uniEq(__uniMemberId, "Animal")) || uniTruthy(uniEq(__uniMemberId, "Dog")))) || uniTruthy(uniEq(__uniMemberId, "identity")))) || uniTruthy(uniEq(__uniMemberId, "Box"))))) {
        return uniCallValue(__uniMemberV, __uniMemberArgs)
    }
    if (uniTruthy((uniTruthy(uniEq(__uniMemberName, "speak")) && uniTruthy(uniEq(uniLen(__uniMemberArgs), 0.0))))) {
        return uniCallMethod(__uniObj, "speak")
    }
    if (uniTruthy((uniTruthy(uniEq(__uniMemberName, "get")) && uniTruthy(uniEq(uniLen(__uniMemberArgs), 0.0))))) {
        return uniCallMethod(__uniObj, "get")
    }
    panic(uniAdd("未定義のメソッド: ", __uniMemberName))
    return nil
}
func identity(x any) any {
    return x
}
func main() {
    var d map[string]any = Dog("Pochi")
    _ = d
    uniPrint(uniCallMember(d, "speak", []any{}))
    uniPrint(identity(42.0))
    uniPrint(uniCallMethod(uniCheckType(Box("hi"), "Box<string>", "Box"), "get"))
}
