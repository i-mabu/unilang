// 📌 クラス lowering（辞書＋メソッドディスパッチ）と構文チェック
package main

import (
	"fmt"
	"strings"
)

func joinComma(parts []string) string { return strings.Join(parts, ",") }

// 💡 collectClasses はトップレベルのクラス定義を集める
func collectClasses(prog *Program) []*Class {
	var out []*Class
	byName := map[string]*Class{}
	for _, s := range prog.Stmts {
		if c, ok := s.(*Class); ok {
			if prev, dup := byName[c.Name]; dup {
				mergeClassInto(prev, c)
				continue
			}
			cp := *c
			byName[c.Name] = &cp
			out = append(out, &cp)
		}
	}
	return out
}

// 💡 mergeClassInto は同名クラス再オープン（struct+impl 等）を統合する
func mergeClassInto(dst, src *Class) {
	if len(dst.Parents) == 0 {
		dst.Parents = src.Parents
	}
	if len(dst.TypeParams) == 0 {
		dst.TypeParams = src.TypeParams
	}
	seenM := map[string]bool{}
	for _, m := range dst.Methods {
		seenM[m.Name] = true
	}
	for _, m := range src.Methods {
		if !seenM[m.Name] {
			dst.Methods = append(dst.Methods, m)
		}
	}
	seenF := map[string]bool{}
	for _, f := range dst.Fields {
		seenF[f.Name] = true
	}
	for _, f := range src.Fields {
		if !seenF[f.Name] {
			dst.Fields = append(dst.Fields, f)
		}
	}
	seenS := map[string]bool{}
	for _, f := range dst.StaticFields {
		seenS[f.Name] = true
	}
	for _, f := range src.StaticFields {
		if !seenS[f.Name] {
			dst.StaticFields = append(dst.StaticFields, f)
		}
	}
}

// 💡 lowerCtx は lowering 中のクラス表（静的メンバー解決用）。
// defining は処理中メソッド・初期化子の定義クラス（private 解決用、クラス外は nil）。
type lowerCtx struct {
	classes  map[string]*Class
	defining *Class
}

// 💡 classChainOf は多重継承の線形化（自クラス→各親を左から深さ優先、重複は初出のみ）。
// interp の classChain と同じ順序で、メソッド解決は最初に見つかった定義が勝つ。
func classChainOf(c *Class, byName map[string]*Class) []*Class {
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
			if parent, ok := byName[name]; ok {
				walk(parent)
			}
		}
	}
	walk(c)
	return out
}

// 💡 methodOrigin は平坦化したメソッドとその定義クラス
type methodOrigin struct {
	Fn       *Fn
	Defining *Class
}

// 💡 effectiveMethodsOrigin は線形化順に平坦化したメソッド一覧を定義クラス付きで返す
func effectiveMethodsOrigin(c *Class, byName map[string]*Class) []methodOrigin {
	seen := map[string]bool{}
	var out []methodOrigin
	for _, cls := range classChainOf(c, byName) {
		for _, m := range cls.Methods {
			if !seen[m.Name] {
				seen[m.Name] = true
				out = append(out, methodOrigin{m, cls})
			}
		}
	}
	return out
}

// 💡 effectiveMethods は線形化順に平坦化したメソッド一覧を返す（先勝ち＝子・左の親が優先）
func effectiveMethods(c *Class, byName map[string]*Class) []*Fn {
	var out []*Fn
	for _, mo := range effectiveMethodsOrigin(c, byName) {
		out = append(out, mo.Fn)
	}
	return out
}

// 💡 fieldOrigin は宣言フィールドとその定義クラス
type fieldOrigin struct {
	Field    *InstanceField
	Defining *Class
}

// 💡 fieldInitOrderOf はフィールド初期化順（親を左から再帰的に先に、次に自クラス）。
// interp の fieldInitOrder と同じ順序で、ダイヤモンドでも1回だけ初期化する。
func fieldInitOrderOf(c *Class, byName map[string]*Class) []fieldOrigin {
	var out []fieldOrigin
	seen := map[string]bool{}
	var walk func(x *Class)
	walk = func(x *Class) {
		if x == nil || seen[x.Name] {
			return
		}
		seen[x.Name] = true
		for _, name := range x.ParentNames() {
			walk(byName[name])
		}
		for _, f := range x.Fields {
			out = append(out, fieldOrigin{f, x})
		}
	}
	walk(c)
	return out
}

// 💡 privateMemberName は private メンバーの生成側名前（定義クラスで修飾）。
// lowering 先の辞書キー・ネイティブ生成のメンバー名の両方に使うことで、
// 同名 private を親子で宣言しても別スロット・別メソッドになる。
func privateMemberName(defining *Class, name string) string {
	return "_uni_priv_" + defining.Name + "_" + name
}

// 💡 isPrivateFieldOf は defining が private フィールド name を宣言しているか返す
func isPrivateFieldOf(defining *Class, name string) bool {
	if defining == nil {
		return false
	}
	for _, f := range defining.Fields {
		if f.Name == name && f.IsPrivate() {
			return true
		}
	}
	return false
}

// 💡 isPrivateMethodOf は defining が private インスタンスメソッド name を宣言しているか返す
func isPrivateMethodOf(defining *Class, name string) bool {
	if defining == nil {
		return false
	}
	for _, m := range defining.Methods {
		if m.Name == name && m.IsPrivate() && !m.Static {
			return true
		}
	}
	return false
}

