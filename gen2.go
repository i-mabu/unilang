// 📌 Kotlin/Swift/C/C++ 生成
package main

import (
	"fmt"
	"strconv"
	"strings"
)

type gen2 struct {
	target string
	sb     strings.Builder
	indent int
	temp   int
	async  bool
}

func (g *gen2) line(s string) {
	g.sb.WriteString(strings.Repeat("    ", g.indent) + s + "\n")
}

func generateGen2(prog *Program, target string, info *typedInfo) (string, error) {
	if target == "c" {
		if err := checkTryBody(prog, target); err != nil {
			return "", err
		}
	}
	classes := effectiveClasses(prog)
	async := hasAsync(prog)
	prog = lowerClasses(prog)
	g := &gen2{target: target, async: async}
	switch target {
	case "kotlin":
		g.sb.WriteString(kotlinPrelude)
		g.sb.WriteString(kotlinCheckHelper)
		if async {
			g.sb.WriteString(kotlinAsyncPrelude)
		}
	case "swift":
		g.sb.WriteString(swiftPrelude)
		g.sb.WriteString(swiftCheckHelper)
		if async {
			g.sb.WriteString(swiftAsyncPrelude)
		}
	case "c":
		g.sb.WriteString(cPrelude)
		g.sb.WriteString(cCheckHelper)
		if async {
			g.sb.WriteString(cAsyncPrelude)
		}
	case "cpp":
		g.sb.WriteString(cppPrelude)
		g.sb.WriteString(cppCheckHelper)
		if async {
			g.sb.WriteString(cppAsyncPrelude)
		}
	}
	var fns []*Fn
	for _, s := range prog.Stmts {
		if f, ok := s.(*Fn); ok {
			fns = append(fns, f)
		}
		if l, ok := s.(*Let); ok && l.Global {
			// 💡 静的フィールドはグローバル変数として宣言し、初期化は
			// main 内のクラス定義位置で行う（実行順・トップレベル参照を保つ）
			switch target {
			case "kotlin":
				g.line("var " + l.Name + ": Any? = null")
			case "swift":
				g.line("var " + l.Name + ": V = nil")
			case "c", "cpp":
				g.line("V " + l.Name + ";")
			}
		}
	}
	// 💡 C/C++ は前方宣言で相互再帰に対応する
	if target == "c" || target == "cpp" {
		for _, f := range fns {
			g.line(g.fnSignature(f) + ";")
			if f.Async {
				g.line(g.fnSignatureNamed(f, asyncImplName(f.Name)) + ";")
				if target == "c" {
					g.line("static V " + f.Name + "__uni_thunk(V* _args, int _n);")
				}
			}
		}
		if len(classes) > 0 {
			g.line(g.dispatchSignature() + ";")
		}
		g.sb.WriteString("\n")
	}
	for _, f := range fns {
		if err := g.fn(f); err != nil {
			return "", err
		}
	}
	if len(classes) > 0 {
		g.dispatch(classes)
	}
	switch target {
	case "kotlin":
		g.line("fun main() {")
	case "swift":
		g.line("do {")
	case "c", "cpp":
		g.line("int main() {")
	}
	g.indent++
	for _, s := range prog.Stmts {
		if _, ok := s.(*Fn); ok {
			continue
		}
		if l, ok := s.(*Let); ok && l.Global {
			// 💡 グローバル宣言済みのため初期化代入だけ出す
			v, err := g.expr(l.Val)
			if err != nil {
				return "", err
			}
			g.line(l.Name + " = " + v + g.semi())
			continue
		}
		if err := g.stmt(s); err != nil {
			return "", err
		}
	}
	if target == "c" || target == "cpp" {
		g.line("return 0;")
	}
	g.indent--
	if target == "swift" {
		g.line("} catch let _ex as UniThrow {")
		g.indent++
		g.line("print(\"未捕捉の例外: \" + uniStr(_ex.value))")
		g.indent--
		g.line("} catch {")
		g.indent++
		g.line("print(\"未捕捉の例外: \\(error)\")")
		g.indent--
		g.line("}")
	} else {
		g.line("}")
	}
	return g.sb.String(), nil
}

