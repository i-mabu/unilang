// 📌 ジェネリクス実行時検査と生成用型情報
package main

import (
	"fmt"
	"math"
	"strings"
)

// 💡 runtimeTypeName は実行時値の型名を返す（検査エラーメッセージ用）
func runtimeTypeName(v interface{}) string {
	switch x := v.(type) {
	case nil:
		return "null"
	case bool:
		return "bool"
	case float64:
		if x == math.Trunc(x) && !math.IsInf(x, 0) {
			return "int"
		}
		return "float"
	case string:
		return "string"
	case []interface{}:
		return "list"
	case *OrderedMap:
		return "dict"
	case *Instance:
		if len(x.TypeArgs) > 0 {
			return x.Class.Name + "<" + strings.Join(x.TypeArgs, ",") + ">"
		}
		return x.Class.Name
	case *Task:
		return "task"
	}
	return fmt.Sprintf("%T", v)
}

// 💡 typeContainsParam は型中に未解決の型パラメータが含まれるか返す
func typeContainsParam(t string, typeParams map[string]bool) bool {
	base, args := typeBaseArgs(t)
	if typeParams[base] {
		return true
	}
	for _, a := range args {
		if typeContainsParam(a, typeParams) {
			return true
		}
	}
	return false
}

// 💡 allTypeParams はプログラム中の全型パラメータ名を集める
func allTypeParams(prog *Program) map[string]bool {
	out := map[string]bool{}
	for _, s := range prog.Stmts {
		switch n := s.(type) {
		case *Fn:
			for _, p := range n.TypeParams {
				out[p] = true
			}
		case *Class:
			for _, p := range n.TypeParams {
				out[p] = true
			}
			for _, m := range n.Methods {
				for _, p := range m.TypeParams {
					out[p] = true
				}
			}
		}
	}
	return out
}

// 💡 classBindingsFor はインスタンスから対象クラスの型パラメータ束縛を求める。
// 継承時は親への型引数（extends Box<int> 等）を辿って置換する。
func classBindingsFor(inst *Instance, target string, classes map[string]*Class) (map[string]string, bool) {
	if inst == nil {
		return nil, false
	}
	type item struct {
		cls      *Class
		bindings map[string]string
	}
	start := map[string]string{}
	for i, tp := range inst.Class.TypeParams {
		if i < len(inst.TypeArgs) && inst.TypeArgs[i] != "" {
			start[tp] = normalizeType(inst.TypeArgs[i])
		}
	}
	queue := []item{{inst.Class, start}}
	seen := map[string]bool{}
	for len(queue) > 0 {
		cur := queue[0]
		queue = queue[1:]
		if seen[cur.cls.Name] {
			continue
		}
		seen[cur.cls.Name] = true
		if cur.cls.Name == target {
			return cur.bindings, true
		}
		for i, parentName := range cur.cls.ParentNames() {
			parent, ok := classes[parentName]
			if !ok {
				continue
			}
			bindings := map[string]string{}
			if i < len(cur.cls.ParentTypeArgs) {
				for j, tp := range parent.TypeParams {
					if j < len(cur.cls.ParentTypeArgs[i]) {
						bindings[tp] = substType(cur.cls.ParentTypeArgs[i][j], cur.bindings)
					}
				}
			}
			queue = append(queue, item{parent, bindings})
		}
	}
	return nil, false
}

// 💡 typeNameCompatible は型名同士の代入互換（実行時束縛の照合用）
func typeNameCompatible(want, got string, classes map[string]*Class) bool {
	want, got = normalizeType(want), normalizeType(got)
	if want == "" || got == "" || want == "unknown" || got == "unknown" || want == "any" || got == "any" {
		return true
	}
	if want == got {
		return true
	}
	if want == "float" && got == "int" {
		return true
	}
	wb, wa := typeBaseArgs(want)
	gb, ga := typeBaseArgs(got)
	if wb == gb {
		if len(wa) == 0 || len(ga) == 0 {
			return true
		}
		if len(wa) != len(ga) {
			return false
		}
		for i := range wa {
			if !typeNameCompatible(wa[i], ga[i], classes) {
				return false
			}
		}
		return true
	}
	if gotCls, ok := classes[gb]; ok {
		// 💡 サブクラス→親クラスは可（型引数は親束縛で照合する）
		inst := &Instance{Class: gotCls}
		if _, ga2 := typeBaseArgs(got); len(ga2) > 0 {
			inst.TypeArgs = ga2
		}
		if bindings, found := classBindingsFor(inst, wb, classes); found {
			if len(wa) == 0 {
				return true
			}
			parent := classes[wb]
			if parent == nil || len(wa) != len(parent.TypeParams) {
				return false
			}
			for i, tp := range parent.TypeParams {
				bound, ok := bindings[tp]
				if ok && bound != "" && bound != "unknown" && !typeNameCompatible(wa[i], bound, classes) {
					return false
				}
			}
			return true
		}
	}
	return false
}

