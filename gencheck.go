// 📌 生成コードへの実行時型検査挿入（呼び出し境界で照合する）
package main

import "strings"

// 💡 estimateExprType は生成時解析用の推定型を返す（不明は "unknown"）
func (info *typedInfo) estimateExprType(n Node, vars map[string]string, typeParams map[string]bool) string {
	switch x := n.(type) {
	case *Num:
		return numType(x.V)
	case *Str:
		return "string"
	case *Bool:
		return "bool"
	case *Null:
		return "null"
	case *Ident:
		if t, ok := vars[x.Name]; ok && t != "" {
			return t
		}
		if t, ok := info.inferred[x.Name]; ok {
			return t
		}
		return "unknown"
	case *List:
		elem := ""
		for _, e := range x.Elems {
			elem = unifyType(elem, info.estimateExprType(e, vars, typeParams))
		}
		if elem == "" || elem == "unknown" || elem == "null" {
			return "list"
		}
		return "list<" + elem + ">"
	case *Dict:
		elem := ""
		for _, v := range x.Vals {
			elem = unifyType(elem, info.estimateExprType(v, vars, typeParams))
		}
		if elem == "" || elem == "unknown" || elem == "null" {
			return "dict"
		}
		return "dict<string," + elem + ">"
	case *Index:
		base, args := typeBaseArgs(info.estimateExprType(x.Obj, vars, typeParams))
		if base == "list" && len(args) > 0 {
			return args[0]
		}
		if base == "dict" && len(args) > 1 {
			return args[1]
		}
		if base == "string" {
			return "string"
		}
	case *Member:
		if id, ok := x.Obj.(*Ident); ok {
			if cls, isClass := info.classes[id.Name]; isClass {
				if _, isVar := vars[id.Name]; !isVar {
					if t, has := info.inferred[cls.Name+"."+x.Name]; has {
						return t
					}
					for _, f := range cls.StaticFields {
						if f.Name == x.Name && f.Type != "" {
							return normalizeType(f.Type)
						}
					}
					return "unknown"
				}
			}
		}
		objType := info.estimateExprType(x.Obj, vars, typeParams)
		base, args := typeBaseArgs(objType)
		if cls, ok := info.classes[base]; ok {
			bindings := map[string]string{}
			for i, tp := range cls.TypeParams {
				if i < len(args) {
					bindings[tp] = args[i]
				}
			}
			if t, has := info.fields[base+"."+x.Name]; has {
				return substType(t, bindings)
			}
			// 💡 継承元フィールド
			for _, parent := range info.checker.chain(cls) {
				if t, has := info.fields[parent.Name+"."+x.Name]; has {
					return substType(t, bindings)
				}
			}
			return "unknown"
		}
		if base == "dict" && len(args) > 1 {
			return args[1]
		}
	case *Call:
		if x.Name == "uniCheckType" && len(x.Args) >= 2 {
			if lit, ok := x.Args[1].(*Str); ok {
				return normalizeType(lit.V)
			}
			return "unknown"
		}
		switch x.Name {
		case "len", "int":
			return "int"
		case "str":
			return "string"
		case "range":
			return "list<int>"
		case "push":
			if len(x.Args) > 0 {
				return info.estimateExprType(x.Args[0], vars, typeParams)
			}
		case "print":
			return "null"
		}
		if cls, ok := info.classes[x.Name]; ok {
			bindings := info.staticBindings(cls.TypeParams, x.TypeArgs, initParamTypes(info, cls), x.Args, vars, typeParams)
			if len(cls.TypeParams) == 0 {
				return cls.Name
			}
			args := make([]string, len(cls.TypeParams))
			for i, tp := range cls.TypeParams {
				if bound, has := bindings[tp]; has {
					args[i] = bound
				} else {
					args[i] = "unknown"
				}
			}
			return cls.Name + "<" + strings.Join(args, ",") + ">"
		}
		if fn, ok := info.fns[x.Name]; ok {
			bindings := info.staticBindings(fn.TypeParams, x.TypeArgs, fn.ParamTypes, x.Args, vars, typeParams)
			ret := fn.ReturnType
			if ret == "" {
				ret = info.returns[fn.Name]
			}
			if ret != "" {
				return substType(ret, bindings)
			}
		}
	case *MethodCall:
		cls, recvType, defining, m := info.resolveMethod(x, vars, typeParams)
		if m != nil {
			bindings := info.methodStaticBindings(cls, recvType, defining, m, x, vars, typeParams)
			ret := m.ReturnType
			if ret == "" && defining != nil {
				ret = info.returns[defining.Name+"."+m.Name]
			}
			if ret != "" {
				return substType(ret, bindings)
			}
		}
	case *Binary:
		lt := info.estimateExprType(x.L, vars, typeParams)
		rt := info.estimateExprType(x.R, vars, typeParams)
		switch x.Op {
		case "&&", "||", "==", "!=", "<", "<=", ">", ">=":
			return "bool"
		case "+":
			if lt == "string" || rt == "string" {
				return "string"
			}
			if isNumeric(lt) && isNumeric(rt) {
				return unifyType(lt, rt)
			}
		case "-", "*", "%":
			if isNumeric(lt) && isNumeric(rt) {
				return unifyType(lt, rt)
			}
		case "/":
			if isNumeric(lt) && isNumeric(rt) {
				return "float"
			}
		}
	case *Unary:
		if x.Op == "!" {
			return "bool"
		}
		return info.estimateExprType(x.V, vars, typeParams)
	case *Await:
		return info.estimateExprType(x.Val, vars, typeParams)
	}
	return "unknown"
}