func (g *gen2) fnSignature(f *Fn) string {
	return g.fnSignatureNamed(f, f.Name)
}

// 💡 fnSignatureNamed は名前を指定して C/C++ の関数シグネチャを作る
func (g *gen2) fnSignatureNamed(f *Fn, name string) string {
	params := make([]string, len(f.Params))
	for i, p := range f.Params {
		params[i] = "V " + p
	}
	return "V " + name + "(" + strings.Join(params, ", ") + ")"
}

func (g *gen2) dispatchSignature() string {
	if g.target == "c" {
		return "V uniCallMethod(V obj, const char* name, int n, ...)"
	}
	return "V uniCallMethod(V obj, std::string name, std::initializer_list<V> args)"
}

func (g *gen2) dispatch(classes []*Class) {
	switch g.target {
	case "kotlin":
		g.line("fun uniCallMethod(obj: Any?, name: String, vararg args: Any?): Any? {")
		g.indent++
		g.line("when (uniStr(uniGet(obj, \"__class\")) + \".\" + name) {")
		g.indent++
		for _, c := range classes {
			for _, m := range c.Methods {
				if m.Name == "init" {
					continue
				}
				callArgs := []string{"obj"}
				for i := range m.Params {
					callArgs = append(callArgs, fmt.Sprintf("args[%d]", i))
				}
				g.line(fmt.Sprintf("%q -> return %s(%s)", c.Name+"."+m.Name, c.Name+"_"+m.Name, strings.Join(callArgs, ", ")))
			}
		}
		g.line("else -> throw Exception(\"未定義のメソッド: \" + name)")
		g.indent--
		g.line("}")
		g.indent--
		g.line("}")
	case "swift":
		g.line("func uniCallMethod(_ obj: V, _ name: String, _ args: [V]) throws -> V {")
		g.indent++
		g.line("switch uniStr(uniGet(obj, \"__class\")) + \".\" + name {")
		for _, c := range classes {
			for _, m := range c.Methods {
				if m.Name == "init" {
					continue
				}
				callArgs := []string{"obj"}
				for i := range m.Params {
					callArgs = append(callArgs, fmt.Sprintf("args[%d]", i))
				}
				g.line(fmt.Sprintf("case %q: return try %s(%s)", c.Name+"."+m.Name, c.Name+"_"+m.Name, strings.Join(callArgs, ", ")))
			}
		}
		g.line("default: throw UniThrow(value: \"未定義のメソッド: \" + name)")
		g.line("}")
		g.indent--
		g.line("}")
	case "c":
		g.line("V uniCallMethod(V obj, const char* name, int n, ...) {")
		g.indent++
		g.line("V args[16]; va_list ap; va_start(ap, n);")
		g.line("for (int i = 0; i < n && i < 16; i++) args[i] = va_arg(ap, V);")
		g.line("va_end(ap);")
		g.line("char* cls = uniToStr(uniGet(obj, vstr(\"__class\")));")
		for _, c := range classes {
			for _, m := range c.Methods {
				if m.Name == "init" {
					continue
				}
				callArgs := []string{"obj"}
				for i := range m.Params {
					callArgs = append(callArgs, fmt.Sprintf("args[%d]", i))
				}
				g.line(fmt.Sprintf("if (strcmp(cls, %q) == 0 && strcmp(name, %q) == 0) return %s(%s);",
					c.Name, m.Name, c.Name+"_"+m.Name, strings.Join(callArgs, ", ")))
			}
		}
		g.line("uniThrow(vstr(\"未定義のメソッド\")); return vnull();")
		g.indent--
		g.line("}")
	case "cpp":
		g.line("V uniCallMethod(V obj, std::string name, std::initializer_list<V> argsList) {")
		g.indent++
		g.line("std::vector<V> args(argsList);")
		g.line("std::string key = uniToStr(uniGet(obj, vstr(\"__class\"))) + \".\" + name;")
		for _, c := range classes {
			for _, m := range c.Methods {
				if m.Name == "init" {
					continue
				}
				callArgs := []string{"obj"}
				for i := range m.Params {
					callArgs = append(callArgs, fmt.Sprintf("args[%d]", i))
				}
				g.line(fmt.Sprintf("if (key == %q) return %s(%s);", c.Name+"."+m.Name, c.Name+"_"+m.Name, strings.Join(callArgs, ", ")))
			}
		}
		g.line("throw vstr(\"未定義のメソッド: \" + name);")
		g.indent--
		g.line("}")
	}
}