// 💡 valueMatchesType は実行時値が型に一致するか返す。
// 未解決の型パラメータ・unknown・any は通す（消去された範囲）。
func valueMatchesType(v interface{}, want string, classes map[string]*Class, typeParams map[string]bool) bool {
	want = normalizeType(want)
	if want == "" || want == "unknown" || want == "any" {
		return true
	}
	base, args := typeBaseArgs(want)
	if typeParams[base] {
		return true
	}
	switch base {
	case "int":
		f, ok := v.(float64)
		return ok && f == math.Trunc(f) && !math.IsInf(f, 0)
	case "float":
		_, ok := v.(float64)
		return ok
	case "string":
		_, ok := v.(string)
		return ok
	case "bool":
		_, ok := v.(bool)
		return ok
	case "null", "void":
		return v == nil
	case "list":
		xs, ok := v.([]interface{})
		if !ok {
			return false
		}
		if len(args) == 0 {
			return true
		}
		for _, e := range xs {
			if !valueMatchesType(e, args[0], classes, typeParams) {
				return false
			}
		}
		return true
	case "dict":
		m, ok := v.(*OrderedMap)
		if !ok {
			// 💡 インスタンスは辞書としても扱える（フィールド参照と同等）
			if inst, isInst := v.(*Instance); isInst {
				m = inst.Fields
			} else {
				return false
			}
		}
		if len(args) < 2 {
			return true
		}
		for _, k := range m.Keys {
			if !valueMatchesType(m.Vals[k], args[1], classes, typeParams) {
				return false
			}
		}
		return true
	}
	// 💡 クラス型: インスタンスのクラス（サブクラス含む）と型引数束縛を照合する
	inst, ok := v.(*Instance)
	if !ok {
		return false
	}
	bindings, found := classBindingsFor(inst, base, classes)
	if !found {
		return false
	}
	if len(args) == 0 {
		return true
	}
	cls := classes[base]
	if cls == nil || len(args) != len(cls.TypeParams) {
		return false
	}
	for i, tp := range cls.TypeParams {
		bound, has := bindings[tp]
		if !has || bound == "" || bound == "unknown" {
			continue // 💡 束縛不明（型引数なし生成等）は通す
		}
		if !typeNameCompatible(args[i], bound, classes) {
			return false
		}
	}
	return true
}

// 💡 checkValueType は不一致時に捕捉可能な型検査エラーを返す
func checkValueType(v interface{}, want string, classes map[string]*Class, typeParams map[string]bool) error {
	if valueMatchesType(v, want, classes, typeParams) {
		return nil
	}
	return &thrownError{fmt.Sprintf("型検査エラー: 期待 %s、実際 %s", normalizeType(want), runtimeTypeName(v))}
}

// 💡 inferTypeFromValue は実行時値から型名を推定する（束縛推定用）
func inferTypeFromValue(v interface{}) string {
	switch x := v.(type) {
	case nil:
		return "null"
	case bool:
		return "bool"
	case float64:
		return numType(x)
	case string:
		return "string"
	case []interface{}:
		elem := ""
		for _, e := range x {
			elem = unifyElem(elem, inferTypeFromValue(e))
		}
		if elem == "" || elem == "unknown" || elem == "null" {
			return "list"
		}
		return "list<" + elem + ">"
	case *OrderedMap:
		elem := ""
		for _, k := range x.Keys {
			elem = unifyElem(elem, inferTypeFromValue(x.Vals[k]))
		}
		if elem == "" || elem == "unknown" || elem == "null" {
			return "dict"
		}
		return "dict<string," + elem + ">"
	case *Instance:
		if len(x.TypeArgs) > 0 {
			return x.Class.Name + "<" + strings.Join(x.TypeArgs, ",") + ">"
		}
		return x.Class.Name
	}
	return "unknown"
}

