// 📌 構文解析
package main

import "fmt"

type parser struct {
	toks []Token
	pos  int
}

func parse(src string) (*Program, error) {
	toks, err := lex(src)
	if err != nil {
		return nil, err
	}
	p := &parser{toks: toks}
	prog := &Program{}
	for p.peek().Kind != "eof" {
		if p.accept(";") {
			continue
		}
		s, err := p.stmt()
		if err != nil {
			return nil, err
		}
		prog.Stmts = append(prog.Stmts, s)
	}
	return prog, nil
}

func (p *parser) peek() Token { return p.toks[p.pos] }
func (p *parser) next() Token { t := p.toks[p.pos]; p.pos++; return t }
func (p *parser) accept(s string) bool {
	if p.peek().Text == s && p.peek().Kind != "eof" {
		p.pos++
		return true
	}
	return false
}
func (p *parser) expect(s string) error {
	if !p.accept(s) {
		return fmt.Errorf("%d行目: %q が必要です（実際は %q）", p.peek().Line, s, p.peek().Text)
	}
	return nil
}

func (p *parser) block() ([]Node, error) {
	if err := p.expect("{"); err != nil {
		return nil, err
	}
	var stmts []Node
	for !p.accept("}") {
		if p.peek().Kind == "eof" {
			return nil, fmt.Errorf("ブロックが閉じていません")
		}
		if p.accept(";") {
			continue
		}
		s, err := p.stmt()
		if err != nil {
			return nil, err
		}
		stmts = append(stmts, s)
	}
	return stmts, nil
}

func (p *parser) stmt() (Node, error) {
	t := p.peek()
	switch {
	case t.Text == "let":
		p.next()
		name := p.next()
		if name.Kind != "ident" {
			return nil, fmt.Errorf("%d行目: 変数名が必要です", name.Line)
		}
		if err := p.expect("="); err != nil {
			return nil, err
		}
		v, err := p.expr()
		return &Let{name.Text, v}, err
	case t.Text == "if":
		p.next()
		cond, err := p.expr()
		if err != nil {
			return nil, err
		}
		then, err := p.block()
		if err != nil {
			return nil, err
		}
		var els []Node
		if p.accept("else") {
			if p.peek().Text == "if" {
				s, err := p.stmt()
				if err != nil {
					return nil, err
				}
				els = []Node{s}
			} else {
				els, err = p.block()
				if err != nil {
					return nil, err
				}
			}
		}
		return &If{cond, then, els}, nil
	case t.Text == "while":
		p.next()
		cond, err := p.expr()
		if err != nil {
			return nil, err
		}
		body, err := p.block()
		return &While{cond, body}, err
	case t.Text == "for":
		p.next()
		name := p.next()
		if err := p.expect("in"); err != nil {
			return nil, err
		}
		iter, err := p.expr()
		if err != nil {
			return nil, err
		}
		body, err := p.block()
		return &For{name.Text, iter, body}, err
	case t.Text == "fn" || (t.Text == "async" && p.toks[p.pos+1].Text == "fn"):
		isAsync := false
		if t.Text == "async" {
			isAsync = true
			p.next()
		}
		p.next() // fn
		name := p.next()
		if name.Kind != "ident" {
			return nil, fmt.Errorf("%d行目: 関数名が必要です", name.Line)
		}
		typeParams, err := p.typeParams()
		if err != nil {
			return nil, err
		}
		if err := p.expect("("); err != nil {
			return nil, err
		}
		var params []string
		if !p.accept(")") {
			for {
				params = append(params, p.next().Text)
				if p.accept(")") {
					break
				}
				if err := p.expect(","); err != nil {
					return nil, err
				}
			}
		}
		body, err := p.block()
		return &Fn{Name: name.Text, Params: params, Body: body, Async: isAsync, TypeParams: typeParams}, err
	case t.Text == "return":
		p.next()
		if p.peek().Text == "}" || p.peek().Text == ";" {
			return &Return{&Null{}}, nil
		}
		v, err := p.expr()
		return &Return{v}, err
	case t.Text == "class":
		p.next()
		name := p.next()
		if name.Kind != "ident" {
			return nil, fmt.Errorf("%d行目: クラス名が必要です", name.Line)
		}
		typeParams, err := p.typeParams()
		if err != nil {
			return nil, err
		}
		cls := &Class{Name: name.Text, TypeParams: typeParams}
		if p.accept("extends") {
			parent := p.next()
			if parent.Kind != "ident" {
				return nil, fmt.Errorf("%d行目: 親クラス名が必要です", parent.Line)
			}
			cls.Parent = parent.Text
			// 💡 親の型引数は実行時消去のため読み飛ばす
			if _, err := p.typeArgs(); err != nil {
				return nil, err
			}
		}
		if err := p.expect("{"); err != nil {
			return nil, err
		}
		for !p.accept("}") {
			if p.peek().Kind == "eof" {
				return nil, fmt.Errorf("クラスが閉じていません")
			}
			if p.accept(";") {
				continue
			}
			m, err := p.stmt()
			if err != nil {
				return nil, err
			}
			fn, ok := m.(*Fn)
			if !ok {
				return nil, fmt.Errorf("%d行目: クラス内には fn のみ書けます", t.Line)
			}
			cls.Methods = append(cls.Methods, fn)
		}
		return cls, nil
	case t.Text == "try":
		p.next()
		body, err := p.block()
		if err != nil {
			return nil, err
		}
		if err := p.expect("catch"); err != nil {
			return nil, err
		}
		varName := ""
		if p.peek().Kind == "ident" {
			varName = p.next().Text
		}
		catchBody, err := p.block()
		return &Try{body, varName, catchBody}, err
	case t.Text == "throw":
		p.next()
		v, err := p.expr()
		return &Throw{v}, err
	case t.Text == "async":
		return nil, fmt.Errorf("%d行目: async は fn の前にのみ書けます", t.Line)
	case t.Text == "break":
		p.next()
		return &Break{}, nil
	case t.Text == "continue":
		p.next()
		return &Continue{}, nil
	}
	// 💡 代入か式文か
	e, err := p.expr()
	if err != nil {
		return nil, err
	}
	if p.accept("=") {
		v, err := p.expr()
		if err != nil {
			return nil, err
		}
		switch e.(type) {
		case *Ident, *Index, *Member:
			return &Assign{e, v}, nil
		}
		return nil, fmt.Errorf("%d行目: 代入先が不正です", t.Line)
	}
	return &ExprStmt{e}, nil
}