func initParamTypes(info *typedInfo, cls *Class) []string {
	if init, _, has := info.checker.findMethod(cls, "init"); has {
		return init.ParamTypes
	}
	return nil
}

// 💡 staticBindings は型引数・実引数推定型から束縛を求める
func (info *typedInfo) staticBindings(
	typeParams []string, typeArgs []string, paramTypes []string,
	args []Node, vars map[string]string, ctxTypeParams map[string]bool,
) map[string]string {
	bindings := map[string]string{}
	if len(typeArgs) > 0 {
		for i, ta := range typeArgs {
			if i < len(typeParams) {
				bindings[typeParams[i]] = normalizeType(ta)
			}
		}
		return bindings
	}
	tpSet := typeParamSet(typeParams)
	for i, arg := range args {
		if i < len(paramTypes) && paramTypes[i] != "" {
			argType := info.estimateExprType(arg, vars, ctxTypeParams)
			_ = info.checker.unifyBinding(paramTypes[i], argType, bindings, tpSet)
		}
	}
	return bindings
}

// 💡 resolveMethod はメソッド呼び出しのレシーバクラスと定義メソッドを返す
func (info *typedInfo) resolveMethod(x *MethodCall, vars map[string]string, typeParams map[string]bool) (*Class, string, *Class, *Fn) {
	// 💡 ClassName.method() 静的呼び出し
	if id, ok := x.Obj.(*Ident); ok {
		if cls, isClass := info.classes[id.Name]; isClass {
			if _, isVar := vars[id.Name]; !isVar {
				m, defining, found := info.checker.findMethod(cls, x.Name)
				if found {
					return cls, cls.Name, defining, m
				}
				return cls, cls.Name, nil, nil
			}
		}
		if id.Name == "this" {
			if t, has := vars["this"]; has {
				base, _ := typeBaseArgs(t)
				if cls, ok := info.classes[base]; ok {
					m, defining, found := info.checker.findMethod(cls, x.Name)
					if found {
						return cls, t, defining, m
					}
				}
			}
			return nil, "unknown", nil, nil
		}
		if id.Name == "super" {
			if t, has := vars["super"]; has {
				base, _ := typeBaseArgs(t)
				if cls, ok := info.classes[base]; ok {
					m, defining, found := info.checker.findMethod(cls, x.Name)
					if found {
						return cls, t, defining, m
					}
				}
			}
			return nil, "unknown", nil, nil
		}
	}
	recvType := info.estimateExprType(x.Obj, vars, typeParams)
	base, _ := typeBaseArgs(recvType)
	cls, ok := info.classes[base]
	if !ok {
		return nil, recvType, nil, nil
	}
	m, defining, found := info.checker.findMethod(cls, x.Name)
	if !found {
		return cls, recvType, nil, nil
	}
	return cls, recvType, defining, m
}

// 💡 methodStaticBindings はレシーバ束縛とメソッド束縛を合わせる
func (info *typedInfo) methodStaticBindings(
	cls *Class, recvType string, defining *Class, m *Fn,
	x *MethodCall, vars map[string]string, typeParams map[string]bool,
) map[string]string {
	bindings := map[string]string{}
	if cls != nil && defining != nil {
		_, recvArgs := typeBaseArgs(recvType)
		inst := &Instance{Class: cls, TypeArgs: recvArgs}
		if classBindings, found := classBindingsFor(inst, defining.Name, info.classes); found {
			for k, v := range classBindings {
				bindings[k] = v
			}
		}
	}
	paramTypes := make([]string, len(m.ParamTypes))
	for i, pt := range m.ParamTypes {
		paramTypes[i] = substType(pt, bindings)
	}
	for k, v := range info.staticBindings(m.TypeParams, x.TypeArgs, paramTypes, x.Args, vars, typeParams) {
		bindings[k] = v
	}
	return bindings
}