// 💡 bindFromValue は型パターン（T / list<T> 等）と実行時値から束縛を推定する
func bindFromValue(pattern string, v interface{}, bindings map[string]string, typeParams map[string]bool, classes map[string]*Class) error {
	pattern = normalizeType(pattern)
	if pattern == "" {
		return nil
	}
	if typeParams[pattern] {
		got := inferTypeFromValue(v)
		if existing, ok := bindings[pattern]; ok {
			if !typeNameCompatible(existing, got, classes) || !typeNameCompatible(got, existing, classes) {
				return &thrownError{fmt.Sprintf("型検査エラー: 型パラメータ %s の束縛が一致しません: %s と %s", pattern, existing, got)}
			}
			return nil
		}
		bindings[pattern] = got
		return nil
	}
	base, args := typeBaseArgs(pattern)
	switch base {
	case "list":
		if len(args) == 1 {
			if xs, ok := v.([]interface{}); ok {
				for _, e := range xs {
					if err := bindFromValue(args[0], e, bindings, typeParams, classes); err != nil {
						return err
					}
				}
			}
		}
	case "dict":
		if len(args) == 2 {
			if m, ok := v.(*OrderedMap); ok {
				for _, k := range m.Keys {
					if err := bindFromValue(args[1], m.Vals[k], bindings, typeParams, classes); err != nil {
						return err
					}
				}
			}
		}
	default:
		if inst, ok := v.(*Instance); ok && len(args) > 0 {
			if clsBindings, found := classBindingsFor(inst, base, classes); found {
				if cls := classes[base]; cls != nil {
					for i, tp := range cls.TypeParams {
						if i < len(args) {
							if bound, has := clsBindings[tp]; has && bound != "" {
								// 💡 Box<T> パターンの T へ実束縛を入れる
								if typeParams[args[i]] {
									if existing, exists := bindings[args[i]]; exists {
										if !typeNameCompatible(existing, bound, classes) {
											return &thrownError{fmt.Sprintf("型検査エラー: 型パラメータ %s の束縛が一致しません: %s と %s", args[i], existing, bound)}
										}
									} else {
										bindings[args[i]] = bound
									}
								}
							}
						}
					}
				}
			}
		}
	}
	return nil
}

// 💡 resolveBindings は型引数・注釈・実引数から型パラメータ束縛を決める。
// callerBindings で型引数中の型パラメータ（g<T> 等）を解決する。
func resolveBindings(
	what string, typeParams []string, typeArgs []string,
	paramTypes []string, args []interface{},
	callerBindings map[string]string, classes map[string]*Class,
) (map[string]string, error) {
	bindings := map[string]string{}
	if len(typeArgs) > 0 {
		if len(typeArgs) != len(typeParams) {
			return nil, fmt.Errorf("%s の型引数が %d 件ですが、型パラメータは %d 件です", what, len(typeArgs), len(typeParams))
		}
		for i, ta := range typeArgs {
			bindings[typeParams[i]] = substType(ta, callerBindings)
		}
		return bindings, nil
	}
	tpSet := typeParamSet(typeParams)
	for i, arg := range args {
		if i < len(paramTypes) && paramTypes[i] != "" {
			if err := bindFromValue(paramTypes[i], arg, bindings, tpSet, classes); err != nil {
				return nil, err
			}
		}
	}
	return bindings, nil
}

// 💡 checkCallValues は引数列を注釈（束縛置換後）と照合する。
// 注釈が無い場合は型引数との位置対応で照合する（静的検査と同じ規則）。
func checkCallValues(
	typeParams []string, typeArgs []string,
	paramTypes []string, args []interface{},
	bindings map[string]string, classes map[string]*Class,
) error {
	hasAnnot := false
	for _, pt := range paramTypes {
		if pt != "" {
			hasAnnot = true
		}
	}
	tpSet := typeParamSet(typeParams)
	for i, arg := range args {
		if i < len(paramTypes) && paramTypes[i] != "" {
			want := substType(paramTypes[i], bindings)
			if err := checkValueType(arg, want, classes, tpSet); err != nil {
				return err
			}
			continue
		}
		if !hasAnnot && len(typeArgs) > 0 && i < len(typeArgs) {
			want := substType(typeArgs[i], bindings)
			// 💡 bindings は typeArgs 自身から作られるため want は解決済み型引数
			if bound, ok := bindings[typeParams[i]]; ok {
				want = bound
			}
			if err := checkValueType(arg, want, classes, tpSet); err != nil {
				return err
			}
		}
	}
	return nil
}