// 💡 fnHeader は関数名と引数名から宣言行を作る
func (g *gen2) fnHeader(f *Fn, name string, paramNames []string) string {
	switch g.target {
	case "kotlin":
		params := make([]string, len(paramNames))
		for i, p := range paramNames {
			params[i] = p + ": Any?"
		}
		return "fun " + name + "(" + strings.Join(params, ", ") + "): Any? {"
	case "swift":
		params := make([]string, len(paramNames))
		for i, p := range paramNames {
			params[i] = "_ " + p + ": V"
		}
		return "func " + name + "(" + strings.Join(params, ", ") + ") throws -> V {"
	default:
		return g.fnSignatureNamed(&Fn{Params: paramNames}, name) + " {"
	}
}

func (g *gen2) fn(f *Fn) error {
	if f.Async {
		return g.asyncFn(f)
	}
	g.line(g.fnHeader(f, f.Name, f.Params))
	g.indent++
	for _, s := range f.Body {
		if err := g.stmt(s); err != nil {
			return err
		}
	}
	if !endsWithReturn(f.Body) {
		switch g.target {
		case "kotlin", "swift":
			g.line("return null")
		case "c", "cpp":
			g.line("return vnull();")
		}
	}
	g.indent--
	g.line("}")
	return nil
}

// 💡 asyncFn は本体を impl 関数へ分け、呼び出し側は遅延実行タスクを返す。
// 本体は await 時まで実行されず、例外も await 時点で伝播する。
func (g *gen2) asyncFn(f *Fn) error {
	implParams := f.Params
	if g.target == "kotlin" || g.target == "swift" {
		// 💡 引数への代入を許すため可変ローカルへ受け直す
		implParams = make([]string, len(f.Params))
		for i, p := range f.Params {
			implParams[i] = p + "__uni_arg"
		}
	}
	g.line(g.fnHeader(f, asyncImplName(f.Name), implParams))
	g.indent++
	for _, p := range f.Params {
		switch g.target {
		case "kotlin":
			g.line("var " + p + ": Any? = " + p + "__uni_arg")
		case "swift":
			g.line("var " + p + ": V = " + p + "__uni_arg")
		}
	}
	for _, s := range f.Body {
		if err := g.stmt(s); err != nil {
			return err
		}
	}
	if !endsWithExit(f.Body) {
		switch g.target {
		case "kotlin":
			g.line("return null")
		case "swift":
			g.line("return nil")
		case "c", "cpp":
			g.line("return vnull();")
		}
	}
	g.indent--
	g.line("}")
	joined := strings.Join(f.Params, ", ")
	if g.target == "c" {
		// 💡 C はクロージャがないため引数を保存する thunk を介す
		callArgs := make([]string, len(f.Params))
		for i := range f.Params {
			callArgs[i] = "_args[" + strconv.Itoa(i) + "]"
		}
		g.line("static V " + f.Name + "__uni_thunk(V* _args, int _n) {")
		g.indent++
		g.line("(void)_n;")
		g.line("return " + asyncImplName(f.Name) + "(" + strings.Join(callArgs, ", ") + ");")
		g.indent--
		g.line("}")
	}
	g.line(g.fnHeader(f, f.Name, f.Params))
	g.indent++
	switch g.target {
	case "kotlin":
		g.line("return UniTask { " + asyncImplName(f.Name) + "(" + joined + ") }")
	case "swift":
		g.line("return UniTask { try " + asyncImplName(f.Name) + "(" + joined + ") }")
	case "c":
		if len(f.Params) == 0 {
			g.line("return uniMakeTask(" + f.Name + "__uni_thunk, NULL, 0);")
		} else {
			g.line("V _args[] = {" + joined + "};")
			g.line("return uniMakeTask(" + f.Name + "__uni_thunk, _args, " + strconv.Itoa(len(f.Params)) + ");")
		}
	case "cpp":
		g.line("return uniMakeTask([=]() mutable { return " + asyncImplName(f.Name) + "(" + joined + "); });")
	}
	g.indent--
	g.line("}")
	return nil
}