// 💡 guaranteedExprType は保証できる場合だけ型と依存を返す
func (info *typedInfo) guaranteedExprType(n Node, gvars map[string]guaranteedType, vars map[string]string, typeParams map[string]bool) (guaranteedType, bool) {
	switch x := n.(type) {
	case *Num, *Str, *Bool, *Null:
		return guaranteedType{typ: info.estimateExprType(n, vars, typeParams), deps: map[string]bool{}}, true
	case *Ident:
		if g, ok := gvars[x.Name]; ok {
			deps := map[string]bool{}
			mergeDeps(deps, g.deps)
			return guaranteedType{typ: g.typ, deps: deps}, true
		}
	case *List:
		elem := ""
		deps := map[string]bool{}
		for _, e := range x.Elems {
			g, ok := info.guaranteedExprType(e, gvars, vars, typeParams)
			if !ok {
				return guaranteedType{}, false
			}
			elem = unifyType(elem, g.typ)
			mergeDeps(deps, g.deps)
		}
		if elem == "" || elem == "null" {
			return guaranteedType{typ: "list", deps: deps}, true
		}
		if elem == "unknown" {
			return guaranteedType{}, false
		}
		return guaranteedType{typ: "list<" + elem + ">", deps: deps}, true
	case *Dict:
		elem := ""
		deps := map[string]bool{}
		for _, v := range x.Vals {
			g, ok := info.guaranteedExprType(v, gvars, vars, typeParams)
			if !ok {
				return guaranteedType{}, false
			}
			elem = unifyType(elem, g.typ)
			mergeDeps(deps, g.deps)
		}
		if elem == "" || elem == "null" {
			return guaranteedType{typ: "dict", deps: deps}, true
		}
		if elem == "unknown" {
			return guaranteedType{}, false
		}
		return guaranteedType{typ: "dict<string," + elem + ">", deps: deps}, true
	case *Index:
		g, ok := info.guaranteedExprType(x.Obj, gvars, vars, typeParams)
		if !ok {
			return guaranteedType{}, false
		}
		base, args := typeBaseArgs(g.typ)
		if base == "list" && len(args) > 0 {
			return guaranteedType{typ: args[0], deps: g.deps}, true
		}
		if base == "dict" && len(args) > 1 {
			return guaranteedType{typ: args[1], deps: g.deps}, true
		}
		if base == "string" {
			return guaranteedType{typ: "string", deps: g.deps}, true
		}
	case *Member:
		// 💡 静的フィールド注釈・強制フィールド型は保証できる
		est := info.estimateExprType(n, vars, typeParams)
		if est != "unknown" {
			if id, ok := x.Obj.(*Ident); ok {
				if cls, isClass := info.classes[id.Name]; isClass {
					if _, isVar := vars[id.Name]; !isVar {
						for _, f := range cls.StaticFields {
							if f.Name == x.Name && f.Type != "" {
								return guaranteedType{typ: est, deps: map[string]bool{}}, true
							}
						}
					}
				}
			}
			if g, ok := info.guaranteedExprType(x.Obj, gvars, vars, typeParams); ok {
				base, _ := typeBaseArgs(g.typ)
				if cls, isClass := info.classes[base]; isClass {
					if _, enforced := enforcedFieldTypes(cls, info.classes)[x.Name]; enforced {
						return guaranteedType{typ: est, deps: g.deps}, true
					}
				}
			}
		}
	case *Call:
		switch x.Name {
		case "len", "int":
			return guaranteedType{typ: "int", deps: map[string]bool{}}, true
		case "str":
			return guaranteedType{typ: "string", deps: map[string]bool{}}, true
		case "range":
			return guaranteedType{typ: "list<int>", deps: map[string]bool{}}, true
		case "push":
			if len(x.Args) == 2 {
				g, ok := info.guaranteedExprType(x.Args[0], gvars, vars, typeParams)
				if ok {
					if _, ok2 := info.guaranteedExprType(x.Args[1], gvars, vars, typeParams); ok2 {
						return g, true
					}
				}
			}
		case "uniCheckType":
			if len(x.Args) >= 2 {
				if lit, ok := x.Args[1].(*Str); ok {
					return guaranteedType{typ: normalizeType(lit.V), deps: map[string]bool{}}, true
				}
			}
		}
		if cls, ok := info.classes[x.Name]; ok {
			est := info.estimateExprType(n, vars, typeParams)
			if !strings.Contains(est, "unknown") {
				return guaranteedType{typ: est, deps: map[string]bool{}}, true
			}
			return guaranteedType{typ: cls.Name, deps: map[string]bool{}}, true
		}
		if fn, ok := info.fns[x.Name]; ok && fn.ReturnType != "" {
			bindings := info.staticBindings(fn.TypeParams, x.TypeArgs, fn.ParamTypes, x.Args, vars, typeParams)
			ret := substType(fn.ReturnType, bindings)
			if !typeContainsParam(ret, typeParams) && !strings.Contains(ret, "unknown") {
				return guaranteedType{typ: ret, deps: map[string]bool{}}, true
			}
			if typeContainsParam(ret, typeParams) {
				// 💡 呼び出し側型パラメータのままなら保証として扱う
				return guaranteedType{typ: ret, deps: map[string]bool{}}, true
			}
		}
	case *MethodCall:
		cls, recvType, defining, m := info.resolveMethod(x, vars, typeParams)
		if m != nil && m.ReturnType != "" {
			bindings := info.methodStaticBindings(cls, recvType, defining, m, x, vars, typeParams)
			ret := substType(m.ReturnType, bindings)
			if !strings.Contains(ret, "unknown") {
				return guaranteedType{typ: ret, deps: map[string]bool{}}, true
			}
		}
	case *Binary:
		lg, lok := info.guaranteedExprType(x.L, gvars, vars, typeParams)
		rg, rok := info.guaranteedExprType(x.R, gvars, vars, typeParams)
		if lok && rok {
			est := info.estimateExprType(n, vars, typeParams)
			if est != "unknown" {
				deps := map[string]bool{}
				mergeDeps(deps, lg.deps)
				mergeDeps(deps, rg.deps)
				return guaranteedType{typ: est, deps: deps}, true
			}
		}
		if x.Op == "&&" || x.Op == "||" || x.Op == "==" || x.Op == "!=" ||
			x.Op == "<" || x.Op == "<=" || x.Op == ">" || x.Op == ">=" {
			return guaranteedType{typ: "bool", deps: map[string]bool{}}, true
		}
	case *Unary:
		if x.Op == "!" {
			return guaranteedType{typ: "bool", deps: map[string]bool{}}, true
		}
		return info.guaranteedExprType(x.V, gvars, vars, typeParams)
	case *Await:
		return info.guaranteedExprType(x.Val, gvars, vars, typeParams)
	}
	return guaranteedType{}, false
}

// 💡 checkTransform は検査挿入と解析を同時に行う走査状態
type checkTransform struct {
	info       *typedInfo
	vars       map[string]string
	gvars      map[string]guaranteedType
	enforced   map[string]string
	typeParams map[string]bool
	returnType string
	qual       string
	cls        *Class
	hasChecks  bool
}

// 💡 addRuntimeChecks は静的型付けターゲット向けに検査呼び出しを挿入した
// プログラムと、検査が挿入されたかどうかを返す。元ASTは変更しない。
func addRuntimeChecks(prog *Program, info *typedInfo) (*Program, bool) {
	t := &checkTransform{
		info:       info,
		vars:       map[string]string{},
		gvars:      map[string]guaranteedType{},
		enforced:   map[string]string{},
		typeParams: map[string]bool{},
	}
	out := &Program{Stmts: t.stmts(prog.Stmts)}
	info.finalizeAnalysis()
	return out, t.hasChecks
}

