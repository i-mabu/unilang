// 📌 生成時の実行時検査挿入と自然な型付け用解析
package main

import "strings"

// 💡 guaranteedType は型と、その保証が依存する引数・トップ変数キー
type guaranteedType struct {
	typ  string
	deps map[string]bool
}

func mergeDeps(dst, src map[string]bool) {
	for k := range src {
		dst[k] = true
	}
}

// 💡 typedInfo は生成器が共有する型情報と解析結果
type typedInfo struct {
	prog     *Program
	checker  *checker
	inferred map[string]string
	returns  map[string]string
	fields   map[string]string
	fns      map[string]*Fn
	classes  map[string]*Class
	// 💡 localCandidates は "qual.name"→型（qual は "" / fn / Class.method）
	localCandidates map[string]string
	localDeps       map[string]map[string]bool
	localInvalid    map[string]bool
	// 💡 paramCalls は qual→呼び出しごとの実引数保証型
	paramCalls map[string][]map[int]guaranteedType
	// 💡 returnExprs は qual→return 式の保証型
	returnExprs map[string][]guaranteedType
	returnCount map[string]int
	// 💡 topCandidates はトップレベル変数の候補型
	topDeps    map[string]map[string]bool
	topInvalid map[string]bool
	// 💡 paramTyped / returnTyped は解析後の確定結果
	paramTyped  map[string][]bool
	returnTyped map[string]bool
	topTyped    map[string]bool
	localTyped  map[string]bool
}

func buildTypedInfo(prog *Program) *typedInfo {
	info := &typedInfo{
		prog:            prog,
		checker:         newChecker(prog),
		inferred:        inferTypes(prog),
		returns:         inferReturnTypes(prog),
		fields:          inferFieldTypes(prog),
		fns:             map[string]*Fn{},
		classes:         map[string]*Class{},
		localCandidates: map[string]string{},
		localDeps:       map[string]map[string]bool{},
		localInvalid:    map[string]bool{},
		paramCalls:      map[string][]map[int]guaranteedType{},
		returnExprs:     map[string][]guaranteedType{},
		returnCount:     map[string]int{},
		topDeps:         map[string]map[string]bool{},
		topInvalid:      map[string]bool{},
		paramTyped:      map[string][]bool{},
		returnTyped:     map[string]bool{},
		topTyped:        map[string]bool{},
		localTyped:      map[string]bool{},
	}
	_ = info.checker.check()
	for _, s := range prog.Stmts {
		switch n := s.(type) {
		case *Fn:
			info.fns[n.Name] = n
		case *Class:
			info.classes[n.Name] = n
		}
	}
	return info
}

// 💡 fnQual は生成される関数名から解析キー（qual）を求める
func (info *typedInfo) fnQual(f *Fn) string {
	if _, ok := info.fns[f.Name]; ok {
		return f.Name
	}
	if _, ok := info.classes[f.Name]; ok {
		return f.Name + ".init"
	}
	// 💡 lowering 済みメソッド Class_method
	for className, cls := range info.classes {
		if strings.HasPrefix(f.Name, className+"_") {
			method := strings.TrimPrefix(f.Name, className+"_")
			for _, m := range cls.Methods {
				if m.Name == method {
					return className + "." + method
				}
			}
			// 💡 継承で平坦化されたメソッドは定義クラス側の qual を探す
			for _, other := range info.classes {
				for _, m := range other.Methods {
					if m.Name == method {
						return other.Name + "." + method
					}
				}
			}
			return className + "." + method
		}
	}
	return f.Name
}

// 💡 sourceFn は qual に対応する元の関数・メソッドを返す
func (info *typedInfo) sourceFn(qual string) (*Fn, *Class) {
	if fn, ok := info.fns[qual]; ok {
		return fn, nil
	}
	if i := strings.LastIndex(qual, "."); i > 0 {
		if cls, ok := info.classes[qual[:i]]; ok {
			for _, x := range info.checker.chain(cls) {
				for _, m := range x.Methods {
					if m.Name == qual[i+1:] {
						return m, x
					}
				}
			}
		}
	}
	return nil, nil
}

