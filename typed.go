// 📌 静的型付けターゲット（Rust/Java/C#）生成
package main

import (
	"fmt"
	"strconv"
	"strings"
)

type typedGen struct {
	target string
	sb     strings.Builder
	indent int
	temp   int
	async  bool
	// 💡 globals は静的フィールド lowering 先の変数名集合（Rust thread_local 用）
	globals map[string]bool
}

func (g *typedGen) line(s string) {
	g.sb.WriteString(strings.Repeat("    ", g.indent) + s + "\n")
}
func (g *typedGen) semi() string { return ";" }

func generateTyped(prog *Program, target string, info *typedInfo) (string, error) {
	classes := effectiveClasses(prog)
	async := hasAsync(prog)
	prog = lowerClasses(prog)
	g := &typedGen{target: target, async: async}
	switch target {
	case "rust":
		g.sb.WriteString(rustPrelude)
		g.sb.WriteString(rustCheckHelper)
		if async {
			g.sb.WriteString(rustAsyncPrelude)
		}
	case "java":
		g.sb.WriteString(javaPreludeHead)
		g.sb.WriteString(javaCheckHelper)
		if async {
			g.sb.WriteString(javaAsyncPrelude)
		}
	case "csharp":
		g.sb.WriteString(csharpPreludeHead)
		g.sb.WriteString(csharpCheckHelper)
		if async {
			g.sb.WriteString(csharpAsyncPrelude)
		}
	}
	g.globals = map[string]bool{}
	for _, s := range prog.Stmts {
		if l, ok := s.(*Let); ok && l.Global {
			g.globals[l.Name] = true
			if target == "rust" {
				// 💡 Rust の静的フィールドは thread_local へ置く（V は Rc を含み
				// Sync でないため static にはできない）。初期化は main 内の
				// クラス定義位置で行い、実行順とトップレベル変数参照を保つ。
				g.line("thread_local! { static UNI_STATIC_" + l.Name + ": std::cell::RefCell<V> = std::cell::RefCell::new(V::Null); }")
			}
		}
	}
	var fns []*Fn
	for _, s := range prog.Stmts {
		if f, ok := s.(*Fn); ok {
			fns = append(fns, f)
		}
	}
	for _, f := range fns {
		if err := g.fn(f); err != nil {
			return "", err
		}
	}
	if len(classes) > 0 {
		g.dispatch(classes)
	}
	if target != "rust" {
		for _, s := range prog.Stmts {
			if l, ok := s.(*Let); ok && l.Global {
				if err := g.stmt(l); err != nil {
					return "", err
				}
			}
		}
	}
	switch target {
	case "rust":
		g.line("fn main() {")
		g.line("    std::panic::set_hook(Box::new(|_| {}));")
	case "java":
		g.line("public static void main(String[] args) {")
	case "csharp":
		g.line("static void Main() {")
	}
	g.indent++
	for _, s := range prog.Stmts {
		if _, ok := s.(*Fn); ok {
			continue
		}
		if l, ok := s.(*Let); ok && l.Global {
			// 💡 静的フィールド初期化はクラス定義位置で実行する
			v, err := g.expr(l.Val)
			if err != nil {
				return "", err
			}
			if target == "rust" {
				g.line("{ let _uni_v = " + v + "; UNI_STATIC_" + l.Name + ".with(|c| *c.borrow_mut() = _uni_v); }")
			} else {
				g.line(g.identName(l.Name) + " = " + v + ";")
			}
			continue
		}
		if err := g.stmt(s); err != nil {
			return "", err
		}
	}
	g.indent--
	g.line("}")
	if target == "java" || target == "csharp" {
		g.line("}")
	}
	return g.sb.String(), nil
}

func (g *typedGen) dispatch(classes []*Class) {
	switch g.target {
	case "rust":
		g.line("fn uni_call_method(obj: V, name: V, args: Vec<V>) -> V {")
		g.indent++
		g.line("match format!(\"{}.{}\", s(&index(obj.clone(), V::Str(\"__class\".to_string()))), s(&name)).as_str() {")
		for _, c := range classes {
			for _, m := range c.Methods {
				if m.Name == "init" {
					continue
				}
				callArgs := []string{"obj"}
				for i := range m.Params {
					callArgs = append(callArgs, fmt.Sprintf("args[%d].clone()", i))
				}
				g.line(fmt.Sprintf("%q => %s(%s),", c.Name+"."+m.Name, c.Name+"_"+m.Name, strings.Join(callArgs, ", ")))
			}
		}
		g.line("_ => panic!(\"未定義のメソッド\"),")
		g.line("}")
		g.indent--
		g.line("}")
	case "java":
		g.line("static Object callMethod(Object obj, Object name, Object... args) {")
		g.indent++
		g.line("switch (s(index(obj, \"__class\")) + \".\" + s(name)) {")
		for _, c := range classes {
			for _, m := range c.Methods {
				if m.Name == "init" {
					continue
				}
				callArgs := []string{"obj"}
				for i := range m.Params {
					callArgs = append(callArgs, fmt.Sprintf("args[%d]", i))
				}
				g.line(fmt.Sprintf("case %q: return %s(%s);", c.Name+"."+m.Name, c.Name+"_"+m.Name, strings.Join(callArgs, ", ")))
			}
		}
		g.line("default: throw new RuntimeException(\"未定義のメソッド\");")
		g.line("}")
		g.indent--
		g.line("}")
	case "csharp":
		g.line("static object CallMethod(object obj, object name, params object[] args) {")
		g.indent++
		g.line("switch (S(Index(obj, \"__class\")) + \".\" + S(name)) {")
		for _, c := range classes {
			for _, m := range c.Methods {
				if m.Name == "init" {
					continue
				}
				callArgs := []string{"obj"}
				for i := range m.Params {
					callArgs = append(callArgs, fmt.Sprintf("args[%d]", i))
				}
				g.line(fmt.Sprintf("case %q: return %s(%s);", c.Name+"."+m.Name, c.Name+"_"+m.Name, strings.Join(callArgs, ", ")))
			}
		}
		g.line("default: throw new Exception(\"未定義のメソッド\");")
		g.line("}")
		g.indent--
		g.line("}")
	}
}