// 💡 resolveStaticMethod は ClassName.method の定義クラスとメソッドを返す
func resolveStaticMethod(cls *Class, name string, byName map[string]*Class) (*Class, *Fn, bool) {
	for _, c := range classChainOf(cls, byName) {
		for _, m := range c.Methods {
			if m.Name == name {
				return c, m, true
			}
		}
	}
	return nil, nil, false
}

// 💡 resolveStaticField は ClassName.field の定義クラスと宣言を返す
func resolveStaticField(cls *Class, name string, byName map[string]*Class) (*Class, *StaticField, bool) {
	for _, c := range classChainOf(cls, byName) {
		for _, f := range c.StaticFields {
			if f.Name == name {
				return c, f, true
			}
		}
	}
	return nil, nil, false
}

// 💡 staticFieldVar は静的フィールドの lowering 先変数名（定義クラス側で共有）
func staticFieldVar(defining *Class, name string) string {
	return defining.Name + "_" + name
}

// 💡 classNeedsFlat はネイティブクラス生成で平坦化が必要か返す。
// 静的メンバー・private・多重継承・宣言フィールドのいずれかがあるクラスは、
// 線形化と共有・可視性を保つため継承を平坦化して生成する。
func classNeedsFlat(c *Class) bool {
	if len(c.ParentNames()) > 1 || len(c.StaticFields) > 0 || len(c.Fields) > 0 {
		return true
	}
	for _, m := range c.Methods {
		if m.Static || m.IsPrivate() {
			return true
		}
	}
	return false
}

// 💡 nativeFlatClasses は平坦化して生成するクラス集合を返す。
// 平坦化が要るクラスと継承でつながるクラス（祖先・子孫）は全て平坦化し、
// super 解決とフィールド初期化の形をそろえる。無関係な単純クラスは
// 従来どおりネイティブ継承で生成する。
func nativeFlatClasses(prog *Program) map[string]bool {
	classes := collectClasses(prog)
	byName := map[string]*Class{}
	for _, c := range classes {
		byName[c.Name] = c
	}
	flat := map[string]bool{}
	for _, c := range classes {
		if classNeedsFlat(c) {
			flat[c.Name] = true
		}
	}
	// 💡 祖先・子孫へ伝播させる（固定点まで繰り返す）
	for changed := true; changed; {
		changed = false
		for _, c := range classes {
			if flat[c.Name] {
				for _, parent := range c.ParentNames() {
					if byName[parent] != nil && !flat[parent] {
						flat[parent] = true
						changed = true
					}
				}
				continue
			}
			for _, parent := range c.ParentNames() {
				if flat[parent] {
					flat[c.Name] = true
					changed = true
					break
				}
			}
		}
	}
	return flat
}

// 💡 lowerClasses はクラスをコンストラクタ関数＋メソッド関数へ変換する。
// インスタンスは {"__class": "Point", ...} という辞書で表す。
func lowerClasses(prog *Program) *Program {
	classes := collectClasses(prog)
	if len(classes) == 0 {
		return &Program{Stmts: lowerStmts(prog.Stmts)}
	}
	out := &Program{}
	byName := map[string]*Class{}
	for _, c := range classes {
		byName[c.Name] = c
	}
	classes = rewriteSuperClasses(classes, byName)
	byName = map[string]*Class{}
	for _, c := range classes {
		byName[c.Name] = c
	}
	// 💡 継承はメソッド平坦化で lowering する（多重継承も線形化順にミックスイン）
	ctx := lowerCtx{classes: byName}
	for _, c := range classes {
		methods := effectiveMethodsOrigin(c, byName)
		var init *methodOrigin
		for i := range methods {
			if methods[i].Fn.Name == "init" && !methods[i].Fn.Static {
				init = &methods[i]
			}
		}
		params := []string{}
		var paramTypes []string
		body := []Node{
			&Let{Name: "_this", Val: &Dict{Keys: []string{"__class"}, Vals: []Node{&Str{c.Name}}}},
		}
		// 💡 宣言フィールドは継承チェーン全体分を init 本体より前に初期化する。
		// private フィールドは定義クラス修飾キーへ入れ、公開名では見えない。
		for _, fo := range fieldInitOrderOf(c, byName) {
			key := fo.Field.Name
			if fo.Field.IsPrivate() {
				key = privateMemberName(fo.Defining, fo.Field.Name)
			}
			val := fo.Field.Val
			if val == nil {
				val = &Null{}
			}
			fctx := ctx
			fctx.defining = fo.Defining
			body = append(body, &Assign{
				&Index{&Ident{"_this"}, &Str{key}},
				lowerExprCtx(val, fctx),
			})
		}
		if init != nil {
			params = init.Fn.Params
			paramTypes = init.Fn.ParamTypes
			ictx := ctx
			ictx.defining = init.Defining
			body = append(body, lowerStmtsCtx(init.Fn.Body, ictx)...)
		}
		body = append(body, &Return{&Ident{"_this"}})
		ctorReturn := c.Name
		if len(c.TypeParams) > 0 {
			ctorReturn += "<" + joinComma(c.TypeParams) + ">"
		}
		out.Stmts = append(out.Stmts, &Fn{
			Name: c.Name, Params: params, Body: body,
			TypeParams: c.TypeParams, ParamTypes: paramTypes, ReturnType: ctorReturn,
		})
		for _, mo := range methods {
			m := mo.Fn
			if m.Name == "init" {
				continue
			}
			mctx := ctx
			mctx.defining = mo.Defining
			methodParamTypes := make([]string, 0, len(m.Params)+1)
			thisType := c.Name
			if len(c.TypeParams) > 0 {
				thisType += "<" + joinComma(c.TypeParams) + ">"
			}
			methodParamTypes = append(methodParamTypes, thisType)
			for i := range m.Params {
				if i < len(m.ParamTypes) {
					methodParamTypes = append(methodParamTypes, m.ParamTypes[i])
				} else {
					methodParamTypes = append(methodParamTypes, "")
				}
			}
			methodTypeParams := append([]string{}, c.TypeParams...)
			for _, tp := range m.TypeParams {
				found := false
				for _, existing := range methodTypeParams {
					if existing == tp {
						found = true
					}
				}
				if !found {
					methodTypeParams = append(methodTypeParams, tp)
				}
			}
			out.Stmts = append(out.Stmts, &Fn{
				Name:       c.Name + "_" + m.Name,
				Params:     append([]string{"_this"}, m.Params...),
				Body:       lowerStmtsCtx(m.Body, mctx),
				Async:      m.Async,
				Static:     m.Static,
				Visibility: m.Visibility,
				ParamTypes: methodParamTypes,
				ReturnType: m.ReturnType,
				TypeParams: methodTypeParams,
			})
		}
	}
	for _, stmt := range prog.Stmts {
		if c, ok := stmt.(*Class); ok {
			// 💡 静的フィールド初期化はクラス定義の位置で let として残す（実行順を保つ）
			for _, f := range c.StaticFields {
				sctx := ctx
				sctx.defining = byName[c.Name]
				out.Stmts = append(out.Stmts, &Let{
					Name:   staticFieldVar(c, f.Name),
					Val:    lowerExprCtx(f.Val, sctx),
					Type:   f.Type,
					Global: true,
				})
			}
			continue
		}
		out.Stmts = append(out.Stmts, lowerStmtCtx(stmt, ctx))
	}
	return out
}

