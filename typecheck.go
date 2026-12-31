// 📌 型検査と型推論（ジェネリクス・可視性・静的メンバーの静的検査）
package main

import (
	"fmt"
	"strings"
)

// 💡 checkProgram は parse 後・run/convert 前に呼ぶ検査入口。
// ジェネリクスの型引数と実引数の一致、型パラメータ束縛の整合、
// private/static のアクセス規則、多重継承の親解決、型注釈との一致を検査する。
// 型が推定できない箇所（unknown）は通す緩い検査で、動的な書き方を壊さない。
//
// 呼び出し形（main.go 側の想定）:
//
//	prog, err := parse(src)
//	if err != nil { return err }
//	if err := checkProgram(prog); err != nil { return err }
func checkProgram(prog *Program) error {
	c := newChecker(prog)
	return c.check()
}

// 💡 inferTypes は変数名→推定型を返す（生成側の自然な型付け用）。
// キーはトップレベル変数がそのままの名前、静的フィールドが "Class.field"、
// 関数・メソッドの引数とローカルが "fn.param" / "Class.method.local" 形式。
// 推定できないものは含めない。検査エラーがあっても推定できた分を返す。
func inferTypes(prog *Program) map[string]string {
	c := newChecker(prog)
	_ = c.check()
	out := make(map[string]string, len(c.inferred))
	for k, v := range c.inferred {
		if v != "" && v != "unknown" {
			out[k] = v
		}
	}
	return out
}

// 💡 inferReturnTypes は関数・メソッド名→推定戻り値型を返す。
// キーは "fn" / "Class.method"。注釈があれば注釈、無ければ
// 引数の推定型（呼び出し側から集めた分を含む）で本体を再推定する。
func inferReturnTypes(prog *Program) map[string]string {
	c := newChecker(prog)
	_ = c.check()
	out := map[string]string{}
	for _, s := range prog.Stmts {
		switch n := s.(type) {
		case *Fn:
			if n.ReturnType != "" {
				out[n.Name] = normalizeType(n.ReturnType)
			} else if t := c.inferReturnWith(n, n.Name, nil); t != "" && t != "unknown" {
				out[n.Name] = t
			}
		case *Class:
			for _, m := range n.Methods {
				key := n.Name + "." + m.Name
				if m.ReturnType != "" {
					out[key] = normalizeType(m.ReturnType)
				} else if t := c.inferReturnWith(m, key, n); t != "" && t != "unknown" {
					out[key] = t
				}
			}
		}
	}
	return out
}

