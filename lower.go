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
	for _, c := range classes {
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
		return &Fn{n.Name, n.Params, lowerStmts(n.Body)}
	case *Return:
		return &Return{lowerExpr(n.Val)}
	case *Throw:
		return &Throw{lowerExpr(n.Val)}
	case *Try:
		return &Try{lowerStmts(n.Body), n.CatchVar, lowerStmts(n.Catch)}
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
