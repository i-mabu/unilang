// 📌 ラムダ・クロージャと try/finally の共通 lowering
package main

import "fmt"

// 💡 クロージャ意味論（全13ターゲット＋インタプリタで統一）:
//   - ラムダは一般の式値。引数・戻り値・リスト/辞書要素・代入・即時呼び出し可。
//   - キャプチャは参照共有。キャプチャされる変数は箱（{"__uni_box": 値}）へ
//     lowering され、作成後の外側の代入もラムダ内の代入も互いに見える。
//   - for 変数は反復ごとに新しい束縛をキャプチャする。
//   - ラムダ本体はトップレベル関数へ lifting し、値は
//     {"__uni_lambda": id, "__uni_env": {キャプチャ名: 箱}} という辞書で表す。
//     呼び出しは uniCallValue が id で振り分ける。名前付き関数・クラス名も
//     同じ形の値として使える。
//   - switch arm 内の break/continue は外側ループへ抜ける（parser 参照）。
//
// 💡 try/finally 意味論（全ターゲットで統一）:
//   finally がある try、または本体/catch から return/break/continue が
//   跨ぐ try は、状態辞書＋番兵例外への lowering で finally の実行と
//   フローの再開を保証する（C/C++/Rust/Go 含む）。finally 内の
//   return/break/continue/throw は元のフローを上書きする。

const (
	lambdaKey    = "__uni_lambda"
	envKey       = "__uni_env"
	boxKey       = "__uni_box"
	flowKey      = "__uni_flow"
	retKey       = "__uni_ret"
	throwKey     = "__uni_throw"
	flowSentinel = "__uni_flow_sentinel__"
)

// 💡 lambdaEntry は uniCallValue の振り分け先1件
type lambdaEntry struct {
	id         string
	fnName     string
	params     []string
	kind       string // lambda / fn / class
	async      bool
	typeParams []string
	paramTypes []string
	returnType string
}

// 💡 lambdaInfo は生成側が uniCallValue / uniCallMember を出すための情報
type lambdaInfo struct {
	callName     string
	memberName   string
	displayName  string
	lenName      string
	typedName    string
	substName    string
	entries      []lambdaEntry
	needed       bool
	memberNeeded bool
	boxedTop     []string
	tempNames    []string
}

// 💡 tBinding は変換時の変数束縛
type tBinding struct {
	name      string
	kind      string // let / param / for / catch / nestedfn / fn / class / self
	boxed     bool
	global    bool
	top       bool
	scope     *tScope
	declClass string // 💡 let p = Point(...) のような既知のクラス型
	// 💡 redecl は同じブロックでの再宣言（生成側の再宣言エラーを避け代入にする）
	redecl   bool
	declPath string
	prevTop  *tBinding
}

type tScope struct {
	parent *tScope
	vars   map[string]*tBinding
}

func newTScope(parent *tScope) *tScope {
	return &tScope{parent: parent, vars: map[string]*tBinding{}}
}

func (s *tScope) lookup(name string) *tBinding {
	for x := s; x != nil; x = x.parent {
		if b, ok := x.vars[name]; ok {
			return b
		}
	}
	return nil
}

// 💡 isDescendantOf は s が anc 自身かその子孫スコープか返す
func (s *tScope) isDescendantOf(anc *tScope) bool {
	for x := s; x != nil; x = x.parent {
		if x == anc {
			return true
		}
	}
	return false
}

type lambdaFrame struct {
	node           Node // *Lambda か *Fn（入れ子関数）
	scope          *tScope
	creationKind   string // top / fn / lambda
	creationStatic bool
}

type initFrame struct {
	binding     *tBinding
	prev        *tBinding
	lambdaDepth int
	letNode     *Let
}

type analyzer struct {
	topFns     map[string]*Fn
	topClasses map[string]*Class
	topScope   *tScope
	fnTopScope *tScope

	declBinding   map[Node]*tBinding
	paramBindings map[Node][]*tBinding
	captures      map[Node][]*tBinding
	thisCaptures  map[Node]bool
	implicit      map[*Assign]*tBinding
	selfInit      map[*Let]bool
	bodyScope     map[Node]*tScope

	lambdaStack []lambdaFrame
	initStack   []initFrame
	err         error
	pathCounter int
	// 💡 dynamicFields はメンバー代入で現れたフィールド名（出現順）
	dynamicFields []string
}

type actx struct {
	scope    *tScope
	kind     string // top / fn / lambda
	class    *Class
	inStatic bool
	path     string
}

// 💡 transformProgram はラムダ・値呼び出し・try/finally を共通形へ lowering する。
// 元ASTは変更しない。
func transformProgram(prog *Program) (*Program, *lambdaInfo, error) {
	a := &analyzer{
		topFns:        map[string]*Fn{},
		topClasses:    map[string]*Class{},
		declBinding:   map[Node]*tBinding{},
		paramBindings: map[Node][]*tBinding{},
		captures:      map[Node][]*tBinding{},
		thisCaptures:  map[Node]bool{},
		implicit:      map[*Assign]*tBinding{},
		selfInit:      map[*Let]bool{},
		bodyScope:     map[Node]*tScope{},
	}
	a.topScope = newTScope(nil)
	a.fnTopScope = newTScope(nil)
	// 💡 トップレベルの関数・クラス・let を先に集める（関数本体からは
	// 宣言位置によらずトップレベル変数を参照できる）
	var topLets []*Let
	for _, s := range prog.Stmts {
		switch n := s.(type) {
		case *Fn:
			a.topFns[n.Name] = n
			b := &tBinding{name: n.Name, kind: "fn", top: true, scope: a.topScope}
			a.topScope.vars[n.Name] = b
			a.fnTopScope.vars[n.Name] = b
		case *Class:
			a.topClasses[n.Name] = n
			b := &tBinding{name: n.Name, kind: "class", top: true, scope: a.topScope}
			a.topScope.vars[n.Name] = b
			a.fnTopScope.vars[n.Name] = b
		case *Let:
			topLets = append(topLets, n)
		}
	}
	for _, n := range topLets {
		b := &tBinding{name: n.Name, kind: "let", top: true, scope: a.topScope, prevTop: a.topScope.vars[n.Name]}
		if b.prevTop != nil && b.prevTop.kind != "let" {
			b.prevTop = nil
		}
		a.declBinding[n] = b
		a.fnTopScope.vars[n.Name] = b
		// 💡 トップレベルラムダが後続の let をキャプチャできるよう先に登録する
		a.topScope.vars[n.Name] = b
	}
	a.walkStmts(prog.Stmts, actx{scope: a.topScope, kind: "top"})
	if a.err != nil {
		return nil, nil, a.err
	}
	r := &rewriter{
		a:         a,
		usedNames: collectNames(prog),
		info:      &lambdaInfo{},
	}
	r.info.callName = r.freshName("uniCallValue")
	r.info.memberName = r.freshName("uniCallMember")
	r.info.displayName = r.freshName("uniDisplayValue")
	r.info.lenName = r.freshName("uniLenValue")
	r.info.typedName = r.freshName("uniCallValueTyped")
	r.info.substName = r.freshName("uniSubstType")
	r.hasLambda = programHasLambda(prog)
	top := &rScope{analysis: a.topScope, vars: map[string]*tBinding{}}
	for name, b := range a.topScope.vars {
		top.vars[name] = b
	}
	stmts := r.stmts(prog.Stmts, rctx{scope: top, kind: "top"})
	out := &Program{}
	out.Stmts = append(out.Stmts, r.lifted...)
	if r.info.needed || r.info.memberNeeded {
		r.info.needed = true
		// 💡 振り分け先は lifting 済みラムダ＋全トップレベル関数・クラス
		// （生成コード往復で辞書中の id がどれを指しても呼べるように）
		entries := append([]lambdaEntry{}, r.entries...)
		for _, s := range prog.Stmts {
			switch n := s.(type) {
			case *Fn:
				entries = append(entries, lambdaEntry{
					id: n.Name, fnName: n.Name, params: n.Params, kind: "fn",
					async: n.Async, typeParams: n.TypeParams, paramTypes: n.ParamTypes,
					returnType: n.ReturnType,
				})
			case *Class:
				var params, paramTypes []string
				for _, m := range n.Methods {
					if m.Name == "init" && !m.Static {
						params, paramTypes = m.Params, m.ParamTypes
					}
				}
				retType := n.Name
				if len(n.TypeParams) > 0 {
					retType += "<"
					for i, tp := range n.TypeParams {
						if i > 0 {
							retType += ","
						}
						retType += tp
					}
					retType += ">"
				}
				entries = append(entries, lambdaEntry{
					id: n.Name, fnName: n.Name, params: params, kind: "class",
					typeParams: n.TypeParams, paramTypes: paramTypes, returnType: retType,
				})
			}
		}
		// 💡 同名の関数・クラス再宣言は最後の定義を振り分け先にする
		deduped := entries[:0]
		pos := map[string]int{}
		for _, e := range entries {
			if i, dup := pos[e.id]; dup {
				deduped[i] = e
			} else {
				pos[e.id] = len(deduped)
				deduped = append(deduped, e)
			}
		}
		r.info.entries = deduped
		out.Stmts = append(out.Stmts, r.callHelper())
		if r.typedNeeded {
			out.Stmts = append(out.Stmts, r.substHelper(), r.typedCallHelper())
		}
		if r.info.memberNeeded {
			out.Stmts = append(out.Stmts, r.memberHelper(prog))
		}
		if r.displayNeeded {
			out.Stmts = append(out.Stmts, r.displayHelper())
		}
		if r.lenNeeded {
			out.Stmts = append(out.Stmts, r.lenHelper())
		}
	}
	// 💡 箱付けトップレベル変数は先に箱を作る（前方キャプチャ・静的初期化子対策）
	seenBoxed := map[string]bool{}
	for _, n := range topLets {
		b := a.declBinding[n]
		if b != nil && b.boxed && !seenBoxed[n.Name] {
			seenBoxed[n.Name] = true
			r.info.boxedTop = append(r.info.boxedTop, n.Name)
			out.Stmts = append(out.Stmts, &Let{Name: n.Name, Val: boxDict(&Null{}), Global: b.global})
		}
	}
	out.Stmts = append(out.Stmts, stmts...)
	return out, r.info, nil
}