// 💡 fnHeader は関数名と引数名から宣言行を作る
// 💡 identName はターゲット予約語をエスケープする
func (g *typedGen) identName(name string) string {
	switch g.target {
	case "csharp":
		switch name {
		case "abstract", "as", "base", "bool", "break", "byte", "case", "catch", "char", "checked", "class", "const", "continue", "decimal", "default", "delegate", "do", "double", "else", "enum", "event", "explicit", "extern", "false", "finally", "fixed", "float", "for", "foreach", "goto", "if", "implicit", "in", "int", "interface", "internal", "is", "lock", "long", "namespace", "new", "null", "object", "operator", "out", "override", "params", "private", "protected", "public", "readonly", "ref", "return", "sbyte", "sealed", "short", "sizeof", "stackalloc", "static", "string", "struct", "switch", "this", "throw", "true", "try", "typeof", "uint", "ulong", "unchecked", "unsafe", "ushort", "using", "virtual", "void", "volatile", "while":
			return "@" + name
		}
	case "java":
		switch name {
		case "abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class", "const", "continue", "default", "do", "double", "else", "enum", "extends", "final", "finally", "float", "for", "goto", "if", "implements", "import", "instanceof", "int", "interface", "long", "native", "new", "package", "private", "protected", "public", "return", "short", "static", "strictfp", "super", "switch", "synchronized", "this", "throw", "throws", "transient", "try", "void", "volatile", "while", "true", "false", "null", "var", "yield", "record", "sealed", "permits":
			return name + "_uni"
		}
	case "rust":
		switch name {
		case "as", "break", "const", "continue", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "static", "struct", "trait", "true", "type", "unsafe", "use", "where", "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try":
			return "r#" + name
		case "self", "Self", "super", "crate":
			return name + "_uni"
		}
	}
	return name
}

func (g *typedGen) fnHeader(name string, paramNames []string) string {
	params := make([]string, len(paramNames))
	for i, p := range paramNames {
		switch g.target {
		case "rust":
			params[i] = g.identName(p) + ": V"
		case "java":
			params[i] = "Object " + g.identName(p)
		case "csharp":
			params[i] = "object " + g.identName(p)
		}
	}
	switch g.target {
	case "rust":
		return "fn " + g.identName(name) + "(" + strings.Join(params, ", ") + ") -> V {"
	case "java":
		return "static Object " + g.identName(name) + "(" + strings.Join(params, ", ") + ") {"
	default:
		return "static object " + g.identName(name) + "(" + strings.Join(params, ", ") + ") {"
	}
}

func (g *typedGen) fn(f *Fn) error {
	if f.Async {
		return g.asyncFn(f)
	}
	g.line(g.fnHeader(f.Name, f.Params))
	g.indent++
	abrupt := false
	for _, s := range f.Body {
		if err := g.stmt(s); err != nil {
			return err
		}
		if g.target == "java" && endsWithExit([]Node{s}) {
			abrupt = true
			break
		}
	}
	if !abrupt && !endsWithExit(f.Body) {
		if g.target == "rust" {
			g.line("V::Null")
		} else {
			g.line("return null;")
		}
	}
	g.indent--
	g.line("}")
	return nil
}