// 💡 enforcedFieldTypes は注釈付き引数から代入されるフィールドの型を返す。
// リテラル等からの推定は動的な再代入を壊すため実行時検査の対象にしない。
func enforcedFieldTypes(cls *Class, classes map[string]*Class) map[string]string {
	out := map[string]string{}
	chain := []*Class{cls}
	seen := map[string]bool{cls.Name: true}
	for i := 0; i < len(chain); i++ {
		for _, name := range chain[i].ParentNames() {
			if parent, ok := classes[name]; ok && !seen[name] {
				seen[name] = true
				chain = append(chain, parent)
			}
		}
	}
	// 💡 親から先に集め、子の定義で上書きする
	for i := len(chain) - 1; i >= 0; i-- {
		c := chain[i]
		for _, m := range c.Methods {
			if m.Static {
				continue
			}
			params := map[string]string{}
			for j, p := range m.Params {
				if j < len(m.ParamTypes) && m.ParamTypes[j] != "" {
					params[p] = normalizeType(m.ParamTypes[j])
				}
			}
			var walk func(stmts []Node)
			walk = func(stmts []Node) {
				for _, s := range stmts {
					switch n := s.(type) {
					case *Assign:
						if mem, ok := n.Target.(*Member); ok {
							if id, ok := mem.Obj.(*Ident); ok && id.Name == "this" {
								if t := annotatedExprType(n.Val, params); t != "" {
									out[mem.Name] = t
								}
							}
						}
					case *If:
						walk(n.Then)
						walk(n.Else)
					case *While:
						walk(n.Body)
					case *For:
						walk(n.Body)
					case *Try:
						walk(n.Body)
						walk(n.Catch)
						walk(n.Finally)
					}
				}
			}
			walk(m.Body)
		}
	}
	return out
}

// 💡 annotatedExprType は注釈付き変数を根拠に型が決まる式だけ型を返す
func annotatedExprType(n Node, vars map[string]string) string {
	switch x := n.(type) {
	case *Ident:
		return vars[x.Name]
	case *Binary:
		lt := annotatedExprType(x.L, vars)
		rt := annotatedExprType(x.R, vars)
		switch x.Op {
		case "&&", "||", "==", "!=", "<", "<=", ">", ">=":
			if lt != "" || rt != "" {
				return "bool"
			}
		case "+":
			if lt == "string" || rt == "string" {
				return "string"
			}
			if isNumeric(lt) && isNumeric(rt) {
				return unifyElem(lt, rt)
			}
			if isNumeric(lt) {
				return lt
			}
			if isNumeric(rt) {
				return rt
			}
		case "-", "*", "%":
			if isNumeric(lt) {
				return lt
			}
			if isNumeric(rt) {
				return rt
			}
		case "/":
			if isNumeric(lt) || isNumeric(rt) {
				return "float"
			}
		}
	case *Unary:
		if x.Op == "!" {
			if annotatedExprType(x.V, vars) != "" {
				return "bool"
			}
			return ""
		}
		return annotatedExprType(x.V, vars)
	case *Index:
		objType := annotatedExprType(x.Obj, vars)
		base, args := typeBaseArgs(objType)
		if base == "list" && len(args) > 0 {
			return args[0]
		}
		if base == "dict" && len(args) > 1 {
			return args[1]
		}
		if base == "string" {
			return "string"
		}
	}
	return ""
}

// 💡 unifyType は推定型同士を統合する（不一致は unknown）
func unifyType(a, b string) string {
	a, b = normalizeType(a), normalizeType(b)
	if a == "" || a == "unknown" {
		return b
	}
	if b == "" || b == "unknown" {
		return a
	}
	if a == b {
		return a
	}
	if isNumeric(a) && isNumeric(b) {
		return "float"
	}
	ab, aa := typeBaseArgs(a)
	bb, ba := typeBaseArgs(b)
	if ab == bb && len(aa) == len(ba) && len(aa) > 0 {
		args := make([]string, len(aa))
		for i := range aa {
			args[i] = unifyType(aa[i], ba[i])
			if args[i] == "unknown" {
				return "unknown"
			}
		}
		return ab + "<" + strings.Join(args, ",") + ">"
	}
	return "unknown"
}