func (g *gen2) block(stmts []Node) error {
	g.indent++
	for _, s := range stmts {
		if err := g.stmt(s); err != nil {
			return err
		}
	}
	g.indent--
	return nil
}

func (g *gen2) semi() string {
	if g.target == "c" || g.target == "cpp" {
		return ";"
	}
	return ""
}

func (g *gen2) stmt(s Node) error {
	switch n := s.(type) {
	case *Let:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		switch g.target {
		case "kotlin":
			g.line("var " + n.Name + ": Any? = " + v)
		case "swift":
			g.line("var " + n.Name + ": V = " + v)
		case "c", "cpp":
			g.line("V " + n.Name + " = " + v + ";")
		}
	case *Assign:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		if id, ok := n.Target.(*Ident); ok {
			g.line(id.Name + " = " + v + g.semi())
			return nil
		}
		if idx, ok := n.Target.(*Index); ok {
			o, err := g.expr(idx.Obj)
			if err != nil {
				return err
			}
			iv, err := g.expr(idx.Idx)
			if err != nil {
				return err
			}
			g.line("uniSet(" + o + ", " + iv + ", " + v + ")" + g.semi())
			return nil
		}
		if m, ok := n.Target.(*Member); ok {
			o, err := g.expr(m.Obj)
			if err != nil {
				return err
			}
			g.line("uniSet(" + o + ", " + g.strLit(m.Name) + ", " + v + ")" + g.semi())
			return nil
		}
		return fmt.Errorf("代入先が不正です")
	case *ExprStmt:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		if g.target == "swift" {
			g.line("_ = " + v)
		} else {
			g.line(v + g.semi())
		}
	case *If:
		c, err := g.expr(n.Cond)
		if err != nil {
			return err
		}
		g.line("if (uniTruthy(" + c + ")) {")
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
		g.line("while (uniTruthy(" + c + ")) {")
		if err := g.block(n.Body); err != nil {
			return err
		}
		g.line("}")
	case *For:
		iter, err := g.expr(n.Iter)
		if err != nil {
			return err
		}
		g.temp++
		t := strconv.Itoa(g.temp)
		switch g.target {
		case "kotlin":
			g.line("for (_item" + t + " in uniList(" + iter + ")) {")
			g.indent++
			g.line("var " + n.Var + ": Any? = _item" + t)
		case "swift":
			g.line("for _item" + t + " in uniList(" + iter + ") {")
			g.indent++
			g.line("var " + n.Var + ": V = _item" + t)
		case "c":
			g.line("{ V _iter" + t + " = " + iter + ";")
			g.indent++
			g.line("for (int _i" + t + " = 0; _i" + t + " < uniListLen(_iter" + t + "); _i" + t + "++) {")
			g.indent++
			g.line("V " + n.Var + " = uniIndexNum(_iter" + t + ", _i" + t + ");")
		case "cpp":
			g.line("for (auto _item" + t + " : uniList(" + iter + ")) {")
			g.indent++
			g.line("V " + n.Var + " = _item" + t + ";")
		}
		for _, st := range n.Body {
			if err := g.stmt(st); err != nil {
				return err
			}
		}
		g.indent--
		g.line("}")
		if g.target == "c" {
			g.indent--
			g.line("}")
		}
	case *Return:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		g.line("return " + v + g.semi())
	case *Break:
		g.line("break" + g.semi())
	case *Continue:
		g.line("continue" + g.semi())
	case *Throw:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		switch g.target {
		case "kotlin":
			g.line("throw Exception(uniStr(" + v + "))")
		case "swift":
			g.line("throw UniThrow(value: " + v + ")")
		case "c":
			g.line("uniThrow(" + v + ");")
		case "cpp":
			g.line("throw " + v + ";")
		}
	case *Try:
		return g.tryStmt(n)
	default:
		return fmt.Errorf("変換未対応の構文です: %T", s)
	}
	return nil
}