// 💡 asyncFn は本体を impl 関数へ分け、呼び出し側は遅延実行タスクを返す。
// 本体は await 時まで実行されず、例外も await 時点で伝播する。
func (g *typedGen) asyncFn(f *Fn) error {
	implParams := f.Params
	if g.target == "rust" {
		// 💡 Rust は引数への代入を許すため可変ローカルへ受け直す
		implParams = make([]string, len(f.Params))
		for i, p := range f.Params {
			implParams[i] = p + "__uni_arg"
		}
	}
	g.line(g.fnHeader(asyncImplName(f.Name), implParams))
	g.indent++
	if g.target == "rust" {
		for _, p := range f.Params {
			g.line("let mut " + g.identName(p) + ": V = " + g.identName(p+"__uni_arg") + ";")
		}
	}
	for _, s := range f.Body {
		if err := g.stmt(s); err != nil {
			return err
		}
	}
	if !endsWithExit(f.Body) {
		if g.target == "rust" {
			g.line("V::Null")
		} else {
			g.line("return null;")
		}
	}
	g.indent--
	g.line("}")
	g.line(g.fnHeader(f.Name, f.Params))
	g.indent++
	escapedParams := make([]string, len(f.Params))
	for i, p := range f.Params {
		escapedParams[i] = g.identName(p)
	}
	joined := strings.Join(escapedParams, ", ")
	switch g.target {
	case "rust":
		g.line("return uni_make_task(Box::new(move || " + g.identName(asyncImplName(f.Name)) + "(" + joined + ")));")
	case "java":
		g.line("return new UniTask(() -> " + g.identName(asyncImplName(f.Name)) + "(" + joined + "));")
	case "csharp":
		g.line("return new UniTask(() => " + g.identName(asyncImplName(f.Name)) + "(" + joined + "));")
	}
	g.indent--
	g.line("}")
	return nil
}

func (g *typedGen) block(stmts []Node) error {
	g.indent++
	for _, s := range stmts {
		if err := g.stmt(s); err != nil {
			return err
		}
		if g.target == "java" && endsWithExit([]Node{s}) {
			break
		}
	}
	g.indent--
	return nil
}

func (g *typedGen) truthyWrap(c string) string {
	switch g.target {
	case "rust":
		return "truthy(&" + c + ")"
	case "java":
		return "truthy(" + c + ")"
	case "csharp":
		return "Truthy(" + c + ")"
	}
	return c
}