type fnSig struct {
	qual       string
	paramTypes []string // 💡 型付けする引数の UniLang 型（しない引数は ""）
	returnType string   // 💡 型付けする戻り値型（しない場合は ""）
	typeParams []string // 💡 シグネチャへ出す型パラメータ（使用分のみ）
	rawParams  []string // 💡 注釈・推定を含む全引数型（検査・推定用）
	rawReturn  string
}

// 💡 rawSignature は注釈・推定による引数・戻り値型を返す（lowering 済み関数用）
func (info *typedInfo) rawSignature(f *Fn) (qual string, rawParams []string, rawReturn string, typeParams []string) {
	qual = info.fnQual(f)
	src, cls := info.sourceFn(qual)
	rawParams = make([]string, len(f.Params))
	for i := range f.Params {
		if i < len(f.ParamTypes) && f.ParamTypes[i] != "" {
			rawParams[i] = normalizeType(f.ParamTypes[i])
		}
	}
	if src != nil {
		offset := len(f.Params) - len(src.Params)
		if offset < 0 {
			offset = 0
		}
		for i, p := range src.Params {
			idx := i + offset
			if idx >= len(rawParams) {
				continue
			}
			if rawParams[idx] == "" {
				if i < len(src.ParamTypes) && src.ParamTypes[i] != "" {
					rawParams[idx] = normalizeType(src.ParamTypes[i])
				} else if t, ok := info.inferred[qual+"."+p]; ok {
					rawParams[idx] = t
				}
			}
		}
		if offset > 0 && cls != nil {
			// 💡 _this はインスタンス辞書型
			rawParams[0] = cls.Name
			if len(cls.TypeParams) > 0 {
				rawParams[0] += "<" + strings.Join(cls.TypeParams, ",") + ">"
			}
		}
		if src.ReturnType != "" {
			rawReturn = normalizeType(src.ReturnType)
		} else if t, ok := info.returns[qual]; ok {
			rawReturn = t
		}
		typeParams = append(typeParams, f.TypeParams...)
		if cls != nil {
			for _, tp := range cls.TypeParams {
				found := false
				for _, existing := range typeParams {
					if existing == tp {
						found = true
					}
				}
				if !found {
					typeParams = append(typeParams, tp)
				}
			}
		}
		if qual == clsNameOf(qual)+".init" && cls != nil {
			rawReturn = cls.Name
			if len(cls.TypeParams) > 0 {
				rawReturn += "<" + strings.Join(cls.TypeParams, ",") + ">"
			}
		}
		return qual, rawParams, rawReturn, typeParams
	}
	if f.ReturnType != "" {
		rawReturn = normalizeType(f.ReturnType)
	}
	return qual, rawParams, rawReturn, f.TypeParams
}

func clsNameOf(qual string) string {
	if i := strings.LastIndex(qual, "."); i > 0 {
		return qual[:i]
	}
	return qual
}

// 💡 signatureFor は対象ターゲットで型付けするシグネチャを返す
func (info *typedInfo) signatureFor(f *Fn, target string) fnSig {
	return info.signatureForQual(f, info.fnQual(f), target)
}