func (t *checkTransform) cloneState() *checkTransform {
	cp := *t
	cp.vars = map[string]string{}
	for k, v := range t.vars {
		cp.vars[k] = v
	}
	cp.gvars = map[string]guaranteedType{}
	for k, v := range t.gvars {
		cp.gvars[k] = v
	}
	cp.enforced = map[string]string{}
	for k, v := range t.enforced {
		cp.enforced[k] = v
	}
	cp.typeParams = map[string]bool{}
	for k, v := range t.typeParams {
		cp.typeParams[k] = v
	}
	return &cp
}

// 💡 allowedClasses は対象クラスとそのサブクラス名一覧を返す
func (t *checkTransform) allowedClasses(base string) string {
	var names []string
	for name, cls := range t.info.classes {
		for _, x := range t.info.checker.chain(cls) {
			if x.Name == base {
				names = append(names, name)
				break
			}
		}
	}
	// 💡 決定的な順序にする（対象クラスを先頭）
	out := []string{base}
	for _, name := range names {
		if name != base {
			out = append(out, name)
		}
	}
	// 💡 残りは名前順
	for i := 1; i < len(out); i++ {
		for j := i + 1; j < len(out); j++ {
			if out[j] < out[i] {
				out[i], out[j] = out[j], out[i]
			}
		}
	}
	return strings.Join(out, ",")
}

// 💡 wrap は必要なら uniCheckType 呼び出しで式を包む
func (t *checkTransform) wrap(expr Node, want string, estimate string) Node {
	want = normalizeType(want)
	if want == "" || want == "unknown" || want == "any" {
		return expr
	}
	if typeContainsParam(want, t.typeParams) {
		return expr
	}
	if estimate != "" && estimate != "unknown" && estimate != "any" {
		if t.info.checker.compatible(want, estimate, t.typeParams) {
			// 💡 型引数付きクラスはタグ付けのため、推定に型引数が無い場合だけ包む
			base, args := typeBaseArgs(want)
			if len(args) > 0 {
				if _, isClass := t.info.classes[base]; isClass {
					_, estArgs := typeBaseArgs(estimate)
					if len(estArgs) == 0 {
						// 💡 型引数が無い場合は実行時検査で包む
					} else {
						return expr
					}
				} else {
					return expr
				}
			} else {
				return expr
			}
		}
	}
	if call, ok := expr.(*Call); ok && call.Name == "uniCheckType" && len(call.Args) >= 2 {
		if lit, isStr := call.Args[1].(*Str); isStr && normalizeType(lit.V) == want {
			return expr
		}
	}
	t.hasChecks = true
	allowed := ""
	if base, _ := typeBaseArgs(want); t.info.classes[base] != nil {
		allowed = t.allowedClasses(base)
	}
	return &Call{Name: "uniCheckType", Args: []Node{expr, &Str{want}, &Str{allowed}}}
}

func (t *checkTransform) recordCall(qual string, args []Node) {
	call := map[int]guaranteedType{}
	for i, arg := range args {
		if g, ok := t.info.guaranteedExprType(arg, t.gvars, t.vars, t.typeParams); ok {
			call[i] = g
		}
	}
	t.info.paramCalls[qual] = append(t.info.paramCalls[qual], call)
}

func (t *checkTransform) stmts(stmts []Node) []Node {
	out := make([]Node, 0, len(stmts))
	for _, s := range stmts {
		out = append(out, t.stmt(s))
	}
	return out
}

func (t *checkTransform) localKey(name string) string {
	if t.qual == "" {
		return name
	}
	return t.qual + "." + name
}

// 💡 noteLocalCandidate はローカル候補型と依存を記録する
func (t *checkTransform) noteLocalCandidate(name, typ string, deps map[string]bool) {
	if typ == "" || typ == "unknown" || typ == "any" {
		return
	}
	key := t.localKey(name)
	if existing, ok := t.info.localCandidates[key]; ok {
		merged := unifyType(existing, typ)
		if merged == "unknown" {
			t.info.localInvalid[key] = true
			return
		}
		t.info.localCandidates[key] = merged
	} else {
		t.info.localCandidates[key] = typ
	}
	if t.info.localDeps[key] == nil {
		t.info.localDeps[key] = map[string]bool{}
	}
	mergeDeps(t.info.localDeps[key], deps)
	if t.qual == "" {
		if t.info.topDeps[name] == nil {
			t.info.topDeps[name] = map[string]bool{}
		}
		mergeDeps(t.info.topDeps[name], deps)
	}
}

