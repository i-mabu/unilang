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
}

func (g *gen) line(s string) {
	g.sb.WriteString(strings.Repeat("    ", g.indent) + s + "\n")
}

func generate(prog *Program, target string) (string, error) {
	// 💡 非同期は全ターゲットでタスク型へ lowering する。
	// async な init だけは意味を統一できないため明示エラーにする。
	switch target {
	case "ruby", "php", "rust", "java", "csharp", "kotlin", "swift", "c", "cpp":
		if err := checkAsyncInit(prog, target); err != nil {
			return "", err
		}
	}
	g := &gen{target: target}
	switch target {
	case "python", "javascript", "typescript", "ruby", "php":
		// 💡 ネイティブクラス生成で未対応の静的/private/多重継承は明示エラー
		if err := checkNativeClassFeatures(prog, target); err != nil {
			return "", err
		}
		if target == "php" {
			g.line("<?php")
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
		if err := checkTryBody(prog, target); err != nil {
			return "", err
		}
		classes := effectiveClasses(prog)
		prog = lowerClasses(prog)
		g.sb.WriteString(goPrelude)
		if len(classes) > 0 {
			g.sb.WriteString(goDispatch(classes))
		}
		var fns []*Fn
		for _, s := range prog.Stmts {
			if f, ok := s.(*Fn); ok {
				fns = append(fns, f)
			}
			// 💡 静的フィールドはパッケージ変数として出す
			if l, ok := s.(*Let); ok && l.Global {
				if err := g.stmt(l); err != nil {
					return "", err
				}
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
				continue
			}
			if err := g.stmt(s); err != nil {
				return "", err
			}
		}
		g.indent--
		g.line("}")
	case "rust", "java", "csharp":
		return generateTyped(prog, target)
	case "kotlin", "swift", "c", "cpp":
		return generateGen2(prog, target)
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

// 💡 goDispatch は lowering したクラスのメソッドディスパッチを生成する
func goDispatch(classes []*Class) string {
	var sb strings.Builder
	sb.WriteString("func uniCallMethod(obj any, name string, args ...any) any {\n")
	sb.WriteString("    m, _ := obj.(map[string]any)\n")
	sb.WriteString("    switch fmt.Sprintf(\"%v.%s\", m[\"__class\"], name) {\n")
	for _, c := range classes {
		for _, m := range c.Methods {
			if m.Name == "init" {
				continue
			}
			callArgs := []string{"obj"}
			for i := range m.Params {
				callArgs = append(callArgs, fmt.Sprintf("args[%d]", i))
			}
			sb.WriteString(fmt.Sprintf("    case %q:\n        return %s(%s)\n",
				c.Name+"."+m.Name, c.Name+"_"+m.Name, strings.Join(callArgs, ", ")))
		}
	}
	sb.WriteString("    }\n    panic(\"未定義のメソッド: \" + name)\n}\n\n")
	return sb.String()
}

func (g *gen) block(stmts []Node) error {
	g.indent++
	for _, s := range stmts {
		if err := g.stmt(s); err != nil {
			return err
		}
	}
	g.indent--
	return nil
}

func (g *gen) stmt(s Node) error {
	switch n := s.(type) {
	case *Let:
		v, err := g.expr(n.Val)
		if err != nil {
			return err
		}
		switch g.target {
		case "javascript":
			g.line("let " + n.Name + " = " + v + ";")
		case "typescript":
			g.line("let " + n.Name + ": any = " + v + ";")
		case "go":
			g.line("var " + n.Name + " any = " + v)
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
			g.line("for _, " + n.Var + " := range uniList(" + iter + ") {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
		default:
			kw := "let"
			g.line("for (" + kw + " " + n.Var + " of " + iter + ") {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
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
			} else if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
		case "go":
			params := make([]string, len(n.Params))
			for i, p := range n.Params {
				params[i] = p + " any"
			}
			if n.Async {
				// 💡 async は chan any を返す goroutine へ lowering する
				g.line("func " + n.Name + "(" + strings.Join(params, ", ") + ") chan any {")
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
				return nil
			}
			g.line("func " + n.Name + "(" + strings.Join(params, ", ") + ") any {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			if !endsWithReturn(n.Body) {
				g.line("    return nil")
			}
			g.line("}")
		case "typescript":
			params := make([]string, len(n.Params))
			for i, p := range n.Params {
				params[i] = p + ": any"
			}
			tp := ""
			if len(n.TypeParams) > 0 {
				tp = "<" + strings.Join(n.TypeParams, ", ") + ">"
			}
			prefix := "function "
			if n.Async {
				prefix = "async function "
			}
			g.line(prefix + n.Name + tp + "(" + strings.Join(params, ", ") + "): any {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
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
		}
		tp := ""
		if g.target == "typescript" && len(n.TypeParams) > 0 {
			tp = "<" + strings.Join(n.TypeParams, ", ") + ">"
		}
		g.line("class " + n.Name + tp + ext + " {")
		g.indent++
		for _, m := range n.Methods {
			name := m.Name
			if name == "init" {
				name = "constructor"
			}
			params := m.Params
			if g.target == "typescript" {
				params = make([]string, len(m.Params))
				for i, p := range m.Params {
					params[i] = p + ": any"
				}
			}
			prefix := ""
			if m.Async && name != "constructor" {
				prefix = "async "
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
			} else if err := g.block(m.Body); err != nil {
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

func (g *gen) tryStmt(n *Try) error {
	catchVar := n.CatchVar
	if catchVar == "" {
		catchVar = "_e"
	}
	switch g.target {
	case "python":
		g.line("try:")
		if err := g.block(n.Body); err != nil {
			return err
		}
		g.line("except Exception as _ex:")
		g.indent++
		g.line(catchVar + " = _ex.args[0] if _ex.args else str(_ex)")
		g.indent--
		return g.block(n.Catch)
	case "ruby":
		g.line("begin")
		if err := g.block(n.Body); err != nil {
			return err
		}
		g.line("rescue => _ex")
		g.indent++
		g.line(catchVar + " = _ex.message")
		g.indent--
		if err := g.block(n.Catch); err != nil {
			return err
		}
		g.line("end")
	case "php":
		g.line("try {")
		if err := g.block(n.Body); err != nil {
			return err
		}
		g.line("} catch (Exception $_ex) {")
		g.indent++
		g.line("$" + catchVar + " = $_ex->getMessage();")
		g.indent--
		if err := g.block(n.Catch); err != nil {
			return err
		}
		g.line("}")
	case "go":
		g.line("func() {")
		g.indent++
		g.line("defer func() {")
		g.indent++
		g.line("if _r := recover(); _r != nil {")
		g.indent++
		g.line("var " + catchVar + " any = _r")
		if err := g.block(n.Catch); err != nil {
			return err
		}
		g.indent--
		g.line("}")
		g.indent--
		g.line("}()")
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
		g.line("} catch (" + catchVar + ") {")
		if err := g.block(n.Catch); err != nil {
			return err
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
			return "(<-" + v + ")", nil
		case "ruby", "php":
			return "uni_await(" + v + ")", nil
		}
		return "", fmt.Errorf("%s変換では非同期（async/await）は未対応です", g.target)
	case *Num:
		return strconv.FormatFloat(x.V, 'g', -1, 64), nil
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
		case "php", "go":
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
		return "{" + strings.Join(parts, ", ") + "}", nil
	case *Index:
		o, err := g.expr(x.Obj)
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
		if g.target == "php" && op == "+" {
			// 💡 文字列連結の判定は生成側では行わず注記する
			return "(" + l + " + " + r + ")", nil
		}
		return "(" + l + " " + op + " " + r + ")", nil
	case *Member:
		if g.target == "ruby" {
			if id, ok := x.Obj.(*Ident); ok && id.Name == "this" {
				return "@" + x.Name, nil
			}
		}
		o, err := g.expr(x.Obj)
		if err != nil {
			return "", err
		}
		if g.target == "php" {
			return o + "->" + x.Name, nil
		}
		return o + "." + x.Name, nil
	case *MethodCall:
		if id, ok := x.Obj.(*Ident); ok && id.Name == "super" {
			args := []string{}
			for _, a := range x.Args {
				v, err := g.expr(a)
				if err != nil {
					return "", err
				}
				args = append(args, v)
			}
			joined := strings.Join(args, ", ")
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
		o, err := g.expr(x.Obj)
		if err != nil {
			return "", err
		}
		args := []string{}
		for _, a := range x.Args {
			v, err := g.expr(a)
			if err != nil {
				return "", err
			}
			args = append(args, v)
		}
		if g.target == "php" {
			return o + "->" + x.Name + "(" + strings.Join(args, ", ") + ")", nil
		}
		return o + "." + x.Name + "(" + strings.Join(args, ", ") + ")", nil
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
		if x.Name == "__callMethod" && g.target == "go" {
			return "uniCallMethod(" + joined + ")", nil
		}
		switch x.Name {
		case "print":
			switch g.target {
			case "python":
				return "print(" + joined + ")", nil
			case "javascript", "typescript":
				return "console.log(" + joined + ")", nil
			case "ruby":
				return "puts " + joined, nil
			case "php":
				return "echo " + joined + " . \"\\n\"", nil
			case "go":
				return "uniPrint(" + joined + ")", nil
			}
		case "len":
			switch g.target {
			case "python", "php":
				fn := "len"
				if g.target == "php" {
					fn = "count"
				}
				return fn + "(" + joined + ")", nil
			case "javascript", "typescript":
				return "(" + args[0] + ").length", nil
			case "ruby":
				return "(" + args[0] + ").length", nil
			case "go":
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
			case "python":
				return "str(" + joined + ")", nil
			case "javascript", "typescript":
				return "String(" + joined + ")", nil
			case "ruby":
				return "(" + args[0] + ").to_s", nil
			case "php":
				return "(string)(" + joined + ")", nil
			case "go":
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