func (info *typedInfo) signatureForQual(f *Fn, qual string, target string) fnSig {
	_, rawParams, rawReturn, typeParams := info.rawSignature(f)
	// 💡 qual 指定時は元の関数・メソッドから型を取り直す
	if src, cls := info.sourceFn(qual); src != nil {
		offset := len(f.Params) - len(src.Params)
		if offset < 0 {
			offset = 0
		}
		for i, param := range src.Params {
			idx := i + offset
			if idx >= len(rawParams) {
				continue
			}
			if i < len(src.ParamTypes) && src.ParamTypes[i] != "" {
				rawParams[idx] = normalizeType(src.ParamTypes[i])
			} else if t, ok := info.inferred[qual+"."+param]; ok {
				rawParams[idx] = t
			}
		}
		if offset > 0 && cls != nil {
			rawParams[0] = cls.Name
			if len(cls.TypeParams) > 0 {
				rawParams[0] += "<" + joinComma(cls.TypeParams) + ">"
			}
		}
		if src.ReturnType != "" {
			rawReturn = normalizeType(src.ReturnType)
		} else if t, ok := info.returns[qual]; ok {
			rawReturn = t
		}
		if strings.HasSuffix(qual, ".init") && cls != nil {
			rawReturn = cls.Name
			if len(cls.TypeParams) > 0 {
				rawReturn += "<" + joinComma(cls.TypeParams) + ">"
			}
		}
		typeParams = append([]string{}, f.TypeParams...)
		if cls != nil {
			for _, tp := range cls.TypeParams {
				if !tpSetContains(typeParams, tp) {
					typeParams = append(typeParams, tp)
				}
			}
		}
	}
	sig := fnSig{qual: qual, rawParams: rawParams, rawReturn: rawReturn}
	sig.paramTypes = make([]string, len(rawParams))
	src, _ := info.sourceFn(qual)
	offset := 0
	if src != nil {
		offset = len(f.Params) - len(src.Params)
		if offset < 0 {
			offset = 0
		}
	}
	genericOK := info.genericEligible(f, qual, target, typeParams)
	for i, t := range rawParams {
		if t == "" {
			continue
		}
		typed := false
		if i < offset {
			typed = true // 💡 _this
		} else if src != nil {
			srcIdx := i - offset
			if srcIdx < len(src.ParamTypes) && src.ParamTypes[srcIdx] != "" {
				typed = true
			} else if typedList := info.paramTyped[qual]; srcIdx < len(typedList) && typedList[srcIdx] {
				typed = true
			}
		} else if i < len(f.ParamTypes) && f.ParamTypes[i] != "" {
			typed = true
		}
		if typed && info.targetEligible(target, t, typeParams, genericOK) {
			sig.paramTypes[i] = t
		}
	}
	// 💡 戻り値は fallthrough（null 返し）がある場合は汎用型へ戻す
	if rawReturn != "" && endsWithExit(f.Body) {
		typed := false
		if src != nil && src.ReturnType != "" {
			typed = true
		} else if info.returnTyped[qual] {
			typed = true
		} else if strings.HasSuffix(qual, ".init") {
			typed = true
		}
		if typed && info.targetEligible(target, rawReturn, typeParams, genericOK) {
			sig.returnType = rawReturn
		}
	}
	// 💡 使用されている型パラメータだけをシグネチャへ出す
	if genericOK {
		used := map[string]bool{}
		for _, t := range sig.paramTypes {
			for _, tp := range typeParams {
				if typeContainsParam(t, map[string]bool{tp: true}) {
					used[tp] = true
				}
			}
		}
		for _, tp := range typeParams {
			if typeContainsParam(sig.returnType, map[string]bool{tp: true}) {
				used[tp] = true
			}
		}
		for _, tp := range typeParams {
			if used[tp] {
				sig.typeParams = append(sig.typeParams, tp)
			}
		}
	}
	return sig
}

// 💡 targetEligible は型を対象ターゲットの自然な型で表せるか返す
func (info *typedInfo) targetEligible(target, t string, typeParams []string, genericOK bool) bool {
	t = normalizeType(t)
	if t == "" || t == "unknown" || t == "any" {
		return false
	}
	base, args := typeBaseArgs(t)
	tpSet := typeParamSet(typeParams)
	if tpSet[base] {
		return genericOK && target != "c"
	}
	switch base {
	case "int", "float", "string", "bool":
		return true
	case "null", "void":
		return target == "typescript"
	case "list":
		switch target {
		case "typescript", "go", "java", "csharp", "kotlin", "swift":
			if len(args) == 0 {
				return true
			}
			return info.targetEligible(target, args[0], typeParams, genericOK) ||
				args[0] == "unknown" || args[0] == "any"
		}
		return false
	case "dict":
		switch target {
		case "typescript", "go", "java", "csharp", "kotlin", "swift":
			if len(args) < 2 {
				return true
			}
			return info.targetEligible(target, args[1], typeParams, genericOK) ||
				args[1] == "unknown" || args[1] == "any"
		}
		return false
	default:
		if _, isClass := info.classes[base]; isClass {
			switch target {
			case "typescript", "go", "java", "csharp", "kotlin", "swift":
				return true
			}
		}
		return false
	}
}