func (p *parser) expr() (Node, error) { return p.or() }

func (p *parser) binary(next func() (Node, error), ops ...string) (Node, error) {
	l, err := next()
	if err != nil {
		return nil, err
	}
	for {
		matched := false
		for _, op := range ops {
			if p.peek().Text == op {
				p.next()
				r, err := next()
				if err != nil {
					return nil, err
				}
				l = &Binary{op, l, r}
				matched = true
				break
			}
		}
		if !matched {
			return l, nil
		}
	}
}

func (p *parser) or() (Node, error)  { return p.binary(p.and, "||") }
func (p *parser) and() (Node, error) { return p.binary(p.cmp, "&&") }
func (p *parser) cmp() (Node, error) {
	return p.binary(p.add, "==", "!=", "<", "<=", ">", ">=")
}
func (p *parser) add() (Node, error) { return p.binary(p.mul, "+", "-") }
func (p *parser) mul() (Node, error) { return p.binary(p.unary, "*", "/", "%") }

func (p *parser) unary() (Node, error) {
	if p.accept("await") {
		v, err := p.unary()
		return &Await{v}, err
	}
	if p.accept("-") {
		v, err := p.unary()
		return &Unary{"-", v}, err
	}
	if p.accept("!") {
		v, err := p.unary()
		return &Unary{"!", v}, err
	}
	return p.postfix()
}

func (p *parser) postfix() (Node, error) {
	e, err := p.primary()
	if err != nil {
		return nil, err
	}
	for {
		if p.accept("[") {
			idx, err := p.expr()
			if err != nil {
				return nil, err
			}
			if err := p.expect("]"); err != nil {
				return nil, err
			}
			e = &Index{e, idx}
			continue
		}
		if p.accept(".") {
			name := p.next()
			if name.Kind != "ident" && name.Kind != "kw" {
				return nil, fmt.Errorf("%d行目: メンバー名が必要です", name.Line)
			}
			if p.accept("(") {
				var args []Node
				if !p.accept(")") {
					for {
						a, err := p.expr()
						if err != nil {
							return nil, err
						}
						args = append(args, a)
						if p.accept(")") {
							break
						}
						if err := p.expect(","); err != nil {
							return nil, err
						}
					}
				}
				e = &MethodCall{e, name.Text, args}
			} else {
				e = &Member{e, name.Text}
			}
			continue
		}
		break
	}
	return e, nil
}