func (t *checkTransform) stmt(s Node) Node {
	switch n := s.(type) {
	case *Let:
		estimate := t.info.estimateExprType(n.Val, t.vars, t.typeParams)
		val := t.expr(n.Val)
		if n.Type != "" {
			val = t.wrap(val, n.Type, estimate)
			t.vars[n.Name] = normalizeType(n.Type)
			t.enforced[n.Name] = normalizeType(n.Type)
			t.gvars[n.Name] = guaranteedType{typ: normalizeType(n.Type), deps: map[string]bool{}}
			t.noteLocalCandidate(n.Name, normalizeType(n.Type), nil)
		} else {
			delete(t.enforced, n.Name)
			t.vars[n.Name] = estimate
			if g, ok := t.info.guaranteedExprType(n.Val, t.gvars, t.vars, t.typeParams); ok {
				t.gvars[n.Name] = g
				t.noteLocalCandidate(n.Name, g.typ, g.deps)
			} else {
				delete(t.gvars, n.Name)
				if t.qual == "" {
					t.info.topInvalid[n.Name] = true
				}
			}
		}
		return &Let{Name: n.Name, Val: val, Type: n.Type, Global: n.Global}
	case *Assign:
		estimate := t.info.estimateExprType(n.Val, t.vars, t.typeParams)
		val := t.expr(n.Val)
		switch target := n.Target.(type) {
		case *Ident:
			if want, enforced := t.enforced[target.Name]; enforced {
				val = t.wrap(val, want, estimate)
			}
			// 💡 候補変数への代入は保証型でなければ候補を無効化する
			key := t.localKey(target.Name)
			if candidate, has := t.info.localCandidates[key]; has {
				if g, ok := t.info.guaranteedExprType(n.Val, t.gvars, t.vars, t.typeParams); ok &&
					t.info.checker.compatible(candidate, g.typ, t.typeParams) {
					t.noteLocalCandidate(target.Name, candidate, g.deps)
					t.gvars[target.Name] = guaranteedType{typ: candidate, deps: g.deps}
				} else if _, enforced := t.enforced[target.Name]; !enforced {
					t.info.localInvalid[key] = true
					if t.qual == "" {
						t.info.topInvalid[target.Name] = true
					}
					delete(t.gvars, target.Name)
				}
			}
			if _, enforced := t.enforced[target.Name]; !enforced {
				t.vars[target.Name] = estimate
				if g, ok := t.info.guaranteedExprType(n.Val, t.gvars, t.vars, t.typeParams); ok {
					if _, hasCandidate := t.info.localCandidates[key]; !hasCandidate {
						t.gvars[target.Name] = g
					}
				}
			}
			return &Assign{Target: &Ident{target.Name}, Val: val}
		case *Index:
			objType := t.info.estimateExprType(target.Obj, t.vars, t.typeParams)
			if base, args := typeBaseArgs(objType); base == "list" && len(args) > 0 {
				val = t.wrap(val, args[0], estimate)
			} else if base == "dict" && len(args) > 1 {
				val = t.wrap(val, args[1], estimate)
			}
			return &Assign{Target: &Index{Obj: t.expr(target.Obj), Idx: t.expr(target.Idx)}, Val: val}
		case *Member:
			if id, ok := target.Obj.(*Ident); ok {
				if cls, isClass := t.info.classes[id.Name]; isClass {
					if _, isVar := t.vars[id.Name]; !isVar {
						// 💡 静的フィールド代入
						if f, _, found := t.info.checker.findStaticField(cls, target.Name); found && f.Type != "" {
							val = t.wrap(val, f.Type, estimate)
						}
						// 💡 グローバル候補の無効化判定
						globalName := cls.Name + "_" + target.Name
						_ = globalName
						return &Assign{Target: &Member{Obj: &Ident{id.Name}, Name: target.Name}, Val: val}
					}
				}
			}
			objType := t.info.estimateExprType(target.Obj, t.vars, t.typeParams)
			if base, args := typeBaseArgs(objType); t.info.classes[base] != nil {
				bindings := map[string]string{}
				cls := t.info.classes[base]
				for i, tp := range cls.TypeParams {
					if i < len(args) {
						bindings[tp] = args[i]
					}
				}
				if ft, has := enforcedFieldTypes(cls, t.info.classes)[target.Name]; has {
					val = t.wrap(val, substType(ft, bindings), estimate)
				}
			}
			return &Assign{Target: &Member{Obj: t.expr(target.Obj), Name: target.Name}, Val: val}
		}
		return &Assign{Target: t.expr(n.Target), Val: val}
	case *ExprStmt:
		return &ExprStmt{Val: t.expr(n.Val)}
	case *If:
		return &If{Cond: t.expr(n.Cond), Then: t.stmts(n.Then), Else: t.stmts(n.Else)}
	case *While:
		return &While{Cond: t.expr(n.Cond), Body: t.stmts(n.Body)}
	case *For:
		iterType := t.info.estimateExprType(n.Iter, t.vars, t.typeParams)
		iter := t.expr(n.Iter)
		elem := "unknown"
		if base, args := typeBaseArgs(iterType); base == "list" && len(args) > 0 {
			elem = args[0]
		}
		oldVar, hadVar := t.vars[n.Var]
		oldG, hadG := t.gvars[n.Var]
		t.vars[n.Var] = elem
		if g, ok := t.info.guaranteedExprType(n.Iter, t.gvars, t.vars, t.typeParams); ok && elem != "unknown" {
			t.gvars[n.Var] = guaranteedType{typ: elem, deps: g.deps}
			t.noteLocalCandidate(n.Var, elem, g.deps)
		} else {
			delete(t.gvars, n.Var)
		}
		body := t.stmts(n.Body)
		if hadVar {
			t.vars[n.Var] = oldVar
		} else {
			delete(t.vars, n.Var)
		}
		if hadG {
			t.gvars[n.Var] = oldG
		} else {
			delete(t.gvars, n.Var)
		}
		return &For{Var: n.Var, Iter: iter, Body: body}
	case *Fn:
		return t.fnNode(n, n.Name, nil)
	case *Class:
		return t.classNode(n)
	case *Return:
		estimate := t.info.estimateExprType(n.Val, t.vars, t.typeParams)
		if g, ok := t.info.guaranteedExprType(n.Val, t.gvars, t.vars, t.typeParams); ok {
			t.info.returnExprs[t.qual] = append(t.info.returnExprs[t.qual], g)
		}
		t.info.returnCount[t.qual]++
		val := t.expr(n.Val)
		if t.returnType != "" {
			val = t.wrap(val, t.returnType, estimate)
		}
		return &Return{Val: val}
	case *Throw:
		return &Throw{Val: t.expr(n.Val)}
	case *Try:
		body := t.stmts(n.Body)
		oldVar, hadVar := t.vars[n.CatchVar]
		if n.CatchVar != "" {
			t.vars[n.CatchVar] = "unknown"
			delete(t.gvars, n.CatchVar)
			delete(t.enforced, n.CatchVar)
		}
		catch := t.stmts(n.Catch)
		if n.CatchVar != "" {
			if hadVar {
				t.vars[n.CatchVar] = oldVar
			} else {
				delete(t.vars, n.CatchVar)
			}
		}
		return &Try{Body: body, CatchVar: n.CatchVar, Catch: catch, Finally: t.stmts(n.Finally), HasCatch: n.HasCatch}
	case *Break:
		return &Break{}
	case *Continue:
		return &Continue{}
	}
	return s
}

