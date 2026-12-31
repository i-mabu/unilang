// 📌 各言語へのコード生成
package main

import (
	"fmt"
	"strconv"
	"strings"
)

type gen struct {
	target string
	sb     strings.Builder
	indent int
	// 💡 classes / flatClasses はネイティブ生成の静的・private・平坦化解決用
	classes     map[string]*Class
	flatClasses map[string]bool
	// 💡 curDefining は生成中メソッド・初期化子の定義クラス（private 解決用）
	curDefining *Class
	curStatic   bool
	// 💡 flat は生成中クラスが平坦化生成かどうか（super 直接解決用）
	flat bool
	// 💡 info は型情報（静的型付けターゲットのみ）
	info *typedInfo
	// 💡 vars は型付け済み変数名→UniLang型
	vars map[string]string
	// 💡 qual は解析キー（"" / fn / Class.method）
	qual string
	// 💡 typeParams は現在の型パラメータ
	typeParams []string
	// 💡 returnType は型付けする戻り値型
	returnType string
	// 💡 topVars は関数から参照されるトップレベル変数（PHP global 宣言用）
	topVars []string
}

func (g *gen) line(s string) {
	g.sb.WriteString(strings.Repeat("    ", g.indent) + s + "\n")
}

func generate(prog *Program, target string) (string, error) {
	transformed, _, err := transformProgram(prog)
	if err != nil {
		return "", err
	}
	prog = transformed
	// 💡 非同期は全ターゲットでタスク型へ lowering する。
	// async な init だけは意味を統一できないため明示エラーにする。
	switch target {
	case "ruby", "php", "rust", "java", "csharp", "kotlin", "swift", "c", "cpp":
		if err := checkAsyncInit(prog, target); err != nil {
			return "", err
		}
	}
	// 💡 生成先の予約語と衝突する識別子は複製上で改名する（元ASTは保つ）
	prog = renameReservedIdents(cloneProgram(prog), target)
	markCapturedGlobals(prog, target)
	var info *typedInfo
	if target == "go" || target == "typescript" || target == "rust" || target == "java" ||
		target == "csharp" || target == "kotlin" || target == "swift" || target == "c" || target == "cpp" {
		info = buildTypedInfo(prog)
		prog, _ = addRuntimeChecks(prog, info)
	}
	g := &gen{target: target, info: info, vars: map[string]string{}}
	switch target {
	case "python", "javascript", "typescript", "ruby", "php":
		// 💡 静的/private/多重継承/宣言フィールドは平坦化生成で対応する
		g.classes = map[string]*Class{}
		for _, c := range collectClasses(prog) {
			g.classes[c.Name] = c
		}
		g.flatClasses = nativeFlatClasses(prog)
		if target == "php" {
			g.topVars = capturedTopVars(prog)
		}
		if target == "php" {
			g.line("<?php")
			g.sb.WriteString(phpPrelude)
		}
		// 💡 print/str/len と文字列連結の整形はインタプリタの stringify に
		// 合わせるため、各言語とも uni_str 系ヘルパーを同梱する
		switch target {
		case "python":
			g.sb.WriteString(pythonPrelude)
		case "javascript":
			g.sb.WriteString(jsPrelude)
		case "typescript":
			g.sb.WriteString(tsPrelude)
			g.sb.WriteString(tsCheckHelper)
		case "ruby":
			g.sb.WriteString(rubyPrelude)
		}
		if programHasCall(prog, "uniCheckType") {
			switch target {
			case "python":
				g.sb.WriteString(pythonCheckHelper)
			case "javascript":
				g.sb.WriteString(jsCheckHelper)
			case "ruby":
				g.sb.WriteString(rubyCheckHelper)
			case "php":
				g.sb.WriteString(phpCheckHelper)
			}
		}
		// 💡 Ruby/PHP は遅延実行タスクのヘルパーを同梱する
		if hasAsync(prog) && target == "ruby" {
			g.sb.WriteString(rubyAsyncPrelude)
		}
		if hasAsync(prog) && target == "php" {
			g.sb.WriteString(phpAsyncPrelude)
		}
		if hasAsync(prog) && (target == "python" || target == "javascript" || target == "typescript") {
			// 💡 トップレベル await のため本体を async 関数で包む
			if target == "python" {
				g.line("import asyncio")
			}
			for _, s := range prog.Stmts {
				switch s.(type) {
				case *Fn, *Class:
					if err := g.stmt(s); err != nil {
						return "", err
					}
				}
			}
			if target == "python" {
				g.line("async def __uni_main():")
			} else {
				g.line("(async () => {")
			}
			g.indent++
			hasBody := false
			for _, s := range prog.Stmts {
				switch s.(type) {
				case *Fn, *Class:
					continue
				}
				hasBody = true
				if err := g.stmt(s); err != nil {
					return "", err
				}
			}
			if !hasBody && target == "python" {
				g.line("pass")
			}
			g.indent--
			if target == "python" {
				g.line("asyncio.run(__uni_main())")
			} else {
				g.line("})();")
			}
			break
		}
		for _, s := range prog.Stmts {
			if err := g.stmt(s); err != nil {
				return "", err
			}
		}
	case "go":
		classes := effectiveClasses(prog)
		prog = lowerClasses(prog)
		g.sb.WriteString(goPrelude)
		g.sb.WriteString(goCheckHelper)
		if len(classes) > 0 {
			g.sb.WriteString(goDispatch(classes, info))
		}
		var fns []*Fn
		for _, s := range prog.Stmts {
			if f, ok := s.(*Fn); ok {
				fns = append(fns, f)
			}
			// 💡 静的フィールドはパッケージ変数として宣言し、初期化は
			// main 内のクラス定義位置で行う（実行順を保つ）
			if l, ok := s.(*Let); ok && l.Global {
				g.line("var " + l.Name + " any")
			}
		}
		for _, f := range fns {
			if err := g.stmt(f); err != nil {
				return "", err
			}
		}
		g.line("func main() {")
		g.indent++
		for _, s := range prog.Stmts {
			if _, ok := s.(*Fn); ok {
				continue
			}
			if l, ok := s.(*Let); ok && l.Global {
				v, err := g.expr(l.Val)
				if err != nil {
					return "", err
				}
				g.line(l.Name + " = " + v)
				continue
			}
			if err := g.stmt(s); err != nil {
				return "", err
			}
		}
		g.indent--
		g.line("}")
	case "rust", "java", "csharp":
		return generateTyped(prog, target, info)
	case "kotlin", "swift", "c", "cpp":
		return generateGen2(prog, target, info)
	default:
		return "", fmt.Errorf("未対応の変換先です: %s", target)
	}
	return g.sb.String(), nil
}

func (g *gen) ident(name string) string {
	if name == "this" {
		switch g.target {
		case "python", "ruby":
			return "self"
		case "php":
			return "$this"
		}
		return "this"
	}
	if g.target == "php" {
		return "$" + name
	}
	return name
}

// 💡 semi は文末セミコロンが要るターゲットで ";" を返す
func (g *gen) semi() string {
	if g.target == "javascript" || g.target == "typescript" || g.target == "php" {
		return ";"
	}
	return ""
}

// 💡 classRef は式がクラス名参照ならそのクラスを返す（同名変数での上書きは判別しない）
func (g *gen) classRef(n Node) *Class {
	id, ok := n.(*Ident)
	if !ok || g.classes == nil {
		return nil
	}
	return g.classes[id.Name]
}

// 💡 nativeMemberName は生成側メンバー名（private は定義クラス修飾）
func nativeMemberName(defining *Class, name, visibility string) string {
	if visibility == "private" {
		return privateMemberName(defining, name)
	}
	return name
}

// 💡 staticAccess は静的フィールド参照の生成形（定義クラス側で共有）
func (g *gen) staticAccess(defining *Class, f *StaticField) string {
	name := nativeMemberName(defining, f.Name, f.Visibility)
	switch g.target {
	case "ruby":
		return defining.Name + ".instance_variable_get(:@" + name + ")"
	case "php":
		return defining.Name + "::$" + name
	}
	return defining.Name + "." + name
}

// 💡 staticCall は静的メソッド呼び出しの生成形（定義クラス側で共有）
func (g *gen) staticCall(defining *Class, m *Fn, args []string) string {
	name := nativeMemberName(defining, m.Name, m.Visibility)
	if g.target == "php" {
		return defining.Name + "::" + name + "(" + strings.Join(args, ", ") + ")"
	}
	return defining.Name + "." + name + "(" + strings.Join(args, ", ") + ")"
}

// 💡 objExpr はメンバーアクセスのレシーバ式を生成する。
// PHP では (new C())->m() のように new へ括弧が要る。
func (g *gen) objExpr(n Node) (string, error) {
	o, err := g.expr(n)
	if err != nil {
		return "", err
	}
	if g.target == "php" {
		if call, ok := n.(*Call); ok && len(call.Name) > 0 && call.Name[0] >= 'A' && call.Name[0] <= 'Z' {
			return "(" + o + ")", nil
		}
	}
	return o, nil
}

// 💡 argSuffix は ", a, b" 形式の引数接尾辞を返す（無ければ ""）
func argSuffix(args []string) string {
	if len(args) == 0 {
		return ""
	}
	return ", " + strings.Join(args, ", ")
}