func lowerStmts(stmts []Node) []Node { return lowerStmtsCtx(stmts, lowerCtx{}) }

func lowerStmtsCtx(stmts []Node, ctx lowerCtx) []Node {
	out := make([]Node, len(stmts))
	for i, stmt := range stmts {
		out[i] = lowerStmtCtx(stmt, ctx)
	}
	return out
}

func lowerStmt(s Node) Node { return lowerStmtCtx(s, lowerCtx{}) }

func lowerStmtCtx(s Node, ctx lowerCtx) Node {
	switch n := s.(type) {
	case *Let:
		return &Let{Name: n.Name, Val: lowerExprCtx(n.Val, ctx), Type: n.Type, Global: n.Global}
	case *Assign:
		// 💡 ClassName.field = ... は定義クラスの静的変数への代入にする
		if m, ok := n.Target.(*Member); ok {
			if cls := ctxClassRef(m.Obj, ctx); cls != nil {
				if defining, _, found := resolveStaticField(cls, m.Name, ctx.classes); found {
					return &Assign{&Ident{staticFieldVar(defining, m.Name)}, lowerExprCtx(n.Val, ctx)}
				}
			}
		}
		return &Assign{lowerExprCtx(n.Target, ctx), lowerExprCtx(n.Val, ctx)}
	case *ExprStmt:
		return &ExprStmt{lowerExprCtx(n.Val, ctx)}
	case *If:
		return &If{lowerExprCtx(n.Cond, ctx), lowerStmtsCtx(n.Then, ctx), lowerStmtsCtx(n.Else, ctx)}
	case *While:
		return &While{lowerExprCtx(n.Cond, ctx), lowerStmtsCtx(n.Body, ctx)}
	case *For:
		return &For{n.Var, lowerExprCtx(n.Iter, ctx), lowerStmtsCtx(n.Body, ctx)}
	case *Fn:
		fnCtx := ctx
		if n.DefiningClass != "" && ctx.classes != nil {
			fnCtx.defining = ctx.classes[n.DefiningClass]
		}
		return &Fn{
			Name: n.Name, Params: n.Params, Body: lowerStmtsCtx(n.Body, fnCtx),
			Async: n.Async, TypeParams: n.TypeParams, Static: n.Static,
			Visibility: n.Visibility, ParamTypes: n.ParamTypes, ReturnType: n.ReturnType,
			DefiningClass: n.DefiningClass,
		}
	case *Return:
		return &Return{lowerExprCtx(n.Val, ctx)}
	case *Throw:
		return &Throw{lowerExprCtx(n.Val, ctx)}
	case *Try:
		return &Try{Body: lowerStmtsCtx(n.Body, ctx), CatchVar: n.CatchVar, Catch: lowerStmtsCtx(n.Catch, ctx), Finally: lowerStmtsCtx(n.Finally, ctx), HasCatch: n.HasCatch}
	case *Class:
		return n
	}
	return s
}

// 💡 ctxClassRef は式がクラス名参照ならそのクラスを返す（同名変数での上書きは lowering では判別しない）
func ctxClassRef(n Node, ctx lowerCtx) *Class {
	id, ok := n.(*Ident)
	if !ok || ctx.classes == nil {
		return nil
	}
	return ctx.classes[id.Name]
}

func lowerExpr(n Node) Node { return lowerExprCtx(n, lowerCtx{}) }