// 💡 fnNode は関数・メソッド本体を変換する
func (t *checkTransform) fnNode(fn *Fn, qual string, cls *Class) Node {
	child := t.cloneState()
	child.qual = qual
	child.cls = cls
	child.returnType = normalizeType(fn.ReturnType)
	child.typeParams = map[string]bool{}
	if cls != nil {
		for _, tp := range cls.TypeParams {
			child.typeParams[tp] = true
		}
	}
	for _, tp := range fn.TypeParams {
		child.typeParams[tp] = true
	}
	// 💡 トップレベル変数は推定だけ引き継ぎ、強制型は引き継がない
	child.enforced = map[string]string{}
	if cls != nil {
		thisType := cls.Name
		if len(cls.TypeParams) > 0 {
			thisType += "<" + strings.Join(cls.TypeParams, ",") + ">"
		}
		child.vars["this"] = thisType
		if names := cls.ParentNames(); len(names) > 0 {
			parentType := names[0]
			if len(cls.ParentTypeArgs) > 0 && len(cls.ParentTypeArgs[0]) > 0 {
				parentType += "<" + strings.Join(cls.ParentTypeArgs[0], ",") + ">"
			}
			child.vars["super"] = parentType
		}
	}
	for i, p := range fn.Params {
		typ := "unknown"
		if i < len(fn.ParamTypes) && fn.ParamTypes[i] != "" {
			typ = normalizeType(fn.ParamTypes[i])
			child.enforced[p] = typ
			child.gvars[p] = guaranteedType{typ: typ, deps: map[string]bool{}}
		} else if inferred, ok := t.info.inferred[qual+"."+p]; ok {
			typ = inferred
			child.gvars[p] = guaranteedType{typ: typ, deps: map[string]bool{qual + "." + p: true}}
		} else {
			delete(child.gvars, p)
		}
		child.vars[p] = typ
	}
	body := child.stmts(fn.Body)
	t.hasChecks = t.hasChecks || child.hasChecks
	return &Fn{
		Name: fn.Name, Params: append([]string{}, fn.Params...), Body: body,
		Async: fn.Async, TypeParams: append([]string{}, fn.TypeParams...),
		Static: fn.Static, Visibility: fn.Visibility,
		ParamTypes: append([]string{}, fn.ParamTypes...), ReturnType: fn.ReturnType,
		DefiningClass: fn.DefiningClass,
	}
}

func (t *checkTransform) classNode(cls *Class) Node {
	out := &Class{
		Name: cls.Name, Parent: cls.Parent, Parents: append([]string{}, cls.Parents...),
		TypeParams:     append([]string{}, cls.TypeParams...),
		ParentTypeArgs: cls.ParentTypeArgs,
	}
	for _, f := range cls.StaticFields {
		child := t.cloneState()
		child.qual = cls.Name
		child.cls = cls
		child.typeParams = typeParamSet(cls.TypeParams)
		estimate := t.info.estimateExprType(f.Val, child.vars, child.typeParams)
		val := child.expr(f.Val)
		if f.Type != "" {
			val = child.wrap(val, f.Type, estimate)
		}
		t.hasChecks = t.hasChecks || child.hasChecks
		out.StaticFields = append(out.StaticFields, &StaticField{
			Name: f.Name, Val: val, Visibility: f.Visibility, Type: f.Type,
		})
	}
	// 💡 宣言フィールドも引き継ぐ（落とすと lowering/平坦化で初期化子と
	// private 修飾キーが消え、静的型付けターゲットだけ値が null になる）
	for _, f := range cls.Fields {
		child := t.cloneState()
		child.qual = cls.Name
		child.cls = cls
		child.typeParams = typeParamSet(cls.TypeParams)
		// 💡 初期化子は this.他フィールド を参照できる
		thisType := cls.Name
		if len(cls.TypeParams) > 0 {
			thisType += "<" + strings.Join(cls.TypeParams, ",") + ">"
		}
		child.vars["this"] = thisType
		var val Node
		if f.Val != nil {
			estimate := t.info.estimateExprType(f.Val, child.vars, child.typeParams)
			val = child.expr(f.Val)
			if f.Type != "" {
				val = child.wrap(val, f.Type, estimate)
			}
		}
		t.hasChecks = t.hasChecks || child.hasChecks
		out.Fields = append(out.Fields, &InstanceField{
			Name: f.Name, Val: val, Visibility: f.Visibility, Type: f.Type,
		})
	}
	for _, m := range cls.Methods {
		node := t.fnNode(m, cls.Name+"."+m.Name, cls)
		out.Methods = append(out.Methods, node.(*Fn))
	}
	return out
}