func (p *parser) primary() (Node, error) {
	t := p.next()
	switch t.Kind {
	case "num":
		return &Num{t.Num}, nil
	case "str":
		return &Str{t.Text}, nil
	case "kw":
		switch t.Text {
		case "true":
			return &Bool{true}, nil
		case "false":
			return &Bool{false}, nil
		case "null":
			return &Null{}, nil
		case "this":
			return &Ident{"this"}, nil
		case "super":
			return &Ident{"super"}, nil
		}
	case "ident":
		if p.peek().Text == "<" {
			save := p.pos
			if _, err := p.typeArgs(); err == nil && p.peek().Text == "(" {
				// 💡 型引数は実行時消去
			} else {
				p.pos = save
			}
		}
		if p.accept("(") {
			var args []Node
			if !p.accept(")") {
				for {
					a, err := p.expr()
					if err != nil {
						return nil, err
					}
					args = append(args, a)
					if p.accept(")") {
						break
					}
					if err := p.expect(","); err != nil {
						return nil, err
					}
				}
			}
			return &Call{t.Text, args}, nil
		}
		return &Ident{t.Text}, nil
	case "sym":
		switch t.Text {
		case "(":
			e, err := p.expr()
			if err != nil {
				return nil, err
			}
			return e, p.expect(")")
		case "[":
			var elems []Node
			if !p.accept("]") {
				for {
					e, err := p.expr()
					if err != nil {
						return nil, err
					}
					elems = append(elems, e)
					if p.accept("]") {
						break
					}
					if err := p.expect(","); err != nil {
						return nil, err
					}
				}
			}
			return &List{elems}, nil
		case "{":
			d := &Dict{}
			if !p.accept("}") {
				for {
					k := p.next()
					if k.Kind != "str" && k.Kind != "ident" {
						return nil, fmt.Errorf("%d行目: 辞書のキーが不正です", k.Line)
					}
					if err := p.expect(":"); err != nil {
						return nil, err
					}
					v, err := p.expr()
					if err != nil {
						return nil, err
					}
					d.Keys = append(d.Keys, k.Text)
					d.Vals = append(d.Vals, v)
					if p.accept("}") {
						break
					}
					if err := p.expect(","); err != nil {
						return nil, err
					}
				}
			}
			return d, nil
		}
	}
	return nil, fmt.Errorf("%d行目: 式が不正です: %q", t.Line, t.Text)
}

// 💡 typeParams は <T, U> 形式の型パラメータ宣言を読む（無ければ nil）
func (p *parser) typeParams() ([]string, error) {
	if !p.accept("<") {
		return nil, nil
	}
	var out []string
	for {
		t := p.next()
		if t.Kind != "ident" {
			return nil, fmt.Errorf("%d行目: 型パラメータ名が必要です", t.Line)
		}
		out = append(out, t.Text)
		if p.accept(">") {
			return out, nil
		}
		if err := p.expect(","); err != nil {
			return nil, err
		}
	}
}

// 💡 typeArgs は <int, string> 形式の型引数を読む（実行時消去）
func (p *parser) typeArgs() ([]string, error) {
	if !p.accept("<") {
		return nil, nil
	}
	var out []string
	for {
		t := p.next()
		if t.Kind != "ident" && t.Kind != "kw" {
			return nil, fmt.Errorf("%d行目: 型名が必要です", t.Line)
		}
		out = append(out, t.Text)
		// 💡 入れ子の型引数 List<int> 等は読み飛ばす
		if p.peek().Text == "<" {
			if _, err := p.typeArgs(); err != nil {
				return nil, err
			}
		}
		if p.accept(">") {
			return out, nil
		}
		if err := p.expect(","); err != nil {
			return nil, err
		}
	}
}