// 💡 superCall は super.method() を第一親の定義への直接呼び出しにする。
// 平坦化生成ではネイティブ継承が無いため、親クラスのメソッドを
// 現在のインスタンスへ束縛して呼ぶ形で線形化の意味を保つ。
func (g *gen) superCall(name string, args []string) (string, error) {
	parents := g.curDefining.ParentNames()
	if len(parents) == 0 {
		return "", fmt.Errorf("%s変換では親クラスが無い super は使えません", g.target)
	}
	parentName := parents[0]
	joined := strings.Join(args, ", ")
	if name == "init" {
		switch g.target {
		case "python":
			return parentName + "._uni_init(self" + argSuffix(args) + ")", nil
		case "javascript", "typescript":
			return parentName + ".prototype._uni_init.call(this" + argSuffix(args) + ")", nil
		case "ruby", "php":
			if !g.flat {
				// 💡 単純生成の子では親 initialize（フィールド初期化込み）を呼ぶ
				if g.target == "ruby" {
					return parentName + ".instance_method(:initialize).bind_call(self" + argSuffix(args) + ")", nil
				}
				return "(new ReflectionMethod(\"" + parentName + "\", \"__construct\"))->invoke($this" + argSuffix(args) + ")", nil
			}
			// 💡 平坦化では定義クラス修飾コピー（_uni_m_定義_init）を呼ぶ。
			// Ruby の bind_call / PHP の Reflection invoke はレシーバが
			// 宣言クラスのインスタンスでないと失敗するため使わない。
			definingName := parentName
			if parentCls := g.classes[parentName]; parentCls != nil {
				if def, _, found := resolveStaticMethod(parentCls, "init", g.classes); found {
					definingName = def.Name
				}
			}
			copyName := "_uni_m_" + definingName + "_init"
			if g.target == "ruby" {
				return "self.send(:" + copyName + argSuffix(args) + ")", nil
			}
			return "$this->" + copyName + "(" + joined + ")", nil
		}
	}
	// 💡 静的メソッドの super は定義クラスの静的呼び出しにする
	if parentCls := g.classes[parentName]; parentCls != nil {
		if defining, m, found := resolveStaticMethod(parentCls, name, g.classes); found {
			if m.Static {
				return g.staticCall(defining, m, args), nil
			}
			native := nativeMemberName(defining, name, m.Visibility)
			switch g.target {
			case "python":
				return parentName + "." + native + "(self" + argSuffix(args) + ")", nil
			case "javascript", "typescript":
				return parentName + ".prototype." + native + ".call(this" + argSuffix(args) + ")", nil
			case "ruby":
				if g.flat {
					return "self.send(:_uni_m_" + defining.Name + "_" + name + argSuffix(args) + ")", nil
				}
				return parentName + ".instance_method(:" + native + ").bind_call(self" + argSuffix(args) + ")", nil
			case "php":
				if g.flat {
					return "$this->_uni_m_" + defining.Name + "_" + name + "(" + joined + ")", nil
				}
				return "(new ReflectionMethod(\"" + parentName + "\", \"" + native + "\"))->invoke($this" + argSuffix(args) + ")", nil
			}
		}
	}
	_ = joined
	return "", fmt.Errorf("%s変換では super.%s の解決先がありません", g.target, name)
}

// 💡 goDispatch は lowering したクラスのメソッドディスパッチを生成する
func goDispatch(classes []*Class, info *typedInfo) string {
	var sb strings.Builder
	sb.WriteString("func uniCallMethod(obj any, name string, args ...any) any {\n")
	sb.WriteString("    m, _ := obj.(map[string]any)\n")
	sb.WriteString("    switch fmt.Sprintf(\"%v.%s\", m[\"__class\"], name) {\n")
	for _, c := range classes {
		for _, m := range c.Methods {
			if m.Name == "init" {
				continue
			}
			sig := info.methodSignature(c, m, "go")
			callArgs := []string{castGoExpr("obj", sigParam(sig, 0))}
			for i := range m.Params {
				typed := sigParam(sig, i+1)
				arg := fmt.Sprintf("args[%d]", i)
				if typed != "" && !typeContainsParam(typed, typeParamSet(sig.typeParams)) {
					arg = castGoExpr(arg, typed)
				}
				callArgs = append(callArgs, arg)
			}
			instantiation := ""
			if len(sig.typeParams) > 0 {
				anys := make([]string, len(sig.typeParams))
				for i := range anys {
					anys[i] = "any"
				}
				instantiation = "[" + strings.Join(anys, ", ") + "]"
			}
			sb.WriteString(fmt.Sprintf("    case %q:\n        return %s%s(%s)\n",
				c.Name+"."+m.Name, c.Name+"_"+m.Name, instantiation, strings.Join(callArgs, ", ")))
		}
	}
	sb.WriteString("    }\n    panic(\"未定義のメソッド: \" + name)\n}\n\n")
	return sb.String()
}

func (g *gen) block(stmts []Node) error {
	g.indent++
	if len(stmts) == 0 && g.target == "python" {
		g.line("pass")
	}
	for _, s := range stmts {
		if err := g.stmt(s); err != nil {
			return err
		}
	}
	g.indent--
	return nil
}

