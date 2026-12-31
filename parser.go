// 📌 構文解析
package main

import (
	"fmt"
	"strings"
)

type parser struct {
	toks []Token
	pos  int
	temp int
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
	// 💡 ラムダ式文（fn(x) => ... / async lambda(x) ...）は式文として読む
	if t.Text == "lambda" || (t.Text == "fn" && p.pos+1 < len(p.toks) && p.toks[p.pos+1].Text == "(") ||
		(t.Text == "async" && p.pos+1 < len(p.toks) && (p.toks[p.pos+1].Text == "lambda" ||
			(p.toks[p.pos+1].Text == "fn" && p.pos+2 < len(p.toks) && p.toks[p.pos+2].Text == "("))) {
		e, err := p.expr()
		if err != nil {
			return nil, err
		}
		return &ExprStmt{e}, nil
	}
	switch {
	case t.Text == "let":
		p.next()
		name := p.next()
		if name.Kind != "ident" {
			return nil, fmt.Errorf("%d行目: 変数名が必要です", name.Line)
		}
		typ, err := p.optTypeAnnot()
		if err != nil {
			return nil, err
		}
		if err := p.expect("="); err != nil {
			return nil, err
		}
		v, err := p.expr()
		return &Let{Name: name.Text, Val: v, Type: typ}, err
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
	case t.Text == "fn" || t.Text == "async" || t.Text == "static" || t.Text == "private" || t.Text == "public":
		mods, err := p.modifiers()
		if err != nil {
			return nil, err
		}
		if p.peek().Text != "fn" {
			return nil, fmt.Errorf("%d行目: async/static/private/public は fn の前にのみ書けます", t.Line)
		}
		// 💡 クラスメンバーは classMember 経由で読むため、ここでの static/private はクラス外
		if mods.static || mods.visibility == "private" {
			return nil, fmt.Errorf("%d行目: static/private はクラス内でのみ書けます", t.Line)
		}
		return p.fnDecl(mods)
	case t.Text == "return":
		p.next()
		if p.peek().Text == "}" || p.peek().Text == ";" {
			return &Return{&Null{}}, nil
		}
		v, err := p.expr()
		return &Return{v}, err
	case t.Text == "class" || t.Text == "struct":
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
			// 💡 多重継承: extends A, B<T> のようにカンマ区切りで複数書ける
			for {
				parent := p.next()
				if parent.Kind != "ident" {
					return nil, fmt.Errorf("%d行目: 親クラス名が必要です", parent.Line)
				}
				cls.Parents = append(cls.Parents, parent.Text)
				args, err := p.typeArgs()
				if err != nil {
					return nil, err
				}
				cls.ParentTypeArgs = append(cls.ParentTypeArgs, args)
				if !p.accept(",") {
					break
				}
			}
			cls.Parent = cls.Parents[0]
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
			if err := p.classMember(cls); err != nil {
				return nil, err
			}
		}
		return cls, nil
	case t.Text == "switch" || t.Text == "match" || t.Text == "when":
		return p.switchStmt()
	case t.Text == "try":
		p.next()
		body, err := p.block()
		if err != nil {
			return nil, err
		}
		tr := &Try{Body: body}
		if p.accept("catch") {
			tr.HasCatch = true
			if p.peek().Kind == "ident" {
				tr.CatchVar = p.next().Text
			}
			tr.Catch, err = p.block()
			if err != nil {
				return nil, err
			}
		}
		if p.accept("finally") {
			tr.Finally, err = p.block()
			if err != nil {
				return nil, err
			}
		}
		if !tr.HasCatch && tr.Finally == nil {
			return nil, fmt.Errorf("%d行目: try には catch か finally が必要です", t.Line)
		}
		return tr, nil
	case t.Text == "throw":
		p.next()
		v, err := p.expr()
		return &Throw{v}, err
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
		if p.accept("(") {
			args, err := p.callArgs()
			if err != nil {
				return nil, err
			}
			e = &CallExpr{Fn: e, Args: args}
			continue
		}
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
			var typeArgs []string
			if p.peek().Text == "<" {
				save := p.pos
				if ta, err := p.typeArgs(); err == nil && p.peek().Text == "(" {
					typeArgs = ta
				} else {
					p.pos = save
				}
			}
			if p.accept("(") {
				args, err := p.callArgs()
				if err != nil {
					return nil, err
				}
				e = &MethodCall{Obj: e, Name: name.Text, Args: args, TypeArgs: typeArgs}
			} else {
				e = &Member{Obj: e, Name: name.Text}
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
		case "lambda", "fn":
			p.pos--
			return p.lambdaExpr(false)
		case "async":
			if p.peek().Text == "lambda" || p.peek().Text == "fn" {
				return p.lambdaExpr(true)
			}
			return nil, fmt.Errorf("%d行目: async の後には lambda / fn が必要です", t.Line)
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
		var typeArgs []string
		if p.peek().Text == "<" {
			save := p.pos
			if ta, err := p.typeArgs(); err == nil && p.peek().Text == "(" {
				// 💡 型引数は実行時消去だが検査用に保持する
				typeArgs = ta
			} else {
				p.pos = save
			}
		}
		if p.accept("(") {
			args, err := p.callArgs()
			if err != nil {
				return nil, err
			}
			return &Call{Name: t.Text, Args: args, TypeArgs: typeArgs}, nil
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

// 💡 typeArgs は <int, list<string>> 形式の型引数を読む（実行時消去、検査用に保持）
func (p *parser) typeArgs() ([]string, error) {
	if !p.accept("<") {
		return nil, nil
	}
	var out []string
	for {
		tn, err := p.typeName()
		if err != nil {
			return nil, err
		}
		out = append(out, tn)
		if p.accept(">") {
			return out, nil
		}
		if err := p.expect(","); err != nil {
			return nil, err
		}
	}
}

// 💡 typeName は int / string / list<int> / Box<string> 等の型名を1つ読む
func (p *parser) typeName() (string, error) {
	t := p.next()
	if t.Kind != "ident" && t.Kind != "kw" {
		return "", fmt.Errorf("%d行目: 型名が必要です", t.Line)
	}
	if p.peek().Text == "<" {
		inner, err := p.typeArgs()
		if err != nil {
			return "", err
		}
		return t.Text + "<" + strings.Join(inner, ",") + ">", nil
	}
	return t.Text, nil
}

// 💡 optTypeAnnot は : 型名 形式の任意の型注釈を読む（無ければ ""）
func (p *parser) optTypeAnnot() (string, error) {
	if !p.accept(":") {
		return "", nil
	}
	return p.typeName()
}

// 💡 callArgs は開き括弧の直後から閉じ括弧までの引数列を読む
func (p *parser) callArgs() ([]Node, error) {
	var args []Node
	if p.accept(")") {
		return args, nil
	}
	for {
		a, err := p.expr()
		if err != nil {
			return nil, err
		}
		args = append(args, a)
		if p.accept(")") {
			return args, nil
		}
		if err := p.expect(","); err != nil {
			return nil, err
		}
	}
}

// 💡 fnModifiers は fn / static let の前置修飾子
type fnModifiers struct {
	async      bool
	static     bool
	visibility string
}

// 💡 modifiers は async/static/private/public を順不同で読む
func (p *parser) modifiers() (fnModifiers, error) {
	var m fnModifiers
	for {
		t := p.peek()
		switch t.Text {
		case "async":
			if m.async {
				return m, fmt.Errorf("%d行目: async が重複しています", t.Line)
			}
			m.async = true
		case "static":
			if m.static {
				return m, fmt.Errorf("%d行目: static が重複しています", t.Line)
			}
			m.static = true
		case "private", "public":
			if m.visibility != "" {
				return m, fmt.Errorf("%d行目: private/public はどちらか一方のみ書けます", t.Line)
			}
			m.visibility = t.Text
		default:
			return m, nil
		}
		p.next()
	}
}

// 💡 fnDecl は修飾子の直後（fn の位置）から関数宣言を読む
func (p *parser) fnDecl(mods fnModifiers) (*Fn, error) {
	if err := p.expect("fn"); err != nil {
		return nil, err
	}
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
	var params, paramTypes []string
	if !p.accept(")") {
		for {
			pt := p.next()
			if pt.Kind != "ident" {
				return nil, fmt.Errorf("%d行目: 引数名が必要です", pt.Line)
			}
			params = append(params, pt.Text)
			typ, err := p.optTypeAnnot()
			if err != nil {
				return nil, err
			}
			paramTypes = append(paramTypes, typ)
			if p.accept(")") {
				break
			}
			if err := p.expect(","); err != nil {
				return nil, err
			}
		}
	}
	retType, err := p.optTypeAnnot()
	if err != nil {
		return nil, err
	}
	body, err := p.block()
	if err != nil {
		return nil, err
	}
	return &Fn{
		Name: name.Text, Params: params, Body: body, Async: mods.async,
		TypeParams: typeParams, Static: mods.static, Visibility: mods.visibility,
		ParamTypes: paramTypes, ReturnType: retType,
	}, nil
}

// 💡 classMember はクラス内のメンバー（fn / let）を1件読んで cls へ追加する
func (p *parser) classMember(cls *Class) error {
	t := p.peek()
	mods, err := p.modifiers()
	if err != nil {
		return err
	}
	if p.peek().Text == "let" {
		if mods.async {
			return fmt.Errorf("%d行目: フィールドに async は書けません", t.Line)
		}
		p.next() // 💡 let を消費する
		name := p.next()
		if name.Kind != "ident" {
			return fmt.Errorf("%d行目: フィールド名が必要です", name.Line)
		}
		typ, err := p.optTypeAnnot()
		if err != nil {
			return err
		}
		if mods.static {
			// 💡 静的フィールドは初期値必須（クラス定義時に評価する）
			if err := p.expect("="); err != nil {
				return err
			}
			v, err := p.expr()
			if err != nil {
				return err
			}
			cls.StaticFields = append(cls.StaticFields, &StaticField{
				Name: name.Text, Val: v, Visibility: mods.visibility, Type: typ,
			})
			return nil
		}
		// 💡 インスタンスフィールドは初期値任意（無ければ null）。
		// private let secret: int = 0 のように可視性・型注釈を書ける。
		var v Node
		if p.accept("=") {
			v, err = p.expr()
			if err != nil {
				return err
			}
		}
		cls.Fields = append(cls.Fields, &InstanceField{
			Name: name.Text, Val: v, Visibility: mods.visibility, Type: typ,
		})
		return nil
	}
	if p.peek().Text != "fn" {
		return fmt.Errorf("%d行目: クラス内には fn と let のみ書けます", t.Line)
	}
	fn, err := p.fnDecl(mods)
	if err != nil {
		return err
	}
	if fn.Static && fn.Name == "init" {
		return fmt.Errorf("%d行目: init は static にできません", t.Line)
	}
	cls.Methods = append(cls.Methods, fn)
	return nil
}

// 💡 switchStmt は switch/match/when を一時変数＋if 連鎖へ展開する。
// 書式: switch 式 { case 値 { ... } case 値, 値 { ... } default { ... } }
// match/when は case の代わりに 値 => { ... } / _ => { ... } も書ける。
func (p *parser) switchStmt() (Node, error) {
	p.next()
	subject, err := p.expr()
	if err != nil {
		return nil, err
	}
	if err := p.expect("{"); err != nil {
		return nil, err
	}
	p.temp++
	tmp := fmt.Sprintf("__switch%d", p.temp)
	type arm struct {
		vals []Node
		body []Node
		def  bool
	}
	var arms []arm
	for !p.accept("}") {
		if p.peek().Kind == "eof" {
			return nil, fmt.Errorf("switch が閉じていません")
		}
		if p.accept(";") {
			continue
		}
		var a arm
		if p.accept("case") || p.accept("when") {
			for {
				v, err := p.expr()
				if err != nil {
					return nil, err
				}
				a.vals = append(a.vals, v)
				if !p.accept(",") {
					break
				}
			}
		} else if p.accept("default") || p.accept("_") {
			a.def = true
		} else {
			// 💡 match 形式: 値 => { ... }（カンマ区切り複数値も可）
			for {
				if p.accept("_") {
					a.def = true
					break
				}
				v, err := p.expr()
				if err != nil {
					return nil, err
				}
				a.vals = append(a.vals, v)
				if p.peek().Text == "=>" {
					break
				}
				if !p.accept(",") {
					break
				}
			}
		}
		p.accept(":")
		p.accept("=>")
		if p.peek().Text == "{" {
			a.body, err = p.block()
			if err != nil {
				return nil, err
			}
		} else {
			// 💡 ブロックなしは次の case/default/} まで文を並べる
			for p.peek().Text != "}" && p.peek().Text != "case" && p.peek().Text != "when" && p.peek().Text != "default" && p.peek().Kind != "eof" {
				// 💡 match 形式の次 arm（値 => / _ =>）で止まる
				if len(a.body) > 0 {
					j := p.pos
					for j < len(p.toks) && p.toks[j].Text != "=>" && p.toks[j].Text != "{" && p.toks[j].Text != "}" && p.toks[j].Kind != "eof" {
						j++
					}
					if j < len(p.toks) && p.toks[j].Text == "=>" && j-p.pos <= 5 {
						break
					}
				}
				if p.accept(";") {
					continue
				}
				s, err := p.stmt()
				if err != nil {
					return nil, err
				}
				a.body = append(a.body, s)
			}
		}
		// 💡 arm 内の break は switch ではなく外側ループを抜ける
		// （末尾 break も落とさない。ループ外の break は検査エラー）
		arms = append(arms, a)
	}
	var chain []Node
	seenDefault := false
	for _, a := range arms {
		if a.def {
			if seenDefault {
				return nil, fmt.Errorf("switch の default が重複しています")
			}
			seenDefault = true
			chain = a.body
		}
	}
	for i := len(arms) - 1; i >= 0; i-- {
		a := arms[i]
		if a.def {
			continue
		}
		var cond Node
		for _, v := range a.vals {
			eq := &Binary{"==", &Ident{tmp}, v}
			if cond == nil {
				cond = eq
			} else {
				cond = &Binary{"||", cond, eq}
			}
		}
		chain = []Node{&If{cond, a.body, chain}}
	}
	// 💡 一時変数への代入と if 連鎖を 1 文にまとめるため while で包まず
	// ブロック相当として Try(finally なし) ではなく If(true) で包む
	stmts := append([]Node{&Let{Name: tmp, Val: subject}}, chain...)
	return &If{&Bool{true}, stmts, nil}, nil
}

// 💡 lambdaExpr は lambda(x) 式 / fn(x) => 式 / lambda(x) { ... } /
// fn fact(n) { ... }（自己参照名付き）/ async lambda(x) 式 を読む。
// let 束縛以外でも一般の式として使える。
func (p *parser) lambdaExpr(async bool) (Node, error) {
	kw := p.next() // 💡 lambda または fn
	lam := &Lambda{Async: async}
	if kw.Text == "fn" && p.peek().Kind == "ident" {
		lam.Name = p.next().Text
	}
	if err := p.expect("("); err != nil {
		return nil, err
	}
	if !p.accept(")") {
		for {
			pt := p.next()
			if pt.Kind != "ident" {
				return nil, fmt.Errorf("%d行目: 引数名が必要です", pt.Line)
			}
			lam.Params = append(lam.Params, pt.Text)
			typ, err := p.optTypeAnnot()
			if err != nil {
				return nil, err
			}
			lam.ParamTypes = append(lam.ParamTypes, typ)
			if p.accept(")") {
				break
			}
			if err := p.expect(","); err != nil {
				return nil, err
			}
		}
	}
	retType, err := p.optTypeAnnot()
	if err != nil {
		return nil, err
	}
	lam.ReturnType = retType
	p.accept("=>")
	if p.peek().Text == "{" {
		lam.Body, err = p.block()
		if err != nil {
			return nil, err
		}
	} else {
		v, err := p.expr()
		if err != nil {
			return nil, err
		}
		lam.Body = []Node{&Return{v}}
	}
	return lam, nil
}
