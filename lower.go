// 📌 クラス lowering（辞書＋メソッドディスパッチ）と構文チェック
package main

import "fmt"

// 💡 collectClasses はトップレベルのクラス定義を集める
func collectClasses(prog *Program) []*Class {
	var out []*Class
	for _, s := range prog.Stmts {
		if c, ok := s.(*Class); ok {
			out = append(out, c)
		}
	}
	return out
}

// 💡 lowerCtx は lowering 中のクラス表（静的メンバー解決用）
type lowerCtx struct {
	classes map[string]*Class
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

// 💡 effectiveMethods は線形化順に平坦化したメソッド一覧を返す（先勝ち＝子・左の親が優先）
func effectiveMethods(c *Class, byName map[string]*Class) []*Fn {
	seen := map[string]bool{}
	var out []*Fn
	for _, cls := range classChainOf(c, byName) {
		for _, m := range cls.Methods {
			if !seen[m.Name] {
				seen[m.Name] = true
				out = append(out, m)
			}
		}
	}
	return out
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

// 💡 checkNativeClassFeatures はネイティブクラス構文で生成するターゲット向けの明示エラー。
// python/javascript/typescript/ruby/php の classStmt が static/private/多重継承を
// ネイティブ構文で出すまでは、黙って落とさずここで止めるために生成側が呼ぶ。
func checkNativeClassFeatures(prog *Program, target string) error {
	for _, c := range collectClasses(prog) {
		if len(c.ParentNames()) > 1 {
			return fmt.Errorf("%s変換では多重継承（class %s extends %v）は未対応です", target, c.Name, c.ParentNames())
		}
		if len(c.StaticFields) > 0 {
			return fmt.Errorf("%s変換では静的フィールド（class %s の static let）は未対応です", target, c.Name)
		}
		for _, m := range c.Methods {
			if m.Static {
				return fmt.Errorf("%s変換では静的メソッド（%s.%s）は未対応です", target, c.Name, m.Name)
			}
			if m.IsPrivate() {
				return fmt.Errorf("%s変換では private メソッド（%s.%s）は未対応です", target, c.Name, m.Name)
			}
		}
	}
	return nil
}

// 💡 hasStaticFields は静的フィールド宣言があるか返す（生成側のグローバル変数対応判定用）
func hasStaticFields(prog *Program) bool {
	for _, c := range collectClasses(prog) {
		if len(c.StaticFields) > 0 {
			return true
		}
	}
	return false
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
		flat := &Class{
			Name: c.Name, Parent: c.Parent, Parents: c.Parents,
			ParentTypeArgs: c.ParentTypeArgs, TypeParams: c.TypeParams,
			StaticFields: c.StaticFields, Methods: effectiveMethods(c, byName),
		}
		var init *Fn
		for _, m := range flat.Methods {
			if m.Name == "init" && !m.Static {
				init = m
			}
		}
		params := []string{}
		body := []Node{
			&Let{Name: "_this", Val: &Dict{Keys: []string{"__class"}, Vals: []Node{&Str{flat.Name}}}},
		}
		if init != nil {
			params = init.Params
			body = append(body, lowerStmtsCtx(init.Body, ctx)...)
		}
		body = append(body, &Return{&Ident{"_this"}})
		out.Stmts = append(out.Stmts, &Fn{Name: flat.Name, Params: params, Body: body})
		for _, m := range flat.Methods {
			if m.Name == "init" {
				continue
			}
			// 💡 静的メソッドも _this 付きで生成する。ClassName.m() は _this=null で呼び、
			// ディスパッチ表（生成側）が obj を渡してもそのまま通る後方互換形。
			out.Stmts = append(out.Stmts, &Fn{
				Name:       flat.Name + "_" + m.Name,
				Params:     append([]string{"_this"}, m.Params...),
				Body:       lowerStmtsCtx(m.Body, ctx),
				Async:      m.Async,
				Static:     m.Static,
				Visibility: m.Visibility,
				ParamTypes: m.ParamTypes,
				ReturnType: m.ReturnType,
				TypeParams: m.TypeParams,
			})
		}
	}
	for _, stmt := range prog.Stmts {
		if c, ok := stmt.(*Class); ok {
			// 💡 静的フィールド初期化はクラス定義の位置で let として残す（実行順を保つ）
			for _, f := range c.StaticFields {
				out.Stmts = append(out.Stmts, &Let{
					Name:   staticFieldVar(c, f.Name),
					Val:    lowerExprCtx(f.Val, ctx),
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
		return &Fn{
			Name: n.Name, Params: n.Params, Body: lowerStmtsCtx(n.Body, ctx),
			Async: n.Async, TypeParams: n.TypeParams, Static: n.Static,
			Visibility: n.Visibility, ParamTypes: n.ParamTypes, ReturnType: n.ReturnType,
		}
	case *Return:
		return &Return{lowerExprCtx(n.Val, ctx)}
	case *Throw:
		return &Throw{lowerExprCtx(n.Val, ctx)}
	case *Try:
		return &Try{lowerStmtsCtx(n.Body, ctx), n.CatchVar, lowerStmtsCtx(n.Catch, ctx)}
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
			StaticFields: c.StaticFields,
		}
		for _, m := range c.Methods {
			cp.Methods = append(cp.Methods, &Fn{
				Name: m.Name, Params: m.Params, Body: m.Body, Async: m.Async,
				TypeParams: m.TypeParams, Static: m.Static, Visibility: m.Visibility,
				ParamTypes: m.ParamTypes, ReturnType: m.ReturnType,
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
		return &Try{rewriteSuperStmts(n.Body, c, byName), n.CatchVar, rewriteSuperStmts(n.Catch, c, byName)}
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
	case *Return, *Throw:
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
		out[i] = &Class{
			Name: c.Name, Parent: c.Parent, Parents: c.Parents,
			ParentTypeArgs: c.ParentTypeArgs, TypeParams: c.TypeParams,
			StaticFields: c.StaticFields, Methods: effectiveMethods(c, byName),
		}
	}
	return out
}