// 💡 inferFieldTypes は "Class.field"→推定フィールド型を返す
func inferFieldTypes(prog *Program) map[string]string {
	c := newChecker(prog)
	_ = c.check()
	out := map[string]string{}
	for _, s := range prog.Stmts {
		cls, ok := s.(*Class)
		if !ok {
			continue
		}
		for _, x := range c.chain(cls) {
			c.collectFieldTypes(x)
			for name, t := range c.fieldTypes[x.Name] {
				if t != "" && t != "unknown" {
					if _, exists := out[cls.Name+"."+name]; !exists {
						out[cls.Name+"."+name] = t
					}
				}
			}
		}
		// 💡 this.field = 引数 の引数推定型（呼び出し側由来）も拾う
		for _, m := range cls.Methods {
			var walk func(stmts []Node)
			walk = func(stmts []Node) {
				for _, st := range stmts {
					switch n := st.(type) {
					case *Assign:
						if mem, ok := n.Target.(*Member); ok {
							if id, ok := mem.Obj.(*Ident); ok && id.Name == "this" {
								if _, exists := out[cls.Name+"."+mem.Name]; !exists {
									if t := c.simpleTypeInferred(n.Val, cls, m); t != "" && t != "unknown" {
										out[cls.Name+"."+mem.Name] = t
									}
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

// 💡 simpleTypeInferred は引数推定型を根拠に単純式の型を返す
func (c *checker) simpleTypeInferred(n Node, cls *Class, m *Fn) string {
	vars := map[string]string{}
	for i, p := range m.Params {
		if i < len(m.ParamTypes) && m.ParamTypes[i] != "" {
			vars[p] = normalizeType(m.ParamTypes[i])
		} else if t, ok := c.inferred[cls.Name+"."+m.Name+"."+p]; ok {
			vars[p] = t
		}
	}
	if t := annotatedExprType(n, vars); t != "" {
		return t
	}
	return c.simpleType(n, vars)
}

// 💡 builtinTypes は組み込み型名（正規化後）
var builtinTypes = map[string]bool{
	"int": true, "float": true, "string": true, "bool": true,
	"null": true, "list": true, "dict": true, "any": true,
	"unknown": true, "void": true,
}

// 💡 normalizeType は型名の表記ゆれ（str/List/number 等）を正規化する
func normalizeType(t string) string {
	t = strings.TrimSpace(t)
	if t == "" {
		return ""
	}
	if i := strings.Index(t, "<"); i >= 0 && strings.HasSuffix(t, ">") {
		base := normalizeType(t[:i])
		args := splitTypeArgs(t[i+1 : len(t)-1])
		for j, a := range args {
			args[j] = normalizeType(a)
		}
		return base + "<" + strings.Join(args, ",") + ">"
	}
	switch strings.ToLower(t) {
	case "str":
		return "string"
	case "boolean":
		return "bool"
	case "number", "double":
		return "float"
	case "integer", "long":
		return "int"
	case "array":
		return "list"
	case "map", "object":
		return "dict"
	}
	if builtinTypes[strings.ToLower(t)] {
		return strings.ToLower(t)
	}
	return t
}

// 💡 splitTypeArgs は list<dict<string,int>> の内側を最上位カンマで割る
func splitTypeArgs(s string) []string {
	var out []string
	depth := 0
	start := 0
	for i, r := range s {
		switch r {
		case '<':
			depth++
		case '>':
			depth--
		case ',':
			if depth == 0 {
				out = append(out, strings.TrimSpace(s[start:i]))
				start = i + 1
			}
		}
	}
	if strings.TrimSpace(s[start:]) != "" {
		out = append(out, strings.TrimSpace(s[start:]))
	}
	return out
}

// 💡 typeBaseArgs は型を基底名と型引数に分ける（Box<int> → Box, [int]）
func typeBaseArgs(t string) (string, []string) {
	t = normalizeType(t)
	if i := strings.Index(t, "<"); i >= 0 && strings.HasSuffix(t, ">") {
		return t[:i], splitTypeArgs(t[i+1 : len(t)-1])
	}
	return t, nil
}

type checker struct {
	prog     *Program
	classes  map[string]*Class
	fns      map[string]*Fn
	inferred map[string]string
	// 💡 fieldTypes はクラス名→フィールド名→推定型（this.x 代入から収集）
	fieldTypes map[string]map[string]string
	// 💡 returnCache は関数名→推定戻り値型（再帰ガード付き）
	returnCache map[string]string
	returnBusy  map[string]bool
	// 💡 inferredConflict は呼び出し側推定が衝突した引数キー
	inferredConflict map[string]bool
}

func newChecker(prog *Program) *checker {
	c := &checker{
		classes:          map[string]*Class{},
		fns:              map[string]*Fn{},
		inferred:         map[string]string{},
		fieldTypes:       map[string]map[string]string{},
		returnCache:      map[string]string{},
		returnBusy:       map[string]bool{},
		inferredConflict: map[string]bool{},
	}
	for _, s := range prog.Stmts {
		switch n := s.(type) {
		case *Class:
			if prev, dup := c.classes[n.Name]; dup {
				cp := *prev
				mergeClassInto(&cp, n)
				c.classes[n.Name] = &cp
			} else {
				c.classes[n.Name] = n
			}
		case *Fn:
			c.fns[n.Name] = n
		}
	}
	c.prog = prog
	return c
}

// 💡 checkCtx は検査中の文脈（所属クラス・型パラメータ・戻り値型）
type checkCtx struct {
	callerClass *Class
	inStatic    bool
	// 💡 nested は関数・メソッド・ラムダ本体内か（入れ子 fn の判定用）
	nested     bool
	typeParams map[string]bool
	returnType string
	fnName     string
	qualPrefix string
	// 💡 loopDepth は break/continue が属するループの深さ（関数・ラムダ境界で0）
	loopDepth int
	// 💡 canReturn は return が書ける文脈か（トップレベルは不可）
	canReturn bool
	// 💡 awaitAllowed は await が書ける文脈か（トップレベル・async内のみ）
	awaitAllowed bool
	// 💡 inLambda はラムダ本体内か（super はラムダ内では使えない）
	inLambda bool
}

type scope struct {
	vars      map[string]string
	annotated map[string]bool
	parent    *scope
}

func newScope(parent *scope) *scope {
	return &scope{vars: map[string]string{}, annotated: map[string]bool{}, parent: parent}
}

func (sc *scope) lookup(name string) (string, bool) {
	for s := sc; s != nil; s = s.parent {
		if t, ok := s.vars[name]; ok {
			return t, true
		}
	}
	return "", false
}

func (sc *scope) isAnnotated(name string) bool {
	for s := sc; s != nil; s = s.parent {
		if _, ok := s.vars[name]; ok {
			return s.annotated[name]
		}
	}
	return false
}

func (sc *scope) set(name, typ string, annotated bool) {
	sc.vars[name] = typ
	sc.annotated[name] = annotated
}

// 💡 assignExisting は既存変数の型を更新する（注釈付きは型を維持）
func (sc *scope) assignExisting(name, typ string) bool {
	for s := sc; s != nil; s = s.parent {
		if _, ok := s.vars[name]; ok {
			if !s.annotated[name] {
				s.vars[name] = typ
			}
			return true
		}
	}
	return false
}

func (c *checker) check() error {
	if err := c.checkDecls(); err != nil {
		return err
	}
	top := newScope(nil)
	return c.walkStmts(c.prog.Stmts, top, checkCtx{awaitAllowed: true})
}

// 💡 checkDecls はクラス・関数の宣言自体の整合（重複・親・循環・型名）を検査する
func (c *checker) checkDecls() error {
	for _, cls := range c.classes {
		seen := map[string]bool{}
		for _, m := range cls.Methods {
			if seen[m.Name] {
				return fmt.Errorf("クラス %s のメンバー %s が重複しています", cls.Name, m.Name)
			}
			seen[m.Name] = true
		}
		for _, f := range cls.StaticFields {
			if seen[f.Name] {
				return fmt.Errorf("クラス %s のメンバー %s が重複しています", cls.Name, f.Name)
			}
			seen[f.Name] = true
		}
		for _, f := range cls.Fields {
			if seen[f.Name] {
				return fmt.Errorf("クラス %s のメンバー %s が重複しています", cls.Name, f.Name)
			}
			seen[f.Name] = true
		}
		for i, parentName := range cls.ParentNames() {
			parent, ok := c.classes[parentName]
			if !ok {
				return fmt.Errorf("クラス %s の親クラス %s が未定義です", cls.Name, parentName)
			}
			if i < len(cls.ParentTypeArgs) && len(cls.ParentTypeArgs[i]) > 0 {
				if len(cls.ParentTypeArgs[i]) != len(parent.TypeParams) {
					return fmt.Errorf("クラス %s の親 %s への型引数が %d 件ですが、型パラメータは %d 件です",
						cls.Name, parentName, len(cls.ParentTypeArgs[i]), len(parent.TypeParams))
				}
				for _, ta := range cls.ParentTypeArgs[i] {
					if err := c.checkTypeName(ta, typeParamSet(cls.TypeParams)); err != nil {
						return err
					}
				}
			}
		}
		if err := c.checkCycle(cls, map[string]bool{}, nil); err != nil {
			return err
		}
	}
	return nil
}

func (c *checker) checkCycle(cls *Class, visiting map[string]bool, path []string) error {
	if visiting[cls.Name] {
		return fmt.Errorf("継承が循環しています: %s", strings.Join(append(path, cls.Name), " -> "))
	}
	visiting[cls.Name] = true
	defer delete(visiting, cls.Name)
	for _, name := range cls.ParentNames() {
		if parent, ok := c.classes[name]; ok {
			if err := c.checkCycle(parent, visiting, append(path, cls.Name)); err != nil {
				return err
			}
		}
	}
	return nil
}

func typeParamSet(params []string) map[string]bool {
	out := map[string]bool{}
	for _, p := range params {
		out[p] = true
	}
	return out
}

// 💡 checkTypeName は型名が組み込み・宣言済みクラス・型パラメータのいずれかか検査する
func (c *checker) checkTypeName(t string, typeParams map[string]bool) error {
	base, args := typeBaseArgs(t)
	if base == "" {
		return nil
	}
	if !builtinTypes[base] && !typeParams[base] {
		if _, ok := c.classes[base]; !ok {
			return fmt.Errorf("未定義の型です: %s", t)
		}
	}
	for _, a := range args {
		if err := c.checkTypeName(a, typeParams); err != nil {
			return err
		}
	}
	return nil
}

// 💡 chain は多重継承の線形化（interp/lower と同じ順序）
func (c *checker) chain(cls *Class) []*Class {
	var out []*Class
	seen := map[string]bool{}
	var walk func(x *Class)
	walk = func(x *Class) {
		if x == nil || seen[x.Name] {
			return
		}
		seen[x.Name] = true
		out = append(out, x)
		for _, name := range x.ParentNames() {
			walk(c.classes[name])
		}
	}
	walk(cls)
	return out
}

func (c *checker) findMethod(cls *Class, name string) (*Fn, *Class, bool) {
	for _, x := range c.chain(cls) {
		for _, m := range x.Methods {
			if m.Name == name {
				return m, x, true
			}
		}
	}
	return nil, nil, false
}

// 💡 findInstanceField はインスタンスフィールドと定義クラスを線形化順に探す
func (c *checker) findInstanceField(cls *Class, name string) (*InstanceField, *Class, bool) {
	for _, x := range c.chain(cls) {
		for _, f := range x.Fields {
			if f.Name == name {
				return f, x, true
			}
		}
	}
	return nil, nil, false
}

func (c *checker) findStaticField(cls *Class, name string) (*StaticField, *Class, bool) {
	for _, x := range c.chain(cls) {
		for _, f := range x.StaticFields {
			if f.Name == name {
				return f, x, true
			}
		}
	}
	return nil, nil, false
}

// 💡 compatible は want へ got を代入できるか（unknown/any は常に可、int→float は可）
func (c *checker) compatible(want, got string, typeParams map[string]bool) bool {
	want, got = normalizeType(want), normalizeType(got)
	if want == "" || got == "" || want == "unknown" || got == "unknown" ||
		want == "any" || got == "any" {
		return true
	}
	if typeParams[want] || typeParams[got] {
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
			if !c.compatible(wa[i], ga[i], typeParams) {
				return false
			}
		}
		return true
	}
	// 💡 サブクラス→親クラスは可
	if gotCls, ok := c.classes[gb]; ok {
		for _, x := range c.chain(gotCls) {
			if x.Name == wb {
				return true
			}
		}
	}
	return false
}

// 💡 substType は型中の型パラメータを束縛で置き換える
func substType(t string, bindings map[string]string) string {
	t = normalizeType(t)
	if bound, ok := bindings[t]; ok {
		return bound
	}
	base, args := typeBaseArgs(t)
	if len(args) == 0 {
		return t
	}
	for i, a := range args {
		args[i] = substType(a, bindings)
	}
	return base + "<" + strings.Join(args, ",") + ">"
}

// 💡 unifyBinding は型パラメータ束縛を1件追加し、既存束縛との不整合をエラーにする。
// paramType が T / list<T> 等のとき argType から T を推定する単純な単一化。
func (c *checker) unifyBinding(paramType, argType string, bindings map[string]string, typeParams map[string]bool) error {
	paramType, argType = normalizeType(paramType), normalizeType(argType)
	if paramType == "" || argType == "" || argType == "unknown" || argType == "any" {
		return nil
	}
	if typeParams[paramType] {
		if existing, ok := bindings[paramType]; ok {
			if !c.compatible(existing, argType, typeParams) || !c.compatible(argType, existing, typeParams) {
				return fmt.Errorf("型パラメータ %s の束縛が一致しません: %s と %s", paramType, existing, argType)
			}
			return nil
		}
		bindings[paramType] = argType
		return nil
	}
	pb, pa := typeBaseArgs(paramType)
	_, aa := typeBaseArgs(argType)
	if len(pa) > 0 && len(pa) == len(aa) {
		_ = pb
		for i := range pa {
			if err := c.unifyBinding(pa[i], aa[i], bindings, typeParams); err != nil {
				return err
			}
		}
	}
	return nil
}

// 💡 checkCallArgs はジェネリクス呼び出しの型引数・実引数・束縛整合を検査する。
// 型注釈がある場合は注釈へ代入して検査し、注釈が無い場合は単純規則として
// i 番目の引数を i 番目の型パラメータに対応付けて型引数と照合する。
func (c *checker) checkCallArgs(
	what string, typeParams []string, typeArgs []string,
	paramTypes []string, argTypes []string, ctx checkCtx,
) (map[string]string, error) {
	bindings := map[string]string{}
	if len(typeArgs) > 0 {
		if len(typeArgs) != len(typeParams) {
			return nil, fmt.Errorf("%s の型引数が %d 件ですが、型パラメータは %d 件です",
				what, len(typeArgs), len(typeParams))
		}
		for i, ta := range typeArgs {
			if err := c.checkTypeName(ta, ctx.typeParams); err != nil {
				return nil, err
			}
			bindings[typeParams[i]] = normalizeType(ta)
		}
	}
	tpSet := typeParamSet(typeParams)
	hasAnnot := false
	for _, pt := range paramTypes {
		if pt != "" {
			hasAnnot = true
		}
	}
	for i, argType := range argTypes {
		if i < len(paramTypes) && paramTypes[i] != "" {
			// 💡 型引数が無い場合は実引数から束縛を推定し、整合を検査する
			if len(typeArgs) == 0 {
				if err := c.unifyBinding(paramTypes[i], argType, bindings, tpSet); err != nil {
					return nil, fmt.Errorf("%s: %w", what, err)
				}
			}
			want := substType(paramTypes[i], bindings)
			if !c.compatible(want, argType, ctx.typeParams) {
				return nil, fmt.Errorf("%s の第%d引数の型が一致しません: 期待 %s、実際 %s",
					what, i+1, want, argType)
			}
			continue
		}
		if !hasAnnot && len(typeArgs) > 0 && i < len(typeArgs) {
			if !c.compatible(typeArgs[i], argType, ctx.typeParams) {
				return nil, fmt.Errorf("%s の第%d引数の型が型引数と一致しません: 期待 %s、実際 %s",
					what, i+1, normalizeType(typeArgs[i]), argType)
			}
		}
	}
	return bindings, nil
}

func (c *checker) walkStmts(stmts []Node, sc *scope, ctx checkCtx) error {
	for _, s := range stmts {
		if err := c.walkStmt(s, sc, ctx); err != nil {
			return err
		}
	}
	return nil
}

func (c *checker) walkStmt(s Node, sc *scope, ctx checkCtx) error {
	switch n := s.(type) {
	case *Let:
		if err := c.checkTypeName(n.Type, ctx.typeParams); err != nil {
			return err
		}
		got, err := c.exprType(n.Val, sc, ctx)
		if err != nil {
			return err
		}
		if n.Type != "" && !c.compatible(n.Type, got, ctx.typeParams) {
			return fmt.Errorf("変数 %s の型注釈 %s と初期値の型 %s が一致しません", n.Name, normalizeType(n.Type), got)
		}
		typ := got
		if n.Type != "" {
			typ = normalizeType(n.Type)
		}
		sc.set(n.Name, typ, n.Type != "")
		c.recordInferred(ctx, n.Name, typ)
	case *Assign:
		got, err := c.exprType(n.Val, sc, ctx)
		if err != nil {
			return err
		}
		switch t := n.Target.(type) {
		case *Ident:
			if want, ok := sc.lookup(t.Name); ok && sc.isAnnotated(t.Name) {
				if !c.compatible(want, got, ctx.typeParams) {
					return fmt.Errorf("変数 %s（%s）へ %s は代入できません", t.Name, want, got)
				}
			}
			if !sc.assignExisting(t.Name, got) {
				sc.set(t.Name, got, false)
			}
			c.recordInferred(ctx, t.Name, got)
		case *Member:
			if err := c.checkMemberAssign(t, got, sc, ctx); err != nil {
				return err
			}
		case *Index:
			if _, err := c.exprType(t, sc, ctx); err != nil {
				return err
			}
		}
	case *ExprStmt:
		_, err := c.exprType(n.Val, sc, ctx)
		return err
	case *If:
		if _, err := c.exprType(n.Cond, sc, ctx); err != nil {
			return err
		}
		if err := c.walkStmts(n.Then, sc, ctx); err != nil {
			return err
		}
		return c.walkStmts(n.Else, sc, ctx)
	case *While:
		if _, err := c.exprType(n.Cond, sc, ctx); err != nil {
			return err
		}
		ctx.loopDepth++
		return c.walkStmts(n.Body, sc, ctx)
	case *For:
		iterType, err := c.exprType(n.Iter, sc, ctx)
		if err != nil {
			return err
		}
		elem := "unknown"
		if base, args := typeBaseArgs(iterType); base == "list" {
			if len(args) > 0 {
				elem = args[0]
			}
		} else if iterType != "unknown" && iterType != "any" {
			return fmt.Errorf("for で回せるのはリストです（%s が指定されています）", iterType)
		}
		sc.set(n.Var, elem, false)
		c.recordInferred(ctx, n.Var, elem)
		ctx.loopDepth++
		return c.walkStmts(n.Body, sc, ctx)
	case *Fn:
		return c.checkFn(n, sc, ctx)
	case *Class:
		return c.checkClass(n, sc, ctx)
	case *Return:
		if !ctx.canReturn {
			return fmt.Errorf("return は関数・メソッド・ラムダ内でのみ使えます")
		}
		got, err := c.exprType(n.Val, sc, ctx)
		if err != nil {
			return err
		}
		if ctx.returnType != "" && !c.compatible(ctx.returnType, got, ctx.typeParams) {
			return fmt.Errorf("%s の戻り値型 %s と実際の %s が一致しません", ctx.fnName, normalizeType(ctx.returnType), got)
		}
	case *Throw:
		_, err := c.exprType(n.Val, sc, ctx)
		return err
	case *Try:
		if err := c.walkStmts(n.Body, sc, ctx); err != nil {
			return err
		}
		if n.CatchVar != "" {
			sc.set(n.CatchVar, "unknown", false)
		}
		if err := c.walkStmts(n.Catch, sc, ctx); err != nil {
			return err
		}
		return c.walkStmts(n.Finally, sc, ctx)
	case *Break:
		if ctx.loopDepth == 0 {
			return fmt.Errorf("break はループ内でのみ使えます（switch arm 内の break は外側ループを抜けます）")
		}
	case *Continue:
		if ctx.loopDepth == 0 {
			return fmt.Errorf("continue はループ内でのみ使えます")
		}
	}
	return nil
}

func (c *checker) recordInferred(ctx checkCtx, name, typ string) {
	if typ == "" || typ == "unknown" {
		return
	}
	key := name
	if ctx.qualPrefix != "" {
		key = ctx.qualPrefix + "." + name
	}
	c.inferred[key] = typ
}

// 💡 recordParamInferred は呼び出し側の実引数型から未注釈引数の型を推定する。
// 複数呼び出しで衝突したら推定を取り消す（汎用値型へ戻す）。
func (c *checker) recordParamInferred(key, typ string) {
	typ = normalizeType(typ)
	if typ == "" || typ == "unknown" || typ == "any" || c.inferredConflict[key] {
		return
	}
	if existing, ok := c.inferred[key]; ok {
		merged := unifyType(existing, typ)
		if merged == "unknown" {
			delete(c.inferred, key)
			c.inferredConflict[key] = true
			return
		}
		c.inferred[key] = merged
		return
	}
	c.inferred[key] = typ
}

// 💡 checkFn は関数本体を検査する（クラス外文脈）
func (c *checker) checkFn(fn *Fn, outer *scope, outerCtx checkCtx) error {
	tp := typeParamSet(fn.TypeParams)
	if outerCtx.nested {
		for name := range outerCtx.typeParams {
			tp[name] = true
		}
	}
	for _, pt := range fn.ParamTypes {
		if err := c.checkTypeName(pt, tp); err != nil {
			return err
		}
	}
	if err := c.checkTypeName(fn.ReturnType, tp); err != nil {
		return err
	}
	sc := newScope(outer)
	ctx := checkCtx{typeParams: tp, returnType: fn.ReturnType, fnName: fn.Name, qualPrefix: fn.Name, canReturn: true, awaitAllowed: fn.Async, nested: true}
	if outerCtx.nested {
		// 💡 入れ子関数はラムダとして扱う（this はキャプチャ可、super は不可）
		ctx.callerClass = outerCtx.callerClass
		ctx.inStatic = outerCtx.inStatic
		ctx.inLambda = true
		ctx.qualPrefix = ""
	}
	for i, p := range fn.Params {
		typ := "unknown"
		if i < len(fn.ParamTypes) && fn.ParamTypes[i] != "" {
			typ = normalizeType(fn.ParamTypes[i])
		}
		sc.set(p, typ, typ != "unknown")
		c.recordInferred(ctx, p, typ)
	}
	return c.walkStmts(fn.Body, sc, ctx)
}

// 💡 checkClass は静的フィールド初期化子と全メソッド本体を検査する
func (c *checker) checkClass(cls *Class, outer *scope, _ checkCtx) error {
	tp := typeParamSet(cls.TypeParams)
	for _, f := range cls.StaticFields {
		if err := c.checkTypeName(f.Type, tp); err != nil {
			return err
		}
		ctx := checkCtx{callerClass: cls, inStatic: true, typeParams: tp, qualPrefix: cls.Name}
		got, err := c.exprType(f.Val, outer, ctx)
		if err != nil {
			return err
		}
		if f.Type != "" && !c.compatible(f.Type, got, tp) {
			return fmt.Errorf("静的フィールド %s.%s の型注釈 %s と初期値の型 %s が一致しません",
				cls.Name, f.Name, normalizeType(f.Type), got)
		}
		typ := got
		if f.Type != "" {
			typ = normalizeType(f.Type)
		}
		c.inferred[cls.Name+"."+f.Name] = typ
	}
	for _, f := range cls.Fields {
		if err := c.checkTypeName(f.Type, tp); err != nil {
			return err
		}
		// 💡 初期化子はインスタンス文脈（this 可、定義クラスの private 可）
		ctx := checkCtx{callerClass: cls, typeParams: tp, qualPrefix: cls.Name}
		got := "null"
		if f.Val != nil {
			var err error
			got, err = c.exprType(f.Val, outer, ctx)
			if err != nil {
				return err
			}
		}
		if f.Type != "" && f.Val != nil && !c.compatible(f.Type, got, tp) {
			return fmt.Errorf("フィールド %s.%s の型注釈 %s と初期値の型 %s が一致しません",
				cls.Name, f.Name, normalizeType(f.Type), got)
		}
		typ := got
		if f.Type != "" {
			typ = normalizeType(f.Type)
		}
		c.inferred[cls.Name+"."+f.Name] = typ
	}
	for _, m := range cls.Methods {
		mtp := typeParamSet(cls.TypeParams)
		for _, p := range m.TypeParams {
			mtp[p] = true
		}
		for _, pt := range m.ParamTypes {
			if err := c.checkTypeName(pt, mtp); err != nil {
				return err
			}
		}
		if err := c.checkTypeName(m.ReturnType, mtp); err != nil {
			return err
		}
		sc := newScope(outer)
		ctx := checkCtx{
			callerClass: cls, inStatic: m.Static, typeParams: mtp,
			returnType: m.ReturnType, fnName: cls.Name + "." + m.Name,
			qualPrefix: cls.Name + "." + m.Name,
			canReturn:  true, awaitAllowed: m.Async, nested: true,
		}
		for i, p := range m.Params {
			typ := "unknown"
			if i < len(m.ParamTypes) && m.ParamTypes[i] != "" {
				typ = normalizeType(m.ParamTypes[i])
			}
			sc.set(p, typ, typ != "unknown")
			c.recordInferred(ctx, p, typ)
		}
		if err := c.walkStmts(m.Body, sc, ctx); err != nil {
			return err
		}
	}
	c.collectFieldTypes(cls)
	return nil
}

// 💡 collectFieldTypes は this.x 代入からインスタンスフィールド型を集める
func (c *checker) collectFieldTypes(cls *Class) {
	if _, done := c.fieldTypes[cls.Name]; done {
		return
	}
	fields := map[string]string{}
	c.fieldTypes[cls.Name] = fields
	for _, f := range cls.Fields {
		if f.Type != "" {
			fields[f.Name] = normalizeType(f.Type)
		} else if f.Val != nil {
			fields[f.Name] = c.simpleType(f.Val, map[string]string{})
		}
	}
	for _, m := range cls.Methods {
		if m.Static {
			continue
		}
		params := map[string]string{}
		for i, p := range m.Params {
			if i < len(m.ParamTypes) && m.ParamTypes[i] != "" {
				params[p] = normalizeType(m.ParamTypes[i])
			}
		}
		var walk func(stmts []Node)
		walk = func(stmts []Node) {
			for _, s := range stmts {
				switch n := s.(type) {
				case *Assign:
					if mem, ok := n.Target.(*Member); ok {
						if id, ok := mem.Obj.(*Ident); ok && id.Name == "this" {
							if _, exists := fields[mem.Name]; !exists {
								fields[mem.Name] = c.simpleType(n.Val, params)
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

// 💡 simpleType は副作用のない単純な型推定（フィールド型収集用）
func (c *checker) simpleType(n Node, vars map[string]string) string {
	switch x := n.(type) {
	case *Num:
		return numType(x.V)
	case *Str:
		return "string"
	case *Bool:
		return "bool"
	case *Null:
		return "null"
	case *List:
		elem := ""
		for _, e := range x.Elems {
			elem = unifyType(elem, c.simpleType(e, vars))
		}
		if elem != "" && elem != "unknown" && elem != "null" {
			return "list<" + elem + ">"
		}
		return "list"
	case *Dict:
		elem := ""
		for _, v := range x.Vals {
			elem = unifyType(elem, c.simpleType(v, vars))
		}
		if elem != "" && elem != "unknown" && elem != "null" {
			return "dict<string," + elem + ">"
		}
		return "dict"
	case *Ident:
		if t, ok := vars[x.Name]; ok {
			return t
		}
	case *Call:
		if _, ok := c.classes[x.Name]; ok {
			if len(x.TypeArgs) > 0 {
				return x.Name + "<" + strings.Join(x.TypeArgs, ",") + ">"
			}
			return x.Name
		}
		switch x.Name {
		case "len", "int":
			return "int"
		case "str":
			return "string"
		case "range":
			return "list<int>"
		}
	case *Binary:
		lt := c.simpleType(x.L, vars)
		rt := c.simpleType(x.R, vars)
		switch x.Op {
		case "&&", "||", "==", "!=", "<", "<=", ">", ">=":
			return "bool"
		case "+":
			if lt == "string" || rt == "string" {
				return "string"
			}
			if isNumeric(lt) && isNumeric(rt) {
				return unifyElem(lt, rt)
			}
		case "-", "*", "%":
			if isNumeric(lt) && isNumeric(rt) {
				return unifyElem(lt, rt)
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
		return c.simpleType(x.V, vars)
	case *Index:
		base, args := typeBaseArgs(c.simpleType(x.Obj, vars))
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
	return "unknown"
}

func numType(v float64) string {
	if v == float64(int64(v)) {
		return "int"
	}
	return "float"
}

// 💡 checkMemberAssign はメンバー代入（静的フィールド・this.field）の規則を検査する
func (c *checker) checkMemberAssign(t *Member, got string, sc *scope, ctx checkCtx) error {
	if cls, ok := c.classRef(t.Obj, sc); ok {
		f, defining, found := c.findStaticField(cls, t.Name)
		if !found {
			if _, fDef, isField := c.findInstanceField(cls, t.Name); isField {
				return fmt.Errorf("インスタンスフィールド %s.%s へはインスタンス経由でアクセスしてください", fDef.Name, t.Name)
			}
			if _, _, isMethod := c.findMethod(cls, t.Name); isMethod {
				return fmt.Errorf("メソッド %s.%s へは代入できません", cls.Name, t.Name)
			}
			return fmt.Errorf("未定義の静的フィールド: %s.%s（static let で宣言してください）", cls.Name, t.Name)
		}
		if err := c.checkPrivateAccess(defining, f.Visibility, t.Name, ctx); err != nil {
			return err
		}
		if f.Type != "" && !c.compatible(f.Type, got, ctx.typeParams) {
			return fmt.Errorf("静的フィールド %s.%s（%s）へ %s は代入できません",
				defining.Name, t.Name, normalizeType(f.Type), got)
		}
		return nil
	}
	if id, ok := t.Obj.(*Ident); ok && id.Name == "this" {
		if ctx.callerClass == nil || ctx.inStatic {
			return fmt.Errorf("this はインスタンスメソッド内でのみ使えます")
		}
		return c.checkInstanceFieldAssign(ctx.callerClass, t.Name, got, ctx)
	}
	objType, err := c.exprType(t.Obj, sc, ctx)
	if err != nil {
		return err
	}
	if base, _ := typeBaseArgs(objType); c.classes[base] != nil {
		return c.checkInstanceFieldAssign(c.classes[base], t.Name, got, ctx)
	}
	return nil
}

// 💡 checkInstanceFieldAssign はインスタンス経由のフィールド代入規則を検査する。
// 宣言フィールドがあれば private・型注釈を検査し、静的フィールドだけが
// ある場合はクラス経由代入を促す。宣言が無い動的フィールドは通す。
func (c *checker) checkInstanceFieldAssign(cls *Class, name, got string, ctx checkCtx) error {
	if f, defining, found := c.findInstanceField(cls, name); found {
		if err := c.checkPrivateAccess(defining, f.Visibility, name, ctx); err != nil {
			return err
		}
		if f.Type != "" && !c.compatible(f.Type, got, ctx.typeParams) {
			return fmt.Errorf("フィールド %s.%s（%s）へ %s は代入できません",
				defining.Name, name, normalizeType(f.Type), got)
		}
		return nil
	}
	if _, defining, found := c.findStaticField(cls, name); found {
		return fmt.Errorf("静的フィールド %s.%s へは %s.%s = ... と代入してください",
			defining.Name, name, defining.Name, name)
	}
	return nil
}

// 💡 classRef は式が変数で上書きされていないクラス名ならそのクラスを返す
func (c *checker) classRef(n Node, sc *scope) (*Class, bool) {
	id, ok := n.(*Ident)
	if !ok || id.Name == "this" || id.Name == "super" {
		return nil, false
	}
	if _, isVar := sc.lookup(id.Name); isVar {
		return nil, false
	}
	cls, ok := c.classes[id.Name]
	return cls, ok
}

func (c *checker) checkPrivateAccess(defining *Class, visibility, name string, ctx checkCtx) error {
	if visibility != "private" {
		return nil
	}
	if ctx.callerClass != nil && ctx.callerClass.Name == defining.Name {
		return nil
	}
	return fmt.Errorf("private メンバー %s.%s へはクラス外からアクセスできません", defining.Name, name)
}

// 💡 receiverClass はレシーバ式のクラスを推定する（不明なら nil）
func (c *checker) receiverClass(n Node, sc *scope, ctx checkCtx) (*Class, string, error) {
	if id, ok := n.(*Ident); ok {
		switch id.Name {
		case "this":
			if ctx.callerClass == nil || ctx.inStatic {
				return nil, "", fmt.Errorf("this はインスタンスメソッド内でのみ使えます")
			}
			return ctx.callerClass, ctx.callerClass.Name, nil
		case "super":
			if ctx.callerClass == nil {
				return nil, "", fmt.Errorf("super はメソッド内でのみ使えます")
			}
			names := ctx.callerClass.ParentNames()
			if len(names) == 0 {
				return nil, "", fmt.Errorf("クラス %s には親クラスがありません", ctx.callerClass.Name)
			}
			return c.classes[names[0]], names[0], nil
		}
	}
	typ, err := c.exprType(n, sc, ctx)
	if err != nil {
		return nil, "", err
	}
	base, _ := typeBaseArgs(typ)
	if cls, ok := c.classes[base]; ok {
		return cls, typ, nil
	}
	return nil, typ, nil
}

func (c *checker) argTypes(args []Node, sc *scope, ctx checkCtx) ([]string, error) {
	out := make([]string, len(args))
	for i, a := range args {
		t, err := c.exprType(a, sc, ctx)
		if err != nil {
			return nil, err
		}
		out[i] = t
	}
	return out, nil
}

func checkArgCount(what string, want, got int) error {
	if want != got {
		return fmt.Errorf("%s の引数が %d 件ですが、%d 件渡されています", what, want, got)
	}
	return nil
}

// 💡 exprType は式を検査しながら推定型を返す
func (c *checker) exprType(n Node, sc *scope, ctx checkCtx) (string, error) {
	switch x := n.(type) {
	case *Num:
		return numType(x.V), nil
	case *Str:
		return "string", nil
	case *Bool:
		return "bool", nil
	case *Null:
		return "null", nil
	case *Ident:
		switch x.Name {
		case "this":
			if ctx.callerClass == nil || ctx.inStatic {
				return "", fmt.Errorf("this はインスタンスメソッド内でのみ使えます")
			}
			return classTypeName(ctx.callerClass), nil
		case "super":
			if ctx.inLambda {
				return "", fmt.Errorf("super はラムダ内では使えません")
			}
			return "", fmt.Errorf("super はメソッド呼び出しでのみ使えます")
		}
		if t, ok := sc.lookup(x.Name); ok {
			return t, nil
		}
		switch x.Name {
		case "print", "len", "range", "str", "int", "push":
			return "", fmt.Errorf("組み込み関数 %s は値として使えません（lambda で包んでください）", x.Name)
		}
		return "unknown", nil
	case *List:
		elem := ""
		for _, e := range x.Elems {
			t, err := c.exprType(e, sc, ctx)
			if err != nil {
				return "", err
			}
			elem = unifyElem(elem, t)
		}
		if elem == "" || elem == "unknown" || elem == "null" {
			return "list", nil
		}
		return "list<" + elem + ">", nil
	case *Dict:
		elem := ""
		for _, v := range x.Vals {
			t, err := c.exprType(v, sc, ctx)
			if err != nil {
				return "", err
			}
			elem = unifyElem(elem, t)
		}
		if elem == "" || elem == "unknown" || elem == "null" {
			return "dict", nil
		}
		return "dict<string," + elem + ">", nil
	case *Index:
		objType, err := c.exprType(x.Obj, sc, ctx)
		if err != nil {
			return "", err
		}
		if _, err := c.exprType(x.Idx, sc, ctx); err != nil {
			return "", err
		}
		base, args := typeBaseArgs(objType)
		switch base {
		case "list":
			if len(args) > 0 {
				return args[0], nil
			}
		case "string":
			return "string", nil
		case "dict":
			if len(args) > 1 {
				return args[1], nil
			}
		}
		return "unknown", nil
	case *Unary:
		t, err := c.exprType(x.V, sc, ctx)
		if err != nil {
			return "", err
		}
		if x.Op == "!" {
			return "bool", nil
		}
		if t == "int" || t == "float" {
			return t, nil
		}
		return "unknown", nil
	case *Binary:
		return c.binaryType(x, sc, ctx)
	case *Await:
		if !ctx.awaitAllowed {
			return "", fmt.Errorf("await は async 関数・async ラムダ内（またはトップレベル）でのみ使えます")
		}
		return c.exprType(x.Val, sc, ctx)
	case *Lambda:
		return c.lambdaType(x, sc, ctx)
	case *CallExpr:
		if _, err := c.exprType(x.Fn, sc, ctx); err != nil {
			return "", err
		}
		if _, err := c.argTypes(x.Args, sc, ctx); err != nil {
			return "", err
		}
		return "unknown", nil
	case *Call:
		return c.callType(x, sc, ctx)
	case *Member:
		return c.memberType(x, sc, ctx)
	case *MethodCall:
		return c.methodCallType(x, sc, ctx)
	}
	return "unknown", nil
}

func classTypeName(cls *Class) string {
	if len(cls.TypeParams) == 0 {
		return cls.Name
	}
	return cls.Name + "<" + strings.Join(cls.TypeParams, ",") + ">"
}

func unifyElem(a, b string) string {
	if a == "" {
		return b
	}
	if a == b {
		return a
	}
	if (a == "int" && b == "float") || (a == "float" && b == "int") {
		return "float"
	}
	return "unknown"
}

func (c *checker) binaryType(x *Binary, sc *scope, ctx checkCtx) (string, error) {
	lt, err := c.exprType(x.L, sc, ctx)
	if err != nil {
		return "", err
	}
	rt, err := c.exprType(x.R, sc, ctx)
	if err != nil {
		return "", err
	}
	switch x.Op {
	case "&&", "||", "==", "!=":
		return "bool", nil
	case "<", "<=", ">", ">=":
		return "bool", nil
	case "+":
		if lt == "string" || rt == "string" {
			return "string", nil
		}
		if isNumeric(lt) && isNumeric(rt) {
			return unifyElem(lt, rt), nil
		}
		if lt != "unknown" && rt != "unknown" && lt != "any" && rt != "any" {
			return "", fmt.Errorf("%s と %s は加算できません", lt, rt)
		}
		return "unknown", nil
	case "-", "*", "/", "%":
		if isNumeric(lt) && isNumeric(rt) {
			if x.Op == "/" {
				return "float", nil
			}
			return unifyElem(lt, rt), nil
		}
		if lt != "unknown" && rt != "unknown" && lt != "any" && rt != "any" &&
			!ctx.typeParams[lt] && !ctx.typeParams[rt] {
			return "", fmt.Errorf("%s と %s には演算子 %s を使えません", lt, rt, x.Op)
		}
		return "unknown", nil
	}
	return "unknown", nil
}

func isNumeric(t string) bool { return t == "int" || t == "float" }

// 💡 callType は関数呼び出し・クラス生成・組み込み関数の検査と戻り値型推定
func (c *checker) callType(x *Call, sc *scope, ctx checkCtx) (string, error) {
	argTypes, err := c.argTypes(x.Args, sc, ctx)
	if err != nil {
		return "", err
	}
	// 💡 同名のローカル変数（ラムダ等）があれば値呼び出しとして扱う
	if _, isVar := sc.lookup(x.Name); isVar {
		for _, ta := range x.TypeArgs {
			if err := c.checkTypeName(ta, ctx.typeParams); err != nil {
				return "", err
			}
		}
		return "unknown", nil
	}
	switch x.Name {
	case "print":
		return "null", nil
	case "len":
		if err := checkArgCount("len", 1, len(x.Args)); err != nil {
			return "", err
		}
		return "int", nil
	case "range":
		if err := checkArgCount("range", 1, len(x.Args)); err != nil {
			return "", err
		}
		return "list<int>", nil
	case "str":
		if err := checkArgCount("str", 1, len(x.Args)); err != nil {
			return "", err
		}
		return "string", nil
	case "int":
		if err := checkArgCount("int", 1, len(x.Args)); err != nil {
			return "", err
		}
		return "int", nil
	case "push":
		if err := checkArgCount("push", 2, len(x.Args)); err != nil {
			return "", err
		}
		return argTypes[0], nil
	}
	if cls, ok := c.classes[x.Name]; ok {
		init, defining, hasInit := c.findMethod(cls, "init")
		var paramTypes []string
		if hasInit {
			if err := checkArgCount(cls.Name, len(init.Params), len(x.Args)); err != nil {
				return "", err
			}
			if err := c.checkPrivateAccess(defining, init.Visibility, "init", ctx); err != nil {
				return "", err
			}
			paramTypes = init.ParamTypes
		} else if len(x.Args) > 0 {
			return "", fmt.Errorf("クラス %s には init がありません", cls.Name)
		}
		bindings, err := c.checkCallArgs(cls.Name, cls.TypeParams, x.TypeArgs, paramTypes, argTypes, ctx)
		if err != nil {
			return "", err
		}
		if hasInit {
			for i, param := range init.Params {
				if (i >= len(paramTypes) || paramTypes[i] == "") && i < len(argTypes) {
					c.recordParamInferred(defining.Name+".init."+param, argTypes[i])
				}
			}
		}
		if len(cls.TypeParams) == 0 {
			return cls.Name, nil
		}
		args := make([]string, len(cls.TypeParams))
		for i, tp := range cls.TypeParams {
			if bound, ok := bindings[tp]; ok {
				args[i] = bound
			} else {
				args[i] = "unknown"
			}
		}
		return cls.Name + "<" + strings.Join(args, ",") + ">", nil
	}
	if fn, ok := c.fns[x.Name]; ok {
		if err := checkArgCount(fn.Name, len(fn.Params), len(x.Args)); err != nil {
			return "", err
		}
		bindings, err := c.checkCallArgs(fn.Name, fn.TypeParams, x.TypeArgs, fn.ParamTypes, argTypes, ctx)
		if err != nil {
			return "", err
		}
		for i, param := range fn.Params {
			if (i >= len(fn.ParamTypes) || fn.ParamTypes[i] == "") && i < len(argTypes) {
				c.recordParamInferred(fn.Name+"."+param, argTypes[i])
			}
		}
		if fn.ReturnType != "" {
			return substType(fn.ReturnType, bindings), nil
		}
		return substType(c.inferReturn(fn), bindings), nil
	}
	if len(x.TypeArgs) > 0 {
		return "", fmt.Errorf("未定義の関数・クラスへ型引数は書けません: %s", x.Name)
	}
	return "unknown", nil
}

// 💡 inferReturn は return 文から戻り値型を推定する（注釈なし関数用）
func (c *checker) inferReturn(fn *Fn) string {
	if t, ok := c.returnCache[fn.Name]; ok {
		return t
	}
	if c.returnBusy[fn.Name] {
		return "unknown"
	}
	c.returnBusy[fn.Name] = true
	defer delete(c.returnBusy, fn.Name)
	result := c.inferReturnWith(fn, fn.Name, nil)
	if result == "" {
		result = "null"
	}
	c.returnCache[fn.Name] = result
	return result
}

// 💡 inferReturnWith は引数推定型とローカル型を追いながら戻り値型を推定する。
// qual は推定キー接頭辞（"fn" / "Class.method"）、cls はメソッドの所属クラス。
func (c *checker) inferReturnWith(fn *Fn, qual string, cls *Class) string {
	key := qual
	if c.returnBusy[key] && cls != nil {
		return "unknown"
	}
	sc := newScope(nil)
	for i, p := range fn.Params {
		typ := "unknown"
		if i < len(fn.ParamTypes) && fn.ParamTypes[i] != "" {
			typ = normalizeType(fn.ParamTypes[i])
		} else if t, ok := c.inferred[qual+"."+p]; ok {
			typ = t
		}
		sc.set(p, typ, false)
	}
	tp := typeParamSet(fn.TypeParams)
	if cls != nil {
		for _, p := range cls.TypeParams {
			tp[p] = true
		}
	}
	ctx := checkCtx{typeParams: tp, callerClass: cls}
	result := ""
	var walk func(stmts []Node)
	walk = func(stmts []Node) {
		for _, s := range stmts {
			switch n := s.(type) {
			case *Let:
				t, err := c.exprType(n.Val, sc, ctx)
				if err != nil {
					t = "unknown"
				}
				if n.Type != "" {
					t = normalizeType(n.Type)
				}
				sc.set(n.Name, t, n.Type != "")
			case *Assign:
				t, err := c.exprType(n.Val, sc, ctx)
				if err != nil {
					t = "unknown"
				}
				if id, ok := n.Target.(*Ident); ok {
					if !sc.assignExisting(id.Name, t) {
						sc.set(id.Name, t, false)
					}
				}
			case *Return:
				if t, err := c.exprType(n.Val, sc, ctx); err == nil {
					result = unifyType(result, t)
				}
			case *If:
				_, _ = c.exprType(n.Cond, sc, ctx)
				walk(n.Then)
				walk(n.Else)
			case *While:
				_, _ = c.exprType(n.Cond, sc, ctx)
				walk(n.Body)
			case *For:
				iterType, _ := c.exprType(n.Iter, sc, ctx)
				elem := "unknown"
				if base, args := typeBaseArgs(iterType); base == "list" && len(args) > 0 {
					elem = args[0]
				}
				sc.set(n.Var, elem, false)
				walk(n.Body)
			case *Try:
				walk(n.Body)
				if n.CatchVar != "" {
					sc.set(n.CatchVar, "unknown", false)
				}
				walk(n.Catch)
				walk(n.Finally)
			case *ExprStmt:
				_, _ = c.exprType(n.Val, sc, ctx)
			}
		}
	}
	if cls != nil {
		c.returnBusy[key] = true
		defer delete(c.returnBusy, key)
	}
	walk(fn.Body)
	if result == "" {
		return "null"
	}
	return result
}

// 💡 memberType はメンバー参照（静的フィールド・インスタンスフィールド・辞書）の検査
func (c *checker) memberType(x *Member, sc *scope, ctx checkCtx) (string, error) {
	if cls, ok := c.classRef(x.Obj, sc); ok {
		f, defining, found := c.findStaticField(cls, x.Name)
		if !found {
			if _, fDef, isField := c.findInstanceField(cls, x.Name); isField {
				return "", fmt.Errorf("インスタンスフィールド %s.%s へはインスタンス経由でアクセスしてください", fDef.Name, x.Name)
			}
			if m, mDef, isMethod := c.findMethod(cls, x.Name); isMethod {
				if m.Static {
					return "", fmt.Errorf("静的メソッド %s.%s は %s.%s(...) と呼び出してください",
						mDef.Name, x.Name, cls.Name, x.Name)
				}
				return "", fmt.Errorf("インスタンスメソッド %s.%s へはインスタンス経由でアクセスしてください", mDef.Name, x.Name)
			}
			return "", fmt.Errorf("未定義の静的フィールド: %s.%s", cls.Name, x.Name)
		}
		if err := c.checkPrivateAccess(defining, f.Visibility, x.Name, ctx); err != nil {
			return "", err
		}
		if f.Type != "" {
			return normalizeType(f.Type), nil
		}
		if t, ok := c.inferred[defining.Name+"."+x.Name]; ok {
			return t, nil
		}
		return "unknown", nil
	}
	if id, ok := x.Obj.(*Ident); ok && id.Name == "this" {
		if ctx.callerClass == nil || ctx.inStatic {
			return "", fmt.Errorf("this はインスタンスメソッド内でのみ使えます")
		}
		if f, defining, found := c.findInstanceField(ctx.callerClass, x.Name); found {
			if err := c.checkPrivateAccess(defining, f.Visibility, x.Name, ctx); err != nil {
				return "", err
			}
			if f.Type != "" {
				return normalizeType(f.Type), nil
			}
			return c.fieldType(ctx.callerClass, x.Name), nil
		}
		if _, defining, found := c.findStaticField(ctx.callerClass, x.Name); found {
			return "", fmt.Errorf("静的フィールド %s.%s へは %s.%s と参照してください",
				defining.Name, x.Name, defining.Name, x.Name)
		}
		return c.fieldType(ctx.callerClass, x.Name), nil
	}
	objType, err := c.exprType(x.Obj, sc, ctx)
	if err != nil {
		return "", err
	}
	base, args := typeBaseArgs(objType)
	if cls, ok := c.classes[base]; ok {
		if f, defining, found := c.findInstanceField(cls, x.Name); found {
			if err := c.checkPrivateAccess(defining, f.Visibility, x.Name, ctx); err != nil {
				return "", err
			}
			if f.Type != "" {
				return normalizeType(f.Type), nil
			}
			return c.fieldType(cls, x.Name), nil
		}
		if _, defining, found := c.findStaticField(cls, x.Name); found {
			return "", fmt.Errorf("静的フィールド %s.%s へは %s.%s と参照してください",
				defining.Name, x.Name, defining.Name, x.Name)
		}
		if m, mDef, isMethod := c.findMethod(cls, x.Name); isMethod {
			_ = m
			return "", fmt.Errorf("メソッド %s.%s は呼び出し形で使ってください", mDef.Name, x.Name)
		}
		return c.fieldType(cls, x.Name), nil
	}
	if base == "dict" && len(args) > 1 {
		return args[1], nil
	}
	return "unknown", nil
}

// 💡 fieldType は継承チェーン上のインスタンスフィールド推定型を返す
func (c *checker) fieldType(cls *Class, name string) string {
	for _, x := range c.chain(cls) {
		c.collectFieldTypes(x)
		if t, ok := c.fieldTypes[x.Name][name]; ok && t != "" {
			return t
		}
	}
	return "unknown"
}

// 💡 methodCallType はメソッド呼び出し（静的・インスタンス・super）の検査
func (c *checker) methodCallType(x *MethodCall, sc *scope, ctx checkCtx) (string, error) {
	argTypes, err := c.argTypes(x.Args, sc, ctx)
	if err != nil {
		return "", err
	}
	// 💡 ClassName.method() は静的メソッド呼び出し
	if cls, ok := c.classRef(x.Obj, sc); ok {
		m, defining, found := c.findMethod(cls, x.Name)
		if f, fDef, isField := c.findStaticField(cls, x.Name); isField {
			// 💡 静的フィールドが保持するラムダの呼び出しを許可する
			if err := c.checkPrivateAccess(fDef, f.Visibility, x.Name, ctx); err != nil {
				return "", err
			}
			return "unknown", nil
		}
		if !found {
			return "", fmt.Errorf("未定義の静的メソッド: %s.%s", cls.Name, x.Name)
		}
		if !m.Static {
			return "", fmt.Errorf("インスタンスメソッド %s.%s へはインスタンス経由でアクセスしてください", defining.Name, x.Name)
		}
		if err := c.checkPrivateAccess(defining, m.Visibility, x.Name, ctx); err != nil {
			return "", err
		}
		return c.checkMethodArgs(cls, m, defining, x, argTypes, ctx)
	}
	isSuper := false
	if id, ok := x.Obj.(*Ident); ok && id.Name == "super" {
		if ctx.inLambda {
			return "", fmt.Errorf("super はラムダ内では使えません")
		}
		isSuper = true
	}
	cls, recvType, err := c.receiverClass(x.Obj, sc, ctx)
	if err != nil {
		return "", err
	}
	if cls == nil {
		// 💡 レシーバ型不明（辞書・unknown 等）は緩く通す
		_ = recvType
		return "unknown", nil
	}
	// 💡 宣言フィールドがある場合は、保持するラムダを優先して呼ぶ意味論にする
	if f, fDef, isField := c.findInstanceField(cls, x.Name); isField {
		if err := c.checkPrivateAccess(fDef, f.Visibility, x.Name, ctx); err != nil {
			return "", err
		}
		return "unknown", nil
	}
	m, defining, found := c.findMethod(cls, x.Name)
	if !found {
		return "", fmt.Errorf("未定義のメソッド: %s.%s", cls.Name, x.Name)
	}
	if isSuper && ctx.inStatic {
		if !m.Static {
			return "", fmt.Errorf("静的メソッド内から super.%s（インスタンスメソッド）は呼べません", x.Name)
		}
	} else if m.Static {
		return "", fmt.Errorf("静的メソッド %s.%s は %s.%s(...) と呼び出してください",
			defining.Name, x.Name, defining.Name, x.Name)
	}
	if err := c.checkPrivateAccess(defining, m.Visibility, x.Name, ctx); err != nil {
		return "", err
	}
	// 💡 レシーバの型引数（Box<int> 等）をクラス型パラメータへ束縛する
	recvBindings := map[string]string{}
	if _, recvArgs := typeBaseArgs(recvType); len(recvArgs) == len(cls.TypeParams) {
		for i, tp := range cls.TypeParams {
			recvBindings[tp] = recvArgs[i]
		}
	}
	return c.checkMethodArgsBound(cls, m, defining, x, argTypes, ctx, recvBindings)
}

func (c *checker) checkMethodArgs(cls *Class, m *Fn, defining *Class, x *MethodCall, argTypes []string, ctx checkCtx) (string, error) {
	return c.checkMethodArgsBound(cls, m, defining, x, argTypes, ctx, nil)
}

func (c *checker) checkMethodArgsBound(
	cls *Class, m *Fn, defining *Class, x *MethodCall,
	argTypes []string, ctx checkCtx, recvBindings map[string]string,
) (string, error) {
	what := defining.Name + "." + m.Name
	if err := checkArgCount(what, len(m.Params), len(x.Args)); err != nil {
		return "", err
	}
	// 💡 クラス型パラメータはレシーバ束縛で、メソッド型パラメータは型引数・実引数で検査する。
	// メソッド側注釈中のクラス型パラメータは先に置換してから照合する。
	paramTypes := make([]string, len(m.ParamTypes))
	for i, pt := range m.ParamTypes {
		paramTypes[i] = substType(pt, recvBindings)
	}
	bindings, err := c.checkCallArgs(what, m.TypeParams, x.TypeArgs, paramTypes, argTypes, ctx)
	if err != nil {
		return "", err
	}
	for i, param := range m.Params {
		if (i >= len(m.ParamTypes) || m.ParamTypes[i] == "") && i < len(argTypes) {
			c.recordParamInferred(what+"."+param, argTypes[i])
		}
	}
	for k, v := range recvBindings {
		if _, ok := bindings[k]; !ok {
			bindings[k] = v
		}
	}
	if m.ReturnType != "" {
		return substType(m.ReturnType, bindings), nil
	}
	// 💡 戻り値注釈が無ければ本体の return から単純推定する
	sc := newScope(nil)
	for i, p := range m.Params {
		typ := "unknown"
		if i < len(paramTypes) && paramTypes[i] != "" {
			typ = paramTypes[i]
		}
		sc.set(p, typ, false)
	}
	mctx := checkCtx{
		callerClass: defining, inStatic: m.Static,
		typeParams: typeParamSet(append(append([]string{}, defining.TypeParams...), m.TypeParams...)),
	}
	result := ""
	var walk func(stmts []Node)
	walk = func(stmts []Node) {
		for _, s := range stmts {
			switch n := s.(type) {
			case *Return:
				if t, err := c.exprType(n.Val, sc, mctx); err == nil {
					result = unifyElem(result, t)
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
	// 💡 自己再帰メソッドの無限推定を避ける
	key := defining.Name + "." + m.Name
	if c.returnBusy[key] {
		return "unknown", nil
	}
	c.returnBusy[key] = true
	walk(m.Body)
	delete(c.returnBusy, key)
	if result == "" {
		result = "null"
	}
	return substType(result, bindings), nil
}

// 💡 lambdaType はラムダ本体を検査する（キャプチャ変数は外側スコープで解決する）
func (c *checker) lambdaType(x *Lambda, sc *scope, ctx checkCtx) (string, error) {
	for _, pt := range x.ParamTypes {
		if err := c.checkTypeName(pt, ctx.typeParams); err != nil {
			return "", err
		}
	}
	if err := c.checkTypeName(x.ReturnType, ctx.typeParams); err != nil {
		return "", err
	}
	child := newScope(sc)
	if x.Name != "" {
		child.set(x.Name, "unknown", false)
	}
	for i, param := range x.Params {
		typ := "unknown"
		if i < len(x.ParamTypes) && x.ParamTypes[i] != "" {
			typ = normalizeType(x.ParamTypes[i])
		}
		child.set(param, typ, typ != "unknown")
	}
	lctx := ctx
	lctx.loopDepth = 0
	lctx.canReturn = true
	lctx.awaitAllowed = x.Async
	lctx.inLambda = true
	lctx.nested = true
	lctx.returnType = x.ReturnType
	lctx.fnName = "lambda"
	lctx.qualPrefix = ""
	if err := c.walkStmts(x.Body, child, lctx); err != nil {
		return "", err
	}
	return "unknown", nil
}