// 💡 genericEligible はジェネリクスシグネチャを出せるか返す。
// Rust/C++ は型パラメータ変数の汎用値としての使用を制限する。
func (info *typedInfo) genericEligible(f *Fn, qual, target string, typeParams []string) bool {
	if len(typeParams) == 0 {
		return true
	}
	if target == "c" {
		return false
	}
	if target != "rust" && target != "cpp" {
		return true
	}
	// 💡 型パラメータ型の変数は return・同型代入・同型引数でのみ使える
	src, _ := info.sourceFn(qual)
	if src == nil {
		src = f
	}
	tpVars := map[string]string{}
	offset := len(f.Params) - len(src.Params)
	if offset < 0 {
		offset = 0
	}
	for i, p := range src.Params {
		if i < len(src.ParamTypes) {
			if tpSet := typeParamSet(typeParams); tpSet[normalizeType(src.ParamTypes[i])] {
				tpVars[p] = normalizeType(src.ParamTypes[i])
			}
		}
	}
	_ = offset
	ok := true
	var walkExpr func(n Node, allowed bool)
	var walkStmts func(stmts []Node)
	walkExpr = func(n Node, allowed bool) {
		switch x := n.(type) {
		case *Ident:
			if _, isTP := tpVars[x.Name]; isTP && !allowed {
				ok = false
			}
		case *Call:
			// 💡 同じ型パラメータ引数への受け渡しだけ許可する
			callee := info.fns[x.Name]
			for i, a := range x.Args {
				argAllowed := false
				if callee != nil && i < len(callee.ParamTypes) {
					if id, isIdent := a.(*Ident); isIdent {
						if tpVars[id.Name] != "" && normalizeType(callee.ParamTypes[i]) == tpVars[id.Name] {
							argAllowed = true
						}
					}
				}
				walkExpr(a, argAllowed)
			}
		case *Binary:
			walkExpr(x.L, false)
			walkExpr(x.R, false)
		case *Unary:
			walkExpr(x.V, false)
		case *Index:
			walkExpr(x.Obj, false)
			walkExpr(x.Idx, false)
		case *Member:
			walkExpr(x.Obj, false)
		case *MethodCall:
			walkExpr(x.Obj, false)
			for _, a := range x.Args {
				walkExpr(a, false)
			}
		case *List:
			for _, e := range x.Elems {
				walkExpr(e, false)
			}
		case *Dict:
			for _, v := range x.Vals {
				walkExpr(v, false)
			}
		case *Await:
			walkExpr(x.Val, false)
		}
	}
	walkStmts = func(stmts []Node) {
		for _, s := range stmts {
			switch n := s.(type) {
			case *Let:
				if id, isIdent := n.Val.(*Ident); isIdent && tpVars[id.Name] != "" {
					tpVars[n.Name] = tpVars[id.Name]
				} else {
					walkExpr(n.Val, false)
					if tpSet := typeParamSet(typeParams); tpSet[normalizeType(n.Type)] {
						// 💡 注釈付き T ローカルへの汎用値代入は変換できない
						ok = false
					}
				}
			case *Assign:
				if id, isIdent := n.Target.(*Ident); isIdent && tpVars[id.Name] != "" {
					if rhs, rhsIdent := n.Val.(*Ident); !rhsIdent || tpVars[rhs.Name] != tpVars[id.Name] {
						ok = false
					}
				} else {
					walkExpr(n.Target, false)
					walkExpr(n.Val, false)
				}
			case *Return:
				if id, isIdent := n.Val.(*Ident); isIdent && tpVars[id.Name] != "" {
					// 💡 そのまま返す形だけ許可
				} else if call, isCall := n.Val.(*Call); isCall {
					walkExpr(call, false)
					// 💡 戻り値が同じ型パラメータの呼び出しは許可する
					if callee := info.fns[call.Name]; callee != nil && tpSetContains(typeParams, normalizeType(callee.ReturnType)) {
						// 許可
					} else if src.ReturnType != "" && tpSetContains(typeParams, normalizeType(src.ReturnType)) {
						ok = false
					}
				} else {
					walkExpr(n.Val, false)
					if src.ReturnType != "" && tpSetContains(typeParams, normalizeType(src.ReturnType)) {
						ok = false
					}
				}
			case *ExprStmt:
				walkExpr(n.Val, false)
			case *If:
				walkExpr(n.Cond, false)
				walkStmts(n.Then)
				walkStmts(n.Else)
			case *While:
				walkExpr(n.Cond, false)
				walkStmts(n.Body)
			case *For:
				walkExpr(n.Iter, false)
				walkStmts(n.Body)
			case *Throw:
				walkExpr(n.Val, false)
			case *Try:
				walkStmts(n.Body)
				walkStmts(n.Catch)
				walkStmts(n.Finally)
			}
		}
	}
	walkStmts(f.Body)
	return ok
}