// 💡 programHasLambda は表示・長さヘルパーの要否判定用にラムダ有無を返す
func programHasLambda(prog *Program) bool {
	found := false
	var walkStmts func(stmts []Node)
	var walkExpr func(n Node)
	walkExpr = func(n Node) {
		switch x := n.(type) {
		case *Lambda:
			found = true
			walkStmts(x.Body)
		case *CallExpr:
			found = true
			walkExpr(x.Fn)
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
		case *Index:
			walkExpr(x.Obj)
			walkExpr(x.Idx)
		case *Call:
			for _, a := range x.Args {
				walkExpr(a)
			}
		case *Binary:
			walkExpr(x.L)
			walkExpr(x.R)
		case *Unary:
			walkExpr(x.V)
		case *Await:
			walkExpr(x.Val)
		case *Member:
			walkExpr(x.Obj)
		case *MethodCall:
			walkExpr(x.Obj)
			for _, a := range x.Args {
				walkExpr(a)
			}
		}
	}
	walkStmts = func(stmts []Node) {
		for _, s := range stmts {
			switch n := s.(type) {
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
			case *Fn:
				walkStmts(n.Body)
			case *Class:
				for _, m := range n.Methods {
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

// 💡 collectNames はプログラム中の全識別子名を集める（生成名の衝突回避用）
func collectNames(prog *Program) map[string]bool {
	names := map[string]bool{}
	var walkStmts func(stmts []Node)
	var walkExpr func(n Node)
	walkExpr = func(n Node) {
		switch x := n.(type) {
		case *Ident:
			names[x.Name] = true
		case *List:
			for _, e := range x.Elems {
				walkExpr(e)
			}
		case *Dict:
			for _, v := range x.Vals {
				walkExpr(v)
			}
		case *Index:
			walkExpr(x.Obj)
			walkExpr(x.Idx)
		case *Call:
			names[x.Name] = true
			for _, arg := range x.Args {
				walkExpr(arg)
			}
		case *CallExpr:
			walkExpr(x.Fn)
			for _, arg := range x.Args {
				walkExpr(arg)
			}
		case *Binary:
			walkExpr(x.L)
			walkExpr(x.R)
		case *Unary:
			walkExpr(x.V)
		case *Await:
			walkExpr(x.Val)
		case *Member:
			walkExpr(x.Obj)
			names[x.Name] = true
		case *MethodCall:
			walkExpr(x.Obj)
			names[x.Name] = true
			for _, arg := range x.Args {
				walkExpr(arg)
			}
		case *Lambda:
			names[x.Name] = true
			for _, p := range x.Params {
				names[p] = true
			}
			walkStmts(x.Body)
		}
	}
	walkStmts = func(stmts []Node) {
		for _, s := range stmts {
			switch n := s.(type) {
			case *Let:
				names[n.Name] = true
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
				names[n.Var] = true
				walkExpr(n.Iter)
				walkStmts(n.Body)
			case *Fn:
				names[n.Name] = true
				for _, p := range n.Params {
					names[p] = true
				}
				walkStmts(n.Body)
			case *Class:
				names[n.Name] = true
				for _, m := range n.Methods {
					names[m.Name] = true
					for _, p := range m.Params {
						names[p] = true
					}
					walkStmts(m.Body)
				}
				for _, f := range n.Fields {
					names[f.Name] = true
					if f.Val != nil {
						walkExpr(f.Val)
					}
				}
				for _, f := range n.StaticFields {
					names[f.Name] = true
					walkExpr(f.Val)
				}
			case *Return:
				walkExpr(n.Val)
			case *Throw:
				walkExpr(n.Val)
			case *Try:
				walkStmts(n.Body)
				names[n.CatchVar] = true
				walkStmts(n.Catch)
				walkStmts(n.Finally)
			}
		}
	}
	walkStmts(prog.Stmts)
	delete(names, "")
	return names
}

// 📌 解析（束縛・キャプチャ・箱付け・グローバル化の判定）

func (a *analyzer) ref(b *tBinding, ctx actx) {
	if b == nil {
		return
	}
	if len(a.lambdaStack) == 0 {
		if b.top && b.kind == "let" && (ctx.kind == "fn" || ctx.inStatic) {
			b.global = true
		}
		return
	}
	for _, fr := range a.lambdaStack {
		if b.scope.isDescendantOf(fr.scope) {
			continue
		}
		found := false
		for _, c := range a.captures[fr.node] {
			if c == b {
				found = true
			}
		}
		if !found {
			a.captures[fr.node] = append(a.captures[fr.node], b)
		}
		switch b.kind {
		case "let", "param", "for", "catch", "nestedfn":
			b.boxed = true
		}
		if b.top && b.kind == "let" && (fr.creationKind == "fn" || fr.creationStatic) {
			b.global = true
		}
	}
}

func (a *analyzer) refThis() {
	for _, fr := range a.lambdaStack {
		a.thisCaptures[fr.node] = true
	}
}

// 💡 resolve は名前を束縛へ解決する（let 初期化子中の自己参照の扱いを含む）
func (a *analyzer) resolve(scope *tScope, name string) *tBinding {
	b := scope.lookup(name)
	if b == nil {
		return nil
	}
	for i := len(a.initStack) - 1; i >= 0; i-- {
		fr := a.initStack[i]
		if b == fr.binding {
			if len(a.lambdaStack) == fr.lambdaDepth {
				// 💡 初期化子中のラムダ外の自己参照は外側の同名束縛を指す
				return fr.prev
			}
			a.selfInit[fr.letNode] = true
			return b
		}
	}
	return b
}

func (a *analyzer) walkStmts(stmts []Node, ctx actx) {
	for _, s := range stmts {
		a.walkStmt(s, ctx)
	}
}

func (a *analyzer) walkStmt(s Node, ctx actx) {
	switch n := s.(type) {
	case *Let:
		b := a.declBinding[n]
		if b == nil {
			b = &tBinding{name: n.Name, kind: "let", scope: ctx.scope}
			a.declBinding[n] = b
		}
		if call, ok := n.Val.(*Call); ok {
			if _, isClass := a.topClasses[call.Name]; isClass && ctx.scope.lookup(call.Name) == nil {
				b.declClass = call.Name
			}
		}
		prev := ctx.scope.vars[n.Name]
		if prev == b {
			prev = b.prevTop
		}
		if prev != nil && prev.scope == ctx.scope && prev.declPath == ctx.path {
			b.redecl = true
		}
		b.declPath = ctx.path
		ctx.scope.vars[n.Name] = b
		a.initStack = append(a.initStack, initFrame{binding: b, prev: prev, lambdaDepth: len(a.lambdaStack), letNode: n})
		a.walkExpr(n.Val, ctx)
		a.initStack = a.initStack[:len(a.initStack)-1]
	case *Assign:
		if m, ok := n.Target.(*Member); ok {
			found := false
			for _, name := range a.dynamicFields {
				if name == m.Name {
					found = true
				}
			}
			if !found {
				a.dynamicFields = append(a.dynamicFields, m.Name)
			}
		}
		a.walkExpr(n.Val, ctx)
		switch t := n.Target.(type) {
		case *Ident:
			if t.Name == "this" || t.Name == "super" {
				return
			}
			b := a.resolve(ctx.scope, t.Name)
			if b == nil {
				b = &tBinding{name: t.Name, kind: "let", scope: ctx.scope, declPath: ctx.path}
				ctx.scope.vars[t.Name] = b
				a.implicit[n] = b
				a.declBinding[n] = b
			} else {
				a.ref(b, ctx)
			}
			if call, ok := n.Val.(*Call); ok {
				if _, isClass := a.topClasses[call.Name]; isClass {
					b.declClass = call.Name
				}
			}
		default:
			a.walkExpr(n.Target, ctx)
		}
	case *ExprStmt:
		a.walkExpr(n.Val, ctx)
	case *If:
		// 💡 変数スコープは関数スコープ（typecheck / interp と同じ）
		a.walkExpr(n.Cond, ctx)
		a.pathCounter++
		child := ctx
		child.path = fmt.Sprintf("%s/then#%d", ctx.path, a.pathCounter)
		a.walkStmts(n.Then, child)
		child.path = fmt.Sprintf("%s/else#%d", ctx.path, a.pathCounter)
		a.walkStmts(n.Else, child)
	case *While:
		a.walkExpr(n.Cond, ctx)
		a.pathCounter++
		child := ctx
		child.path = fmt.Sprintf("%s/while#%d", ctx.path, a.pathCounter)
		a.walkStmts(n.Body, child)
	case *For:
		a.walkExpr(n.Iter, ctx)
		a.pathCounter++
		child := ctx
		child.path = fmt.Sprintf("%s/for#%d", ctx.path, a.pathCounter)
		b := &tBinding{name: n.Var, kind: "for", scope: ctx.scope, declPath: child.path}
		if prev := ctx.scope.vars[n.Var]; prev != nil && prev.scope == ctx.scope && prev.declPath == child.path {
			b.redecl = true
		}
		ctx.scope.vars[n.Var] = b
		a.declBinding[n] = b
		a.bodyScope[n] = ctx.scope
		a.walkStmts(n.Body, child)
	case *Fn:
		if ctx.kind == "top" && ctx.scope == a.topScope {
			a.walkFnBody(n, actx{scope: a.fnTopScope, kind: "fn"})
			return
		}
		// 💡 入れ子関数はラムダとして扱う（キャプチャ意味論を統一する）
		b := &tBinding{name: n.Name, kind: "nestedfn", scope: ctx.scope, declPath: ctx.path}
		if prev := ctx.scope.vars[n.Name]; prev != nil && prev.scope == ctx.scope && prev.declPath == ctx.path {
			b.redecl = true
		}
		ctx.scope.vars[n.Name] = b
		a.declBinding[n] = b
		bodyScope := newTScope(ctx.scope)
		a.bodyScope[n] = bodyScope
		a.paramBindings[n] = a.makeParams(n.Params, bodyScope)
		a.lambdaStack = append(a.lambdaStack, lambdaFrame{node: n, scope: bodyScope, creationKind: ctx.kind, creationStatic: ctx.inStatic})
		child := ctx
		child.scope = bodyScope
		child.kind = "lambda"
		child.path = ""
		a.walkStmts(n.Body, child)
		a.lambdaStack = a.lambdaStack[:len(a.lambdaStack)-1]
	case *Class:
		if ctx.kind != "top" || ctx.scope != a.topScope {
			if a.err == nil {
				a.err = fmt.Errorf("class はトップレベルでのみ宣言できます: %s", n.Name)
			}
			return
		}
		for _, f := range n.StaticFields {
			a.walkExpr(f.Val, actx{scope: a.topScope, kind: "top", class: n, inStatic: true})
		}
		for _, f := range n.Fields {
			if f.Val != nil {
				a.walkExpr(f.Val, actx{scope: a.fnTopScope, kind: "fn", class: n})
			}
		}
		for _, m := range n.Methods {
			a.walkFnBody(m, actx{scope: a.fnTopScope, kind: "fn", class: n, inStatic: m.Static})
		}
	case *Return:
		a.walkExpr(n.Val, ctx)
	case *Throw:
		a.walkExpr(n.Val, ctx)
	case *Try:
		a.pathCounter++
		child := ctx
		child.path = fmt.Sprintf("%s/try#%d", ctx.path, a.pathCounter)
		a.bodyScope[n] = ctx.scope
		a.walkStmts(n.Body, child)
		catchCtx := ctx
		catchCtx.path = fmt.Sprintf("%s/catch#%d", ctx.path, a.pathCounter)
		if n.CatchVar != "" {
			b := &tBinding{name: n.CatchVar, kind: "catch", scope: ctx.scope, declPath: catchCtx.path}
			ctx.scope.vars[n.CatchVar] = b
			a.declBinding[n] = b
		}
		a.walkStmts(n.Catch, catchCtx)
		finCtx := ctx
		finCtx.path = fmt.Sprintf("%s/finally#%d", ctx.path, a.pathCounter)
		a.walkStmts(n.Finally, finCtx)
	}
}

func (a *analyzer) makeParams(params []string, scope *tScope) []*tBinding {
	out := make([]*tBinding, len(params))
	for i, p := range params {
		b := &tBinding{name: p, kind: "param", scope: scope}
		scope.vars[p] = b
		out[i] = b
	}
	return out
}

func (a *analyzer) walkFnBody(fn *Fn, ctx actx) {
	bodyScope := newTScope(ctx.scope)
	a.bodyScope[fn] = bodyScope
	a.paramBindings[fn] = a.makeParams(fn.Params, bodyScope)
	child := ctx
	child.scope = bodyScope
	child.path = ""
	a.walkStmts(fn.Body, child)
}

func (a *analyzer) walkExpr(n Node, ctx actx) {
	switch x := n.(type) {
	case *Ident:
		switch x.Name {
		case "this":
			a.refThis()
			return
		case "super":
			return
		}
		b := a.resolve(ctx.scope, x.Name)
		if b != nil && b.kind != "fn" && b.kind != "class" {
			a.ref(b, ctx)
		}
	case *List:
		for _, e := range x.Elems {
			a.walkExpr(e, ctx)
		}
	case *Dict:
		for _, v := range x.Vals {
			a.walkExpr(v, ctx)
		}
	case *Index:
		a.walkExpr(x.Obj, ctx)
		a.walkExpr(x.Idx, ctx)
	case *Call:
		b := a.resolve(ctx.scope, x.Name)
		if b != nil && b.kind != "fn" && b.kind != "class" {
			a.ref(b, ctx)
		}
		for _, arg := range x.Args {
			a.walkExpr(arg, ctx)
		}
	case *CallExpr:
		a.walkExpr(x.Fn, ctx)
		for _, arg := range x.Args {
			a.walkExpr(arg, ctx)
		}
	case *Binary:
		a.walkExpr(x.L, ctx)
		a.walkExpr(x.R, ctx)
	case *Unary:
		a.walkExpr(x.V, ctx)
	case *Await:
		a.walkExpr(x.Val, ctx)
	case *Member:
		a.walkExpr(x.Obj, ctx)
	case *MethodCall:
		a.walkExpr(x.Obj, ctx)
		for _, arg := range x.Args {
			a.walkExpr(arg, ctx)
		}
	case *Lambda:
		bodyScope := newTScope(ctx.scope)
		a.bodyScope[x] = bodyScope
		if x.Name != "" {
			bodyScope.vars[x.Name] = &tBinding{name: x.Name, kind: "self", scope: bodyScope}
		}
		a.paramBindings[x] = a.makeParams(x.Params, bodyScope)
		a.lambdaStack = append(a.lambdaStack, lambdaFrame{node: x, scope: bodyScope, creationKind: ctx.kind, creationStatic: ctx.inStatic})
		child := ctx
		child.scope = bodyScope
		child.kind = "lambda"
		child.path = ""
		a.walkStmts(x.Body, child)
		a.lambdaStack = a.lambdaStack[:len(a.lambdaStack)-1]
	}
}

// 📌 書き換え

type rScope struct {
	analysis *tScope
	parent   *rScope
	vars     map[string]*tBinding
}

func (s *rScope) lookup(name string) *tBinding {
	for x := s; x != nil; x = x.parent {
		if b, ok := x.vars[name]; ok {
			return b
		}
	}
	return nil
}

func (s *rScope) child(analysis *tScope) *rScope {
	return &rScope{analysis: analysis, parent: s, vars: map[string]*tBinding{}}
}

type rctx struct {
	scope    *rScope
	kind     string // top / fn / lambda
	class    *Class
	inStatic bool
	// 💡 lambda は書き換え中の最内ラムダ（本体の中だけ非 nil）
	lambda      Node
	lambdaScope *tScope
	lambdaID    string
	envName     string
	// 💡 initBinding は let 初期化子中の自己参照解決用
	initBinding *tBinding
	initPrev    *tBinding
	initLambda  Node
}

type rewriter struct {
	a             *analyzer
	usedNames     map[string]bool
	info          *lambdaInfo
	lifted        []Node
	entries       []lambdaEntry
	counter       int
	hasLambda     bool
	displayNeeded bool
	lenNeeded     bool
	typedNeeded   bool
	memberNames   []string
}

func (r *rewriter) freshName(base string) string {
	if !r.usedNames[base] {
		r.usedNames[base] = true
		return base
	}
	for i := 1; ; i++ {
		name := fmt.Sprintf("%s%d", base, i)
		if !r.usedNames[name] {
			r.usedNames[name] = true
			return name
		}
	}
}

func (r *rewriter) freshTemp(base string) string {
	for {
		r.counter++
		name := fmt.Sprintf("%s%d", base, r.counter)
		if !r.usedNames[name] {
			r.usedNames[name] = true
			r.info.tempNames = append(r.info.tempNames, name)
			return name
		}
	}
}

func boxDict(val Node) Node {
	return &Dict{Keys: []string{boxKey}, Vals: []Node{val}}
}

func boxIndex(obj Node) Node {
	return &Index{Obj: obj, Idx: &Str{boxKey}}
}

// 💡 resolve は書き換え時の名前解決（let 初期化子の自己参照を含む）
func (r *rewriter) resolve(ctx rctx, name string) *tBinding {
	b := ctx.scope.lookup(name)
	if b != nil && ctx.initBinding != nil && b == ctx.initBinding && ctx.lambda == ctx.initLambda {
		return ctx.initPrev
	}
	return b
}

// 💡 captured は束縛が最内ラムダのキャプチャかどうか返す
func (r *rewriter) captured(ctx rctx, b *tBinding) bool {
	return ctx.lambda != nil && !b.scope.isDescendantOf(ctx.lambdaScope)
}

// 💡 refExpr は束縛の値参照式を作る
func (r *rewriter) refExpr(ctx rctx, b *tBinding) Node {
	if b.kind == "fn" || b.kind == "class" {
		r.info.needed = true
		return &Dict{
			Keys: []string{lambdaKey, envKey},
			Vals: []Node{&Str{b.name}, &Dict{}},
		}
	}
	if b.kind == "self" && !r.captured(ctx, b) {
		r.info.needed = true
		return &Dict{
			Keys: []string{lambdaKey, envKey},
			Vals: []Node{&Str{ctx.lambdaID}, &Ident{ctx.envName}},
		}
	}
	var base Node
	if r.captured(ctx, b) {
		base = &Index{Obj: &Ident{ctx.envName}, Idx: &Str{b.name}}
	} else {
		base = &Ident{b.name}
	}
	if b.boxed {
		return boxIndex(base)
	}
	return base
}

// 💡 boxRefExpr はキャプチャ用に箱そのものを指す式を作る
func (r *rewriter) boxRefExpr(ctx rctx, b *tBinding) Node {
	if b.kind == "self" {
		// 💡 自己参照ラムダは箱ではなく値そのものを環境へ入れる
		return r.refExpr(ctx, b)
	}
	if r.captured(ctx, b) {
		return &Index{Obj: &Ident{ctx.envName}, Idx: &Str{b.name}}
	}
	return &Ident{b.name}
}

func (r *rewriter) stmts(stmts []Node, ctx rctx) []Node {
	var out []Node
	for _, s := range stmts {
		out = append(out, r.stmt(s, ctx)...)
	}
	return out
}

// 💡 paramPrologue は箱付け引数の受け直し文と引数名列を作る
func (r *rewriter) paramPrologue(node Node, params []string) ([]string, []Node) {
	bindings := r.a.paramBindings[node]
	names := make([]string, len(params))
	var prologue []Node
	for i, p := range params {
		names[i] = p
		if i < len(bindings) && bindings[i].boxed {
			argName := r.freshName(p + "__uni_arg")
			names[i] = argName
			prologue = append(prologue, &Let{Name: p, Val: boxDict(&Ident{argName})})
		}
	}
	return names, prologue
}

// 💡 fnBodyScope は関数・メソッド本体の書き換えスコープを作る
func (r *rewriter) fnBodyScope(node Node, params []string) *rScope {
	top := &rScope{analysis: r.a.fnTopScope, vars: map[string]*tBinding{}}
	for name, b := range r.a.fnTopScope.vars {
		top.vars[name] = b
	}
	body := top.child(r.a.bodyScope[node])
	bindings := r.a.paramBindings[node]
	for i, p := range params {
		if i < len(bindings) {
			body.vars[p] = bindings[i]
		}
	}
	return body
}

func (r *rewriter) stmt(s Node, ctx rctx) []Node {
	switch n := s.(type) {
	case *Let:
		b := r.a.declBinding[n]
		initCtx := ctx
		initCtx.initBinding = b
		initCtx.initPrev = ctx.scope.lookup(n.Name)
		if initCtx.initPrev == b {
			initCtx.initPrev = b.prevTop
		}
		initCtx.initLambda = ctx.lambda
		val := r.expr(n.Val, initCtx)
		ctx.scope.vars[n.Name] = b
		// 💡 型注釈付きの箱付け変数は一時変数で初期値を検査してから箱へ入れる
		typedVal := func() ([]Node, Node) {
			if n.Type == "" {
				return nil, val
			}
			tmp := r.freshTemp("__uniVal")
			return []Node{&Let{Name: tmp, Val: val, Type: n.Type}}, &Ident{tmp}
		}
		if b.top && b.boxed {
			// 💡 箱はプログラム先頭で作成済みのため中身への代入にする
			if r.a.selfInit[n] {
				out := []Node{&Assign{Target: boxIndex(&Ident{n.Name}), Val: val}}
				if n.Type != "" {
					tmp := r.freshTemp("__uniVal")
					out = append(out, &Let{Name: tmp, Val: boxIndex(&Ident{n.Name}), Type: n.Type})
				}
				return out
			}
			pre, v := typedVal()
			return append(pre, &Assign{Target: boxIndex(&Ident{n.Name}), Val: v})
		}
		if b.redecl {
			if b.boxed {
				if r.a.selfInit[n] {
					out := []Node{
						&Assign{Target: &Ident{n.Name}, Val: boxDict(&Null{})},
						&Assign{Target: boxIndex(&Ident{n.Name}), Val: val},
					}
					if n.Type != "" {
						tmp := r.freshTemp("__uniVal")
						out = append(out, &Let{Name: tmp, Val: boxIndex(&Ident{n.Name}), Type: n.Type})
					}
					return out
				}
				pre, v := typedVal()
				return append(pre, &Assign{Target: &Ident{n.Name}, Val: boxDict(v)})
			}
			pre, v := typedVal()
			return append(pre, &Assign{Target: &Ident{n.Name}, Val: v})
		}
		if b.boxed {
			if r.a.selfInit[n] {
				out := []Node{
					&Let{Name: n.Name, Val: boxDict(&Null{}), Global: b.global},
					&Assign{Target: boxIndex(&Ident{n.Name}), Val: val},
				}
				if n.Type != "" {
					tmp := r.freshTemp("__uniVal")
					out = append(out, &Let{Name: tmp, Val: boxIndex(&Ident{n.Name}), Type: n.Type})
				}
				return out
			}
			pre, v := typedVal()
			return append(pre, &Let{Name: n.Name, Val: boxDict(v), Global: b.global})
		}
		return []Node{&Let{Name: n.Name, Val: val, Type: n.Type, Global: b.global}}
	case *Assign:
		val := r.expr(n.Val, ctx)
		if b, implicit := r.a.implicit[n]; implicit {
			ctx.scope.vars[b.name] = b
			if b.boxed {
				return []Node{&Let{Name: b.name, Val: boxDict(val)}}
			}
			return []Node{&Let{Name: b.name, Val: val}}
		}
		switch t := n.Target.(type) {
		case *Ident:
			if t.Name == "this" || t.Name == "super" {
				return []Node{&Assign{Target: &Ident{t.Name}, Val: val}}
			}
			b := r.resolve(ctx, t.Name)
			if b == nil || b.kind == "fn" || b.kind == "class" {
				return []Node{&Assign{Target: &Ident{t.Name}, Val: val}}
			}
			if b.boxed {
				var base Node
				if r.captured(ctx, b) {
					base = &Index{Obj: &Ident{ctx.envName}, Idx: &Str{b.name}}
				} else {
					base = &Ident{b.name}
				}
				return []Node{&Assign{Target: boxIndex(base), Val: val}}
			}
			return []Node{&Assign{Target: &Ident{t.Name}, Val: val}}
		case *Index:
			return []Node{&Assign{
				Target: &Index{Obj: r.expr(t.Obj, ctx), Idx: r.expr(t.Idx, ctx)},
				Val:    val,
			}}
		case *Member:
			obj := r.expr(t.Obj, ctx)
			if id, ok := t.Obj.(*Ident); ok {
				if b := r.resolve(ctx, id.Name); b != nil && (b.kind == "fn" || b.kind == "class") {
					obj = &Ident{id.Name}
				}
			}
			return []Node{&Assign{
				Target: &Member{Obj: obj, Name: t.Name},
				Val:    val,
			}}
		}
		return []Node{&Assign{Target: r.expr(n.Target, ctx), Val: val}}
	case *ExprStmt:
		return []Node{&ExprStmt{Val: r.expr(n.Val, ctx)}}
	case *If:
		return []Node{&If{
			Cond: r.expr(n.Cond, ctx),
			Then: r.stmts(n.Then, ctx),
			Else: r.stmts(n.Else, ctx),
		}}
	case *While:
		return []Node{&While{Cond: r.expr(n.Cond, ctx), Body: r.stmts(n.Body, ctx)}}
	case *For:
		iter := r.expr(n.Iter, ctx)
		b := r.a.declBinding[n]
		bodyCtx := ctx
		bodyCtx.scope.vars[n.Var] = b
		body := r.stmts(n.Body, bodyCtx)
		if b != nil && b.boxed {
			itemName := r.freshTemp("__uniItem")
			prologue := &Let{Name: n.Var, Val: boxDict(&Ident{itemName})}
			return []Node{&For{Var: itemName, Iter: iter, Body: append([]Node{prologue}, body...)}}
		}
		return []Node{&For{Var: n.Var, Iter: iter, Body: body}}
	case *Fn:
		if ctx.kind == "top" {
			names, prologue := r.paramPrologue(n, n.Params)
			bodyCtx := rctx{scope: r.fnBodyScope(n, n.Params), kind: "fn"}
			body := append(prologue, r.stmts(n.Body, bodyCtx)...)
			return []Node{&Fn{
				Name: n.Name, Params: names, Body: body, Async: n.Async,
				TypeParams: n.TypeParams, Static: n.Static, Visibility: n.Visibility,
				ParamTypes: n.ParamTypes, ReturnType: n.ReturnType,
			}}
		}
		// 💡 入れ子関数はラムダ値への束縛へ変換する
		b := r.a.declBinding[n]
		ctx.scope.vars[n.Name] = b
		lam := &Lambda{
			Params: n.Params, ParamTypes: n.ParamTypes,
			ReturnType: n.ReturnType, Body: n.Body, Async: n.Async,
		}
		// 💡 解析結果（キャプチャ・引数束縛・本体スコープ）を引き継ぐ
		r.a.captures[lam] = r.a.captures[n]
		r.a.thisCaptures[lam] = r.a.thisCaptures[n]
		r.a.paramBindings[lam] = r.a.paramBindings[n]
		r.a.bodyScope[lam] = r.a.bodyScope[n]
		val := r.lambdaExpr(lam, ctx)
		if b.boxed {
			if b.redecl {
				return []Node{
					&Assign{Target: &Ident{n.Name}, Val: boxDict(&Null{})},
					&Assign{Target: boxIndex(&Ident{n.Name}), Val: val},
				}
			}
			return []Node{
				&Let{Name: n.Name, Val: boxDict(&Null{})},
				&Assign{Target: boxIndex(&Ident{n.Name}), Val: val},
			}
		}
		if b.redecl {
			return []Node{&Assign{Target: &Ident{n.Name}, Val: val}}
		}
		return []Node{&Let{Name: n.Name, Val: val}}
	case *Class:
		out := &Class{
			Name: n.Name, Parent: n.Parent, Parents: n.Parents,
			ParentTypeArgs: n.ParentTypeArgs, TypeParams: n.TypeParams,
		}
		for _, f := range n.StaticFields {
			val := r.expr(f.Val, rctx{scope: ctx.scope, kind: "top", class: n, inStatic: true})
			out.StaticFields = append(out.StaticFields, &StaticField{
				Name: f.Name, Val: val, Visibility: f.Visibility, Type: f.Type,
			})
		}
		for _, f := range n.Fields {
			nf := &InstanceField{Name: f.Name, Visibility: f.Visibility, Type: f.Type}
			if f.Val != nil {
				top := &rScope{analysis: r.a.fnTopScope, vars: map[string]*tBinding{}}
				for name, b := range r.a.fnTopScope.vars {
					top.vars[name] = b
				}
				nf.Val = r.expr(f.Val, rctx{scope: top, kind: "fn", class: n})
			}
			out.Fields = append(out.Fields, nf)
		}
		for _, m := range n.Methods {
			names, prologue := r.paramPrologue(m, m.Params)
			bodyCtx := rctx{scope: r.fnBodyScope(m, m.Params), kind: "fn", class: n, inStatic: m.Static}
			body := append(prologue, r.stmts(m.Body, bodyCtx)...)
			out.Methods = append(out.Methods, &Fn{
				Name: m.Name, Params: names, Body: body, Async: m.Async,
				TypeParams: m.TypeParams, Static: m.Static, Visibility: m.Visibility,
				ParamTypes: m.ParamTypes, ReturnType: m.ReturnType,
			})
		}
		return []Node{out}
	case *Return:
		return []Node{&Return{Val: r.expr(n.Val, ctx)}}
	case *Throw:
		return []Node{&Throw{Val: r.expr(n.Val, ctx)}}
	case *Try:
		body := r.stmts(n.Body, ctx)
		catchVar := n.CatchVar
		if b := r.a.declBinding[n]; b != nil {
			ctx.scope.vars[n.CatchVar] = b
		}
		catchBody := r.stmts(n.Catch, ctx)
		if b := r.a.declBinding[n]; b != nil && b.boxed {
			errName := r.freshTemp("__uniErr")
			prologue := &Let{Name: n.CatchVar, Val: boxDict(&Ident{errName})}
			catchBody = append([]Node{prologue}, catchBody...)
			catchVar = errName
		}
		finally := r.stmts(n.Finally, ctx)
		return r.tryExpand(body, catchVar, catchBody, n.HasCatch || n.Catch != nil, finally)
	case *Break:
		return []Node{&Break{}}
	case *Continue:
		return []Node{&Continue{}}
	}
	return []Node{s}
}

func (r *rewriter) expr(n Node, ctx rctx) Node {
	switch x := n.(type) {
	case *Ident:
		switch x.Name {
		case "this":
			if ctx.lambda != nil {
				return &Index{Obj: &Ident{ctx.envName}, Idx: &Str{"this"}}
			}
			return &Ident{"this"}
		case "super":
			return &Ident{"super"}
		}
		b := r.resolve(ctx, x.Name)
		if b == nil {
			return &Ident{x.Name}
		}
		return r.refExpr(ctx, b)
	case *List:
		elems := make([]Node, len(x.Elems))
		for i, e := range x.Elems {
			elems[i] = r.expr(e, ctx)
		}
		return &List{Elems: elems}
	case *Dict:
		vals := make([]Node, len(x.Vals))
		for i, v := range x.Vals {
			vals[i] = r.expr(v, ctx)
		}
		return &Dict{Keys: append([]string{}, x.Keys...), Vals: vals}
	case *Index:
		return &Index{Obj: r.expr(x.Obj, ctx), Idx: r.expr(x.Idx, ctx)}
	case *Binary:
		return &Binary{Op: x.Op, L: r.expr(x.L, ctx), R: r.expr(x.R, ctx)}
	case *Unary:
		return &Unary{Op: x.Op, V: r.expr(x.V, ctx)}
	case *Await:
		return &Await{Val: r.expr(x.Val, ctx)}
	case *Call:
		args := make([]Node, len(x.Args))
		for i, arg := range x.Args {
			args[i] = r.expr(arg, ctx)
		}
		b := r.resolve(ctx, x.Name)
		if b != nil && b.kind != "fn" && b.kind != "class" {
			r.info.needed = true
			if len(x.TypeArgs) > 0 {
				r.typedNeeded = true
				typeArgs := make([]Node, len(x.TypeArgs))
				for i, ta := range x.TypeArgs {
					typeArgs[i] = &Str{ta}
				}
				return &Call{Name: r.info.typedName, Args: []Node{
					r.refExpr(ctx, b), &List{Elems: args}, &List{Elems: typeArgs},
				}}
			}
			return &Call{Name: r.info.callName, Args: []Node{r.refExpr(ctx, b), &List{Elems: args}}}
		}
		if r.hasLambda && b == nil {
			switch x.Name {
			case "print":
				r.info.needed = true
				r.displayNeeded = true
				for i := range args {
					args[i] = &Call{Name: r.info.displayName, Args: []Node{args[i]}}
				}
			case "str":
				if len(args) == 1 {
					r.info.needed = true
					r.displayNeeded = true
					args[0] = &Call{Name: r.info.displayName, Args: []Node{args[0]}}
				}
			case "len":
				if len(args) == 1 {
					r.info.needed = true
					r.lenNeeded = true
					return &Call{Name: r.info.lenName, Args: args}
				}
			}
		}
		return &Call{Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
	case *CallExpr:
		args := make([]Node, len(x.Args))
		for i, arg := range x.Args {
			args[i] = r.expr(arg, ctx)
		}
		r.info.needed = true
		return &Call{Name: r.info.callName, Args: []Node{r.expr(x.Fn, ctx), &List{Elems: args}}}
	case *Member:
		if id, ok := x.Obj.(*Ident); ok {
			if b := r.resolve(ctx, id.Name); b != nil && (b.kind == "fn" || b.kind == "class") {
				return &Member{Obj: &Ident{id.Name}, Name: x.Name}
			}
		}
		return &Member{Obj: r.expr(x.Obj, ctx), Name: x.Name}
	case *MethodCall:
		args := make([]Node, len(x.Args))
		for i, arg := range x.Args {
			args[i] = r.expr(arg, ctx)
		}
		// 💡 静的フィールド保持ラムダは直接値呼び出しにする
		if id, ok := x.Obj.(*Ident); ok && (r.resolve(ctx, id.Name) == nil || r.resolve(ctx, id.Name).kind == "class") {
			if cls := r.a.topClasses[id.Name]; cls != nil {
				if _, _, found := resolveStaticField(cls, x.Name, r.a.topClasses); found {
					r.info.needed = true
					return &Call{Name: r.info.callName, Args: []Node{
						&Member{Obj: &Ident{id.Name}, Name: x.Name}, &List{Elems: args},
					}}
				}
			}
		}
		// 💡 既知レシーバの private フィールド保持ラムダは直接値呼び出しにする
		if clsName := r.receiverClassName(x, ctx); clsName != "" {
			if cls := r.a.topClasses[clsName]; cls != nil {
				for _, c := range classChainOf(cls, r.a.topClasses) {
					for _, f := range c.Fields {
						if f.Name == x.Name && f.IsPrivate() {
							r.info.needed = true
							return &Call{Name: r.info.callName, Args: []Node{
								&Member{Obj: r.expr(x.Obj, ctx), Name: x.Name}, &List{Elems: args},
							}}
						}
					}
				}
			}
		}
		if r.keepMethodCall(x, ctx) {
			obj := r.expr(x.Obj, ctx)
			if id, ok := x.Obj.(*Ident); ok {
				if b := r.resolve(ctx, id.Name); b != nil && (b.kind == "fn" || b.kind == "class") {
					obj = &Ident{id.Name}
				}
			}
			return &MethodCall{Obj: obj, Name: x.Name, Args: args, TypeArgs: x.TypeArgs}
		}
		r.info.memberNeeded = true
		foundName := false
		for _, name := range r.memberNames {
			if name == x.Name {
				foundName = true
			}
		}
		if !foundName {
			r.memberNames = append(r.memberNames, x.Name)
		}
		return &Call{
			Name: r.info.memberName,
			Args: []Node{r.expr(x.Obj, ctx), &Str{x.Name}, &List{Elems: args}},
		}
	case *Lambda:
		return r.lambdaExpr(x, ctx)
	}
	return n
}

// 💡 receiverClassName は既知レシーバのクラス名を返す（不明は ""）
func (r *rewriter) receiverClassName(x *MethodCall, ctx rctx) string {
	if id, ok := x.Obj.(*Ident); ok {
		if id.Name == "this" && ctx.class != nil {
			return ctx.class.Name
		}
		if b := r.resolve(ctx, id.Name); b != nil {
			return b.declClass
		}
		return ""
	}
	if call, ok := x.Obj.(*Call); ok {
		if _, isClass := r.a.topClasses[call.Name]; isClass {
			if b := r.resolve(ctx, call.Name); b == nil || b.kind == "class" {
				return call.Name
			}
		}
	}
	return ""
}

// 💡 keepMethodCall はメソッド呼び出しをそのまま残せるか判定する。
// 残せない形（辞書のラムダフィールド・型不明レシーバ等）は
// uniCallMember 経由にしてフィールドのラムダも呼べるようにする。
func (r *rewriter) keepMethodCall(x *MethodCall, ctx rctx) bool {
	if x.Name == "init" {
		return true
	}
	id, isIdent := x.Obj.(*Ident)
	if isIdent && id.Name == "super" {
		return true
	}
	if isIdent {
		if b := r.resolve(ctx, id.Name); b == nil || b.kind == "class" {
			if _, isClass := r.a.topClasses[id.Name]; isClass {
				return true // 💡 静的メソッド呼び出し
			}
		}
	}
	// 💡 定義クラスの private メソッドは直接解決を保つ
	if ctx.class != nil && isPrivateMethodOf(ctx.class, x.Name) {
		return true
	}
	clsName := r.receiverClassName(x, ctx)
	if clsName != "" {
		if cls := r.a.topClasses[clsName]; cls != nil {
			byName := r.a.topClasses
			foundMethod := false
			for _, mo := range effectiveMethodsOrigin(cls, byName) {
				if mo.Fn.Name == x.Name && mo.Fn.Name != "init" {
					foundMethod = true
				}
			}
			if foundMethod {
				// 💡 同名インスタンスフィールド（ラムダ保持）がある場合は
				// フィールド優先の意味論にするため uniCallMember へ回す
				for _, c := range classChainOf(cls, byName) {
					for _, f := range c.Fields {
						if f.Name == x.Name {
							return false
						}
					}
				}
				return true
			}
		}
	}
	return false
}

// 💡 lambdaExpr はラムダを lifting し、クロージャ辞書式を作る
func (r *rewriter) lambdaExpr(lam *Lambda, ctx rctx) Node {
	r.info.needed = true
	id := r.freshTemp("__uniLambda")
	envName := r.freshName("__uniEnv")
	names, prologue := r.paramPrologue(lam, lam.Params)
	bodyScope := ctx.scope.child(r.a.bodyScope[lam])
	if lam.Name != "" {
		if b := r.a.bodyScope[lam].vars[lam.Name]; b != nil {
			bodyScope.vars[lam.Name] = b
		}
	}
	bindings := r.a.paramBindings[lam]
	for i, p := range lam.Params {
		if i < len(bindings) {
			bodyScope.vars[p] = bindings[i]
		}
	}
	bodyCtx := rctx{
		scope: bodyScope, kind: "lambda", class: ctx.class, inStatic: ctx.inStatic,
		lambda: lam, lambdaScope: r.a.bodyScope[lam], lambdaID: id, envName: envName,
	}
	body := append(prologue, r.stmts(lam.Body, bodyCtx)...)
	defining := ""
	if ctx.class != nil {
		defining = ctx.class.Name
	}
	r.lifted = append(r.lifted, &Fn{
		Name:          id,
		Params:        append([]string{envName}, names...),
		Body:          body,
		Async:         lam.Async,
		ParamTypes:    append([]string{""}, lam.ParamTypes...),
		ReturnType:    lam.ReturnType,
		DefiningClass: defining,
	})
	r.entries = append(r.entries, lambdaEntry{
		id: id, fnName: id, params: lam.Params, kind: "lambda",
		async: lam.Async, paramTypes: lam.ParamTypes, returnType: lam.ReturnType,
	})
	// 💡 環境辞書（キャプチャ名 → 箱。this は値そのもの）
	env := &Dict{}
	for _, b := range r.a.captures[lam] {
		env.Keys = append(env.Keys, b.name)
		env.Vals = append(env.Vals, r.boxRefExpr(ctx, b))
	}
	if r.a.thisCaptures[lam] {
		env.Keys = append(env.Keys, "this")
		if ctx.lambda != nil {
			env.Vals = append(env.Vals, &Index{Obj: &Ident{ctx.envName}, Idx: &Str{"this"}})
		} else {
			env.Vals = append(env.Vals, &Ident{"this"})
		}
	}
	return &Dict{
		Keys: []string{lambdaKey, envKey},
		Vals: []Node{&Str{id}, env},
	}
}

// 📌 try/finally の状態辞書＋番兵例外への展開

// 💡 flowKinds は文列から跨ぐフローの種類を集める（入れ子ループ内の
// break/continue は跨がない）
func flowKinds(stmts []Node, loopDepth int, out map[string]bool) {
	for _, s := range stmts {
		switch n := s.(type) {
		case *Return:
			out["return"] = true
		case *Break:
			if loopDepth == 0 {
				out["break"] = true
			}
		case *Continue:
			if loopDepth == 0 {
				out["continue"] = true
			}
		case *If:
			flowKinds(n.Then, loopDepth, out)
			flowKinds(n.Else, loopDepth, out)
		case *While:
			flowKinds(n.Body, loopDepth+1, out)
		case *For:
			flowKinds(n.Body, loopDepth+1, out)
		case *Try:
			flowKinds(n.Body, loopDepth, out)
			flowKinds(n.Catch, loopDepth, out)
			flowKinds(n.Finally, loopDepth, out)
		}
	}
}

// 💡 rewriteFlow は跨ぐ return/break/continue を状態記録＋番兵 throw へ置換する
func rewriteFlow(stmts []Node, state string, loopDepth int) []Node {
	var out []Node
	setFlow := func(code float64) Node {
		return &Assign{
			Target: &Index{Obj: &Ident{state}, Idx: &Str{flowKey}},
			Val:    &Num{code},
		}
	}
	for _, s := range stmts {
		switch n := s.(type) {
		case *Return:
			out = append(out,
				&Assign{Target: &Index{Obj: &Ident{state}, Idx: &Str{retKey}}, Val: n.Val},
				setFlow(1),
				&Throw{Val: &Str{flowSentinel}},
			)
		case *Break:
			if loopDepth == 0 {
				out = append(out, setFlow(2), &Throw{Val: &Str{flowSentinel}})
			} else {
				out = append(out, n)
			}
		case *Continue:
			if loopDepth == 0 {
				out = append(out, setFlow(3), &Throw{Val: &Str{flowSentinel}})
			} else {
				out = append(out, n)
			}
		case *If:
			out = append(out, &If{
				Cond: n.Cond,
				Then: rewriteFlow(n.Then, state, loopDepth),
				Else: rewriteFlow(n.Else, state, loopDepth),
			})
		case *While:
			out = append(out, &While{Cond: n.Cond, Body: rewriteFlow(n.Body, state, loopDepth+1)})
		case *For:
			out = append(out, &For{Var: n.Var, Iter: n.Iter, Body: rewriteFlow(n.Body, state, loopDepth+1)})
		case *Try:
			out = append(out, &Try{
				Body:     rewriteFlow(n.Body, state, loopDepth),
				CatchVar: n.CatchVar,
				Catch:    rewriteFlow(n.Catch, state, loopDepth),
				Finally:  rewriteFlow(n.Finally, state, loopDepth),
				HasCatch: n.HasCatch,
			})
		default:
			out = append(out, s)
		}
	}
	return out
}

// 💡 tryExpand は try 文を展開する。finally も跨ぐフローも無い try は
// そのまま残す（生成コードの安定性のため）。
func (r *rewriter) tryExpand(body []Node, catchVar string, catchBody []Node, hasCatch bool, finally []Node) []Node {
	kinds := map[string]bool{}
	flowKinds(body, 0, kinds)
	flowKinds(catchBody, 0, kinds)
	if hasCatch && len(finally) == 0 && len(kinds) == 0 {
		return []Node{&Try{Body: body, CatchVar: catchVar, Catch: catchBody, HasCatch: hasCatch}}
	}
	state := r.freshTemp("__uniSt")
	catchName := r.freshTemp("__uniE")
	flowIs := func(code float64) Node {
		return &Binary{Op: "==", L: &Index{Obj: &Ident{state}, Idx: &Str{flowKey}}, R: &Num{code}}
	}
	sentinelCond := func(name string) Node {
		return &Binary{
			Op: "&&",
			L:  &Binary{Op: "==", L: &Ident{name}, R: &Str{flowSentinel}},
			R:  &Binary{Op: "!=", L: &Index{Obj: &Ident{state}, Idx: &Str{flowKey}}, R: &Num{0}},
		}
	}
	recordThrow := func(name string) []Node {
		return []Node{
			&Assign{Target: &Index{Obj: &Ident{state}, Idx: &Str{flowKey}}, Val: &Num{4}},
			&Assign{Target: &Index{Obj: &Ident{state}, Idx: &Str{throwKey}}, Val: &Ident{name}},
		}
	}
	var elseBranch []Node
	if hasCatch {
		catchName2 := r.freshTemp("__uniE")
		if catchVar != "" {
			elseBranch = append(elseBranch, &Let{Name: catchVar, Val: &Ident{catchName}})
		}
		elseBranch = append(elseBranch, &Try{
			Body:     rewriteFlow(catchBody, state, 0),
			CatchVar: catchName2,
			Catch: []Node{&If{
				Cond: sentinelCond(catchName2),
				Else: recordThrow(catchName2),
			}},
			HasCatch: true,
		})
	} else {
		elseBranch = recordThrow(catchName)
	}
	out := []Node{
		&Let{Name: state, Val: &Dict{
			Keys: []string{flowKey, retKey, throwKey},
			Vals: []Node{&Num{0}, &Null{}, &Null{}},
		}},
		&Try{
			Body:     rewriteFlow(body, state, 0),
			CatchVar: catchName,
			Catch:    []Node{&If{Cond: sentinelCond(catchName), Else: elseBranch}},
			HasCatch: true,
		},
	}
	out = append(out, finally...)
	if kinds["return"] {
		out = append(out, &If{
			Cond: flowIs(1),
			Then: []Node{&Return{Val: &Index{Obj: &Ident{state}, Idx: &Str{retKey}}}},
		})
	}
	if kinds["break"] {
		out = append(out, &If{Cond: flowIs(2), Then: []Node{&Break{}}})
	}
	if kinds["continue"] {
		out = append(out, &If{Cond: flowIs(3), Then: []Node{&Continue{}}})
	}
	out = append(out, &If{
		Cond: flowIs(4),
		Then: []Node{&Throw{Val: &Index{Obj: &Ident{state}, Idx: &Str{throwKey}}}},
	})
	return out
}

// 📌 値呼び出し・メンバー呼び出し・表示・長さヘルパー（UniLang AST で合成）

// 💡 probeLambdaID は値がラムダ辞書なら id を取り出す文列を作る
func probeLambdaID(valueName, idName, errName string) []Node {
	return probeLambdaIDDecl(valueName, idName, errName, true)
}

// 💡 probeLambdaIDDecl は id の宣言有無を指定できる版
func probeLambdaIDDecl(valueName, idName, errName string, declare bool) []Node {
	var first Node
	if declare {
		first = &Let{Name: idName, Val: &Null{}}
	} else {
		first = &Assign{Target: &Ident{idName}, Val: &Null{}}
	}
	return []Node{
		first,
		&Try{
			Body:     []Node{&Assign{Target: &Ident{idName}, Val: &Index{Obj: &Ident{valueName}, Idx: &Str{lambdaKey}}}},
			CatchVar: errName,
			Catch:    []Node{&Assign{Target: &Ident{idName}, Val: &Null{}}},
			HasCatch: true,
		},
	}
}

// 💡 knownLambdaCond は id が既知の振り分け先のどれかと一致する条件を作る
func (r *rewriter) knownLambdaCond(idName string) Node {
	var cond Node
	for _, e := range r.info.entries {
		eq := &Binary{Op: "==", L: &Ident{idName}, R: &Str{e.id}}
		if cond == nil {
			cond = eq
		} else {
			cond = &Binary{Op: "||", L: cond, R: eq}
		}
	}
	if cond == nil {
		cond = &Bool{V: false}
	}
	return cond
}

// 💡 callHelper は uniCallValue(f, args) を合成する
func (r *rewriter) callHelper() Node {
	fName := r.freshName("__uniF")
	argsName := r.freshName("__uniArgs")
	idName := r.freshName("__uniId")
	envName := r.freshName("__uniCallEnv")
	errName := r.freshName("__uniCallErr")
	body := probeLambdaID(fName, idName, errName)
	for _, e := range r.info.entries {
		callArgs := []Node{}
		if e.kind == "lambda" {
			callArgs = append(callArgs, &Ident{envName})
		}
		for i := range e.params {
			callArgs = append(callArgs, &Index{Obj: &Ident{argsName}, Idx: &Num{V: float64(i)}})
		}
		inner := []Node{
			&If{
				Cond: &Binary{Op: "!=", L: &Call{Name: "len", Args: []Node{&Ident{argsName}}}, R: &Num{V: float64(len(e.params))}},
				Then: []Node{&Throw{Val: &Binary{Op: "+", L: &Str{V: "引数の数が一致しません: "}, R: &Ident{idName}}}},
			},
		}
		if e.kind == "lambda" {
			inner = append(inner,
				&Let{Name: envName, Val: &Null{}},
				&Try{
					Body:     []Node{&Assign{Target: &Ident{envName}, Val: &Index{Obj: &Ident{fName}, Idx: &Str{envKey}}}},
					CatchVar: errName,
					Catch:    []Node{&Assign{Target: &Ident{envName}, Val: &Null{}}},
					HasCatch: true,
				},
				&If{
					Cond: &Binary{Op: "==", L: &Ident{envName}, R: &Null{}},
					Then: []Node{&Assign{Target: &Ident{envName}, Val: &Dict{}}},
				},
			)
		}
		for i := range e.params {
			if i < len(e.paramTypes) && e.paramTypes[i] != "" {
				inner = append(inner, &ExprStmt{Val: &Call{Name: "uniCheckType", Args: []Node{
					&Index{Obj: &Ident{argsName}, Idx: &Num{V: float64(i)}},
					&Str{e.paramTypes[i]}, &Str{r.allowedClassesCSV(e.paramTypes[i])},
				}}})
			}
		}
		if e.returnType != "" && !e.async {
			resultName := r.freshName("__uniCallResult")
			inner = append(inner,
				&Let{Name: resultName, Val: &Call{Name: e.fnName, Args: callArgs}},
				&ExprStmt{Val: &Call{Name: "uniCheckType", Args: []Node{
					&Ident{resultName}, &Str{e.returnType}, &Str{r.allowedClassesCSV(e.returnType)},
				}}},
				&Return{Val: &Ident{resultName}},
			)
		} else {
			inner = append(inner, &Return{Val: &Call{Name: e.fnName, Args: callArgs}})
		}
		body = append(body, &If{
			Cond: &Binary{Op: "==", L: &Ident{idName}, R: &Str{e.id}},
			Then: inner,
		})
	}
	body = append(body, &Throw{Val: &Str{V: "呼び出せない値です"}})
	return &Fn{Name: r.info.callName, Params: []string{fName, argsName}, Body: body}
}

// 💡 displayHelper はラムダ表示を "<lambda>" へ統一する
func (r *rewriter) displayHelper() Node {
	vName := r.freshName("__uniDisplayV")
	idName := r.freshName("__uniDisplayId")
	errName := r.freshName("__uniDisplayErr")
	body := probeLambdaID(vName, idName, errName)
	body = append(body,
		&If{Cond: r.knownLambdaCond(idName), Then: []Node{&Return{Val: &Str{V: "<lambda>"}}}},
		&Return{Val: &Ident{vName}},
	)
	return &Fn{Name: r.info.displayName, Params: []string{vName}, Body: body}
}

// 💡 lenHelper はラムダへの len を明示エラーにする
func (r *rewriter) lenHelper() Node {
	vName := r.freshName("__uniLenV")
	idName := r.freshName("__uniLenId")
	errName := r.freshName("__uniLenErr")
	body := probeLambdaID(vName, idName, errName)
	body = append(body,
		&If{Cond: r.knownLambdaCond(idName), Then: []Node{&Throw{Val: &Str{V: "ラムダの長さは取得できません"}}}},
		&Return{Val: &Call{Name: "len", Args: []Node{&Ident{vName}}}},
	)
	return &Fn{Name: r.info.lenName, Params: []string{vName}, Body: body}
}

// 💡 memberHelper は uniCallMember(obj, name, args) を合成する。
// フィールド保持ラムダを優先し、無ければメソッドへ振り分ける。
func (r *rewriter) memberHelper(prog *Program) Node {
	objName := r.freshName("__uniObj")
	nameName := r.freshName("__uniMemberName")
	argsName := r.freshName("__uniMemberArgs")
	vName := r.freshName("__uniMemberV")
	idName := r.freshName("__uniMemberId")
	errName := r.freshName("__uniMemberErr")
	probeDeclared := false
	probe := func(value Node) []Node {
		out := []Node{
			&Assign{Target: &Ident{vName}, Val: &Null{}},
			&Try{
				Body:     []Node{&Assign{Target: &Ident{vName}, Val: value}},
				CatchVar: errName,
				Catch:    []Node{&Assign{Target: &Ident{vName}, Val: &Null{}}},
				HasCatch: true,
			},
		}
		out = append(out, probeLambdaIDDecl(vName, idName, errName, !probeDeclared)...)
		probeDeclared = true
		out = append(out, &If{
			Cond: r.knownLambdaCond(idName),
			Then: []Node{&Return{Val: &Call{Name: r.info.callName, Args: []Node{&Ident{vName}, &Ident{argsName}}}}},
		})
		return out
	}
	body := []Node{&Let{Name: vName, Val: &Null{}}}
	// 💡 辞書・lowering 済みインスタンスのフィールドを添字で探す
	body = append(body, probe(&Index{Obj: &Ident{objName}, Idx: &Ident{nameName}})...)
	// 💡 ネイティブインスタンスの宣言・動的フィールドを名前ごとに探す
	probeNames := []string{}
	seenProbe := map[string]bool{}
	addProbe := func(name string) {
		if seenProbe[name] {
			return
		}
		for _, used := range r.memberNames {
			if used == name {
				seenProbe[name] = true
				probeNames = append(probeNames, name)
				return
			}
		}
	}
	classes := collectClasses(prog)
	byName := map[string]*Class{}
	for _, c := range classes {
		byName[c.Name] = c
	}
	for _, c := range classes {
		for _, fo := range fieldInitOrderOf(c, byName) {
			if !fo.Field.IsPrivate() {
				addProbe(fo.Field.Name)
			}
		}
	}
	for _, name := range r.a.dynamicFields {
		addProbe(name)
	}
	for _, name := range probeNames {
		inner := probe(&Member{Obj: &Ident{objName}, Name: name})
		body = append(body, &If{
			Cond: &Binary{Op: "==", L: &Ident{nameName}, R: &Str{name}},
			Then: inner,
		})
	}
	// 💡 インスタンスメソッド振り分け（private / init は除く）
	type dispatch struct {
		name  string
		arity int
		cls   string // 💡 静的メソッドの定義クラス（インスタンスは ""）
	}
	var instanceDispatch []dispatch
	seenInstance := map[string]bool{}
	for _, c := range classes {
		for _, mo := range effectiveMethodsOrigin(c, byName) {
			m := mo.Fn
			if m.Name == "init" || m.Static || m.IsPrivate() {
				continue
			}
			key := m.Name + "/" + fmt.Sprint(len(m.Params))
			if seenInstance[key] {
				continue
			}
			seenInstance[key] = true
			instanceDispatch = append(instanceDispatch, dispatch{name: m.Name, arity: len(m.Params)})
		}
	}
	argList := func(arity int) []Node {
		args := make([]Node, arity)
		for i := range args {
			args[i] = &Index{Obj: &Ident{argsName}, Idx: &Num{V: float64(i)}}
		}
		return args
	}
	condFor := func(d dispatch) Node {
		return &Binary{
			Op: "&&",
			L:  &Binary{Op: "==", L: &Ident{nameName}, R: &Str{d.name}},
			R:  &Binary{Op: "==", L: &Call{Name: "len", Args: []Node{&Ident{argsName}}}, R: &Num{V: float64(d.arity)}},
		}
	}
	for _, d := range instanceDispatch {
		body = append(body, &If{
			Cond: condFor(d),
			Then: []Node{&Return{Val: &MethodCall{Obj: &Ident{objName}, Name: d.name, Args: argList(d.arity)}}},
		})
	}
	// 💡 静的メソッドは名前・引数数が一意な場合だけインスタンス経由でも呼ぶ
	staticCount := map[string]int{}
	var staticDispatch []dispatch
	seenStatic := map[string]bool{}
	for _, c := range classes {
		for _, mo := range effectiveMethodsOrigin(c, byName) {
			m := mo.Fn
			if m.Name == "init" || !m.Static || m.IsPrivate() {
				continue
			}
			key := m.Name + "/" + fmt.Sprint(len(m.Params))
			staticCount[key]++
			if seenStatic[key] || seenInstance[key] {
				continue
			}
			seenStatic[key] = true
			staticDispatch = append(staticDispatch, dispatch{name: m.Name, arity: len(m.Params), cls: mo.Defining.Name})
		}
	}
	for _, d := range staticDispatch {
		if staticCount[d.name+"/"+fmt.Sprint(d.arity)] != 1 {
			continue
		}
		body = append(body, &If{
			Cond: condFor(d),
			Then: []Node{&Return{Val: &MethodCall{Obj: &Ident{d.cls}, Name: d.name, Args: argList(d.arity)}}},
		})
	}
	body = append(body, &Throw{Val: &Binary{Op: "+", L: &Str{V: "未定義のメソッド: "}, R: &Ident{nameName}}})
	return &Fn{Name: r.info.memberName, Params: []string{objName, nameName, argsName}, Body: body}
}

// 💡 allowedClassesCSV はクラス型検査で許可するクラス名一覧を返す
func (r *rewriter) allowedClassesCSV(typeName string) string {
	base, _ := typeBaseArgs(normalizeType(typeName))
	if r.a.topClasses[base] == nil {
		return ""
	}
	names := []string{base}
	for _, c := range collectClasses(&Program{}) {
		_ = c
	}
	// 💡 子孫クラスを出現順に集める
	var ordered []*Class
	for _, c := range r.a.topClasses {
		ordered = append(ordered, c)
	}
	// 💡 map 走査順に依存しないよう名前順にそろえる
	for i := 0; i < len(ordered); i++ {
		for j := i + 1; j < len(ordered); j++ {
			if ordered[j].Name < ordered[i].Name {
				ordered[i], ordered[j] = ordered[j], ordered[i]
			}
		}
	}
	for _, c := range ordered {
		if c.Name == base {
			continue
		}
		for _, anc := range classChainOf(c, r.a.topClasses) {
			if anc.Name == base {
				names = append(names, c.Name)
				break
			}
		}
	}
	out := ""
	for i, name := range names {
		if i > 0 {
			out += ","
		}
		out += name
	}
	return out
}

// 💡 substHelper は型文字列中の型パラメータ名を置換する関数を合成する
func (r *rewriter) substHelper() Node {
	tName := r.freshName("__uniSubstT")
	namesName := r.freshName("__uniSubstNames")
	valuesName := r.freshName("__uniSubstValues")
	outName := r.freshName("__uniSubstOut")
	iName := r.freshName("__uniSubstI")
	jName := r.freshName("__uniSubstJ")
	kName := r.freshName("__uniSubstK")
	mName := r.freshName("__uniSubstM")
	cName := r.freshName("__uniSubstC")
	wordName := r.freshName("__uniSubstWord")
	replName := r.freshName("__uniSubstRepl")
	startName := r.freshName("__uniSubstStart")
	alpha := "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_"
	alnum := alpha + "0123456789"
	contains := func(set string, ch Node) Node {
		// 💡 文字集合への所属を等値の論理和で表す
		var cond Node
		for _, c := range set {
			eq := &Binary{Op: "==", L: ch, R: &Str{string(c)}}
			if cond == nil {
				cond = eq
			} else {
				cond = &Binary{Op: "||", L: cond, R: eq}
			}
		}
		return cond
	}
	body := []Node{
		&Let{Name: outName, Val: &Str{}},
		&Let{Name: iName, Val: &Num{}},
		&While{
			Cond: &Binary{Op: "<", L: &Ident{iName}, R: &Call{Name: "len", Args: []Node{&Ident{tName}}}},
			Body: []Node{
				&Let{Name: cName, Val: &Index{Obj: &Ident{tName}, Idx: &Ident{iName}}},
				&If{
					Cond: contains(alpha, &Ident{cName}),
					Then: []Node{
						&Let{Name: jName, Val: &Ident{iName}},
						&While{
							Cond: &Binary{Op: "&&",
								L: &Binary{Op: "<", L: &Ident{jName}, R: &Call{Name: "len", Args: []Node{&Ident{tName}}}},
								R: contains(alnum, &Index{Obj: &Ident{tName}, Idx: &Ident{jName}})},
							Body: []Node{
								&Assign{Target: &Ident{jName}, Val: &Binary{Op: "+", L: &Ident{jName}, R: &Num{V: 1}}},
							},
						},
						&Let{Name: wordName, Val: &Str{}},
						&Let{Name: kName, Val: &Ident{iName}},
						&While{
							Cond: &Binary{Op: "<", L: &Ident{kName}, R: &Ident{jName}},
							Body: []Node{
								&Assign{Target: &Ident{wordName}, Val: &Binary{Op: "+", L: &Ident{wordName}, R: &Index{Obj: &Ident{tName}, Idx: &Ident{kName}}}},
								&Assign{Target: &Ident{kName}, Val: &Binary{Op: "+", L: &Ident{kName}, R: &Num{V: 1}}},
							},
						},
						&Let{Name: replName, Val: &Ident{wordName}},
						&Let{Name: mName, Val: &Num{}},
						&While{
							Cond: &Binary{Op: "<", L: &Ident{mName}, R: &Call{Name: "len", Args: []Node{&Ident{namesName}}}},
							Body: []Node{
								&If{
									Cond: &Binary{Op: "==", L: &Ident{wordName}, R: &Index{Obj: &Ident{namesName}, Idx: &Ident{mName}}},
									Then: []Node{
										&Assign{Target: &Ident{replName}, Val: &Index{Obj: &Ident{valuesName}, Idx: &Ident{mName}}},
									},
								},
								&Assign{Target: &Ident{mName}, Val: &Binary{Op: "+", L: &Ident{mName}, R: &Num{V: 1}}},
							},
						},
						&Assign{Target: &Ident{outName}, Val: &Binary{Op: "+", L: &Ident{outName}, R: &Ident{replName}}},
						&Assign{Target: &Ident{iName}, Val: &Ident{jName}},
					},
					Else: []Node{
						&Assign{Target: &Ident{outName}, Val: &Binary{Op: "+", L: &Ident{outName}, R: &Ident{cName}}},
						&Assign{Target: &Ident{iName}, Val: &Binary{Op: "+", L: &Ident{iName}, R: &Num{V: 1}}},
					},
				},
			},
		},
		&Return{Val: &Ident{outName}},
	}
	_ = startName
	return &Fn{Name: r.info.substName, Params: []string{tName, namesName, valuesName}, Body: body}
}

// 💡 typedCallHelper は型引数付き値呼び出しを検査付きで振り分ける
func (r *rewriter) typedCallHelper() Node {
	fName := r.freshName("__uniTypedF")
	argsName := r.freshName("__uniTypedArgs")
	typeArgsName := r.freshName("__uniTypedTypeArgs")
	idName := r.freshName("__uniTypedId")
	envName := r.freshName("__uniTypedEnv")
	errName := r.freshName("__uniTypedErr")
	resultName := r.freshName("__uniTypedResult")
	body := probeLambdaID(fName, idName, errName)
	for _, e := range r.info.entries {
		callArgs := []Node{}
		if e.kind == "lambda" {
			callArgs = append(callArgs, &Ident{envName})
		}
		for i := range e.params {
			callArgs = append(callArgs, &Index{Obj: &Ident{argsName}, Idx: &Num{V: float64(i)}})
		}
		inner := []Node{
			&If{
				Cond: &Binary{Op: "!=", L: &Call{Name: "len", Args: []Node{&Ident{typeArgsName}}}, R: &Num{V: float64(len(e.typeParams))}},
				Then: []Node{&Throw{Val: &Binary{Op: "+", L: &Str{V: "型引数の数が一致しません: "}, R: &Ident{idName}}}},
			},
			&If{
				Cond: &Binary{Op: "!=", L: &Call{Name: "len", Args: []Node{&Ident{argsName}}}, R: &Num{V: float64(len(e.params))}},
				Then: []Node{&Throw{Val: &Binary{Op: "+", L: &Str{V: "引数の数が一致しません: "}, R: &Ident{idName}}}},
			},
		}
		hasAnnot := false
		for _, pt := range e.paramTypes {
			if pt != "" {
				hasAnnot = true
			}
		}
		typeParamList := &List{}
		for _, tp := range e.typeParams {
			typeParamList.Elems = append(typeParamList.Elems, &Str{tp})
		}
		for i := range e.params {
			var want Node
			allowed := ""
			if i < len(e.paramTypes) && e.paramTypes[i] != "" {
				want = &Call{Name: r.info.substName, Args: []Node{
					&Str{e.paramTypes[i]}, typeParamList, &Ident{typeArgsName},
				}}
				allowed = r.allowedClassesCSV(e.paramTypes[i])
			} else if !hasAnnot && i < len(e.typeParams) {
				want = &Index{Obj: &Ident{typeArgsName}, Idx: &Num{V: float64(i)}}
			}
			if want != nil {
				inner = append(inner, &ExprStmt{Val: &Call{Name: "uniCheckType", Args: []Node{
					&Index{Obj: &Ident{argsName}, Idx: &Num{V: float64(i)}},
					want, &Str{allowed},
				}}})
			}
		}
		if e.kind == "lambda" {
			inner = append(inner,
				&Let{Name: envName, Val: &Null{}},
				&Try{
					Body:     []Node{&Assign{Target: &Ident{envName}, Val: &Index{Obj: &Ident{fName}, Idx: &Str{envKey}}}},
					CatchVar: errName,
					Catch:    []Node{&Assign{Target: &Ident{envName}, Val: &Null{}}},
					HasCatch: true,
				},
				&If{
					Cond: &Binary{Op: "==", L: &Ident{envName}, R: &Null{}},
					Then: []Node{&Assign{Target: &Ident{envName}, Val: &Dict{}}},
				},
			)
		}
		inner = append(inner, &Let{Name: resultName, Val: &Call{Name: e.fnName, Args: callArgs}})
		if e.returnType != "" && !e.async {
			inner = append(inner, &ExprStmt{Val: &Call{Name: "uniCheckType", Args: []Node{
				&Ident{resultName},
				&Call{Name: r.info.substName, Args: []Node{
					&Str{e.returnType}, typeParamList, &Ident{typeArgsName},
				}},
				&Str{r.allowedClassesCSV(e.returnType)},
			}}})
		}
		inner = append(inner, &Return{Val: &Ident{resultName}})
		body = append(body, &If{
			Cond: &Binary{Op: "==", L: &Ident{idName}, R: &Str{e.id}},
			Then: inner,
		})
	}
	body = append(body, &Throw{Val: &Str{V: "呼び出せない値です"}})
	return &Fn{Name: r.info.typedName, Params: []string{fName, argsName, typeArgsName}, Body: body}
}

// 💡 programHasCall は指定名の呼び出しがプログラム中にあるか返す
func programHasCall(prog *Program, name string) bool {
	found := false
	var walkStmts func(stmts []Node)
	var walkExpr func(n Node)
	walkExpr = func(n Node) {
		if n == nil || found {
			return
		}
		switch x := n.(type) {
		case *Call:
			if x.Name == name {
				found = true
			}
			for _, a := range x.Args {
				walkExpr(a)
			}
		case *CallExpr:
			walkExpr(x.Fn)
			for _, a := range x.Args {
				walkExpr(a)
			}
		case *Lambda:
			walkStmts(x.Body)
		case *List:
			for _, e := range x.Elems {
				walkExpr(e)
			}
		case *Dict:
			for _, v := range x.Vals {
				walkExpr(v)
			}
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
		case *Binary:
			walkExpr(x.L)
			walkExpr(x.R)
		case *Unary:
			walkExpr(x.V)
		case *Await:
			walkExpr(x.Val)
		}
	}
	walkStmts = func(stmts []Node) {
		for _, s := range stmts {
			if found {
				return
			}
			switch n := s.(type) {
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
			case *Fn:
				walkStmts(n.Body)
			case *Class:
				for _, f := range n.StaticFields {
					walkExpr(f.Val)
				}
				for _, f := range n.Fields {
					walkExpr(f.Val)
				}
				for _, m := range n.Methods {
					walkStmts(m.Body)
				}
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

// 💡 programHasCallPrefix は指定接頭辞の呼び出しがあるか返す
func programHasCallPrefix(prog *Program, prefix string) bool {
	// 💡 衝突回避で連番が付いたヘルパー名も検出する
	for _, name := range []string{prefix, prefix + "1", prefix + "2", prefix + "3"} {
		if programHasCall(prog, name) {
			return true
		}
	}
	return false
}