func lowerExprCtx(n Node, ctx lowerCtx) Node {
	switch x := n.(type) {
	case *Ident:
		if x.Name == "this" {
			return &Ident{"_this"}
		}
		return x
	case *Member:
		// 💡 ClassName.field は定義クラスの静的変数参照にする
		if cls := ctxClassRef(x.Obj, ctx); cls != nil {
			if defining, _, found := resolveStaticField(cls, x.Name, ctx.classes); found {
				return &Ident{staticFieldVar(defining, x.Name)}
			}
		}
		// 💡 定義クラスのメソッド内からの private フィールド参照は修飾キーへ
		if isPrivateFieldOf(ctx.defining, x.Name) {
			return &Index{lowerExprCtx(x.Obj, ctx), &Str{privateMemberName(ctx.defining, x.Name)}}
		}
		return &Index{lowerExprCtx(x.Obj, ctx), &Str{x.Name}}
	case *MethodCall:
		// 💡 ClassName.method() は定義クラスの静的関数呼び出し（_this=null）にする。
		// インスタンスメソッドをクラス経由で呼ぶ形は typecheck / interp が明示エラーにする。
		if cls := ctxClassRef(x.Obj, ctx); cls != nil {
			if defining, m, found := resolveStaticMethod(cls, x.Name, ctx.classes); found && m.Static {
				args := []Node{&Null{}}
				for _, a := range x.Args {
					args = append(args, lowerExprCtx(a, ctx))
				}
				return &Call{Name: defining.Name + "_" + x.Name, Args: args, TypeArgs: x.TypeArgs}
			}
		}
		// 💡 定義クラスのメソッド内からの private 呼び出しは定義クラス関数へ直接つなぐ
		// （子で同名 private を再宣言しても親側の定義を呼ぶ非仮想解決）。
		if isPrivateMethodOf(ctx.defining, x.Name) {
			args := []Node{lowerExprCtx(x.Obj, ctx)}
			for _, a := range x.Args {
				args = append(args, lowerExprCtx(a, ctx))
			}
			return &Call{Name: ctx.defining.Name + "_" + x.Name, Args: args, TypeArgs: x.TypeArgs}
		}
		args := []Node{lowerExprCtx(x.Obj, ctx), &Str{x.Name}}
		for _, a := range x.Args {
			args = append(args, lowerExprCtx(a, ctx))
		}
		return &Call{Name: "__callMethod", Args: args}
	case *List:
		elems := make([]Node, len(x.Elems))
		for i, e := range x.Elems {
			elems[i] = lowerExprCtx(e, ctx)
		}
		return &List{elems}
	case *Dict:
		vals := make([]Node, len(x.Vals))
		for i, v := range x.Vals {
			vals[i] = lowerExprCtx(v, ctx)
		}
		return &Dict{x.Keys, vals}
	case *Index:
		return &Index{lowerExprCtx(x.Obj, ctx), lowerExprCtx(x.Idx, ctx)}
	case *Call:
		args := make([]Node, len(x.Args))
		for i, a := range x.Args {
			args[i] = lowerExprCtx(a, ctx)
		}
		return &Call{Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
	case *Binary:
		return &Binary{x.Op, lowerExprCtx(x.L, ctx), lowerExprCtx(x.R, ctx)}
	case *Unary:
		return &Unary{x.Op, lowerExprCtx(x.V, ctx)}
	case *Await:
		return &Await{lowerExprCtx(x.Val, ctx)}
	}
	return n
}

// 💡 checkTryBody は try 本体内の return/break/continue を検出する。
// Go/Rust/C 生成では意味が変わるため明示エラーにする。
func checkTryBody(prog *Program, target string) error {
	var walkStmts func(stmts []Node, inTry bool) error
	walkStmts = func(stmts []Node, inTry bool) error {
		for _, s := range stmts {
			switch n := s.(type) {
			case *Try:
				if err := walkStmts(n.Body, true); err != nil {
					return err
				}
				if err := walkStmts(n.Catch, inTry); err != nil {
					return err
				}
				if err := walkStmts(n.Finally, inTry); err != nil {
					return err
				}
			case *If:
				if err := walkStmts(n.Then, inTry); err != nil {
					return err
				}
				if err := walkStmts(n.Else, inTry); err != nil {
					return err
				}
			case *While:
				if err := walkStmts(n.Body, inTry); err != nil {
					return err
				}
			case *For:
				if err := walkStmts(n.Body, inTry); err != nil {
					return err
				}
			case *Fn:
				if err := walkStmts(n.Body, false); err != nil {
					return err
				}
			case *Class:
				for _, m := range n.Methods {
					if err := walkStmts(m.Body, false); err != nil {
						return err
					}
				}
				for _, f := range n.Fields {
					if f.Val != nil {
						if err := walkStmts([]Node{&ExprStmt{f.Val}}, false); err != nil {
							return err
						}
					}
				}
			case *Return, *Break, *Continue:
				if inTry {
					return fmt.Errorf("%s変換では try 本体内の return/break/continue は未対応です", target)
				}
			}
		}
		return nil
	}
	return walkStmts(prog.Stmts, false)
}

// 💡 classFields は init 内の this.x 代入からフィールド名を集める
func classFields(c *Class) []string {
	var fields []string
	seen := map[string]bool{}
	var walk func(stmts []Node)
	walk = func(stmts []Node) {
		for _, s := range stmts {
			switch n := s.(type) {
			case *Assign:
				if m, ok := n.Target.(*Member); ok {
					if id, ok := m.Obj.(*Ident); ok && id.Name == "this" && !seen[m.Name] {
						seen[m.Name] = true
						fields = append(fields, m.Name)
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
	for _, m := range c.Methods {
		if m.Static {
			continue
		}
		walk(m.Body)
	}
	return fields
}

// 💡 endsWithReturn は末尾が return かを返す（到達不能コード回避）
func endsWithReturn(stmts []Node) bool {
	if len(stmts) == 0 {
		return false
	}
	_, ok := stmts[len(stmts)-1].(*Return)
	return ok
}

// 💡 rewriteSuper はクラス定義内の super 呼び出しを親クラスへの直接呼び出しへ書き換える。
// super.init は親 init 本体の展開、super.m() は Parent_m(_this, ...) になる。
func rewriteSuperClasses(classes []*Class, byName map[string]*Class) []*Class {
	// 💡 元ASTを壊さないようコピーして書き換える（複数ターゲット生成のため）
	out := make([]*Class, len(classes))
	copied := map[string]*Class{}
	for i, c := range classes {
		cp := &Class{
			Name: c.Name, Parent: c.Parent, Parents: c.Parents,
			ParentTypeArgs: c.ParentTypeArgs, TypeParams: c.TypeParams,
			StaticFields: c.StaticFields, Fields: c.Fields,
		}
		for _, m := range c.Methods {
			cp.Methods = append(cp.Methods, &Fn{
				Name: m.Name, Params: m.Params, Body: m.Body, Async: m.Async,
				TypeParams: m.TypeParams, Static: m.Static, Visibility: m.Visibility,
				ParamTypes: m.ParamTypes, ReturnType: m.ReturnType,
				DefiningClass: m.DefiningClass,
			})
		}
		out[i] = cp
		copied[c.Name] = cp
	}
	for _, c := range out {
		if len(c.ParentNames()) == 0 {
			continue
		}
		for _, m := range c.Methods {
			m.Body = rewriteSuperStmts(m.Body, c, copied)
		}
	}
	return out
}

func rewriteSuperStmts(stmts []Node, c *Class, byName map[string]*Class) []Node {
	var out []Node
	for _, s := range stmts {
		// 💡 super.init(...) 文は親 init 展開に置き換える
		if es, ok := s.(*ExprStmt); ok {
			if mc, ok := es.Val.(*MethodCall); ok && isSuper(mc.Obj) && mc.Name == "init" {
				out = append(out, expandParentInit(c, mc.Args, byName)...)
				continue
			}
		}
		out = append(out, rewriteSuperStmt(s, c, byName))
	}
	return out
}

func isSuper(n Node) bool {
	id, ok := n.(*Ident)
	return ok && id.Name == "super"
}

func expandParentInit(c *Class, args []Node, byName map[string]*Class) []Node {
	// 💡 super.init は第一親の init を展開する（多重継承の他親 init は自動実行しない）
	names := c.ParentNames()
	if len(names) == 0 {
		return nil
	}
	parent, ok := byName[names[0]]
	if !ok {
		return nil
	}
	// 💡 init を定義する祖先を探す
	for p := parent; p != nil; {
		for _, m := range p.Methods {
			if m.Name == "init" {
				var out []Node
				for i, param := range m.Params {
					if i < len(args) {
						// 💡 同名の識別子をそのまま渡す場合は再宣言しない
						if id, ok := args[i].(*Ident); ok && id.Name == param {
							continue
						}
						out = append(out, &Let{Name: param, Val: rewriteSuperExpr(args[i], c, byName)})
					}
				}
				// 💡 親 init 内の super.init は親の文脈で展開済みのはずだが念のため再帰する
				out = append(out, rewriteSuperStmts(m.Body, p, byName)...)
				return out
			}
		}
		pNames := p.ParentNames()
		if len(pNames) == 0 {
			return nil
		}
		next, ok := byName[pNames[0]]
		if !ok {
			return nil
		}
		p = next
	}
	return nil
}

func rewriteSuperStmt(s Node, c *Class, byName map[string]*Class) Node {
	switch n := s.(type) {
	case *Let:
		return &Let{Name: n.Name, Val: rewriteSuperExpr(n.Val, c, byName), Type: n.Type}
	case *Assign:
		return &Assign{rewriteSuperExpr(n.Target, c, byName), rewriteSuperExpr(n.Val, c, byName)}
	case *ExprStmt:
		return &ExprStmt{rewriteSuperExpr(n.Val, c, byName)}
	case *If:
		return &If{rewriteSuperExpr(n.Cond, c, byName), rewriteSuperStmts(n.Then, c, byName), rewriteSuperStmts(n.Else, c, byName)}
	case *While:
		return &While{rewriteSuperExpr(n.Cond, c, byName), rewriteSuperStmts(n.Body, c, byName)}
	case *For:
		return &For{n.Var, rewriteSuperExpr(n.Iter, c, byName), rewriteSuperStmts(n.Body, c, byName)}
	case *Return:
		return &Return{rewriteSuperExpr(n.Val, c, byName)}
	case *Throw:
		return &Throw{rewriteSuperExpr(n.Val, c, byName)}
	case *Try:
		return &Try{Body: rewriteSuperStmts(n.Body, c, byName), CatchVar: n.CatchVar, Catch: rewriteSuperStmts(n.Catch, c, byName), Finally: rewriteSuperStmts(n.Finally, c, byName), HasCatch: n.HasCatch}
	}
	return s
}

func rewriteSuperExpr(n Node, c *Class, byName map[string]*Class) Node {
	switch x := n.(type) {
	case *MethodCall:
		args := make([]Node, len(x.Args))
		for i, a := range x.Args {
			args[i] = rewriteSuperExpr(a, c, byName)
		}
		if isSuper(x.Obj) {
			parentName := ""
			if names := c.ParentNames(); len(names) > 0 {
				parentName = names[0]
			}
			return &Call{Name: parentName + "_" + x.Name, Args: append([]Node{&Ident{"this"}}, args...), TypeArgs: x.TypeArgs}
		}
		return &MethodCall{Obj: rewriteSuperExpr(x.Obj, c, byName), Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
	case *Member:
		return &Member{rewriteSuperExpr(x.Obj, c, byName), x.Name}
	case *Index:
		return &Index{rewriteSuperExpr(x.Obj, c, byName), rewriteSuperExpr(x.Idx, c, byName)}
	case *Call:
		args := make([]Node, len(x.Args))
		for i, a := range x.Args {
			args[i] = rewriteSuperExpr(a, c, byName)
		}
		return &Call{Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
	case *Binary:
		return &Binary{x.Op, rewriteSuperExpr(x.L, c, byName), rewriteSuperExpr(x.R, c, byName)}
	case *Unary:
		return &Unary{x.Op, rewriteSuperExpr(x.V, c, byName)}
	case *Await:
		return &Await{rewriteSuperExpr(x.Val, c, byName)}
	case *List:
		elems := make([]Node, len(x.Elems))
		for i, e := range x.Elems {
			elems[i] = rewriteSuperExpr(e, c, byName)
		}
		return &List{elems}
	case *Dict:
		vals := make([]Node, len(x.Vals))
		for i, v := range x.Vals {
			vals[i] = rewriteSuperExpr(v, c, byName)
		}
		return &Dict{x.Keys, vals}
	}
	return n
}

// 💡 hasAsync はプログラムに async/await があるか返す
func hasAsync(prog *Program) bool {
	found := false
	var walkExpr func(n Node)
	var walkStmts func(stmts []Node)
	walkExpr = func(n Node) {
		switch x := n.(type) {
		case *Await:
			found = true
			walkExpr(x.Val)
		case *Lambda:
			if x.Async {
				found = true
			}
			walkStmts(x.Body)
		case *CallExpr:
			walkExpr(x.Fn)
			for _, a := range x.Args {
				walkExpr(a)
			}
		case *Binary:
			walkExpr(x.L)
			walkExpr(x.R)
		case *Unary:
			walkExpr(x.V)
		case *Index:
			walkExpr(x.Obj)
			walkExpr(x.Idx)
		case *Member:
			walkExpr(x.Obj)
		case *MethodCall:
			walkExpr(x.Obj)
			for _, a := range x.Args {
				walkExpr(a)
			}
		case *Call:
			for _, a := range x.Args {
				walkExpr(a)
			}
		case *List:
			for _, e := range x.Elems {
				walkExpr(e)
			}
		case *Dict:
			for _, v := range x.Vals {
				walkExpr(v)
			}
		}
	}
	walkStmts = func(stmts []Node) {
		for _, s := range stmts {
			switch n := s.(type) {
			case *Fn:
				if n.Async {
					found = true
				}
				walkStmts(n.Body)
			case *Class:
				for _, m := range n.Methods {
					if m.Async {
						found = true
					}
					walkStmts(m.Body)
				}
				for _, f := range n.Fields {
					if f.Val != nil {
						walkExpr(f.Val)
					}
				}
				for _, f := range n.StaticFields {
					walkExpr(f.Val)
				}
			case *Let:
				walkExpr(n.Val)
			case *Assign:
				walkExpr(n.Target)
				walkExpr(n.Val)
			case *ExprStmt:
				walkExpr(n.Val)
			case *If:
				walkExpr(n.Cond)
				walkStmts(n.Then)
				walkStmts(n.Else)
			case *While:
				walkExpr(n.Cond)
				walkStmts(n.Body)
			case *For:
				walkExpr(n.Iter)
				walkStmts(n.Body)
			case *Return:
				walkExpr(n.Val)
			case *Throw:
				walkExpr(n.Val)
			case *Try:
				walkStmts(n.Body)
				walkStmts(n.Catch)
				walkStmts(n.Finally)
			}
		}
	}
	walkStmts(prog.Stmts)
	return found
}

// 💡 endsWithExit は末尾が return/throw（または両分岐とも）で終わるか返す。
// async 本体の末尾に到達不能な戻り値を足さないために使う。
func endsWithExit(stmts []Node) bool {
	if len(stmts) == 0 {
		return false
	}
	switch n := stmts[len(stmts)-1].(type) {
	case *Return, *Throw, *Break, *Continue:
		return true
	case *If:
		return len(n.Else) > 0 && endsWithExit(n.Then) && endsWithExit(n.Else)
	}
	return false
}

// 💡 asyncImplName は async 関数の本体（遅延実行される実体）の名前を返す。
// async 呼び出しはタスクを返すだけにし、本体は await 時まで実行しない。
func asyncImplName(name string) string {
	return name + "__uni_impl"
}

// 💡 checkAsyncInit は async な init を明示エラーにする。
// コンストラクタはインスタンスを返すため、タスクを返して遅延実行する
// 意味論と統一できない。
func checkAsyncInit(prog *Program, target string) error {
	for _, s := range prog.Stmts {
		c, ok := s.(*Class)
		if !ok {
			continue
		}
		for _, m := range c.Methods {
			if m.Async && m.Name == "init" {
				return fmt.Errorf("%s変換では async な init は未対応です", target)
			}
		}
	}
	return nil
}

// 💡 effectiveClasses は継承を平坦化したクラス一覧を返す（ディスパッチ生成用）。
// 多重継承・静的メソッドも線形化順に含む。静的メソッドも _this 付き関数のため
// ディスパッチ表に載せても呼び出し形は壊れない（クラス経由呼び出しは直接呼ぶ）。
func effectiveClasses(prog *Program) []*Class {
	classes := collectClasses(prog)
	byName := map[string]*Class{}
	for _, c := range classes {
		byName[c.Name] = c
	}
	classes = rewriteSuperClasses(classes, byName)
	byName = map[string]*Class{}
	for _, c := range classes {
		byName[c.Name] = c
	}
	out := make([]*Class, len(classes))
	for i, c := range classes {
		// 💡 ディスパッチ表には private メソッドを載せない（クラス外呼び出しを
		// 未定義メソッドとして失敗させる。private 呼び出しは直接呼び出しへ
		// lowering 済みのため表は不要）。
		var methods []*Fn
		for _, m := range effectiveMethods(c, byName) {
			if !m.IsPrivate() {
				methods = append(methods, m)
			}
		}
		out[i] = &Class{
			Name: c.Name, Parent: c.Parent, Parents: c.Parents,
			ParentTypeArgs: c.ParentTypeArgs, TypeParams: c.TypeParams,
			StaticFields: c.StaticFields, Fields: c.Fields, Methods: methods,
		}
	}
	return out
}

// 💡 markCapturedGlobals は関数・メソッド・フィールド初期化子から参照される
// トップレベル変数を Global にする。lowering 系ターゲットではトップレベル
// 文が main 内ローカルになるため、そのままでは関数から参照できない
// （静的フィールドと同じグローバル宣言＋定義位置代入へ寄せる）。
// ネイティブ系（Python/JS/TS）はトップレベルスコープで参照できるため対象外。
func markCapturedGlobals(prog *Program, target string) {
	switch target {
	case "go", "rust", "java", "csharp", "kotlin", "swift", "c", "cpp":
	case "ruby":
		renameRubyGlobals(prog)
		return
	default:
		return
	}
	refs := map[string]bool{}
	var walk func(n Node)
	var walkAll func(stmts []Node)
	walkAll = func(stmts []Node) {
		for _, s := range stmts {
			walk(s)
		}
	}
	walk = func(n Node) {
		switch x := n.(type) {
		case *Ident:
			refs[x.Name] = true
		case *Let:
			walk(x.Val)
		case *Assign:
			walk(x.Target)
			walk(x.Val)
		case *ExprStmt:
			walk(x.Val)
		case *If:
			walk(x.Cond)
			walkAll(x.Then)
			walkAll(x.Else)
		case *While:
			walk(x.Cond)
			walkAll(x.Body)
		case *For:
			walk(x.Iter)
			walkAll(x.Body)
		case *Fn:
			walkAll(x.Body)
		case *Class:
			for _, f := range x.Fields {
				if f.Val != nil {
					walk(f.Val)
				}
			}
			for _, m := range x.Methods {
				walkAll(m.Body)
			}
		case *Return:
			walk(x.Val)
		case *Throw:
			walk(x.Val)
		case *Try:
			walkAll(x.Body)
			walkAll(x.Catch)
			walkAll(x.Finally)
		case *List:
			for _, e := range x.Elems {
				walk(e)
			}
		case *Dict:
			for _, v := range x.Vals {
				walk(v)
			}
		case *Index:
			walk(x.Obj)
			walk(x.Idx)
		case *Call:
			for _, a := range x.Args {
				walk(a)
			}
		case *Binary:
			walk(x.L)
			walk(x.R)
		case *Member:
			walk(x.Obj)
		case *MethodCall:
			walk(x.Obj)
			for _, a := range x.Args {
				walk(a)
			}
		case *Await:
			walk(x.Val)
		case *Unary:
			walk(x.V)
		}
	}
	for _, s := range prog.Stmts {
		switch s.(type) {
		case *Fn, *Class:
			walk(s)
		}
	}
	for _, s := range prog.Stmts {
		if l, ok := s.(*Let); ok && refs[l.Name] {
			l.Global = true
		}
	}
}

// 💡 capturedTopVars は関数・メソッド・フィールド初期化子から参照される
// トップレベル let 変数名を定義順に返す（PHP の global 宣言用）
func capturedTopVars(prog *Program) []string {
	refs := map[string]bool{}
	var walk func(n Node)
	var walkAll func(stmts []Node)
	walkAll = func(stmts []Node) {
		for _, s := range stmts {
			walk(s)
		}
	}
	walk = func(n Node) {
		switch x := n.(type) {
		case *Ident:
			refs[x.Name] = true
		case *Let:
			walk(x.Val)
		case *Assign:
			walk(x.Target)
			walk(x.Val)
		case *ExprStmt:
			walk(x.Val)
		case *If:
			walk(x.Cond)
			walkAll(x.Then)
			walkAll(x.Else)
		case *While:
			walk(x.Cond)
			walkAll(x.Body)
		case *For:
			walk(x.Iter)
			walkAll(x.Body)
		case *Fn:
			walkAll(x.Body)
		case *Class:
			for _, f := range x.Fields {
				if f.Val != nil {
					walk(f.Val)
				}
			}
			for _, m := range x.Methods {
				walkAll(m.Body)
			}
		case *Return:
			walk(x.Val)
		case *Throw:
			walk(x.Val)
		case *Try:
			walkAll(x.Body)
			walkAll(x.Catch)
			walkAll(x.Finally)
		case *List:
			for _, e := range x.Elems {
				walk(e)
			}
		case *Dict:
			for _, v := range x.Vals {
				walk(v)
			}
		case *Index:
			walk(x.Obj)
			walk(x.Idx)
		case *Call:
			for _, a := range x.Args {
				walk(a)
			}
		case *Binary:
			walk(x.L)
			walk(x.R)
		case *Member:
			walk(x.Obj)
		case *MethodCall:
			walk(x.Obj)
			for _, a := range x.Args {
				walk(a)
			}
		case *Await:
			walk(x.Val)
		case *Unary:
			walk(x.V)
		}
	}
	for _, s := range prog.Stmts {
		switch s.(type) {
		case *Fn, *Class:
			walk(s)
		}
	}
	var out []string
	for _, s := range prog.Stmts {
		if l, ok := s.(*Let); ok && refs[l.Name] {
			out = append(out, l.Name)
		}
	}
	return out
}

// 💡 renameRubyGlobals は Ruby で def の外のトップレベル変数を参照できるよう
// 捕捉変数を $name（グローバル変数）へ改名する。同名の引数・ローカルが
// ある関数内では改名しない。
func renameRubyGlobals(prog *Program) {
	captured := map[string]bool{}
	for _, name := range capturedTopVars(prog) {
		captured[name] = true
	}
	if len(captured) == 0 {
		return
	}
	// 💡 boundNames は関数内で束縛される名前（引数・let・for・catch）
	boundNames := func(params []string, body []Node) map[string]bool {
		bound := map[string]bool{}
		for _, p := range params {
			bound[p] = true
		}
		var walk func(n Node)
		var walkAll func(stmts []Node)
		walkAll = func(stmts []Node) {
			for _, s := range stmts {
				walk(s)
			}
		}
		walk = func(n Node) {
			switch x := n.(type) {
			case *Let:
				bound[x.Name] = true
				walk(x.Val)
			case *Assign:
				walk(x.Target)
				walk(x.Val)
			case *ExprStmt:
				walk(x.Val)
			case *If:
				walk(x.Cond)
				walkAll(x.Then)
				walkAll(x.Else)
			case *While:
				walk(x.Cond)
				walkAll(x.Body)
			case *For:
				bound[x.Var] = true
				walk(x.Iter)
				walkAll(x.Body)
			case *Return:
				walk(x.Val)
			case *Throw:
				walk(x.Val)
			case *Try:
				if x.CatchVar != "" {
					bound[x.CatchVar] = true
				}
				walkAll(x.Body)
				walkAll(x.Catch)
				walkAll(x.Finally)
			case *List:
				for _, e := range x.Elems {
					walk(e)
				}
			case *Dict:
				for _, v := range x.Vals {
					walk(v)
				}
			case *Index:
				walk(x.Obj)
				walk(x.Idx)
			case *Call:
				for _, a := range x.Args {
					walk(a)
				}
			case *Binary:
				walk(x.L)
				walk(x.R)
			case *Member:
				walk(x.Obj)
			case *MethodCall:
				walk(x.Obj)
				for _, a := range x.Args {
					walk(a)
				}
			case *Await:
				walk(x.Val)
			case *Unary:
				walk(x.V)
			}
		}
		walkAll(body)
		return bound
	}
	var rename func(n Node, bound map[string]bool)
	var renameAll func(stmts []Node, bound map[string]bool)
	renameAll = func(stmts []Node, bound map[string]bool) {
		for _, s := range stmts {
			rename(s, bound)
		}
	}
	rename = func(n Node, bound map[string]bool) {
		switch x := n.(type) {
		case *Ident:
			if captured[x.Name] && !bound[x.Name] {
				x.Name = "$" + x.Name
			}
		case *Let:
			rename(x.Val, bound)
			if captured[x.Name] && !bound[x.Name] {
				x.Name = "$" + x.Name
			}
		case *Assign:
			rename(x.Target, bound)
			rename(x.Val, bound)
		case *ExprStmt:
			rename(x.Val, bound)
		case *If:
			rename(x.Cond, bound)
			renameAll(x.Then, bound)
			renameAll(x.Else, bound)
		case *While:
			rename(x.Cond, bound)
			renameAll(x.Body, bound)
		case *For:
			rename(x.Iter, bound)
			renameAll(x.Body, bound)
		case *Fn:
			inner := boundNames(x.Params, x.Body)
			for k := range bound {
				inner[k] = true
			}
			renameAll(x.Body, inner)
		case *Class:
			for _, f := range x.Fields {
				if f.Val != nil {
					rename(f.Val, map[string]bool{})
				}
			}
			for _, f := range x.StaticFields {
				if f.Val != nil {
					rename(f.Val, map[string]bool{})
				}
			}
			for _, m := range x.Methods {
				renameAll(m.Body, boundNames(m.Params, m.Body))
			}
		case *Return:
			rename(x.Val, bound)
		case *Throw:
			rename(x.Val, bound)
		case *Try:
			renameAll(x.Body, bound)
			renameAll(x.Catch, bound)
			renameAll(x.Finally, bound)
		case *List:
			for _, e := range x.Elems {
				rename(e, bound)
			}
		case *Dict:
			for _, v := range x.Vals {
				rename(v, bound)
			}
		case *Index:
			rename(x.Obj, bound)
			rename(x.Idx, bound)
		case *Call:
			for _, a := range x.Args {
				rename(a, bound)
			}
		case *Binary:
			rename(x.L, bound)
			rename(x.R, bound)
		case *Member:
			rename(x.Obj, bound)
		case *MethodCall:
			rename(x.Obj, bound)
			for _, a := range x.Args {
				rename(a, bound)
			}
		case *Await:
			rename(x.Val, bound)
		case *Unary:
			rename(x.V, bound)
		}
	}
	renameAll(prog.Stmts, map[string]bool{})
}