func (g *gen2) tryStmt(n *Try) error {
	catchVar := n.CatchVar
	if catchVar == "" {
		catchVar = "_e"
	}
	hasCatch := n.HasCatch || n.Catch != nil
	hasFinally := len(n.Finally) > 0
	switch g.target {
	case "kotlin":
		g.line("try {")
		if err := g.block(n.Body); err != nil {
			return err
		}
		if hasCatch {
			g.line("} catch (_ex: Exception) {")
			g.indent++
			g.line("var " + catchVar + ": Any? = _ex.message")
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
	case "swift":
		if hasFinally {
			g.line("do {")
			g.indent++
			g.line("defer {")
			g.indent++
			if err := g.block(n.Finally); err != nil {
				return err
			}
			g.indent--
			g.line("}")
		}
		g.line("do {")
		if err := g.block(n.Body); err != nil {
			return err
		}
		if hasCatch {
			g.line("} catch let _ex as UniThrow {")
			g.indent++
			g.line("var " + catchVar + ": V = _ex.value")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
			g.line("} catch {")
			g.indent++
			g.line("var " + catchVar + ": V = \"\\(error)\"")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
		}
		g.line("}")
		if hasFinally {
			g.indent--
			g.line("}")
		}
	case "c":
		g.line("uniJmpTop++;")
		g.line("if (setjmp(uniJmp[uniJmpTop - 1]) == 0) {")
		if err := g.block(n.Body); err != nil {
			return err
		}
		g.indent++
		g.line("uniJmpTop--;")
		g.indent--
		if hasCatch {
			g.line("} else {")
			g.indent++
			g.line("V " + catchVar + " = uniThrown;")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
		}
		g.line("}")
		if hasFinally {
			// 💡 C は return/break を跨ぐ finally を保証できない（通常・例外経路では実行）
			g.line("{")
			if err := g.block(n.Finally); err != nil {
				return err
			}
			g.line("}")
		}
	case "cpp":
		g.line("try {")
		if err := g.block(n.Body); err != nil {
			return err
		}
		if hasCatch {
			g.line("} catch (V _ex) {")
			g.indent++
			g.line("V " + catchVar + " = _ex;")
			g.indent--
			if err := g.block(n.Catch); err != nil {
				return err
			}
		} else if hasFinally {
			g.line("} catch (...) {")
			g.indent++
			if err := g.block(n.Finally); err != nil {
				return err
			}
			g.line("throw;")
			g.indent--
		}
		g.line("}")
		if hasFinally {
			g.line("{")
			if err := g.block(n.Finally); err != nil {
				return err
			}
			g.line("}")
		}
	}
	return nil
}

func (g *gen2) strLit(s string) string {
	q := strconv.Quote(s)
	switch g.target {
	case "kotlin":
		q = strings.ReplaceAll(q, "$", "${'$'}")
		return q
	case "swift":
		q = strings.ReplaceAll(q, "\\(", "\\\\(")
		return q
	case "c", "cpp":
		return "vstr(" + q + ")"
	}
	return q
}

func (g *gen2) expr(n Node) (string, error) {
	switch x := n.(type) {
	case *Await:
		v, err := g.expr(x.Val)
		if err != nil {
			return "", err
		}
		if g.target == "swift" {
			return "(try uniAwait(" + v + "))", nil
		}
		return "uniAwait(" + v + ")", nil
	case *Num:
		s := strconv.FormatFloat(x.V, 'g', -1, 64)
		if !strings.Contains(s, ".") && !strings.Contains(s, "e") {
			s += ".0"
		}
		if g.target == "c" || g.target == "cpp" {
			return "vnum(" + s + ")", nil
		}
		return s, nil
	case *Str:
		return g.strLit(x.V), nil
	case *Bool:
		if g.target == "c" || g.target == "cpp" {
			return fmt.Sprintf("vbool(%v)", x.V), nil
		}
		return fmt.Sprintf("%v", x.V), nil
	case *Null:
		if g.target == "c" || g.target == "cpp" {
			return "vnull()", nil
		}
		if g.target == "swift" {
			return "nil", nil
		}
		return "null", nil
	case *Ident:
		return x.Name, nil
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
		case "kotlin":
			return "mutableListOf<Any?>(" + strings.Join(parts, ", ") + ")", nil
		case "swift":
			return "UniList([" + strings.Join(parts, ", ") + "])", nil
		case "c":
			if len(parts) == 0 {
				return "vlist(0)", nil
			}
			return "vlist(" + strconv.Itoa(len(parts)) + ", " + strings.Join(parts, ", ") + ")", nil
		case "cpp":
			return "vlist({" + strings.Join(parts, ", ") + "})", nil
		}
	case *Dict:
		parts := []string{}
		for i, k := range x.Keys {
			v, err := g.expr(x.Vals[i])
			if err != nil {
				return "", err
			}
			switch g.target {
			case "kotlin":
				parts = append(parts, strconv.Quote(k)+" to "+v)
			case "swift":
				parts = append(parts, strconv.Quote(k)+": "+v)
			case "c":
				parts = append(parts, strconv.Quote(k)+", "+v)
			case "cpp":
				parts = append(parts, "{"+strconv.Quote(k)+", "+v+"}")
			}
		}
		switch g.target {
		case "kotlin":
			return "mutableMapOf<String, Any?>(" + strings.Join(parts, ", ") + ")", nil
		case "swift":
			if len(parts) == 0 {
				return "UniDict([:])", nil
			}
			return "UniDict([" + strings.Join(parts, ", ") + "])", nil
		case "c":
			if len(parts) == 0 {
				return "vdict(0)", nil
			}
			return "vdict(" + strconv.Itoa(len(x.Keys)) + ", " + strings.Join(parts, ", ") + ")", nil
		case "cpp":
			return "vdict({" + strings.Join(parts, ", ") + "})", nil
		}
	case *Index:
		o, err := g.expr(x.Obj)
		if err != nil {
			return "", err
		}
		idx, err := g.expr(x.Idx)
		if err != nil {
			return "", err
		}
		return "uniGet(" + o + ", " + idx + ")", nil
	case *Member:
		o, err := g.expr(x.Obj)
		if err != nil {
			return "", err
		}
		return "uniGet(" + o + ", " + g.strLit(x.Name) + ")", nil
	case *MethodCall:
		o, err := g.expr(x.Obj)
		if err != nil {
			return "", err
		}
		args := []string{o, g.strLit(x.Name)}
		for _, a := range x.Args {
			v, err := g.expr(a)
			if err != nil {
				return "", err
			}
			args = append(args, v)
		}
		return g.callMethodExpr(args, len(x.Args)), nil
	case *Unary:
		v, err := g.expr(x.V)
		if err != nil {
			return "", err
		}
		if x.Op == "-" {
			return "uniNeg(" + v + ")", nil
		}
		if g.target == "c" || g.target == "cpp" {
			return "vbool(!uniTruthy(" + v + "))", nil
		}
		return "(!uniTruthy(" + v + "))", nil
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
			if g.target == "c" || g.target == "cpp" {
				return "vbool(uniTruthy(" + l + ") " + x.Op + " uniTruthy(" + r + "))", nil
			}
			return "(uniTruthy(" + l + ") " + x.Op + " uniTruthy(" + r + "))", nil
		}
		names := map[string]string{
			"+": "uniAdd", "-": "uniSub", "*": "uniMul", "/": "uniDiv",
			"%": "uniMod", "==": "uniEq", "!=": "uniNe", "<": "uniLt",
			"<=": "uniLe", ">": "uniGt", ">=": "uniGe",
		}
		return names[x.Op] + "(" + l + ", " + r + ")", nil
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
		switch x.Name {
		case "__callMethod":
			return g.callMethodExpr(args, len(args)-2), nil
		case "print":
			if g.async && (g.target == "c" || g.target == "cpp") {
				// 💡 タスクは表示だけ "<task>" へ差し替える
				wrapped := make([]string, len(args))
				for i, a := range args {
					wrapped[i] = "uniTaskStr(" + a + ")"
				}
				args = wrapped
				joined = strings.Join(args, ", ")
			}
			switch g.target {
			case "kotlin", "swift":
				return "uniPrint(" + joined + ")", nil
			case "c":
				if len(args) == 0 {
					return "uniPrint(0)", nil
				}
				return "uniPrint(" + strconv.Itoa(len(args)) + ", " + joined + ")", nil
			case "cpp":
				return "uniPrint({" + joined + "})", nil
			}
		case "len":
			return "uniLen(" + joined + ")", nil
		case "range":
			return "uniRange(" + joined + ")", nil
		case "str":
			if g.async && (g.target == "c" || g.target == "cpp") && len(args) > 0 {
				return "uniStrV(uniTaskStr(" + args[0] + "))", nil
			}
			return "uniStrV(" + joined + ")", nil
		case "int":
			return "uniInt(" + joined + ")", nil
		case "push":
			return "uniPush(" + joined + ")", nil
		}
		if g.target == "swift" {
			return "(try " + x.Name + "(" + joined + "))", nil
		}
		return x.Name + "(" + joined + ")", nil
	}
	return "", fmt.Errorf("変換未対応の式です: %T", n)
}

