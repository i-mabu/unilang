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
	// 💡 継承はメソッド平坦化で lowering する（子が親を上書き）
	var effective func(c *Class, seen map[string]bool) []*Fn
	effective = func(c *Class, seen map[string]bool) []*Fn {
		if c == nil || seen[c.Name] {
			return nil
		}
		seen[c.Name] = true
		var methods []*Fn
		if parent, ok := byName[c.Parent]; ok {
			methods = append(methods, effective(parent, seen)...)
		}
		for _, m := range c.Methods {
			replaced := false
			for i, existing := range methods {
				if existing.Name == m.Name {
					methods[i] = m
					replaced = true
				}
			}
			if !replaced {
				methods = append(methods, m)
			}
		}
		return methods
	}
	for _, c := range classes {
		c = &Class{Name: c.Name, Parent: c.Parent, TypeParams: c.TypeParams, Methods: effective(c, map[string]bool{})}
		var init *Fn
		for _, m := range c.Methods {
			if m.Name == "init" {
				init = m
			}
		}
		params := []string{}
		body := []Node{
			&Let{Name: "_this", Val: &Dict{Keys: []string{"__class"}, Vals: []Node{&Str{c.Name}}}},
		}
		if init != nil {
			params = init.Params
			body = append(body, lowerStmts(init.Body)...)
		}
		body = append(body, &Return{&Ident{"_this"}})
		out.Stmts = append(out.Stmts, &Fn{Name: c.Name, Params: params, Body: body})
		for _, m := range c.Methods {
			if m.Name == "init" {
				continue
			}
			out.Stmts = append(out.Stmts, &Fn{
				Name:   c.Name + "_" + m.Name,
				Params: append([]string{"_this"}, m.Params...),
				Body:   lowerStmts(m.Body),
				Async:  m.Async,
			})
		}
	}
	for _, s := range prog.Stmts {
		if _, ok := s.(*Class); ok {
			continue
		}
		out.Stmts = append(out.Stmts, lowerStmt(s))
	}
	return out
}

func lowerStmts(stmts []Node) []Node {
	out := make([]Node, len(stmts))
	for i, s := range stmts {
		out[i] = lowerStmt(s)
	}
	return out
}

func lowerStmt(s Node) Node {
	switch n := s.(type) {
	case *Let:
		return &Let{n.Name, lowerExpr(n.Val)}
	case *Assign:
		return &Assign{lowerExpr(n.Target), lowerExpr(n.Val)}
	case *ExprStmt:
		return &ExprStmt{lowerExpr(n.Val)}
	case *If:
		return &If{lowerExpr(n.Cond), lowerStmts(n.Then), lowerStmts(n.Else)}
	case *While:
		return &While{lowerExpr(n.Cond), lowerStmts(n.Body)}
	case *For:
		return &For{n.Var, lowerExpr(n.Iter), lowerStmts(n.Body)}
	case *Fn:
		return &Fn{Name: n.Name, Params: n.Params, Body: lowerStmts(n.Body), Async: n.Async, TypeParams: n.TypeParams}
	case *Return:
		return &Return{lowerExpr(n.Val)}
	case *Throw:
		return &Throw{lowerExpr(n.Val)}
	case *Try:
		return &Try{lowerStmts(n.Body), n.CatchVar, lowerStmts(n.Catch)}
	case *Class:
		return n
	}
	return s
}

func lowerExpr(n Node) Node {
	switch x := n.(type) {
	case *Ident:
		if x.Name == "this" {
			return &Ident{"_this"}
		}
		return x
	case *Member:
		return &Index{lowerExpr(x.Obj), &Str{x.Name}}
	case *MethodCall:
		args := []Node{lowerExpr(x.Obj), &Str{x.Name}}
		for _, a := range x.Args {
			args = append(args, lowerExpr(a))
		}
		return &Call{"__callMethod", args}
	case *List:
		elems := make([]Node, len(x.Elems))
		for i, e := range x.Elems {
			elems[i] = lowerExpr(e)
		}
		return &List{elems}
	case *Dict:
		vals := make([]Node, len(x.Vals))
		for i, v := range x.Vals {
			vals[i] = lowerExpr(v)
		}
		return &Dict{x.Keys, vals}
	case *Index:
		return &Index{lowerExpr(x.Obj), lowerExpr(x.Idx)}
	case *Call:
		args := make([]Node, len(x.Args))
		for i, a := range x.Args {
			args[i] = lowerExpr(a)
		}
		return &Call{x.Name, args}
	case *Binary:
		return &Binary{x.Op, lowerExpr(x.L), lowerExpr(x.R)}
	case *Unary:
		return &Unary{x.Op, lowerExpr(x.V)}
	case *Await:
		return &Await{lowerExpr(x.Val)}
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
		cp := &Class{Name: c.Name, Parent: c.Parent, TypeParams: c.TypeParams}
		for _, m := range c.Methods {
			cp.Methods = append(cp.Methods, &Fn{Name: m.Name, Params: m.Params, Body: m.Body, Async: m.Async, TypeParams: m.TypeParams})
		}
		out[i] = cp
		copied[c.Name] = cp
	}
	for _, c := range out {
		if c.Parent == "" {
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
	parent, ok := byName[c.Parent]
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
		next, ok := byName[p.Parent]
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
		return &Let{n.Name, rewriteSuperExpr(n.Val, c, byName)}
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
			return &Call{Name: c.Parent + "_" + x.Name, Args: append([]Node{&Ident{"this"}}, args...)}
		}
		return &MethodCall{rewriteSuperExpr(x.Obj, c, byName), x.Name, args}
	case *Member:
		return &Member{rewriteSuperExpr(x.Obj, c, byName), x.Name}
	case *Index:
		return &Index{rewriteSuperExpr(x.Obj, c, byName), rewriteSuperExpr(x.Idx, c, byName)}
	case *Call:
		args := make([]Node, len(x.Args))
		for i, a := range x.Args {
			args[i] = rewriteSuperExpr(a, c, byName)
		}
		return &Call{Name: x.Name, Args: args}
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

// 💡 effectiveClasses は継承を平坦化したクラス一覧を返す（ディスパッチ生成用）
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
	var effective func(c *Class, seen map[string]bool) []*Fn
	effective = func(c *Class, seen map[string]bool) []*Fn {
		if c == nil || seen[c.Name] {
			return nil
		}
		seen[c.Name] = true
		var methods []*Fn
		if parent, ok := byName[c.Parent]; ok {
			methods = append(methods, effective(parent, seen)...)
		}
		for _, m := range c.Methods {
			replaced := false
			for i, existing := range methods {
				if existing.Name == m.Name {
					methods[i] = m
					replaced = true
				}
			}
			if !replaced {
				methods = append(methods, m)
			}
		}
		return methods
	}
	out := make([]*Class, len(classes))
	for i, c := range classes {
		out[i] = &Class{Name: c.Name, Parent: c.Parent, TypeParams: c.TypeParams, Methods: effective(c, map[string]bool{})}
	}
	return out
}