// 💡 wrapCallArgs は引数列へ注釈・型引数に基づく検査を挿入する
func (t *checkTransform) wrapCallArgs(
	args []Node, transformed []Node, typeParams []string, typeArgs []string,
	paramTypes []string, bindings map[string]string,
) []Node {
	hasAnnot := hasAnnot(paramTypes)
	for i := range transformed {
		estimate := t.info.estimateExprType(args[i], t.vars, t.typeParams)
		if i < len(paramTypes) && paramTypes[i] != "" {
			transformed[i] = t.wrap(transformed[i], substType(paramTypes[i], bindings), estimate)
		} else if !hasAnnot && len(typeArgs) > 0 && i < len(typeArgs) {
			want := normalizeType(typeArgs[i])
			if i < len(typeParams) {
				if bound, ok := bindings[typeParams[i]]; ok {
					want = bound
				}
			}
			transformed[i] = t.wrap(transformed[i], want, estimate)
		}
	}
	return transformed
}

func (t *checkTransform) expr(n Node) Node {
	switch x := n.(type) {
	case *Num, *Str, *Bool, *Null, *Ident:
		return n
	case *List:
		elems := make([]Node, len(x.Elems))
		for i, e := range x.Elems {
			elems[i] = t.expr(e)
		}
		return &List{Elems: elems}
	case *Dict:
		vals := make([]Node, len(x.Vals))
		for i, v := range x.Vals {
			vals[i] = t.expr(v)
		}
		return &Dict{Keys: append([]string{}, x.Keys...), Vals: vals}
	case *Index:
		return &Index{Obj: t.expr(x.Obj), Idx: t.expr(x.Idx)}
	case *Member:
		return &Member{Obj: t.expr(x.Obj), Name: x.Name}
	case *Unary:
		return &Unary{Op: x.Op, V: t.expr(x.V)}
	case *Binary:
		return &Binary{Op: x.Op, L: t.expr(x.L), R: t.expr(x.R)}
	case *Await:
		inner := t.expr(x.Val)
		// 💡 async 呼び出しの戻り値検査は await 時点で行う
		want := ""
		switch call := x.Val.(type) {
		case *Call:
			if fn, ok := t.info.fns[call.Name]; ok && fn.Async && fn.ReturnType != "" {
				bindings := t.info.staticBindings(fn.TypeParams, call.TypeArgs, fn.ParamTypes, call.Args, t.vars, t.typeParams)
				want = substType(fn.ReturnType, bindings)
			}
		case *MethodCall:
			cls, recvType, defining, m := t.info.resolveMethod(call, t.vars, t.typeParams)
			if m != nil && m.Async && m.ReturnType != "" {
				bindings := t.info.methodStaticBindings(cls, recvType, defining, m, call, t.vars, t.typeParams)
				want = substType(m.ReturnType, bindings)
			}
		}
		awaited := &Await{Val: inner}
		if want != "" {
			return t.wrap(awaited, want, "unknown")
		}
		return awaited
	case *Call:
		return t.callExpr(x)
	case *MethodCall:
		return t.methodCallExpr(x)
	}
	return n
}