// 💡 callMethodExpr は args=[obj, "name", 実引数...] から呼び出しを作る
func (g *gen2) callMethodExpr(args []string, argc int) string {
	switch g.target {
	case "kotlin":
		return "uniCallMethod(" + strings.Join(args, ", ") + ")"
	case "swift":
		rest := "[]"
		if argc > 0 {
			rest = "[" + strings.Join(args[2:], ", ") + "]"
		}
		return "(try uniCallMethod(" + args[0] + ", " + args[1] + ", " + rest + "))"
	case "c":
		// 💡 args[1] は vstr("name") 形式なので文字列リテラルへ戻す
		name := strings.TrimSuffix(strings.TrimPrefix(args[1], "vstr("), ")")
		rest := ""
		if argc > 0 {
			rest = ", " + strings.Join(args[2:], ", ")
		}
		return "uniCallMethod(" + args[0] + ", " + name + ", " + strconv.Itoa(argc) + rest + ")"
	case "cpp":
		name := strings.TrimSuffix(strings.TrimPrefix(args[1], "vstr("), ")")
		rest := "{}"
		if argc > 0 {
			rest = "{" + strings.Join(args[2:], ", ") + "}"
		}
		return "uniCallMethod(" + args[0] + ", " + name + ", " + rest + ")"
	}
	return ""
}