func (g *gen) stmt(s Node) error {
	if fn, ok := s.(*Fn); ok {
		// 💡 トップレベル関数はクラス文脈を引き継がない。lifting 済みラムダは
		// 定義クラスの private 解決のため DefiningClass を引き継ぐ
		savedDef, savedStatic, savedFlat := g.curDefining, g.curStatic, g.flat
		g.curDefining, g.curStatic, g.flat = nil, false, false
		if fn.DefiningClass != "" && g.classes != nil {
			g.curDefining = g.classes[fn.DefiningClass]
			g.flat = g.flatClasses[fn.DefiningClass]
		}
		defer func() { g.curDefining, g.curStatic, g.flat = savedDef, savedStatic, savedFlat }()
	}
	switch n := s.(type) {
	case *Let:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		typed := g.typedLetType(n)
		if typed != "" {
			g.vars[n.Name] = typed
		} else {
			delete(g.vars, n.Name)
		}
		switch g.target {
		case "javascript":
			g.line("let " + n.Name + " = " + v + ";")
		case "typescript":
			tsType := "any"
			if typed != "" {
				tsType = tsTypeName(typed, g.typeParams)
			}
			g.line("let " + n.Name + ": " + tsType + " = " + v + ";")
		case "go":
			if typed != "" {
				g.line("var " + n.Name + " " + goTypeName(typed, g.typeParams) + " = " + g.convertGo(n.Val, v, typed))
			} else {
				g.line("var " + n.Name + " any = " + v)
			}
			g.line("_ = " + n.Name)
		case "php":
			g.line("$" + n.Name + " = " + v + ";")
		default:
			g.line(n.Name + " = " + v)
		}
	case *Assign:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		// 💡 静的フィールド・private フィールドへの代入は定義クラス側へつなぐ
		if m, ok := n.Target.(*Member); ok && g.target != "go" {
			if cls := g.classRef(m.Obj); cls != nil {
				if defining, f, found := resolveStaticField(cls, m.Name, g.classes); found {
					name := nativeMemberName(defining, f.Name, f.Visibility)
					if g.target == "ruby" {
						g.line(defining.Name + ".instance_variable_set(:@" + name + ", " + v + ")")
					} else {
						g.line(g.staticAccess(defining, f) + " = " + v + g.semi())
					}
					return nil
				}
			}
			if isPrivateFieldOf(g.curDefining, m.Name) {
				name := privateMemberName(g.curDefining, m.Name)
				if g.target == "ruby" {
					if id, ok := m.Obj.(*Ident); ok && id.Name == "this" {
						g.line("@" + name + " = " + v)
						return nil
					}
					o, err := g.objExpr(m.Obj)
					if err != nil {
						return err
					}
					g.line(o + ".instance_variable_set(:@" + name + ", " + v + ")")
					return nil
				}
				o, err := g.objExpr(m.Obj)
				if err != nil {
					return err
				}
				sep := "."
				if g.target == "php" {
					sep = "->"
				}
				g.line(o + sep + name + " = " + v + g.semi())
				return nil
			}
		}
		if g.target == "go" {
			if idx, ok := n.Target.(*Index); ok {
				o, err := g.expr(idx.Obj)
				if err != nil {
					return err
				}
				iv, err := g.expr(idx.Idx)
				if err != nil {
					return err
				}
				g.line("uniSetIndex(" + o + ", " + iv + ", " + v + ")")
				return nil
			}
		}
		if g.target == "ruby" {
			if m, ok := n.Target.(*Member); ok {
				if id, ok := m.Obj.(*Ident); ok && id.Name == "this" {
					g.line("@" + m.Name + " = " + v)
					return nil
				}
			}
		}
		if g.target == "go" {
			if id, ok := n.Target.(*Ident); ok {
				if typed, has := g.vars[id.Name]; has && typed != "" {
					v = g.convertGo(n.Val, v, typed)
				}
			}
		}
		if g.target == "php" {
			if idx, ok := n.Target.(*Index); ok {
				if inner, ok := idx.Obj.(*Index); ok {
					if key, ok := inner.Idx.(*Str); ok && key.V == boxKey {
						boxExpr, err := g.expr(inner)
						if err != nil {
							return err
						}
						iv, err := g.expr(idx.Idx)
						if err != nil {
							return err
						}
						g.line("$__uniBoxTmp = " + boxExpr + ";")
						g.line("$__uniBoxTmp[" + iv + "] = " + v + ";")
						g.line(boxExpr + " = $__uniBoxTmp;")
						return nil
					}
				}
			}
		}
		t, err := g.expr(n.Target)
		if err != nil {
			return err
		}
		semi := ""
		if g.target == "javascript" || g.target == "typescript" || g.target == "php" {
			semi = ";"
		}
		g.line(t + " = " + v + semi)
	case *ExprStmt:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		semi := ""
		if g.target == "javascript" || g.target == "typescript" || g.target == "php" {
			semi = ";"
		}
		g.line(v + semi)
	case *If:
		c, err := g.expr(n.Cond)
		if err != nil {
			return err
		}
		switch g.target {
		case "python":
			g.line("if " + c + ":")
			if err := g.block(n.Then); err != nil {
				return err
			}
			if len(n.Else) > 0 {
				g.line("else:")
				return g.block(n.Else)
			}
		case "ruby":
			g.line("if " + c)
			if err := g.block(n.Then); err != nil {
				return err
			}
			if len(n.Else) > 0 {
				g.line("else")
				if err := g.block(n.Else); err != nil {
					return err
				}
			}
			g.line("end")
		default:
			cond := c
			if g.target == "go" {
				cond = "uniTruthy(" + c + ")"
			}
			g.line("if (" + cond + ") {")
			if err := g.block(n.Then); err != nil {
				return err
			}
			if len(n.Else) > 0 {
				g.line("} else {")
				if err := g.block(n.Else); err != nil {
					return err
				}
			}
			g.line("}")
		}
	case *While:
		c, err := g.expr(n.Cond)
		if err != nil {
			return err
		}
		switch g.target {
		case "python":
			g.line("while " + c + ":")
			return g.block(n.Body)
		case "ruby":
			g.line("while " + c)
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("end")
		case "go":
			g.line("for uniTruthy(" + c + ") {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
		default:
			g.line("while (" + c + ") {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
		}
	case *For:
		iter, err := g.expr(n.Iter)
		if err != nil {
			return err
		}
		switch g.target {
		case "python":
			g.line("for " + n.Var + " in " + iter + ":")
			return g.block(n.Body)
		case "ruby":
			g.line("for " + n.Var + " in " + iter)
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("end")
		case "php":
			g.line("foreach (" + iter + " as $" + n.Var + ") {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
		case "go":
			elemTyped := ""
			if g.info != nil {
				elemTyped = g.info.localTypeFor(g.qual, n.Var, "go", g.typeParams)
			}
			oldVar, hadVar := g.vars[n.Var]
			if elemTyped != "" {
				g.line("for _, _item := range uniList(" + iter + ") {")
				g.indent++
				g.line("var " + n.Var + " " + goTypeName(elemTyped, g.typeParams) + " = " + castGoExpr("_item", elemTyped))
				g.indent--
				g.vars[n.Var] = elemTyped
			} else {
				g.line("for _, " + n.Var + " := range uniList(" + iter + ") {")
				delete(g.vars, n.Var)
			}
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
			if hadVar {
				g.vars[n.Var] = oldVar
			} else {
				delete(g.vars, n.Var)
			}
		default:
			kw := "let"
			g.line("for (" + kw + " " + n.Var + " of " + iter + ") {")
			oldVar, hadVar := g.vars[n.Var]
			if g.info != nil && g.target == "typescript" {
				if elemTyped := g.info.localTypeFor(g.qual, n.Var, "typescript", g.typeParams); elemTyped != "" {
					g.vars[n.Var] = elemTyped
				} else {
					delete(g.vars, n.Var)
				}
			}
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
			if hadVar {
				g.vars[n.Var] = oldVar
			} else {
				delete(g.vars, n.Var)
			}
		}
	case *Fn:
		switch g.target {
		case "python":
			prefix := "def "
			if n.Async {
				prefix = "async def "
			}
			g.line(prefix + n.Name + "(" + strings.Join(n.Params, ", ") + "):")
			if len(n.Body) == 0 {
				g.indent++
				g.line("pass")
				g.indent--
				return nil
			}
			return g.block(n.Body)
		case "ruby":
			g.line("def " + n.Name + "(" + strings.Join(n.Params, ", ") + ")")
			if n.Async {
				if err := g.rubyAsyncBody(n.Body); err != nil {
					return err
				}
			} else if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("end")
		case "php":
			params := make([]string, len(n.Params))
			for i, p := range n.Params {
				params[i] = "$" + p
			}
			g.line("function " + n.Name + "(" + strings.Join(params, ", ") + ") {")
			if n.Async {
				if err := g.phpAsyncBody(n.Params, n.Body); err != nil {
					return err
				}
			} else if err := func() error {
				g.emitPhpGlobals(n.Params, n.Body)
				return g.block(n.Body)
			}(); err != nil {
				return err
			}
			g.line("}")
		case "go":
			sig := g.info.signatureFor(n, "go")
			params := make([]string, len(n.Params))
			for i, p := range n.Params {
				if typed := sigParam(sig, i); typed != "" {
					params[i] = p + " " + goTypeName(typed, sig.typeParams)
				} else {
					params[i] = p + " any"
				}
			}
			tp := ""
			if len(sig.typeParams) > 0 {
				parts := make([]string, len(sig.typeParams))
				for i, tpName := range sig.typeParams {
					parts[i] = tpName + " any"
				}
				tp = "[" + strings.Join(parts, ", ") + "]"
			}
			savedVars, savedQual, savedTP, savedReturn := g.vars, g.qual, g.typeParams, g.returnType
			g.vars = g.cloneVars()
			for i, p := range n.Params {
				if typed := sigParam(sig, i); typed != "" {
					g.vars[p] = typed
				} else {
					delete(g.vars, p)
				}
			}
			g.qual = sig.qual
			g.typeParams = sig.typeParams
			if n.Async {
				g.returnType = ""
				// 💡 async は chan any を返す goroutine へ lowering する
				g.line("func " + n.Name + tp + "(" + strings.Join(params, ", ") + ") chan any {")
				g.indent++
				g.line("_ch := make(chan any, 1)")
				g.line("go func() { _ch <- func() any {")
				g.indent++
				if err := g.block(n.Body); err != nil {
					return err
				}
				if !endsWithReturn(n.Body) {
					g.line("return nil")
				}
				g.indent--
				g.line("}() }()")
				g.line("return _ch")
				g.indent--
				g.line("}")
				g.vars, g.qual, g.typeParams, g.returnType = savedVars, savedQual, savedTP, savedReturn
				return nil
			}
			g.returnType = sig.returnType
			retType := "any"
			if sig.returnType != "" {
				retType = goTypeName(sig.returnType, sig.typeParams)
			}
			g.line("func " + n.Name + tp + "(" + strings.Join(params, ", ") + ") " + retType + " {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			if !endsWithReturn(n.Body) {
				g.line("    return nil")
			}
			g.line("}")
			g.vars, g.qual, g.typeParams, g.returnType = savedVars, savedQual, savedTP, savedReturn
		case "typescript":
			sig := g.info.signatureFor(n, "typescript")
			params := make([]string, len(n.Params))
			for i, p := range n.Params {
				if typed := sigParam(sig, i); typed != "" {
					params[i] = p + ": " + tsTypeName(typed, sig.typeParams)
				} else {
					params[i] = p + ": any"
				}
			}
			tp := ""
			if len(sig.typeParams) > 0 {
				tp = "<" + strings.Join(sig.typeParams, ", ") + ">"
			}
			prefix := "function "
			retType := "any"
			if sig.returnType != "" {
				retType = tsTypeName(sig.returnType, sig.typeParams)
			}
			if n.Async {
				prefix = "async function "
				retType = "Promise<" + retType + ">"
			}
			savedVars, savedQual, savedTP, savedReturn := g.vars, g.qual, g.typeParams, g.returnType
			g.vars = g.cloneVars()
			for i, p := range n.Params {
				if typed := sigParam(sig, i); typed != "" {
					g.vars[p] = typed
				} else {
					delete(g.vars, p)
				}
			}
			g.qual = sig.qual
			g.typeParams = sig.typeParams
			g.returnType = sig.returnType
			g.line(prefix + n.Name + tp + "(" + strings.Join(params, ", ") + "): " + retType + " {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
			g.vars, g.qual, g.typeParams, g.returnType = savedVars, savedQual, savedTP, savedReturn
		default:
			prefix := "function "
			if n.Async {
				prefix = "async function "
			}
			g.line(prefix + n.Name + "(" + strings.Join(n.Params, ", ") + ") {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
		}
	case *Return:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		if g.target == "go" && g.returnType != "" {
			v = g.convertGo(n.Val, v, g.returnType)
		}
		semi := ""
		if g.target != "python" && g.target != "ruby" && g.target != "go" {
			semi = ";"
		}
		g.line("return " + v + semi)
	case *Break:
		semi := ""
		if g.target == "javascript" || g.target == "typescript" || g.target == "php" {
			semi = ";"
		}
		g.line("break" + semi)
	case *Continue:
		if g.target == "ruby" {
			g.line("next")
		} else {
			semi := ""
			if g.target == "javascript" || g.target == "typescript" || g.target == "php" {
				semi = ";"
			}
			g.line("continue" + semi)
		}
	case *Class:
		return g.classStmt(n)
	case *Throw:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		switch g.target {
		case "python":
			g.line("raise Exception(" + v + ")")
		case "ruby":
			g.line("raise " + v)
		case "php":
			g.line("throw new Exception(" + v + ");")
		case "go":
			g.line("panic(" + v + ")")
		default:
			g.line("throw " + v + ";")
		}
	case *Try:
		return g.tryStmt(n)
	default:
		return fmt.Errorf("変換未対応の構文です: %T", s)
	}
	return nil
}

// 💡 rubyAsyncBody は async 本体を遅延実行 lambda に包んでタスクを返す。
// lambda 内の return は lambda 自体から戻るため意味が一致する。
func (g *gen) rubyAsyncBody(body []Node) error {
	g.indent++
	g.line("return UniTask.new(-> {")
	g.indent++
	for _, s := range body {
		if err := g.stmt(s); err != nil {
			return err
		}
	}
	if !endsWithExit(body) {
		g.line("nil")
	}
	g.indent--
	g.line("})")
	g.indent--
	return nil
}

// 💡 phpAsyncBody は async 本体を遅延実行クロージャに包んでタスクを返す。
// 引数は use で取り込み、メソッドでは $this が自動で束縛される。
func (g *gen) phpAsyncBody(params []string, body []Node) error {
	use := ""
	if len(params) > 0 {
		captured := make([]string, len(params))
		for i, p := range params {
			captured[i] = "$" + p
		}
		use = " use (" + strings.Join(captured, ", ") + ")"
	}
	g.indent++
	g.line("return new UniTask(function()" + use + " {")
	g.indent++
	if names := g.phpGlobalNames(params, body); len(names) > 0 {
		parts := make([]string, len(names))
		for i, name := range names {
			parts[i] = "$" + name
		}
		g.line("global " + strings.Join(parts, ", ") + ";")
	}
	for _, s := range body {
		if err := g.stmt(s); err != nil {
			return err
		}
	}
	g.indent--
	g.line("});")
	g.indent--
	return nil
}

// 📌 Ruby/PHP 生成コード用タスク（遅延実行・結果キャッシュ・例外は await 時）
const rubyAsyncPrelude = `class UniTask
    def initialize(fn)
        @fn = fn
        @done = false
        @running = false
        @val = nil
        @err = nil
    end
    def await
        if !@done
            raise "タスクの再帰的な await はできません" if @running
            @running = true
            begin
                @val = @fn.call
            rescue => e
                @err = e
            end
            @running = false
            @done = true
        end
        raise @err if @err
        @val
    end
    def to_s
        "<task>"
    end
end
def uni_await(v)
    v.is_a?(UniTask) ? v.await : v
end

`

// 📌 Python 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const pythonPrelude = `def uni_str(v):
    if v is None:
        return "null"
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        if v != v:
            return "NaN"
        if v == float("inf"):
            return "+Inf"
        if v == float("-inf"):
            return "-Inf"
        return str(int(v)) if v.is_integer() else repr(v)
    if isinstance(v, str):
        return v
    if isinstance(v, (list, tuple)):
        return "[" + ", ".join(uni_str(x) for x in v) + "]"
    if isinstance(v, dict):
        if "__uni_lambda" in v and "__uni_env" in v:
            return "<lambda>"
        return "{" + ", ".join(str(k) + ": " + uni_str(x) for k, x in v.items() if not str(k).startswith("_uni_priv_")) + "}"
    if type(v).__name__ == "coroutine":
        return "<task>"
    if hasattr(v, "__dict__"):
        return "{" + ", ".join(k + ": " + uni_str(x) for k, x in vars(v).items() if not k.startswith("_uni_priv_")) + "}"
    return str(v)
def uni_print(*args):
    print(" ".join(uni_str(a) for a in args))
def uni_len(v):
    if isinstance(v, (str, list, tuple, dict)):
        return len(v)
    if hasattr(v, "__dict__") and type(v).__name__ != "coroutine":
        return len([k for k in vars(v) if not k.startswith("_uni_priv_")])
    raise TypeError("len: 対象外の型です")
def uni_add(a, b):
    if isinstance(a, str) or isinstance(b, str):
        return uni_str(a) + uni_str(b)
    return a + b

`

// 📌 JavaScript 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const jsPrelude = `function uniStr(v) {
    if (v === null || v === undefined) return "null";
    if (typeof v === "boolean") return v ? "true" : "false";
    if (typeof v === "number") {
        if (v === Infinity) return "+Inf";
        if (v === -Infinity) return "-Inf";
        return String(v);
    }
    if (typeof v === "string") return v;
    if (Array.isArray(v)) return "[" + v.map(uniStr).join(", ") + "]";
    if (typeof v === "object") {
        if (typeof Promise !== "undefined" && v instanceof Promise) return "<task>";
        if ("__uni_lambda" in v && "__uni_env" in v) return "<lambda>";
        if (v instanceof Error) return v.message;
        const parts = [];
        for (const k of Object.keys(v)) {
            if (k.startsWith("_uni_priv_") || k === "__class" || k === "__typeArgs") continue;
            parts.push(k + ": " + uniStr(v[k]));
        }
        return "{" + parts.join(", ") + "}";
    }
    return String(v);
}
function uniPrint(...args) {
    console.log(args.map(uniStr).join(" "));
    return null;
}
function uniLen(v) {
    if (typeof v === "string") return [...v].length;
    if (Array.isArray(v)) return v.length;
    if (typeof v === "object" && v !== null && !(typeof Promise !== "undefined" && v instanceof Promise)) {
        return Object.keys(v).filter((k) => !k.startsWith("_uni_priv_") && k !== "__class" && k !== "__typeArgs").length;
    }
    throw new TypeError("len: 対象外の型です");
}
function uniAdd(a, b) {
    if (typeof a === "string" || typeof b === "string") return uniStr(a) + uniStr(b);
    return a + b;
}

`

// 📌 TypeScript 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const tsPrelude = `function uniStr(v: any): string {
    if (v === null || v === undefined) return "null";
    if (typeof v === "boolean") return v ? "true" : "false";
    if (typeof v === "number") {
        if (v === Infinity) return "+Inf";
        if (v === -Infinity) return "-Inf";
        return String(v);
    }
    if (typeof v === "string") return v;
    if (Array.isArray(v)) return "[" + v.map(uniStr).join(", ") + "]";
    if (typeof v === "object") {
        if (typeof Promise !== "undefined" && v instanceof Promise) return "<task>";
        if ("__uni_lambda" in v && "__uni_env" in v) return "<lambda>";
        if (v instanceof Error) return v.message;
        const parts: string[] = [];
        for (const k of Object.keys(v)) {
            if (k.startsWith("_uni_priv_") || k === "__class" || k === "__typeArgs") continue;
            parts.push(k + ": " + uniStr(v[k]));
        }
        return "{" + parts.join(", ") + "}";
    }
    return String(v);
}
function uniPrint(...args: any[]): any {
    console.log(args.map(uniStr).join(" "));
    return null;
}
function uniLen(v: any): number {
    if (typeof v === "string") return [...v].length;
    if (Array.isArray(v)) return v.length;
    if (typeof v === "object" && v !== null && !(typeof Promise !== "undefined" && v instanceof Promise)) {
        return Object.keys(v).filter((k) => !k.startsWith("_uni_priv_") && k !== "__class" && k !== "__typeArgs").length;
    }
    throw new TypeError("len: 対象外の型です");
}
function uniAdd(a: any, b: any): any {
    if (typeof a === "string" || typeof b === "string") return uniStr(a) + uniStr(b);
    return a + b;
}

`

// 📌 Ruby 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const rubyPrelude = `def uni_str(v)
    return "null" if v.nil?
    return v ? "true" : "false" if v.is_a?(TrueClass) || v.is_a?(FalseClass)
    if v.is_a?(Float)
        return "NaN" if v.nan?
        return "+Inf" if v == Float::INFINITY
        return "-Inf" if v == -Float::INFINITY
        return v.to_i.to_s if v == v.truncate
        return v.to_s
    end
    return v if v.is_a?(String)
    return "[" + v.map { |x| uni_str(x) }.join(", ") + "]" if v.is_a?(Array)
    if v.is_a?(Hash)
        return "<lambda>" if v.key?("__uni_lambda") && v.key?("__uni_env")
        parts = []
        v.each { |k, x| parts << (k.to_s + ": " + uni_str(x)) unless k.to_s.start_with?("_uni_priv_") }
        return "{" + parts.join(", ") + "}"
    end
    return "<task>" if defined?(UniTask) && v.is_a?(UniTask)
    return v.to_s if v.is_a?(Numeric)
    parts = []
    v.instance_variables.each do |name|
        key = name.to_s[1..-1]
        parts << (key + ": " + uni_str(v.instance_variable_get(name))) unless key.start_with?("_uni_priv_")
    end
    "{" + parts.join(", ") + "}"
end
def uni_print(*args)
    puts args.map { |a| uni_str(a) }.join(" ")
    nil
end
def uni_len(v)
    return v.length if v.is_a?(String) || v.is_a?(Array) || v.is_a?(Hash)
    if !v.nil? && !v.is_a?(TrueClass) && !v.is_a?(FalseClass) && !v.is_a?(Numeric) && !(defined?(UniTask) && v.is_a?(UniTask))
        return v.instance_variables.count { |name| !name.to_s[1..-1].start_with?("_uni_priv_") }
    end
    raise TypeError, "len: 対象外の型です"
end
def uni_add(a, b)
    return uni_str(a) + uni_str(b) if a.is_a?(String) || b.is_a?(String)
    a + b
end

`

// 📌 PHP 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const phpPrelude = `function uni_str($v) {
    if ($v === null) { return "null"; }
    if (is_bool($v)) { return $v ? "true" : "false"; }
    if ($v instanceof ArrayObject) { $v = $v->getArrayCopy(); }
    if (is_array($v) && isset($v["__uni_lambda"]) && isset($v["__uni_env"])) { return "<lambda>"; }
    if (is_float($v)) {
        if (is_nan($v)) { return "NaN"; }
        if (is_infinite($v)) { return $v > 0 ? "+Inf" : "-Inf"; }
        if (floor($v) === $v && abs($v) < 1e15) { return (string)(int)$v; }
        return (string)$v;
    }
    if (is_array($v)) {
        $parts = [];
        foreach ($v as $k => $x) { $parts[] = is_int($k) ? uni_str($x) : $k . ": " . uni_str($x); }
        $isList = $v === [] || array_keys($v) === range(0, count($v) - 1);
        return $isList ? "[" . implode(", ", $parts) . "]" : "{" . implode(", ", $parts) . "}";
    }
    if (is_object($v)) {
        if (method_exists($v, "__toString")) { return (string)$v; }
        $parts = [];
        foreach (get_object_vars($v) as $k => $x) {
            if (str_starts_with($k, "_uni_priv_")) { continue; }
            $parts[] = $k . ": " . uni_str($x);
        }
        return "{" . implode(", ", $parts) . "}";
    }
    return (string)$v;
}
function uni_print(...$args) {
    echo implode(" ", array_map("uni_str", $args)) . "\n";
    return null;
}
function uni_len($v) {
    if ($v instanceof ArrayObject) { $v = $v->getArrayCopy(); }
    if (is_string($v)) {
        $n = preg_match_all("/./us", $v);
        return $n === false ? strlen($v) : $n;
    }
    if (is_array($v)) { return count($v); }
    if (is_object($v) && !($v instanceof UniTask)) {
        $n = 0;
        foreach (get_object_vars($v) as $k => $x) {
            if (!str_starts_with($k, "_uni_priv_")) { $n++; }
        }
        return $n;
    }
    throw new TypeError("len: 対象外の型です");
}
function uni_add($a, $b) {
    if (is_string($a) || is_string($b)) { return uni_str($a) . uni_str($b); }
    return $a + $b;
}

`

const phpAsyncPrelude = `class UniTask {
    private $fn;
    private $done = false;
    private $running = false;
    private $val = null;
    private $err = null;
    public function __construct($fn) { $this->fn = $fn; }
    public function await() {
        if (!$this->done) {
            if ($this->running) { throw new Exception("タスクの再帰的な await はできません"); }
            $this->running = true;
            try { $this->val = ($this->fn)(); } catch (Throwable $e) { $this->err = $e; }
            $this->running = false;
            $this->done = true;
        }
        if ($this->err !== null) { throw $this->err; }
        return $this->val;
    }
    public function __toString() { return "<task>"; }
}
function uni_await($v) { return $v instanceof UniTask ? $v->await() : $v; }

`

func (g *gen) classStmt(n *Class) error {
	if g.flatClasses[n.Name] {
		return g.flatClassStmt(n)
	}
	savedDef, savedStatic, savedFlat := g.curDefining, g.curStatic, g.flat
	g.curDefining, g.curStatic, g.flat = n, false, false
	defer func() { g.curDefining, g.curStatic, g.flat = savedDef, savedStatic, savedFlat }()
	fields := classFields(n)
	switch g.target {
	case "python":
		parent := ""
		if n.Parent != "" {
			parent = "(" + n.Parent + ")"
		}
		g.line("class " + n.Name + parent + ":")
		g.indent++
		if len(n.Methods) == 0 {
			g.line("pass")
		}
		for _, m := range n.Methods {
			name := m.Name
			if name == "init" {
				name = "__init__"
			}
			params := append([]string{"self"}, m.Params...)
			prefix := "def "
			if m.Async {
				prefix = "async def "
			}
			g.line(prefix + name + "(" + strings.Join(params, ", ") + "):")
			if len(m.Body) == 0 {
				g.indent++
				g.line("pass")
				g.indent--
			} else if err := g.block(m.Body); err != nil {
				return err
			}
		}
		g.indent--
	case "javascript", "typescript":
		ext := ""
		if n.Parent != "" {
			ext = " extends " + n.Parent
			if g.target == "typescript" && len(n.ParentTypeArgs) > 0 && len(n.ParentTypeArgs[0]) > 0 {
				ext += "<" + strings.Join(n.ParentTypeArgs[0], ", ") + ">"
			}
		}
		tp := ""
		if g.target == "typescript" && len(n.TypeParams) > 0 {
			tp = "<" + strings.Join(n.TypeParams, ", ") + ">"
		}
		g.line("class " + n.Name + tp + ext + " {")
		g.indent++
		if g.target == "typescript" {
			for _, field := range fields {
				fieldType := "any"
				if t, ok := g.info.fields[n.Name+"."+field]; ok {
					if g.info.targetEligible("typescript", t, n.TypeParams, true) {
						fieldType = tsTypeName(t, n.TypeParams)
					}
				}
				g.line(field + "!: " + fieldType + ";")
			}
		}
		for _, m := range n.Methods {
			name := m.Name
			if name == "init" {
				name = "constructor"
			}
			params := m.Params
			prefix := ""
			if m.Async && name != "constructor" {
				prefix = "async "
			}
			if g.target == "typescript" {
				sig := g.info.signatureForQual(m, n.Name+"."+m.Name, "typescript")
				// 💡 クラス型パラメータはクラス宣言側で受ける
				methodTP := []string{}
				for _, tpName := range sig.typeParams {
					if !tpSetContains(n.TypeParams, tpName) {
						methodTP = append(methodTP, tpName)
					}
				}
				allTP := append(append([]string{}, n.TypeParams...), methodTP...)
				params = make([]string, len(m.Params))
				for i, p := range m.Params {
					if typed := sigParam(sig, i); typed != "" {
						params[i] = p + ": " + tsTypeName(typed, allTP)
					} else {
						params[i] = p + ": any"
					}
				}
				tpStr := ""
				if len(methodTP) > 0 && name != "constructor" {
					tpStr = "<" + strings.Join(methodTP, ", ") + ">"
				}
				retStr := ""
				if name != "constructor" {
					retType := "any"
					if sig.returnType != "" {
						retType = tsTypeName(sig.returnType, allTP)
					}
					if m.Async {
						retType = "Promise<" + retType + ">"
					}
					retStr = ": " + retType
				}
				savedVars, savedQual, savedTP, savedReturn := g.vars, g.qual, g.typeParams, g.returnType
				g.vars = g.cloneVars()
				for i, p := range m.Params {
					if typed := sigParam(sig, i); typed != "" {
						g.vars[p] = typed
					} else {
						delete(g.vars, p)
					}
				}
				thisType := n.Name
				if len(n.TypeParams) > 0 {
					thisType += "<" + strings.Join(n.TypeParams, ",") + ">"
				}
				g.vars["this"] = thisType
				g.qual = n.Name + "." + m.Name
				g.typeParams = allTP
				g.returnType = sig.returnType
				g.line(prefix + name + tpStr + "(" + strings.Join(params, ", ") + ")" + retStr + " {")
				if err := g.block(m.Body); err != nil {
					return err
				}
				g.line("}")
				g.vars, g.qual, g.typeParams, g.returnType = savedVars, savedQual, savedTP, savedReturn
				continue
			}
			g.line(prefix + name + "(" + strings.Join(params, ", ") + ") {")
			if err := g.block(m.Body); err != nil {
				return err
			}
			g.line("}")
		}
		g.indent--
		g.line("}")
	case "ruby":
		parent := ""
		if n.Parent != "" {
			parent = " < " + n.Parent
		}
		g.line("class " + n.Name + parent)
		g.indent++
		if len(fields) > 0 {
			attrs := make([]string, len(fields))
			for i, f := range fields {
				attrs[i] = ":" + f
			}
			g.line("attr_accessor " + strings.Join(attrs, ", "))
		}
		for _, m := range n.Methods {
			name := m.Name
			if name == "init" {
				name = "initialize"
			}
			g.line("def " + name + "(" + strings.Join(m.Params, ", ") + ")")
			if m.Async {
				if err := g.rubyAsyncBody(m.Body); err != nil {
					return err
				}
			} else if err := g.block(m.Body); err != nil {
				return err
			}
			g.line("end")
		}
		g.indent--
		g.line("end")
	case "php":
		ext := ""
		if n.Parent != "" {
			ext = " extends " + n.Parent
		}
		g.line("class " + n.Name + ext + " {")
		g.indent++
		for _, f := range fields {
			g.line("public $" + f + ";")
		}
		for _, m := range n.Methods {
			name := m.Name
			if name == "init" {
				name = "__construct"
			}
			params := make([]string, len(m.Params))
			for i, p := range m.Params {
				params[i] = "$" + p
			}
			g.line("public function " + name + "(" + strings.Join(params, ", ") + ") {")
			if m.Async {
				if err := g.phpAsyncBody(m.Params, m.Body); err != nil {
					return err
				}
			} else if err := func() error {
				g.emitPhpGlobals(m.Params, m.Body)
				return g.block(m.Body)
			}(); err != nil {
				return err
			}
			g.line("}")
		}
		g.indent--
		g.line("}")
	default:
		return fmt.Errorf("%s変換ではクラスは未対応です", g.target)
	}
	return nil
}

// 💡 ctxBlock は定義クラス文脈でメソッド本体を生成する
func (g *gen) ctxBlock(defining *Class, static bool, body []Node) error {
	savedDef, savedStatic, savedFlat := g.curDefining, g.curStatic, g.flat
	g.curDefining, g.curStatic, g.flat = defining, static, true
	err := g.block(body)
	g.curDefining, g.curStatic, g.flat = savedDef, savedStatic, savedFlat
	return err
}

// 💡 ctxExpr は定義クラス文脈で初期化子式を生成する
func (g *gen) ctxExpr(defining *Class, static bool, val Node) (string, error) {
	if val == nil {
		val = &Null{}
	}
	savedDef, savedStatic, savedFlat := g.curDefining, g.curStatic, g.flat
	g.curDefining, g.curStatic, g.flat = defining, static, true
	v, err := g.expr(val)
	g.curDefining, g.curStatic, g.flat = savedDef, savedStatic, savedFlat
	return v, err
}

// 💡 collectThisAssigns は this.x 代入のフィールド名を集める（動的フィールド宣言用）
func collectThisAssigns(stmts []Node, seen map[string]bool, out *[]string) {
	for _, s := range stmts {
		switch n := s.(type) {
		case *Assign:
			if m, ok := n.Target.(*Member); ok {
				if id, ok := m.Obj.(*Ident); ok && id.Name == "this" && !seen[m.Name] {
					seen[m.Name] = true
					*out = append(*out, m.Name)
				}
			}
		case *If:
			collectThisAssigns(n.Then, seen, out)
			collectThisAssigns(n.Else, seen, out)
		case *While:
			collectThisAssigns(n.Body, seen, out)
		case *For:
			collectThisAssigns(n.Body, seen, out)
		case *Try:
			collectThisAssigns(n.Body, seen, out)
			collectThisAssigns(n.Catch, seen, out)
			collectThisAssigns(n.Finally, seen, out)
		}
	}
}

// 💡 flatClassStmt は静的/private/多重継承/宣言フィールドを含むクラスを
// 継承平坦化して生成する。インスタンスメソッドは線形化順にコピーし、
// 静的メンバーは定義クラスにだけ置いて参照をそちらへつなぐことで
// 共有を保つ。private は定義クラス修飾名にすることで可視性を保つ。
// 宣言フィールドは継承チェーン全体分をコンストラクタで init 本体より
// 前に初期化し、init 本体は _uni_init に分けて super.init と分離する。
func (g *gen) flatClassStmt(n *Class) error {
	methods := effectiveMethodsOrigin(n, g.classes)
	var init *methodOrigin
	var instanceMethods []methodOrigin
	for i := range methods {
		mo := methods[i]
		if mo.Fn.Name == "init" && !mo.Fn.Static {
			init = &methods[i]
			continue
		}
		if !mo.Fn.Static {
			instanceMethods = append(instanceMethods, mo)
		}
	}
	if init != nil && init.Fn.Async {
		return fmt.Errorf("%s変換では async な init は未対応です", g.target)
	}
	var ownStatic []*Fn
	for _, m := range n.Methods {
		if m.Static {
			ownStatic = append(ownStatic, m)
		}
	}
	fields := fieldInitOrderOf(n, g.classes)
	// 💡 動的フィールド（this.x 代入のみ）は宣言済み・メソッド名と衝突しない分だけ拾う
	seen := map[string]bool{}
	for _, fo := range fields {
		seen[fo.Field.Name] = true
	}
	for _, mo := range methods {
		seen[mo.Fn.Name] = true
	}
	for _, f := range n.StaticFields {
		seen[f.Name] = true
	}
	var dynamic []string
	if init != nil {
		collectThisAssigns(init.Fn.Body, seen, &dynamic)
	}
	for _, mo := range instanceMethods {
		collectThisAssigns(mo.Fn.Body, seen, &dynamic)
	}
	initParams := []string{}
	if init != nil {
		initParams = init.Fn.Params
	}
	fieldName := func(fo fieldOrigin) string {
		return nativeMemberName(fo.Defining, fo.Field.Name, fo.Field.Visibility)
	}
	switch g.target {
	case "python":
		g.line("class " + n.Name + ":")
		g.indent++
		emitted := false
		if init != nil || len(fields) > 0 {
			g.line("def __init__(self" + argSuffix(initParams) + "):")
			g.indent++
			for _, fo := range fields {
				v, err := g.ctxExpr(fo.Defining, false, fo.Field.Val)
				if err != nil {
					return err
				}
				g.line("self." + fieldName(fo) + " = " + v)
			}
			if init != nil {
				g.line("self._uni_init(" + strings.Join(initParams, ", ") + ")")
			}
			g.indent--
			emitted = true
		}
		if init != nil {
			g.line("def _uni_init(self" + argSuffix(initParams) + "):")
			if len(init.Fn.Body) == 0 {
				g.indent++
				g.line("pass")
				g.indent--
			} else if err := g.ctxBlock(init.Defining, false, init.Fn.Body); err != nil {
				return err
			}
			emitted = true
		}
		for _, m := range ownStatic {
			g.line("@staticmethod")
			prefix := "def "
			if m.Async {
				prefix = "async def "
			}
			g.line(prefix + nativeMemberName(n, m.Name, m.Visibility) + "(" + strings.Join(m.Params, ", ") + "):")
			if len(m.Body) == 0 {
				g.indent++
				g.line("pass")
				g.indent--
			} else if err := g.ctxBlock(n, true, m.Body); err != nil {
				return err
			}
			emitted = true
		}
		for _, mo := range instanceMethods {
			prefix := "def "
			if mo.Fn.Async {
				prefix = "async def "
			}
			name := nativeMemberName(mo.Defining, mo.Fn.Name, mo.Fn.Visibility)
			g.line(prefix + name + "(self" + argSuffix(mo.Fn.Params) + "):")
			if len(mo.Fn.Body) == 0 {
				g.indent++
				g.line("pass")
				g.indent--
			} else if err := g.ctxBlock(mo.Defining, false, mo.Fn.Body); err != nil {
				return err
			}
			emitted = true
		}
		if !emitted {
			g.line("pass")
		}
		g.indent--
	case "javascript", "typescript":
		tp := ""
		if g.target == "typescript" && len(n.TypeParams) > 0 {
			tp = "<" + strings.Join(n.TypeParams, ", ") + ">"
		}
		typedParams := func(params []string) string {
			if g.target != "typescript" {
				return strings.Join(params, ", ")
			}
			out := make([]string, len(params))
			for i, p := range params {
				out[i] = p + ": any"
			}
			return strings.Join(out, ", ")
		}
		g.line("class " + n.Name + tp + " {")
		g.indent++
		for _, fo := range fields {
			v, err := g.ctxExpr(fo.Defining, false, fo.Field.Val)
			if err != nil {
				return err
			}
			if g.target == "typescript" {
				g.line(fieldName(fo) + ": any = " + v + ";")
			} else {
				g.line(fieldName(fo) + " = " + v + ";")
			}
		}
		if g.target == "typescript" {
			for _, d := range dynamic {
				g.line(d + ": any;")
			}
			for _, f := range n.StaticFields {
				g.line("static " + nativeMemberName(n, f.Name, f.Visibility) + ": any;")
			}
		}
		if init != nil {
			g.line("constructor(" + typedParams(initParams) + ") {")
			g.indent++
			g.line("this._uni_init(" + strings.Join(initParams, ", ") + ");")
			g.indent--
			g.line("}")
			g.line("_uni_init(" + typedParams(initParams) + ") {")
			if err := g.ctxBlock(init.Defining, false, init.Fn.Body); err != nil {
				return err
			}
			g.line("}")
		}
		for _, m := range ownStatic {
			prefix := "static "
			if m.Async {
				prefix = "static async "
			}
			g.line(prefix + nativeMemberName(n, m.Name, m.Visibility) + "(" + typedParams(m.Params) + ") {")
			if err := g.ctxBlock(n, true, m.Body); err != nil {
				return err
			}
			g.line("}")
		}
		for _, mo := range instanceMethods {
			prefix := ""
			if mo.Fn.Async {
				prefix = "async "
			}
			name := nativeMemberName(mo.Defining, mo.Fn.Name, mo.Fn.Visibility)
			g.line(prefix + name + "(" + typedParams(mo.Fn.Params) + ") {")
			if err := g.ctxBlock(mo.Defining, false, mo.Fn.Body); err != nil {
				return err
			}
			g.line("}")
		}
		g.indent--
		g.line("}")
	case "ruby":
		g.line("class " + n.Name)
		g.indent++
		var attrs []string
		for _, fo := range fields {
			if !fo.Field.IsPrivate() {
				attrs = append(attrs, ":"+fo.Field.Name)
			}
		}
		for _, d := range dynamic {
			attrs = append(attrs, ":"+d)
		}
		if len(attrs) > 0 {
			g.line("attr_accessor " + strings.Join(attrs, ", "))
		}
		if init != nil || len(fields) > 0 {
			g.line("def initialize(" + strings.Join(initParams, ", ") + ")")
			g.indent++
			for _, fo := range fields {
				v, err := g.ctxExpr(fo.Defining, false, fo.Field.Val)
				if err != nil {
					return err
				}
				g.line("@" + fieldName(fo) + " = " + v)
			}
			if init != nil {
				g.line("_uni_init(" + strings.Join(initParams, ", ") + ")")
			}
			g.indent--
			g.line("end")
		}
		if init != nil {
			g.line("def _uni_init(" + strings.Join(initParams, ", ") + ")")
			if err := g.ctxBlock(init.Defining, false, init.Fn.Body); err != nil {
				return err
			}
			g.line("end")
		}
		for _, m := range ownStatic {
			g.line("def self." + nativeMemberName(n, m.Name, m.Visibility) + "(" + strings.Join(m.Params, ", ") + ")")
			if err := g.rubyMethodBody(n, true, m); err != nil {
				return err
			}
			g.line("end")
		}
		var privates []string
		for _, mo := range instanceMethods {
			name := nativeMemberName(mo.Defining, mo.Fn.Name, mo.Fn.Visibility)
			g.line("def " + name + "(" + strings.Join(mo.Fn.Params, ", ") + ")")
			if err := g.rubyMethodBody(mo.Defining, false, mo.Fn); err != nil {
				return err
			}
			g.line("end")
			if mo.Fn.IsPrivate() {
				privates = append(privates, ":"+name)
			}
		}
		// 💡 super 解決用の定義クラス修飾コピー（影に隠れた親メソッド・init 含む）
		for _, mo := range chainMethods(n, g.classes) {
			copyName := "_uni_m_" + mo.Defining.Name + "_" + mo.Fn.Name
			g.line("def " + copyName + "(" + strings.Join(mo.Fn.Params, ", ") + ")")
			if err := g.rubyMethodBody(mo.Defining, false, mo.Fn); err != nil {
				return err
			}
			g.line("end")
			privates = append(privates, ":"+copyName)
		}
		if len(privates) > 0 {
			g.line("private " + strings.Join(privates, ", "))
		}
		g.indent--
		g.line("end")
	case "php":
		phpParams := func(params []string) string {
			out := make([]string, len(params))
			for i, p := range params {
				out[i] = "$" + p
			}
			return strings.Join(out, ", ")
		}
		g.line("class " + n.Name + " {")
		g.indent++
		for _, fo := range fields {
			g.line("public $" + fieldName(fo) + ";")
		}
		for _, d := range dynamic {
			g.line("public $" + d + ";")
		}
		for _, f := range n.StaticFields {
			g.line("public static $" + nativeMemberName(n, f.Name, f.Visibility) + ";")
		}
		if init != nil || len(fields) > 0 {
			g.line("public function __construct(" + phpParams(initParams) + ") {")
			g.indent++
			{
				var initExprs []Node
				for _, fo := range fields {
					if fo.Field.Val != nil {
						initExprs = append(initExprs, &ExprStmt{fo.Field.Val})
					}
				}
				if names := g.phpGlobalNames(initParams, initExprs); len(names) > 0 {
					parts := make([]string, len(names))
					for i, name := range names {
						parts[i] = "$" + name
					}
					g.line("global " + strings.Join(parts, ", ") + ";")
				}
			}
			for _, fo := range fields {
				v, err := g.ctxExpr(fo.Defining, false, fo.Field.Val)
				if err != nil {
					return err
				}
				g.line("$this->" + fieldName(fo) + " = " + v + ";")
			}
			if init != nil {
				g.line("$this->_uni_init(" + phpParams(initParams) + ");")
			}
			g.indent--
			g.line("}")
		}
		if init != nil {
			g.line("public function _uni_init(" + phpParams(initParams) + ") {")
			g.emitPhpGlobals(initParams, init.Fn.Body)
			if err := g.ctxBlock(init.Defining, false, init.Fn.Body); err != nil {
				return err
			}
			g.line("}")
		}
		for _, m := range ownStatic {
			g.line("public static function " + nativeMemberName(n, m.Name, m.Visibility) + "(" + phpParams(m.Params) + ") {")
			if err := g.phpMethodBody(n, true, m); err != nil {
				return err
			}
			g.line("}")
		}
		for _, mo := range instanceMethods {
			name := nativeMemberName(mo.Defining, mo.Fn.Name, mo.Fn.Visibility)
			g.line("public function " + name + "(" + phpParams(mo.Fn.Params) + ") {")
			if err := g.phpMethodBody(mo.Defining, false, mo.Fn); err != nil {
				return err
			}
			g.line("}")
		}
		// 💡 super 解決用の定義クラス修飾コピー（影に隠れた親メソッド・init 含む）
		for _, mo := range chainMethods(n, g.classes) {
			g.line("public function _uni_m_" + mo.Defining.Name + "_" + mo.Fn.Name + "(" + phpParams(mo.Fn.Params) + ") {")
			if err := g.phpMethodBody(mo.Defining, false, mo.Fn); err != nil {
				return err
			}
			g.line("}")
		}
		g.indent--
		g.line("}")
	default:
		return fmt.Errorf("%s変換ではクラスは未対応です", g.target)
	}
	// 💡 静的フィールド初期化はクラス定義直後に置く（自クラスの静的
	// メソッド参照や任意の初期化子式を全ターゲットで通すため）。
	for _, f := range n.StaticFields {
		v, err := g.ctxExpr(n, true, f.Val)
		if err != nil {
			return err
		}
		name := nativeMemberName(n, f.Name, f.Visibility)
		switch g.target {
		case "ruby":
			g.line(n.Name + ".instance_variable_set(:@" + name + ", " + v + ")")
		case "php":
			g.line(n.Name + "::$" + name + " = " + v + ";")
		default:
			g.line(n.Name + "." + name + " = " + v + g.semi())
		}
	}
	return nil
}

// 💡 chainMethods は継承チェーン上の全インスタンスメソッドを定義クラス付きで返す。
// 平坦化で影に隠れた親メソッドも super 解決用コピーとして必要になる。
func chainMethods(n *Class, byName map[string]*Class) []methodOrigin {
	var out []methodOrigin
	for _, cls := range classChainOf(n, byName) {
		for _, m := range cls.Methods {
			if !m.Static {
				out = append(out, methodOrigin{m, cls})
			}
		}
	}
	return out
}

// 💡 rubyMethodBody は文脈付きで Ruby メソッド本体を生成する（async 含む）
func (g *gen) rubyMethodBody(defining *Class, static bool, m *Fn) error {
	savedDef, savedStatic, savedFlat := g.curDefining, g.curStatic, g.flat
	g.curDefining, g.curStatic, g.flat = defining, static, true
	var err error
	if m.Async {
		err = g.rubyAsyncBody(m.Body)
	} else {
		err = g.block(m.Body)
	}
	g.curDefining, g.curStatic, g.flat = savedDef, savedStatic, savedFlat
	return err
}

// 💡 phpMethodBody は文脈付きで PHP メソッド本体を生成する（async 含む）
func (g *gen) phpMethodBody(defining *Class, static bool, m *Fn) error {
	savedDef, savedStatic, savedFlat := g.curDefining, g.curStatic, g.flat
	g.curDefining, g.curStatic, g.flat = defining, static, true
	var err error
	if m.Async {
		err = g.phpAsyncBody(m.Params, m.Body)
	} else {
		g.emitPhpGlobals(m.Params, m.Body)
		err = g.block(m.Body)
	}
	g.curDefining, g.curStatic, g.flat = savedDef, savedStatic, savedFlat
	return err
}

func (g *gen) tryStmt(n *Try) error {
	catchVar := n.CatchVar
	if catchVar == "" {
		catchVar = "_e"
	}
	hasCatch := n.HasCatch || n.Catch != nil
	hasFinally := len(n.Finally) > 0
	switch g.target {
	case "python":
		g.line("try:")
		if err := g.block(n.Body); err != nil {
			return err
		}
		if hasCatch {
			g.line("except Exception as _ex:")
			g.indent++
			g.line(catchVar + " = _ex.args[0] if _ex.args else str(_ex)")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
		}
		if hasFinally {
			g.line("finally:")
			return g.block(n.Finally)
		}
		return nil
	case "ruby":
		g.line("begin")
		if err := g.block(n.Body); err != nil {
			return err
		}
		if hasCatch {
			g.line("rescue => _ex")
			g.indent++
			g.line(catchVar + " = _ex.message")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
		}
		if hasFinally {
			g.line("ensure")
			if err := g.block(n.Finally); err != nil {
				return err
			}
		}
		g.line("end")
	case "php":
		g.line("try {")
		if err := g.block(n.Body); err != nil {
			return err
		}
		if hasCatch {
			g.line("} catch (Throwable $_ex) {")
			g.indent++
			g.line("$" + catchVar + " = $_ex->getMessage();")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
		}
		if hasFinally {
			g.line("} finally {")
			if err := g.block(n.Finally); err != nil {
				return err
			}
		}
		g.line("}")
	case "go":
		g.line("func() {")
		g.indent++
		if hasFinally {
			g.line("defer func() {")
			g.indent++
			if err := g.block(n.Finally); err != nil {
				return err
			}
			g.indent--
			g.line("}()")
		}
		if hasCatch {
			g.line("defer func() {")
			g.indent++
			g.line("if _r := recover(); _r != nil {")
			g.indent++
			g.line("var " + catchVar + " any = _r")
			g.line("_ = " + catchVar)
			if err := g.block(n.Catch); err != nil {
				return err
			}
			g.indent--
			g.line("}")
			g.indent--
			g.line("}()")
		}
		if err := g.block(n.Body); err != nil {
			return err
		}
		g.indent--
		g.line("}()")
	default:
		g.line("try {")
		if err := g.block(n.Body); err != nil {
			return err
		}
		if hasCatch {
			g.line("} catch (" + catchVar + ") {")
			if err := g.block(n.Catch); err != nil {
				return err
			}
		}
		if hasFinally {
			g.line("} finally {")
			if err := g.block(n.Finally); err != nil {
				return err
			}
		}
		g.line("}")
	}
	return nil
}

func (g *gen) expr(n Node) (string, error) {
	switch x := n.(type) {
	case *Await:
		v, err := g.expr(x.Val)
		if err != nil {
			return "", err
		}
		switch g.target {
		case "python", "javascript", "typescript":
			return "(await " + v + ")", nil
		case "go":
			return "uniAwait(" + v + ")", nil
		case "ruby", "php":
			return "uni_await(" + v + ")", nil
		}
		return "", fmt.Errorf("%s変換では非同期（async/await）は未対応です", g.target)
	case *Num:
		text := strconv.FormatFloat(x.V, 'g', -1, 64)
		if g.target == "go" && !strings.Contains(text, ".") && !strings.Contains(text, "e") {
			text += ".0"
		}
		return text, nil
	case *Str:
		return strconv.Quote(x.V), nil
	case *Bool:
		if g.target == "python" {
			if x.V {
				return "True", nil
			}
			return "False", nil
		}
		if x.V {
			return "true", nil
		}
		return "false", nil
	case *Null:
		switch g.target {
		case "python":
			return "None", nil
		case "ruby":
			return "nil", nil
		case "php":
			return "null", nil
		case "go":
			return "nil", nil
		}
		return "null", nil
	case *Ident:
		return g.ident(x.Name), nil
	case *List:
		parts := []string{}
		for _, e := range x.Elems {
			v, err := g.expr(e)
			if err != nil {
				return "", err
			}
			parts = append(parts, v)
		}
		if g.target == "go" {
			return "[]any{" + strings.Join(parts, ", ") + "}", nil
		}
		if g.target == "php" {
			return "[" + strings.Join(parts, ", ") + "]", nil
		}
		return "[" + strings.Join(parts, ", ") + "]", nil
	case *Dict:
		parts := []string{}
		for i, k := range x.Keys {
			v, err := g.expr(x.Vals[i])
			if err != nil {
				return "", err
			}
			switch g.target {
			case "python", "php":
				parts = append(parts, strconv.Quote(k)+": "+v)
				if g.target == "php" {
					parts[len(parts)-1] = strconv.Quote(k) + " => " + v
				}
			case "go":
				parts = append(parts, strconv.Quote(k)+": "+v)
			case "ruby":
				parts = append(parts, strconv.Quote(k)+" => "+v)
			default:
				parts = append(parts, strconv.Quote(k)+": "+v)
			}
		}
		if g.target == "go" {
			return "map[string]any{" + strings.Join(parts, ", ") + "}", nil
		}
		if g.target == "php" {
			// 💡 PHP の辞書は連想配列 ["k" => v]（{} は構文エラーになる）
			// 💡 PHP の配列は値コピーのため、キャプチャ箱だけ参照共有オブジェクトにする
			if len(x.Keys) == 1 && x.Keys[0] == boxKey {
				return "new ArrayObject([" + strings.Join(parts, ", ") + "])", nil
			}
			return "[" + strings.Join(parts, ", ") + "]", nil
		}
		return "{" + strings.Join(parts, ", ") + "}", nil
	case *Index:
		o, err := g.objExpr(x.Obj)
		if err != nil {
			return "", err
		}
		idx, err := g.expr(x.Idx)
		if err != nil {
			return "", err
		}
		if g.target == "go" {
			return "uniIndex(" + o + ", " + idx + ")", nil
		}
		return o + "[" + idx + "]", nil
	case *Unary:
		v, err := g.expr(x.V)
		if err != nil {
			return "", err
		}
		if g.target == "go" {
			if x.Op == "-" {
				return "uniNeg(" + v + ")", nil
			}
			return "(!uniTruthy(" + v + "))", nil
		}
		if x.Op == "!" && g.target == "python" {
			return "(not " + v + ")", nil
		}
		return "(" + x.Op + v + ")", nil
	case *Binary:
		l, err := g.expr(x.L)
		if err != nil {
			return "", err
		}
		r, err := g.expr(x.R)
		if err != nil {
			return "", err
		}
		op := x.Op
		if g.target == "go" {
			helpers := map[string]string{
				"+": "uniAdd", "-": "uniSub", "*": "uniMul", "/": "uniDiv",
				"%": "uniMod", "==": "uniEq", "!=": "uniNe", "<": "uniLt",
				"<=": "uniLe", ">": "uniGt", ">=": "uniGe",
			}
			if h, ok := helpers[op]; ok {
				return h + "(" + l + ", " + r + ")", nil
			}
			if op == "&&" {
				return "(uniTruthy(" + l + ") && uniTruthy(" + r + "))", nil
			}
			if op == "||" {
				return "(uniTruthy(" + l + ") || uniTruthy(" + r + "))", nil
			}
		}
		if g.target == "python" {
			if op == "&&" {
				op = "and"
			}
			if op == "||" {
				op = "or"
			}
		}
		if op == "+" {
			// 💡 文字列連結の整形をインタプリタへ合わせる（PHP の + は
			// 連結にならず、他言語も真偽値・リスト等の表示が異なる）
			switch g.target {
			case "python", "ruby", "php":
				return "uni_add(" + l + ", " + r + ")", nil
			case "javascript", "typescript":
				return "uniAdd(" + l + ", " + r + ")", nil
			}
		}
		return "(" + l + " " + op + " " + r + ")", nil
	case *Member:
		// 💡 ClassName.field は定義クラスの静的フィールド参照にする
		if cls := g.classRef(x.Obj); cls != nil {
			if defining, f, found := resolveStaticField(cls, x.Name, g.classes); found {
				return g.staticAccess(defining, f), nil
			}
		}
		// 💡 定義クラスのメソッド内からの private フィールド参照は修飾名へ
		if isPrivateFieldOf(g.curDefining, x.Name) {
			name := privateMemberName(g.curDefining, x.Name)
			if g.target == "ruby" {
				if id, ok := x.Obj.(*Ident); ok && id.Name == "this" {
					return "@" + name, nil
				}
				o, err := g.objExpr(x.Obj)
				if err != nil {
					return "", err
				}
				return o + ".instance_variable_get(:@" + name + ")", nil
			}
			o, err := g.objExpr(x.Obj)
			if err != nil {
				return "", err
			}
			if g.target == "php" {
				return o + "->" + name, nil
			}
			return o + "." + name, nil
		}
		if g.target == "ruby" {
			if id, ok := x.Obj.(*Ident); ok && id.Name == "this" {
				return "@" + x.Name, nil
			}
		}
		o, err := g.objExpr(x.Obj)
		if err != nil {
			return "", err
		}
		if g.target == "php" {
			return o + "->" + x.Name, nil
		}
		return o + "." + x.Name, nil
	case *MethodCall:
		args := []string{}
		for _, a := range x.Args {
			v, err := g.expr(a)
			if err != nil {
				return "", err
			}
			args = append(args, v)
		}
		joined := strings.Join(args, ", ")
		if id, ok := x.Obj.(*Ident); ok && id.Name == "super" {
			// 💡 平坦化生成（と Ruby）では第一親の定義へ直接つなぐ。
			// super は第一親のみで、多重継承の他親 init は自動実行しない。
			if (g.flat || g.target == "ruby") && g.curDefining != nil {
				return g.superCall(x.Name, args)
			}
			switch g.target {
			case "python":
				name := x.Name
				if name == "init" {
					name = "__init__"
				}
				return "super()." + name + "(" + joined + ")", nil
			case "javascript", "typescript":
				if x.Name == "init" {
					return "super(" + joined + ")", nil
				}
				return "super." + x.Name + "(" + joined + ")", nil
			case "ruby":
				if x.Name == "init" {
					return "super(" + joined + ")", nil
				}
				return "super." + x.Name + "(" + joined + ")", nil
			case "php":
				name := x.Name
				if name == "init" {
					name = "__construct"
				}
				return "parent::" + name + "(" + joined + ")", nil
			}
			return "", fmt.Errorf("%s変換では super は未対応です", g.target)
		}
		// 💡 ClassName.method() は定義クラスの静的メソッド呼び出しにする
		if cls := g.classRef(x.Obj); cls != nil {
			if defining, m, found := resolveStaticMethod(cls, x.Name, g.classes); found && m.Static {
				return g.staticCall(defining, m, args), nil
			}
		}
		o, err := g.objExpr(x.Obj)
		if err != nil {
			return "", err
		}
		// 💡 定義クラスのメソッド内からの private 呼び出しは修飾名へ
		if x.Name != "init" && isPrivateMethodOf(g.curDefining, x.Name) {
			name := privateMemberName(g.curDefining, x.Name)
			switch g.target {
			case "ruby":
				return o + ".send(:" + name + argSuffix(args) + ")", nil
			case "php":
				return o + "->" + name + "(" + joined + ")", nil
			}
			return o + "." + name + "(" + joined + ")", nil
		}
		// 💡 平坦化生成では init 本体を _uni_init に分ける
		if x.Name == "init" && g.flat && g.curDefining != nil {
			if g.target == "php" {
				return o + "->_uni_init(" + joined + ")", nil
			}
			return o + "._uni_init(" + joined + ")", nil
		}
		if g.target == "php" {
			return o + "->" + x.Name + "(" + joined + ")", nil
		}
		return o + "." + x.Name + "(" + joined + ")", nil
	case *Call:
		args := []string{}
		for _, a := range x.Args {
			v, err := g.expr(a)
			if err != nil {
				return "", err
			}
			args = append(args, v)
		}
		if g.target == "go" && g.info != nil && x.Name != "uniCheckType" {
			if x.Name == "__callMethod" && len(x.Args) >= 2 {
				if lit, ok := x.Args[1].(*Str); ok {
					paramTypes := g.info.methodParamTypes(x.Args[0], lit.V, g.vars, "go")
					for i, typed := range paramTypes {
						if typed != "" && i+2 < len(args) {
							args[i+2] = g.convertGo(x.Args[i+2], args[i+2], typed)
						}
					}
				}
			} else {
				paramTypes := g.info.callParamTypesForCall(x, g.vars, "go")
				// 💡 静的メソッド直接呼び出しは先頭 _this を除く
				offset := 0
				if len(paramTypes) == len(args)+1 {
					offset = 1
				}
				for i := range args {
					if i+offset < len(paramTypes) && paramTypes[i+offset] != "" {
						args[i] = g.convertGo(x.Args[i], args[i], paramTypes[i+offset])
					}
				}
			}
		}
		joined := strings.Join(args, ", ")
		if x.Name == "__callMethod" && g.target == "go" {
			return "uniCallMethod(" + joined + ")", nil
		}
		switch x.Name {
		case "print":
			switch g.target {
			case "python", "ruby", "php":
				return "uni_print(" + joined + ")", nil
			case "javascript", "typescript", "go":
				return "uniPrint(" + joined + ")", nil
			}
		case "len":
			switch g.target {
			case "python", "ruby", "php":
				return "uni_len(" + joined + ")", nil
			case "javascript", "typescript", "go":
				return "uniLen(" + joined + ")", nil
			}
		case "range":
			switch g.target {
			case "python":
				return "list(range(" + joined + "))", nil
			case "javascript", "typescript":
				return "Array.from({length: " + args[0] + "}, (_, i) => i)", nil
			case "ruby":
				return "(0..." + args[0] + ").to_a", nil
			case "php":
				return "range(0, " + args[0] + " - 1)", nil
			case "go":
				return "uniRange(" + joined + ")", nil
			}
		case "str":
			switch g.target {
			case "python", "ruby", "php":
				return "uni_str(" + joined + ")", nil
			case "javascript", "typescript", "go":
				return "uniStr(" + joined + ")", nil
			}
		case "int":
			switch g.target {
			case "python":
				return "int(" + joined + ")", nil
			case "javascript", "typescript":
				return "Math.trunc(Number(" + joined + "))", nil
			case "ruby":
				return "(" + args[0] + ").to_i", nil
			case "php":
				return "(int)(" + joined + ")", nil
			case "go":
				return "uniInt(" + joined + ")", nil
			}
		case "push":
			switch g.target {
			case "python":
				return "(" + args[0] + " + [" + args[1] + "])", nil
			case "javascript", "typescript":
				return "([...(" + args[0] + "), " + args[1] + "])", nil
			case "ruby":
				return "(" + args[0] + " + [" + args[1] + "])", nil
			case "php":
				return "array_merge(" + args[0] + ", [" + args[1] + "])", nil
			case "go":
				return "append(uniList(" + args[0] + "), " + args[1] + ")", nil
			}
		}
		if g.target == "ruby" && len(x.Name) > 0 && x.Name[0] >= 'A' && x.Name[0] <= 'Z' {
			return x.Name + ".new(" + joined + ")", nil
		}
		if (g.target == "javascript" || g.target == "typescript") && len(x.Name) > 0 && x.Name[0] >= 'A' && x.Name[0] <= 'Z' {
			return "new " + x.Name + "(" + joined + ")", nil
		}
		if g.target == "php" && len(x.Name) > 0 && x.Name[0] >= 'A' && x.Name[0] <= 'Z' {
			return "new " + x.Name + "(" + joined + ")", nil
		}
		return x.Name + "(" + joined + ")", nil
	}
	return "", fmt.Errorf("変換未対応の式です: %T", n)
}

// 💡 sigParam はシグネチャの i 番目の型付け引数型を返す
func sigParam(sig fnSig, i int) string {
	if i >= 0 && i < len(sig.paramTypes) {
		return sig.paramTypes[i]
	}
	return ""
}

// 💡 goTypeName は UniLang 型を Go 型名へ変換する
func goTypeName(t string, typeParams []string) string {
	t = normalizeType(t)
	if tpSetContains(typeParams, t) {
		return t
	}
	base, _ := typeBaseArgs(t)
	switch base {
	case "int", "float":
		return "float64"
	case "string":
		return "string"
	case "bool":
		return "bool"
	case "list":
		return "[]any"
	case "dict":
		return "map[string]any"
	default:
		return "map[string]any"
	}
}

// 💡 tsTypeName は UniLang 型を TypeScript 型名へ変換する
func tsTypeName(t string, typeParams []string) string {
	t = normalizeType(t)
	if t == "" || t == "unknown" || t == "any" {
		return "any"
	}
	if tpSetContains(typeParams, t) {
		return t
	}
	base, args := typeBaseArgs(t)
	switch base {
	case "int", "float":
		return "number"
	case "string":
		return "string"
	case "bool":
		return "boolean"
	case "null":
		return "null"
	case "void":
		return "void"
	case "list":
		if len(args) > 0 {
			return tsTypeName(args[0], typeParams) + "[]"
		}
		return "any[]"
	case "dict":
		if len(args) > 1 {
			return "Record<string, " + tsTypeName(args[1], typeParams) + ">"
		}
		return "Record<string, any>"
	default:
		if len(args) > 0 {
			parts := make([]string, len(args))
			for i, a := range args {
				parts[i] = tsTypeName(a, typeParams)
			}
			return base + "<" + strings.Join(parts, ", ") + ">"
		}
		return base
	}
}

// 💡 castGoExpr は汎用値式を型付け型へ変換する
func castGoExpr(expr string, want string) string {
	if want == "" {
		return expr
	}
	return expr + ".(" + goTypeName(want, nil) + ")"
}

// 💡 convertGo は式を型付け型の値として使える形へ変換する
func (g *gen) convertGo(node Node, expr string, want string) string {
	if want == "" {
		return expr
	}
	if typeContainsParam(want, allTypeParams(g.info.prog)) && !tpSetContains(g.typeParams, normalizeType(want)) {
		// 💡 解決できない型パラメータへの変換はしない
		if base, _ := typeBaseArgs(want); g.info.classes[base] == nil && !builtinTypes[base] {
			return expr
		}
	}
	switch x := node.(type) {
	case *Null:
		// 💡 nil.(map[string]any) は不正なため型付き nil にする（静的メソッドの _this 等）
		return goTypeName(want, nil) + "(nil)"
	case *Num:
		if (normalizeType(want) == "int" || normalizeType(want) == "float") &&
			!strings.Contains(expr, ".") && !strings.Contains(expr, "e") {
			return expr + ".0"
		}
		return expr
	case *Str, *Bool:
		return expr
	case *Ident:
		if typed, ok := g.vars[x.Name]; ok && typed != "" {
			return expr
		}
	case *List, *Dict:
		return expr
	case *Call:
		if x.Name == "uniCheckType" {
			return castGoExpr(expr, want)
		}
		// 💡 型付け戻り値の呼び出しはそのまま使える
		if g.info != nil {
			if fn, ok := g.info.fns[x.Name]; ok {
				if sig := g.info.signatureFor(fn, "go"); sig.returnType != "" && !fn.Async {
					return expr
				}
			}
			if _, isClass := g.info.classes[x.Name]; isClass {
				return expr
			}
		}
	}
	if tpSetContains(g.typeParams, normalizeType(want)) {
		return expr + ".(" + normalizeType(want) + ")"
	}
	return castGoExpr(expr, want)
}

// 💡 typedLetType は let 変数を型付けする場合の型を返す
func (g *gen) typedLetType(n *Let) string {
	if g.info == nil {
		return ""
	}
	if n.Name == "_this" && strings.HasSuffix(g.qual, ".init") {
		return clsNameOf(g.qual)
	}
	if n.Type != "" {
		if g.info.targetEligible(g.target, n.Type, g.typeParams, g.target != "c") {
			return normalizeType(n.Type)
		}
		return ""
	}
	if n.Global {
		if t := g.info.globalTypeFor(n.Name, g.target); t != "" {
			return t
		}
	}
	return g.info.localTypeFor(g.qual, n.Name, g.target, g.typeParams)
}

func (g *gen) cloneVars() map[string]string {
	out := map[string]string{}
	for k, v := range g.vars {
		out[k] = v
	}
	return out
}

// 💡 phpGlobalNames は関数本体で参照されるトップレベル変数のうち、
// 引数・ローカルで束縛されていないものを定義順に返す
func (g *gen) phpGlobalNames(params []string, body []Node) []string {
	if len(g.topVars) == 0 {
		return nil
	}
	bound := map[string]bool{}
	for _, p := range params {
		bound[p] = true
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
	var out []string
	for _, name := range g.topVars {
		if refs[name] && !bound[name] {
			out = append(out, name)
		}
	}
	return out
}

// 💡 emitPhpGlobals は関数・メソッド本体の先頭に global 宣言を出す
// （block の直前に呼ぶ。インデントは block と同じ深さに合わせる）
func (g *gen) emitPhpGlobals(params []string, body []Node) {
	names := g.phpGlobalNames(params, body)
	if len(names) == 0 {
		return
	}
	parts := make([]string, len(names))
	for i, name := range names {
		parts[i] = "$" + name
	}
	g.indent++
	g.line("global " + strings.Join(parts, ", ") + ";")
	g.indent--
}