func tpSetContains(typeParams []string, t string) bool {
	for _, tp := range typeParams {
		if tp == t {
			return true
		}
	}
	return false
}

// 💡 localTypeFor はローカル変数を型付けする場合の型を返す
func (info *typedInfo) localTypeFor(qual, name, target string, typeParams []string) string {
	key := qual + "." + name
	if qual == "" {
		key = name
		if !info.topTyped[name] {
			return ""
		}
	} else if !info.localTyped[key] {
		return ""
	}
	t := info.localCandidates[key]
	if t == "" {
		return ""
	}
	genericOK := target != "c" && target != "rust" && target != "cpp" ||
		!typeContainsParam(t, typeParamSet(typeParams))
	if info.targetEligible(target, t, typeParams, genericOK) {
		return t
	}
	return ""
}

// 💡 globalTypeFor は静的フィールド用グローバル変数の型を返す
func (info *typedInfo) globalTypeFor(name, target string) string {
	// 💡 Class_field 形式から Class.field を探す
	for className := range info.classes {
		if strings.HasPrefix(name, className+"_") {
			field := strings.TrimPrefix(name, className+"_")
			if t, ok := info.fields[className+"."+field]; ok {
				// 💡 注釈由来かどうかは生成側の Let.Type で判定するため候補だけ返す
				if info.targetEligible(target, t, nil, false) {
					return t
				}
			}
			if t, ok := info.inferred[className+"."+field]; ok {
				if info.targetEligible(target, t, nil, false) {
					return t
				}
			}
		}
	}
	return ""
}

// 💡 callParamTypes は呼び出し先の型付け引数型を返す（通常関数・コンストラクタ・静的メソッド）。
// 型パラメータは呼び出し側の型引数・推定で置換し、解決できない分は変換しない。
func (info *typedInfo) callParamTypes(name string, target string) []string {
	return info.callParamTypesForCall(&Call{Name: name}, nil, target)
}