// 📌 Kotlin/Swift/C/C++ 生成コード用タスク（遅延実行・結果キャッシュ・例外は await 時）
const kotlinAsyncPrelude = `class UniTask(private val run: () -> Any?) {
    private var done = false
    private var running = false
    private var value: Any? = null
    private var error: Exception? = null
    fun await(): Any? {
        if (!done) {
            if (running) throw Exception("タスクの再帰的な await はできません")
            running = true
            try { value = run() } catch (e: Exception) { error = e }
            running = false
            done = true
        }
        error?.let { throw it }
        return value
    }
    override fun toString(): String = "<task>"
}
fun uniAwait(v: Any?): Any? = if (v is UniTask) v.await() else v

`

const swiftAsyncPrelude = `final class UniTask: CustomStringConvertible {
    private let run: () throws -> V
    private var done = false
    private var running = false
    private var value: V = nil
    private var error: Error? = nil
    init(_ run: @escaping () throws -> V) { self.run = run }
    var description: String { return "<task>" }
    func await() throws -> V {
        if !done {
            if running { throw UniThrow(value: "タスクの再帰的な await はできません") }
            running = true
            do { value = try run() } catch { self.error = error }
            running = false
            done = true
        }
        if let e = error { throw e }
        return value
    }
}
func uniAwait(_ v: V) throws -> V {
    if let t = v as? UniTask { return try t.await() }
    return v
}

`