func (g *typedGen) stmt(s Node) error {
	switch n := s.(type) {
	case *Let:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		switch g.target {
		case "rust":
			g.line("let mut " + g.identName(n.Name) + ": V = " + v + ";")
		case "java":
			if n.Global {
				g.line("static Object " + g.identName(n.Name) + ";")
			} else {
				g.line("Object " + g.identName(n.Name) + " = " + v + ";")
			}
		case "csharp":
			if n.Global {
				g.line("static object " + g.identName(n.Name) + ";")
			} else {
				g.line("object " + g.identName(n.Name) + " = " + v + ";")
			}
		}
	case *Assign:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		if id, ok := n.Target.(*Ident); ok {
			if g.target == "rust" && g.globals[id.Name] {
				// 💡 右辺を先に評価してから借りる（C.count = C.count + 1 対策）
				g.line("{ let _uni_v = " + v + "; UNI_STATIC_" + id.Name + ".with(|c| *c.borrow_mut() = _uni_v); }")
			} else {
				g.line(g.identName(id.Name) + " = " + v + ";")
			}
		} else if idx, ok := n.Target.(*Index); ok {
			o, err := g.expr(idx.Obj)
			if err != nil {
				return err
			}
			iv, err := g.expr(idx.Idx)
			if err != nil {
				return err
			}
			switch g.target {
			case "rust":
				g.line("setindex(" + o + ", " + iv + ", " + v + ");")
			case "java":
				g.line("setindex(" + o + ", " + iv + ", " + v + ");")
			case "csharp":
				g.line("SetIndex(" + o + ", " + iv + ", " + v + ");")
			}
		} else {
			return fmt.Errorf("%s変換では添字代入は未対応です", g.target)
		}
	case *ExprStmt:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		g.line(v + ";")
	case *If:
		c, err := g.expr(n.Cond)
		if err != nil {
			return err
		}
		if g.target == "rust" {
			g.line("if " + g.truthyWrap(c) + " {")
		} else {
			g.line("if (" + g.truthyWrap(c) + ") {")
		}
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
	case *While:
		c, err := g.expr(n.Cond)
		if err != nil {
			return err
		}
		if g.target == "rust" {
			g.line("while " + g.truthyWrap(c) + " {")
		} else {
			g.line("while (" + g.truthyWrap(c) + ") {")
		}
		if err := g.block(n.Body); err != nil {
			return err
		}
		g.line("}")
	case *For:
		iter, err := g.expr(n.Iter)
		if err != nil {
			return err
		}
		switch g.target {
		case "rust":
			g.line("for " + g.identName(n.Var) + " in list(" + iter + ") {")
		case "java":
			g.line("for (Object " + g.identName(n.Var) + " : list(" + iter + ")) {")
		case "csharp":
			g.line("foreach (object " + g.identName(n.Var) + " in ListOf(" + iter + ")) {")
		}
		if err := g.block(n.Body); err != nil {
			return err
		}
		g.line("}")
	case *Return:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		if g.target == "rust" {
			g.line("return " + v + ";")
		} else {
			g.line("return " + v + ";")
		}
	case *Break:
		g.line("break;")
	case *Continue:
		g.line("continue;")
	case *Throw:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		switch g.target {
		case "rust":
			g.line("panic!(\"{}\", s(&" + v + "));")
		case "java":
			g.line("throw new RuntimeException(s(" + v + "));")
		case "csharp":
			g.line("throw new Exception(S(" + v + "));")
		}
	case *Try:
		catchVar := n.CatchVar
		if catchVar == "" {
			catchVar = "_e"
		}
		switch g.target {
		case "rust":
			g.line("match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("})) {")
			g.indent++
			g.line("Ok(_) => {}")
			g.line("Err(_ex) => {")
			g.indent++
			g.line("let mut " + g.identName(catchVar) + ": V = V::Str(if let Some(x) = _ex.downcast_ref::<String>() { x.clone() } else if let Some(x) = _ex.downcast_ref::<&str>() { x.to_string() } else { String::new() });")
			for _, st := range n.Catch {
				if err := g.stmt(st); err != nil {
					return err
				}
			}
			g.indent--
			g.line("}")
			g.indent--
			g.line("}")
			if len(n.Finally) > 0 {
				g.line("{")
				if err := g.block(n.Finally); err != nil {
					return err
				}
				g.line("}")
			}
		case "java":
			g.temp++
			exName := "_ex" + strconv.Itoa(g.temp)
			g.line("try {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("} catch (RuntimeException " + exName + ") {")
			g.indent++
			g.line("Object " + g.identName(catchVar) + " = " + exName + ".getMessage();")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
			if len(n.Finally) > 0 {
				g.line("} finally {")
				if err := g.block(n.Finally); err != nil {
					return err
				}
			}
			g.line("}")
		case "csharp":
			g.temp++
			exName := "_ex" + strconv.Itoa(g.temp)
			g.line("try {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("} catch (Exception " + exName + ") {")
			g.indent++
			g.line("object " + g.identName(catchVar) + " = " + exName + ".Message;")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
			if len(n.Finally) > 0 {
				g.line("} finally {")
				if err := g.block(n.Finally); err != nil {
					return err
				}
			}
			g.line("}")
		}
	default:
		return fmt.Errorf("変換未対応の構文です: %T", s)
	}
	return nil
}

func (g *typedGen) num(v float64) string {
	s := strconv.FormatFloat(v, 'g', -1, 64)
	switch g.target {
	case "rust":
		if !strings.Contains(s, ".") {
			s += ".0"
		}
		return "V::Num(" + s + ")"
	case "java":
		if !strings.Contains(s, ".") {
			s += ".0"
		}
		return s
	case "csharp":
		if !strings.Contains(s, ".") {
			s += ".0"
		}
		return s
	}
	return s
}

func (g *typedGen) expr(n Node) (string, error) {
	switch x := n.(type) {
	case *Await:
		v, err := g.expr(x.Val)
		if err != nil {
			return "", err
		}
		switch g.target {
		case "rust":
			return "uni_await(" + v + ")", nil
		case "java":
			return "uniAwait(" + v + ")", nil
		default:
			return "UniAwait(" + v + ")", nil
		}
	case *Num:
		return g.num(x.V), nil
	case *Str:
		if g.target == "rust" {
			return "V::Str(" + strconv.Quote(x.V) + ".to_string())", nil
		}
		return strconv.Quote(x.V), nil
	case *Bool:
		if g.target == "rust" {
			return fmt.Sprintf("V::Bool(%v)", x.V), nil
		}
		return fmt.Sprintf("%v", x.V), nil
	case *Null:
		if g.target == "rust" {
			return "V::Null", nil
		}
		return "null", nil
	case *Ident:
		if g.target == "rust" {
			if g.globals[x.Name] {
				return "UNI_STATIC_" + x.Name + ".with(|c| c.borrow().clone())", nil
			}
			return g.identName(x.Name) + ".clone()", nil
		}
		return g.identName(x.Name), nil
	case *List:
		parts := []string{}
		for _, e := range x.Elems {
			v, err := g.expr(e)
			if err != nil {
				return "", err
			}
			parts = append(parts, v)
		}
		switch g.target {
		case "rust":
			return "V::List(std::rc::Rc::new(std::cell::RefCell::new(vec![" + strings.Join(parts, ", ") + "])))", nil
		case "java":
			return "listOf(" + strings.Join(parts, ", ") + ")", nil
		case "csharp":
			return "ListLit(" + strings.Join(parts, ", ") + ")", nil
		}
	case *Dict:
		parts := []string{}
		for i, k := range x.Keys {
			v, err := g.expr(x.Vals[i])
			if err != nil {
				return "", err
			}
			switch g.target {
			case "rust":
				parts = append(parts, "("+strconv.Quote(k)+".to_string(), "+v+")")
			case "java", "csharp":
				parts = append(parts, strconv.Quote(k)+", "+v)
			}
		}
		switch g.target {
		case "rust":
			return "V::Dict(std::rc::Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::from([" + strings.Join(parts, ", ") + "]))))", nil
		case "java":
			return "dictOf(" + strings.Join(parts, ", ") + ")", nil
		case "csharp":
			return "DictOf(" + strings.Join(parts, ", ") + ")", nil
		}
		return "", fmt.Errorf("%s変換では辞書は未対応です", g.target)
	case *Index:
		o, err := g.expr(x.Obj)
		if err != nil {
			return "", err
		}
		idx, err := g.expr(x.Idx)
		if err != nil {
			return "", err
		}
		switch g.target {
		case "rust":
			return "index(" + o + ", " + idx + ")", nil
		case "java":
			return "index(" + o + ", " + idx + ")", nil
		case "csharp":
			return "Index(" + o + ", " + idx + ")", nil
		}
	case *Unary:
		v, err := g.expr(x.V)
		if err != nil {
			return "", err
		}
		if x.Op == "-" {
			switch g.target {
			case "rust":
				return "neg(" + v + ")", nil
			case "java":
				return "neg(" + v + ")", nil
			case "csharp":
				return "Neg(" + v + ")", nil
			}
		}
		if g.target == "rust" {
			return "V::Bool(!" + g.truthyWrap(v) + ")", nil
		}
		return "(!" + g.truthyWrap(v) + ")", nil
	case *Binary:
		l, err := g.expr(x.L)
		if err != nil {
			return "", err
		}
		r, err := g.expr(x.R)
		if err != nil {
			return "", err
		}
		if x.Op == "&&" || x.Op == "||" {
			if g.target == "rust" {
				return "V::Bool(" + g.truthyWrap(l) + " " + x.Op + " " + g.truthyWrap(r) + ")", nil
			}
			return "(" + g.truthyWrap(l) + " " + x.Op + " " + g.truthyWrap(r) + ")", nil
		}
		names := map[string][3]string{
			"+": {"add", "add", "Add"}, "-": {"sub", "sub", "Sub"},
			"*": {"mul", "mul", "Mul"}, "/": {"div", "div", "Div"},
			"%": {"modv", "modv", "Mod"}, "==": {"eq", "eq", "Eq"},
			"!=": {"ne", "ne", "Ne"}, "<": {"lt", "lt", "Lt"},
			"<=": {"le", "le", "Le"}, ">": {"gt", "gt", "Gt"},
			">=": {"ge", "ge", "Ge"},
		}
		idx := map[string]int{"rust": 0, "java": 1, "csharp": 2}[g.target]
		return names[x.Op][idx] + "(" + l + ", " + r + ")", nil
	case *Call:
		args := []string{}
		for _, a := range x.Args {
			v, err := g.expr(a)
			if err != nil {
				return "", err
			}
			args = append(args, v)
		}
		joined := strings.Join(args, ", ")
		if x.Name == "__callMethod" {
			switch g.target {
			case "rust":
				rest := "vec![]"
				if len(args) > 2 {
					rest = "vec![" + strings.Join(args[2:], ", ") + "]"
				}
				return "uni_call_method(" + args[0] + ", " + args[1] + ", " + rest + ")", nil
			case "java":
				return "callMethod(" + joined + ")", nil
			case "csharp":
				return "CallMethod(" + joined + ")", nil
			}
		}
		switch x.Name {
		case "print":
			switch g.target {
			case "rust":
				if g.async {
					// 💡 タスクは辞書マーカーで表すため表示だけ差し替える
					wrapped := make([]string, len(args))
					for i, a := range args {
						wrapped[i] = "uni_task_str(" + a + ")"
					}
					return "printv(vec![" + strings.Join(wrapped, ", ") + "])", nil
				}
				return "printv(vec![" + joined + "])", nil
			case "java":
				return "printv(" + joined + ")", nil
			case "csharp":
				return "Print(" + joined + ")", nil
			}
		case "len":
			switch g.target {
			case "rust":
				return "lenv(" + joined + ")", nil
			case "java":
				return "lenv(" + joined + ")", nil
			case "csharp":
				return "Len(" + joined + ")", nil
			}
		case "range":
			switch g.target {
			case "rust":
				return "rangev(" + joined + ")", nil
			case "java":
				return "rangev(" + joined + ")", nil
			case "csharp":
				return "Range(" + joined + ")", nil
			}
		case "str":
			switch g.target {
			case "rust":
				if g.async && len(args) > 0 {
					return "strv(uni_task_str(" + args[0] + "))", nil
				}
				return "strv(" + joined + ")", nil
			case "java":
				return "strv(" + joined + ")", nil
			case "csharp":
				return "Str(" + joined + ")", nil
			}
		case "int":
			switch g.target {
			case "rust":
				return "intv(" + joined + ")", nil
			case "java":
				return "intv(" + joined + ")", nil
			case "csharp":
				return "Int(" + joined + ")", nil
			}
		case "push":
			switch g.target {
			case "rust":
				return "pushv(" + joined + ")", nil
			case "java":
				return "pushv(" + joined + ")", nil
			case "csharp":
				return "Push(" + joined + ")", nil
			}
		}
		return g.identName(x.Name) + "(" + joined + ")", nil
	}
	return "", fmt.Errorf("変換未対応の式です: %T", n)
}

// 📌 Rust/Java/C# 生成コード用タスク（遅延実行・結果キャッシュ・例外は await 時）
const rustAsyncPrelude = `struct UniTaskState { run: Option<Box<dyn FnOnce() -> V>>, done: bool, running: bool, val: V, err: Option<String> }
thread_local! {
    static UNI_TASKS: std::cell::RefCell<std::collections::HashMap<i64, std::rc::Rc<std::cell::RefCell<UniTaskState>>>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static UNI_TASK_NEXT: std::cell::Cell<i64> = std::cell::Cell::new(1);
}
fn uni_make_task(run: Box<dyn FnOnce() -> V>) -> V {
    let id = UNI_TASK_NEXT.with(|c| { let id = c.get(); c.set(id + 1); id });
    let state = std::rc::Rc::new(std::cell::RefCell::new(UniTaskState { run: Some(run), done: false, running: false, val: V::Null, err: None }));
    UNI_TASKS.with(|m| { m.borrow_mut().insert(id, state); });
    V::Dict(std::rc::Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::from([("__uni_task".to_string(), V::Num(id as f64)), ("__uni_task_magic".to_string(), V::Str("uni-task".to_string()))]))))
}
fn uni_task_id(v: &V) -> Option<i64> {
    if let V::Dict(m) = v {
        let m = m.borrow();
        if matches!(m.get("__uni_task_magic"), Some(V::Str(x)) if x == "uni-task") {
            if let Some(V::Num(n)) = m.get("__uni_task") { return Some(*n as i64); }
        }
    }
    None
}
fn uni_task_str(v: V) -> V { if uni_task_id(&v).is_some() { V::Str("<task>".to_string()) } else { v } }
fn uni_await(v: V) -> V {
    let id = match uni_task_id(&v) { Some(i) => i, None => return v };
    let state = match UNI_TASKS.with(|m| m.borrow().get(&id).cloned()) { Some(s) => s, None => return v };
    let run = {
        let mut b = state.borrow_mut();
        if b.done {
            if let Some(e) = &b.err { panic!("{}", e.clone()); }
            return b.val.clone();
        }
        if b.running { panic!("タスクの再帰的な await はできません"); }
        b.running = true;
        b.run.take()
    };
    match run {
        Some(f) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            Ok(val) => {
                let mut b = state.borrow_mut();
                b.running = false; b.done = true; b.val = val.clone();
                val
            }
            Err(e) => {
                let msg = if let Some(x) = e.downcast_ref::<String>() { x.clone() } else if let Some(x) = e.downcast_ref::<&str>() { x.to_string() } else { String::new() };
                {
                    let mut b = state.borrow_mut();
                    b.running = false; b.done = true; b.err = Some(msg.clone());
                }
                panic!("{}", msg);
            }
        },
        None => V::Null,
    }
}

`

const javaAsyncPrelude = `    static class UniTask {
        java.util.function.Supplier<Object> run;
        boolean done = false;
        boolean running = false;
        Object val = null;
        RuntimeException err = null;
        UniTask(java.util.function.Supplier<Object> run) { this.run = run; }
        Object await() {
            if (!done) {
                if (running) throw new RuntimeException("タスクの再帰的な await はできません");
                running = true;
                try { val = run.get(); } catch (RuntimeException e) { err = e; }
                running = false;
                done = true;
            }
            if (err != null) throw err;
            return val;
        }
        public String toString() { return "<task>"; }
    }
    static Object uniAwait(Object v) { return v instanceof UniTask ? ((UniTask) v).await() : v; }
`

const csharpAsyncPrelude = `    class UniTask {
        Func<object> run;
        bool done = false;
        bool running = false;
        object val = null;
        Exception err = null;
        public UniTask(Func<object> run) { this.run = run; }
        public object Await() {
            if (!done) {
                if (running) throw new Exception("タスクの再帰的な await はできません");
                running = true;
                try { val = run(); } catch (Exception e) { err = e; }
                running = false;
                done = true;
            }
            if (err != null) throw err;
            return val;
        }
        public override string ToString() { return "<task>"; }
    }
    static object UniAwait(object v) { return v is UniTask ? ((UniTask) v).Await() : v; }
`

const rustPrelude = `#[derive(Clone, Debug)]
enum V { Null, Bool(bool), Num(f64), Str(String), List(std::rc::Rc<std::cell::RefCell<Vec<V>>>), Dict(std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, V>>>) }
fn s(v: &V) -> String {
    match v {
        V::Null => "null".to_string(),
        V::Bool(b) => b.to_string(),
        V::Num(n) => if n.fract() == 0.0 { format!("{}", *n as i64) } else { format!("{}", n) },
        V::Str(x) => x.clone(),
        V::List(xs) => format!("[{}]", xs.borrow().iter().map(|e| s(e)).collect::<Vec<_>>().join(", ")),
        V::Dict(m) => if m.borrow().contains_key("__uni_lambda") && m.borrow().contains_key("__uni_env") { "<lambda>".to_string() } else { format!("{{{}}}", m.borrow().iter().filter(|(k, _)| !k.starts_with("_uni_priv_")).map(|(k, e)| format!("{}: {}", k, s(e))).collect::<Vec<_>>().join(", ")) },
    }
}
fn num(v: &V) -> f64 { match v { V::Num(n) => *n, V::Str(x) => x.parse().unwrap_or(0.0), _ => 0.0 } }
fn truthy(v: &V) -> bool { match v { V::Null => false, V::Bool(b) => *b, V::Num(n) => *n != 0.0, V::Str(x) => !x.is_empty(), _ => true } }
fn printv(args: Vec<V>) -> V { println!("{}", args.iter().map(|a| s(a)).collect::<Vec<_>>().join(" ")); V::Null }
fn add(a: V, b: V) -> V { if matches!(a, V::Str(_)) || matches!(b, V::Str(_)) { V::Str(s(&a) + &s(&b)) } else { V::Num(num(&a) + num(&b)) } }
fn sub(a: V, b: V) -> V { V::Num(num(&a) - num(&b)) }
fn mul(a: V, b: V) -> V { V::Num(num(&a) * num(&b)) }
fn div(a: V, b: V) -> V { V::Num(num(&a) / num(&b)) }
fn modv(a: V, b: V) -> V { V::Num(num(&a) % num(&b)) }
fn neg(a: V) -> V { V::Num(-num(&a)) }
fn eq(a: V, b: V) -> V { V::Bool(s(&a) == s(&b)) }
fn ne(a: V, b: V) -> V { V::Bool(s(&a) != s(&b)) }
fn lt(a: V, b: V) -> V { V::Bool(num(&a) < num(&b)) }
fn le(a: V, b: V) -> V { V::Bool(num(&a) <= num(&b)) }
fn gt(a: V, b: V) -> V { V::Bool(num(&a) > num(&b)) }
fn ge(a: V, b: V) -> V { V::Bool(num(&a) >= num(&b)) }
fn lenv(a: V) -> V { V::Num(match &a { V::List(xs) => xs.borrow().len() as f64, V::Str(x) => x.chars().count() as f64, V::Dict(m) => m.borrow().len() as f64, _ => 0.0 }) }
fn rangev(a: V) -> V { V::List(std::rc::Rc::new(std::cell::RefCell::new((0..num(&a) as i64).map(|i| V::Num(i as f64)).collect()))) }
fn list(a: V) -> Vec<V> { match a { V::List(xs) => xs.borrow().clone(), _ => vec![] } }
fn index(a: V, i: V) -> V { match a { V::List(xs) => xs.borrow()[num(&i) as usize].clone(), V::Str(x) => V::Str(x.chars().nth(num(&i) as usize).unwrap().to_string()), V::Dict(m) => m.borrow().get(&s(&i)).cloned().unwrap_or(V::Null), _ => V::Null } }
fn setindex(a: V, i: V, v: V) { match a { V::List(xs) => { xs.borrow_mut()[num(&i) as usize] = v; } V::Dict(m) => { m.borrow_mut().insert(s(&i), v); } _ => {} } }
fn strv(a: V) -> V { V::Str(s(&a)) }
fn intv(a: V) -> V { V::Num(num(&a).trunc()) }
fn pushv(a: V, b: V) -> V { let mut xs = list(a); xs.push(b); V::List(std::rc::Rc::new(std::cell::RefCell::new(xs))) }

`

const javaPreludeHead = `import java.util.*;
public class Main {
    static String s(Object v) {
        if (v == null) return "null";
        if (v instanceof Double) { double d = (Double) v; return d == Math.floor(d) ? String.valueOf((long) d) : String.valueOf(d); }
        if (v instanceof List) { List<?> xs = (List<?>) v; List<String> p = new ArrayList<>(); for (Object e : xs) p.add(s(e)); return "[" + String.join(", ", p) + "]"; }
        if (v instanceof Map) { Map<?, ?> m = (Map<?, ?>) v; if (m.containsKey("__uni_lambda") && m.containsKey("__uni_env")) return "<lambda>"; List<String> p = new ArrayList<>(); for (Map.Entry<?, ?> e : m.entrySet()) { if (!String.valueOf(e.getKey()).startsWith("_uni_priv_")) p.add(e.getKey() + ": " + s(e.getValue())); } return "{" + String.join(", ", p) + "}"; }
        return String.valueOf(v);
    }
    static double num(Object v) { return v instanceof Number ? ((Number) v).doubleValue() : Double.parseDouble(String.valueOf(v)); }
    static boolean truthy(Object v) { if (v == null) return false; if (v instanceof Boolean) return (Boolean) v; if (v instanceof Number) return num(v) != 0; if (v instanceof String) return !((String) v).isEmpty(); return true; }
    static Object printv(Object... args) { List<String> p = new ArrayList<>(); for (Object a : args) p.add(s(a)); System.out.println(String.join(" ", p)); return null; }
    static Object add(Object a, Object b) { if (a instanceof String || b instanceof String) return s(a) + s(b); return num(a) + num(b); }
    static Object sub(Object a, Object b) { return num(a) - num(b); }
    static Object mul(Object a, Object b) { return num(a) * num(b); }
    static Object div(Object a, Object b) { return num(a) / num(b); }
    static Object modv(Object a, Object b) { return num(a) % num(b); }
    static Object neg(Object a) { return -num(a); }
    static Object eq(Object a, Object b) { return s(a).equals(s(b)); }
    static Object ne(Object a, Object b) { return !s(a).equals(s(b)); }
    static Object lt(Object a, Object b) { return num(a) < num(b); }
    static Object le(Object a, Object b) { return num(a) <= num(b); }
    static Object gt(Object a, Object b) { return num(a) > num(b); }
    static Object ge(Object a, Object b) { return num(a) >= num(b); }
    static Object lenv(Object a) { if (a instanceof List) return (double) ((List<?>) a).size(); if (a instanceof String) return (double) ((String) a).length(); if (a instanceof Map) return (double) ((Map<?, ?>) a).size(); return 0.0; }
    static Object rangev(Object a) { List<Object> o = new ArrayList<>(); for (int i = 0; i < num(a); i++) o.add((double) i); return o; }
    static List<Object> list(Object a) { return a instanceof List ? (List<Object>) a : new ArrayList<>(); }
    static List<Object> listOf(Object... xs) { return new ArrayList<>(Arrays.asList(xs)); }
    static Object index(Object a, Object i) { if (a instanceof List) return ((List<?>) a).get((int) num(i)); if (a instanceof String) return String.valueOf(((String) a).charAt((int) num(i))); if (a instanceof Map) return ((Map<?, ?>) a).get(s(i)); return null; }
    static Object strv(Object a) { return s(a); }
    static Object intv(Object a) { return Math.floor(num(a)); }
    static Object pushv(Object a, Object b) { List<Object> o = new ArrayList<>(list(a)); o.add(b); return o; }
    static Object dictOf(Object... kv) { Map<String, Object> m = new LinkedHashMap<>(); for (int i = 0; i + 1 < kv.length; i += 2) m.put(s(kv[i]), kv[i + 1]); return m; }
    static void setindex(Object a, Object i, Object v) { if (a instanceof List) ((List<Object>) a).set((int) num(i), v); else if (a instanceof Map) ((Map<String, Object>) a).put(s(i), v); }
`

const csharpPreludeHead = `using System;
using System.Collections.Generic;
class Program {
    static string S(object v) {
        if (v == null) return "null";
        if (v is double) { double d = (double)v; return d == Math.Floor(d) ? ((long)d).ToString() : d.ToString(); }
        if (v is bool) return ((bool)v) ? "true" : "false";
        if (v is List<object>) { var p = new List<string>(); foreach (var e in (List<object>)v) p.Add(S(e)); return "[" + string.Join(", ", p) + "]"; }
        if (v is Dictionary<string, object>) { var m = (Dictionary<string, object>)v; if (m.ContainsKey("__uni_lambda") && m.ContainsKey("__uni_env")) return "<lambda>"; var p = new List<string>(); foreach (var kv in m) { if (!kv.Key.StartsWith("_uni_priv_")) p.Add(kv.Key + ": " + S(kv.Value)); } return "{" + string.Join(", ", p) + "}"; }
        return v.ToString();
    }
    static double Num(object v) { return v is double ? (double)v : double.Parse(S(v)); }
    static bool Truthy(object v) { if (v == null) return false; if (v is bool) return (bool)v; if (v is double) return Num(v) != 0; if (v is string) return ((string)v).Length > 0; return true; }
    static object Print(params object[] args) { var p = new List<string>(); foreach (var a in args) p.Add(S(a)); Console.WriteLine(string.Join(" ", p)); return null; }
    static object Add(object a, object b) { if (a is string || b is string) return S(a) + S(b); return Num(a) + Num(b); }
    static object Sub(object a, object b) { return Num(a) - Num(b); }
    static object Mul(object a, object b) { return Num(a) * Num(b); }
    static object Div(object a, object b) { return Num(a) / Num(b); }
    static object Mod(object a, object b) { return Num(a) % Num(b); }
    static object Neg(object a) { return -Num(a); }
    static object Eq(object a, object b) { return S(a) == S(b); }
    static object Ne(object a, object b) { return S(a) != S(b); }
    static object Lt(object a, object b) { return Num(a) < Num(b); }
    static object Le(object a, object b) { return Num(a) <= Num(b); }
    static object Gt(object a, object b) { return Num(a) > Num(b); }
    static object Ge(object a, object b) { return Num(a) >= Num(b); }
    static object Len(object a) { if (a is List<object>) return (double)((List<object>)a).Count; if (a is string) return (double)((string)a).Length; if (a is Dictionary<string, object>) return (double)((Dictionary<string, object>)a).Count; return 0.0; }
    static object Range(object a) { var o = new List<object>(); for (int i = 0; i < Num(a); i++) o.Add((double)i); return o; }
    static List<object> ListLit(params object[] xs) { return new List<object>(xs); }
    static List<object> ListOf(object a) { return a is List<object> ? (List<object>)a : new List<object>(); }
    static object Index(object a, object i) { if (a is List<object>) return ((List<object>)a)[(int)Num(i)]; if (a is string) return ((string)a)[(int)Num(i)].ToString(); if (a is Dictionary<string, object>) { object v; return ((Dictionary<string, object>)a).TryGetValue(S(i), out v) ? v : null; } return null; }
    static object Str(object a) { return S(a); }
    static object Int(object a) { return Math.Floor(Num(a)); }
    static object Push(object a, object b) { var o = new List<object>(ListOf(a)); o.Add(b); return o; }
    static object DictOf(params object[] kv) { var m = new Dictionary<string, object>(); for (int i = 0; i + 1 < kv.Length; i += 2) m[S(kv[i])] = kv[i + 1]; return m; }
    static void SetIndex(object a, object i, object v) { if (a is List<object>) ((List<object>)a)[(int)Num(i)] = v; else if (a is Dictionary<string, object>) ((Dictionary<string, object>)a)[S(i)] = v; }
`