func (t *checkTransform) callExpr(x *Call) Node {
	args := make([]Node, len(x.Args))
	for i, a := range x.Args {
		args[i] = t.expr(a)
	}
	switch x.Name {
	case "push":
		if len(args) == 2 {
			listType := t.info.estimateExprType(x.Args[0], t.vars, t.typeParams)
			if base, targs := typeBaseArgs(listType); base == "list" && len(targs) > 0 {
				estimate := t.info.estimateExprType(x.Args[1], t.vars, t.typeParams)
				args[1] = t.wrap(args[1], targs[0], estimate)
			}
		}
		return &Call{Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
	case "print", "len", "range", "str", "int":
		return &Call{Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
	}
	if cls, ok := t.info.classes[x.Name]; ok {
		init, defining, hasInit := t.info.checker.findMethod(cls, "init")
		var paramTypes []string
		qual := cls.Name + ".init"
		if hasInit {
			paramTypes = init.ParamTypes
			qual = defining.Name + ".init"
			t.recordCall(qual, x.Args)
		}
		bindings := t.info.staticBindings(cls.TypeParams, x.TypeArgs, paramTypes, x.Args, t.vars, t.typeParams)
		args = t.wrapCallArgs(x.Args, args, cls.TypeParams, x.TypeArgs, paramTypes, bindings)
		call := &Call{Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
		if len(cls.TypeParams) > 0 {
			wantArgs := make([]string, len(cls.TypeParams))
			concrete := true
			for i, tp := range cls.TypeParams {
				bound, has := bindings[tp]
				if !has || bound == "" || bound == "unknown" || typeContainsParam(bound, t.typeParams) {
					concrete = false
					break
				}
				wantArgs[i] = bound
			}
			if concrete {
				return t.wrap(call, cls.Name+"<"+strings.Join(wantArgs, ",")+">", cls.Name)
			}
		}
		return call
	}
	if fn, ok := t.info.fns[x.Name]; ok {
		t.recordCall(fn.Name, x.Args)
		bindings := t.info.staticBindings(fn.TypeParams, x.TypeArgs, fn.ParamTypes, x.Args, t.vars, t.typeParams)
		args = t.wrapCallArgs(x.Args, args, fn.TypeParams, x.TypeArgs, fn.ParamTypes, bindings)
		call := &Call{Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
		if fn.ReturnType != "" && !fn.Async {
			want := substType(fn.ReturnType, bindings)
			// 💡 本体 return 検査で足りる具体型は二重に包まない。
			// 型パラメータを含む戻り値は呼び出し側束縛で初めて具体化するため包む。
			if typeContainsParam(fn.ReturnType, typeParamSet(fn.TypeParams)) {
				return t.wrap(call, want, "unknown")
			}
		}
		return call
	}
	return &Call{Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
}

func (t *checkTransform) methodCallExpr(x *MethodCall) Node {
	cls, recvType, defining, m := t.info.resolveMethod(x, t.vars, t.typeParams)
	obj := t.expr(x.Obj)
	args := make([]Node, len(x.Args))
	for i, a := range x.Args {
		args[i] = t.expr(a)
	}
	if m == nil || defining == nil {
		return &MethodCall{Obj: obj, Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
	}
	qual := defining.Name + "." + m.Name
	t.recordCall(qual, x.Args)
	bindings := t.info.methodStaticBindings(cls, recvType, defining, m, x, t.vars, t.typeParams)
	paramTypes := make([]string, len(m.ParamTypes))
	for i, pt := range m.ParamTypes {
		paramTypes[i] = substType(pt, bindings)
	}
	args = t.wrapCallArgs(x.Args, args, m.TypeParams, x.TypeArgs, paramTypes, bindings)
	call := &MethodCall{Obj: obj, Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
	if m.ReturnType != "" && !m.Async {
		want := substType(m.ReturnType, bindings)
		// 💡 クラス・メソッド型パラメータを含む戻り値はレシーバ束縛で包む
		allTP := typeParamSet(defining.TypeParams)
		for _, tp := range m.TypeParams {
			allTP[tp] = true
		}
		if typeContainsParam(m.ReturnType, allTP) {
			return t.wrap(call, want, "unknown")
		}
	}
	return call
}

// 💡 finalizeAnalysis は依存関係を解いて型付け可否を確定する
func (info *typedInfo) finalizeAnalysis() {
	// 💡 引数型付け: 注釈付き、または全呼び出しで保証型が一致する場合
	quals := map[string]bool{}
	for qual := range info.paramCalls {
		quals[qual] = true
	}
	for _, s := range info.prog.Stmts {
		switch n := s.(type) {
		case *Fn:
			quals[n.Name] = true
		case *Class:
			for _, m := range n.Methods {
				quals[n.Name+"."+m.Name] = true
			}
		}
	}
	// 💡 依存の有効性（引数キー・トップ変数名）
	validDep := map[string]bool{}
	// 💡 トップ変数は候補があり無効化されていなければ仮に有効
	for name := range info.localCandidates {
		if !strings.Contains(name, ".") && !info.localInvalid[name] && !info.topInvalid[name] {
			validDep[name] = true
		}
	}
	for iter := 0; iter < 10; iter++ {
		changed := false
		for qual := range quals {
			src, _ := info.sourceFn(qual)
			if src == nil {
				continue
			}
			typed := make([]bool, len(src.Params))
			for i, p := range src.Params {
				if i < len(src.ParamTypes) && src.ParamTypes[i] != "" {
					typed[i] = true
					if !validDep[qual+"."+p] {
						validDep[qual+"."+p] = true
						changed = true
					}
					continue
				}
				inferred, hasInferred := info.inferred[qual+"."+p]
				calls := info.paramCalls[qual]
				if !hasInferred || len(calls) == 0 {
					continue
				}
				ok := true
				for _, call := range calls {
					g, has := call[i]
					if !has || !info.checker.compatible(inferred, g.typ, nil) {
						ok = false
						break
					}
					for dep := range g.deps {
						if dep == qual+"."+p {
							continue
						}
						if !validDep[dep] {
							ok = false
							break
						}
					}
					if !ok {
						break
					}
				}
				typed[i] = ok
				if ok && !validDep[qual+"."+p] {
					validDep[qual+"."+p] = true
					changed = true
				}
			}
			info.paramTyped[qual] = typed
		}
		// 💡 トップ変数の依存が無効なら取り消す
		for name := range validDep {
			if strings.Contains(name, ".") {
				continue
			}
			for dep := range info.topDeps[name] {
				if !validDep[dep] {
					delete(validDep, name)
					changed = true
					break
				}
			}
		}
		if !changed {
			break
		}
	}
	for name := range info.localCandidates {
		if !strings.Contains(name, ".") {
			info.topTyped[name] = validDep[name] && !info.localInvalid[name] && !info.topInvalid[name]
		}
	}
	// 💡 ローカル候補は依存が全て有効な場合だけ型付けする
	for key := range info.localCandidates {
		if info.localInvalid[key] {
			continue
		}
		ok := true
		for dep := range info.localDeps[key] {
			if !validDep[dep] {
				// 💡 自分自身への依存（sum = sum + x）は候補自体で解ける
				if dep == key {
					continue
				}
				ok = false
				break
			}
		}
		info.localTyped[key] = ok
	}
	// 💡 戻り値型付け: 全 return が保証型で推定型と一致する場合
	for qual, ret := range info.returns {
		src, _ := info.sourceFn(qual)
		if src == nil || src.ReturnType != "" {
			continue
		}
		if info.returnCount[qual] == 0 || len(info.returnExprs[qual]) != info.returnCount[qual] {
			continue
		}
		ok := true
		for _, g := range info.returnExprs[qual] {
			if !info.checker.compatible(ret, g.typ, nil) {
				ok = false
				break
			}
			for dep := range g.deps {
				if !validDep[dep] && dep != qual {
					// 💡 ローカル候補への依存は localTyped で判定する
					if !info.localTyped[dep] {
						ok = false
						break
					}
				}
			}
			if !ok {
				break
			}
		}
		info.returnTyped[qual] = ok
	}
}