const cppAsyncPrelude = `#include <exception>
#include <functional>
#include <map>
struct UniTaskState {
    std::function<V()> run;
    bool done = false;
    bool running = false;
    V val;
    std::exception_ptr err = nullptr;
};
static std::map<long long, std::shared_ptr<UniTaskState>>& uniTasks() {
    static std::map<long long, std::shared_ptr<UniTaskState>> m;
    return m;
}
static bool uniIsTask(const V& v) {
    if (v.t != 5 || !v.map) return false;
    bool magic = false, id = false;
    for (auto& kv : *v.map) {
        if (kv.first == "__uni_task_magic" && uniToStr(kv.second) == "uni-task") magic = true;
        if (kv.first == "__uni_task") id = true;
    }
    return magic && id;
}
static V uniTaskStr(const V& v) { return uniIsTask(v) ? vstr("<task>") : v; }
static V uniMakeTask(std::function<V()> run) {
    static long long next = 1;
    auto st = std::make_shared<UniTaskState>();
    st->run = run;
    long long id = next++;
    uniTasks()[id] = st;
    return vdict({{"__uni_task", vnum((double)id)}, {"__uni_task_magic", vstr("uni-task")}});
}
static V uniAwait(const V& v) {
    if (!uniIsTask(v)) return v;
    long long id = 0;
    for (auto& kv : *v.map) if (kv.first == "__uni_task") id = (long long)uniNum(kv.second);
    auto it = uniTasks().find(id);
    if (it == uniTasks().end()) return v;
    auto st = it->second;
    if (!st->done) {
        if (st->running) throw vstr("タスクの再帰的な await はできません");
        st->running = true;
        try { st->val = st->run(); } catch (...) { st->err = std::current_exception(); }
        st->running = false;
        st->done = true;
    }
    if (st->err) std::rethrow_exception(st->err);
    return st->val;
}

`

const cAsyncPrelude = `typedef V (*UniTaskRun)(V* args, int n);
typedef struct UniTaskState {
    UniTaskRun run; V* args; int n;
    int done; int running; int hasErr;
    V val; V err;
} UniTaskState;
static UniTaskState** uniTasks = NULL;
static int uniTaskCount = 0;
static int uniTaskCap = 0;
static V uniMakeTask(UniTaskRun run, V* args, int n) {
    UniTaskState* st = (UniTaskState*)calloc(1, sizeof(UniTaskState));
    st->run = run;
    st->n = n;
    if (n > 0) {
        st->args = (V*)malloc(sizeof(V) * n);
        for (int i = 0; i < n; i++) st->args[i] = args[i];
    }
    if (uniTaskCount >= uniTaskCap) {
        uniTaskCap = uniTaskCap > 0 ? uniTaskCap * 2 : 16;
        uniTasks = (UniTaskState**)realloc(uniTasks, sizeof(UniTaskState*) * uniTaskCap);
    }
    int id = uniTaskCount++;
    uniTasks[id] = st;
    V v = vmake(6);
    v.p->len = id;
    return v;
}
static int uniIsTask(V v) { return v.p->t == 6; }
static V uniTaskStr(V v) { return uniIsTask(v) ? vstr("<task>") : v; }
static V uniAwait(V v) {
    if (!uniIsTask(v)) return v;
    UniTaskState* st = uniTasks[v.p->len];
    if (st->done) {
        if (st->hasErr) uniThrow(st->err);
        return st->val;
    }
    if (st->running) uniThrow(vstr("タスクの再帰的な await はできません"));
    st->running = 1;
    uniJmpTop++;
    if (setjmp(uniJmp[uniJmpTop - 1]) == 0) {
        st->val = st->run(st->args, st->n);
        uniJmpTop--;
        st->running = 0;
        st->done = 1;
        return st->val;
    } else {
        st->err = uniThrown;
        st->hasErr = 1;
        st->running = 0;
        st->done = 1;
        uniThrow(st->err);
        return vnull();
    }
}

`