func (info *typedInfo) callParamTypesForCall(x *Call, vars map[string]string, target string) []string {
	name := x.Name
	subst := func(paramTypes []string, bindings map[string]string) []string {
		out := make([]string, len(paramTypes))
		for i, t := range paramTypes {
			if t == "" {
				continue
			}
			resolved := substType(t, bindings)
			if typeContainsParam(resolved, allTypeParams(info.prog)) {
				continue
			}
			out[i] = resolved
		}
		return out
	}
	if fn, ok := info.fns[name]; ok {
		bindings := info.staticBindings(fn.TypeParams, x.TypeArgs, fn.ParamTypes, x.Args, vars, nil)
		return subst(info.signatureFor(fn, target).paramTypes, bindings)
	}
	if cls, ok := info.classes[name]; ok {
		init, _, hasInit := info.checker.findMethod(cls, "init")
		fake := &Fn{Name: cls.Name, TypeParams: cls.TypeParams, ReturnType: cls.Name}
		var paramTypes []string
		if hasInit {
			fake.Params = init.Params
			fake.ParamTypes = init.ParamTypes
			fake.Body = init.Body
			paramTypes = init.ParamTypes
		}
		bindings := info.staticBindings(cls.TypeParams, x.TypeArgs, paramTypes, x.Args, vars, nil)
		return subst(info.signatureForQual(fake, cls.Name+".init", target).paramTypes, bindings)
	}
	// 💡 lowering 済み静的メソッド Class_method
	for className, cls := range info.classes {
		if strings.HasPrefix(name, className+"_") {
			method := strings.TrimPrefix(name, className+"_")
			for _, x := range info.checker.chain(cls) {
				for _, m := range x.Methods {
					if m.Name == method {
						fake := &Fn{
							Name: name, Params: append([]string{"_this"}, m.Params...),
							ParamTypes: append([]string{x.Name}, m.ParamTypes...),
							ReturnType: m.ReturnType, TypeParams: m.TypeParams, Body: m.Body,
						}
						return subst(info.signatureForQual(fake, x.Name+"."+method, target).paramTypes, map[string]string{})
					}
				}
			}
		}
	}
	return nil
}

// 💡 methodParamTypes は __callMethod 経由メソッドの型付け引数型を返す
func (info *typedInfo) methodParamTypes(obj Node, method string, vars map[string]string, target string) []string {
	recvType := info.estimateExprType(obj, vars, nil)
	base, _ := typeBaseArgs(recvType)
	cls, ok := info.classes[base]
	if !ok {
		return nil
	}
	m, defining, found := info.checker.findMethod(cls, method)
	if !found {
		return nil
	}
	fake := &Fn{
		Name:       defining.Name + "_" + method,
		Params:     append([]string{"_this"}, m.Params...),
		ParamTypes: append([]string{defining.Name}, m.ParamTypes...),
		ReturnType: m.ReturnType, TypeParams: m.TypeParams, Body: m.Body,
	}
	sig := info.signatureForQual(fake, defining.Name+"."+method, target)
	if len(sig.paramTypes) > 0 {
		_, recvArgs := typeBaseArgs(recvType)
		bindings := map[string]string{}
		inst := &Instance{Class: cls, TypeArgs: recvArgs}
		if classBindings, found := classBindingsFor(inst, defining.Name, info.classes); found {
			for k, v := range classBindings {
				bindings[k] = v
			}
		}
		out := make([]string, len(sig.paramTypes)-1)
		for i, t := range sig.paramTypes[1:] {
			if t == "" {
				continue
			}
			resolved := substType(t, bindings)
			if typeContainsParam(resolved, allTypeParams(info.prog)) {
				continue
			}
			out[i] = resolved
		}
		return out
	}
	return nil
}

// 💡 methodSignature はメソッドの型付けシグネチャを返す（ディスパッチ用）
func (info *typedInfo) methodSignature(cls *Class, m *Fn, target string) fnSig {
	fake := &Fn{
		Name:       cls.Name + "_" + m.Name,
		Params:     append([]string{"_this"}, m.Params...),
		ParamTypes: append([]string{cls.Name}, m.ParamTypes...),
		ReturnType: m.ReturnType, TypeParams: m.TypeParams, Body: m.Body,
	}
	// 💡 継承メソッドの推定型は定義クラス側 qual にあるためそちらで引く
	qual := cls.Name + "." + m.Name
	if _, defining := info.sourceFn(qual); defining != nil {
		qual = defining.Name + "." + m.Name
	}
	return info.signatureForQual(fake, qual, target)
}
