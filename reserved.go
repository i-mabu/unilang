// 📌 生成先言語の予約語と衝突する識別子のリネーム
package main

import "strings"

// 💡 reservedIdents はターゲット言語で変数・関数・クラス名に使えない語。
// UniLang のキーワードと重なるものも含めて列挙する（生成ヘルパーの
// 入口名 main も、ユーザー定義と衝突するため含める）。
var reservedIdents = map[string][]string{
	"python":     {"False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield"},
	"javascript": {"abstract", "arguments", "await", "boolean", "break", "byte", "case", "catch", "char", "class", "const", "continue", "debugger", "default", "delete", "do", "double", "else", "enum", "eval", "export", "extends", "false", "final", "finally", "float", "for", "function", "goto", "if", "implements", "import", "in", "instanceof", "int", "interface", "let", "long", "native", "new", "null", "package", "private", "protected", "public", "return", "short", "static", "super", "switch", "synchronized", "this", "throw", "transient", "true", "try", "typeof", "var", "void", "volatile", "while", "with", "yield"},
	"typescript": {"abstract", "arguments", "await", "boolean", "break", "byte", "case", "catch", "char", "class", "const", "continue", "debugger", "default", "delete", "do", "double", "else", "enum", "eval", "export", "extends", "false", "final", "finally", "float", "for", "function", "goto", "if", "implements", "import", "in", "instanceof", "int", "interface", "let", "long", "native", "new", "null", "package", "private", "protected", "public", "return", "short", "static", "super", "switch", "synchronized", "this", "throw", "transient", "true", "try", "typeof", "var", "void", "volatile", "while", "with", "yield"},
	"go":         {"break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "for", "func", "go", "goto", "if", "import", "interface", "main", "map", "package", "range", "return", "select", "struct", "switch", "type", "var"},
	"ruby":       {"BEGIN", "END", "alias", "and", "begin", "break", "case", "class", "def", "defined", "do", "else", "elsif", "end", "ensure", "false", "for", "if", "in", "module", "next", "nil", "not", "or", "redo", "rescue", "retry", "return", "self", "super", "then", "true", "undef", "unless", "until", "when", "while", "yield"},
	"php":        {"abstract", "and", "array", "as", "break", "callable", "case", "catch", "class", "clone", "const", "continue", "declare", "default", "do", "echo", "else", "elseif", "empty", "enddeclare", "endfor", "endforeach", "endif", "endswitch", "endwhile", "extends", "final", "finally", "fn", "for", "foreach", "function", "global", "goto", "if", "implements", "include", "include_once", "instanceof", "insteadof", "interface", "isset", "list", "match", "namespace", "new", "or", "print", "private", "protected", "public", "require", "require_once", "return", "static", "switch", "throw", "trait", "try", "unset", "use", "var", "while", "xor", "yield", "yield_from", "int", "float", "bool", "string", "true", "false", "null", "void", "iterable", "object", "mixed", "parent", "self"},
	"rust":       {"abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro", "main", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type", "typeof", "union", "unsafe", "unsized", "use", "virtual", "where", "while", "yield"},
	"java":       {"abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class", "const", "continue", "default", "do", "double", "else", "enum", "extends", "final", "finally", "float", "for", "goto", "if", "implements", "import", "instanceof", "int", "interface", "long", "main", "native", "new", "package", "permits", "private", "protected", "public", "record", "return", "sealed", "short", "static", "strictfp", "super", "switch", "synchronized", "this", "throw", "throws", "transient", "try", "var", "void", "volatile", "while", "yield", "true", "false", "null"},
	"csharp":     {"abstract", "as", "base", "bool", "break", "byte", "case", "catch", "char", "checked", "class", "const", "continue", "decimal", "default", "delegate", "do", "double", "else", "enum", "event", "explicit", "extern", "false", "finally", "fixed", "float", "for", "foreach", "goto", "if", "implicit", "in", "int", "interface", "internal", "is", "lock", "long", "Main", "namespace", "new", "null", "object", "operator", "out", "override", "params", "private", "protected", "public", "readonly", "ref", "return", "sbyte", "sealed", "short", "sizeof", "stackalloc", "static", "string", "struct", "switch", "this", "throw", "true", "try", "typeof", "uint", "ulong", "unchecked", "unsafe", "ushort", "using", "virtual", "void", "volatile", "while"},
	"kotlin":     {"as", "break", "class", "continue", "do", "else", "false", "for", "fun", "if", "in", "interface", "is", "main", "null", "object", "package", "return", "super", "this", "throw", "true", "try", "typealias", "typeof", "val", "var", "when", "while"},
	"swift":      {"Any", "Self", "actor", "as", "associatedtype", "break", "case", "catch", "class", "continue", "default", "defer", "deinit", "do", "else", "enum", "extension", "fallthrough", "false", "fileprivate", "for", "func", "guard", "if", "import", "in", "init", "inout", "internal", "is", "let", "nil", "open", "operator", "precedencegroup", "private", "protocol", "public", "repeat", "rethrows", "return", "self", "static", "struct", "subscript", "super", "switch", "throw", "throws", "true", "try", "typealias", "var", "where", "while"},
	"c":          {"_Atomic", "_Bool", "_Complex", "_Generic", "_Imaginary", "_Noreturn", "_Static_assert", "_Thread_local", "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "main", "register", "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while"},
	"cpp":        {"_Atomic", "_Bool", "_Complex", "_Generic", "_Imaginary", "_Noreturn", "_Static_assert", "_Thread_local", "alignas", "alignof", "and", "and_eq", "asm", "atomic_cancel", "atomic_commit", "atomic_noexcept", "auto", "bitand", "bitor", "bool", "break", "case", "catch", "char", "char16_t", "char32_t", "char8_t", "class", "compl", "concept", "const", "const_cast", "consteval", "constexpr", "constinit", "continue", "co_await", "co_return", "co_yield", "decltype", "default", "delete", "do", "double", "dynamic_cast", "else", "enum", "explicit", "export", "extern", "false", "final", "float", "for", "friend", "goto", "if", "import", "inline", "int", "long", "main", "module", "mutable", "namespace", "new", "noexcept", "not", "not_eq", "nullptr", "operator", "or", "or_eq", "override", "private", "protected", "public", "reflexpr", "register", "reinterpret_cast", "requires", "restrict", "return", "short", "signed", "sizeof", "static", "static_assert", "static_cast", "struct", "switch", "synchronized", "template", "this", "thread_local", "throw", "true", "try", "type", "typedef", "typeid", "typename", "union", "unsigned", "using", "virtual", "void", "volatile", "wchar_t", "while", "xor", "xor_eq"},
}

// 💡 builtinNames は組み込み呼び出し名。生成側が名前で判定するため
// リネーム対象から外す（range が Go の予約語でも組み込みとして出す）。
var builtinNames = map[string]bool{
	"print": true, "len": true, "range": true, "str": true, "int": true, "push": true,
}

// 💡 renameReservedIdents は複製済みプログラム内の予約語識別子を
// name_uni へ一貫して改名する。メソッド名・フィールド名・辞書キーは
// 文字列キーや属性として出すため対象外。
func renameReservedIdents(prog *Program, target string) *Program {
	reserved := map[string]bool{}
	for _, w := range reservedIdents[target] {
		reserved[w] = true
	}
	if len(reserved) == 0 {
		return prog
	}
	// 💡 既存の全識別子を集め、改名先が衝突しないようにする
	used := map[string]bool{}
	declaredTypes := map[string]bool{}
	var collect func(n Node)
	var collectAll func(stmts []Node)
	collectAll = func(stmts []Node) {
		for _, s := range stmts {
			collect(s)
		}
	}
	collect = func(n Node) {
		switch x := n.(type) {
		case *Let:
			used[x.Name] = true
			collect(x.Val)
		case *Assign:
			collect(x.Target)
			collect(x.Val)
		case *ExprStmt:
			collect(x.Val)
		case *If:
			collect(x.Cond)
			collectAll(x.Then)
			collectAll(x.Else)
		case *While:
			collect(x.Cond)
			collectAll(x.Body)
		case *For:
			used[x.Var] = true
			collect(x.Iter)
			collectAll(x.Body)
		case *Fn:
			used[x.Name] = true
			for _, p := range x.Params {
				used[p] = true
			}
			for _, tp := range x.TypeParams {
				used[tp] = true
				declaredTypes[tp] = true
			}
			collectAll(x.Body)
		case *Class:
			used[x.Name] = true
			declaredTypes[x.Name] = true
			for _, tp := range x.TypeParams {
				used[tp] = true
				declaredTypes[tp] = true
			}
			for _, f := range x.Fields {
				if f.Val != nil {
					collect(f.Val)
				}
			}
			for _, f := range x.StaticFields {
				if f.Val != nil {
					collect(f.Val)
				}
			}
			for _, m := range x.Methods {
				collect(m)
			}
		case *Return:
			collect(x.Val)
		case *Throw:
			collect(x.Val)
		case *Try:
			used[x.CatchVar] = true
			collectAll(x.Body)
			collectAll(x.Catch)
			collectAll(x.Finally)
		case *Ident:
			used[x.Name] = true
		case *List:
			for _, e := range x.Elems {
				collect(e)
			}
		case *Dict:
			for _, v := range x.Vals {
				collect(v)
			}
		case *Index:
			collect(x.Obj)
			collect(x.Idx)
		case *Call:
			used[x.Name] = true
			for _, a := range x.Args {
				collect(a)
			}
		case *Binary:
			collect(x.L)
			collect(x.R)
		case *Member:
			collect(x.Obj)
		case *MethodCall:
			collect(x.Obj)
			for _, a := range x.Args {
				collect(a)
			}
		case *Await:
			collect(x.Val)
		case *Unary:
			collect(x.V)
		}
	}
	collectAll(prog.Stmts)
	rename := map[string]string{}
	name := func(s string) string {
		if s == "" || !reserved[s] || s == "this" || s == "super" {
			return s
		}
		if r, ok := rename[s]; ok {
			return r
		}
		r := s + "_uni"
		for used[r] || reserved[r] {
			r += "_uni"
		}
		used[r] = true
		rename[s] = r
		return r
	}
	// 💡 型注釈内のクラス名・型パラメータ名も改名に追随させる
	typeName := func(s string) string {
		if s == "" {
			return s
		}
		var sb strings.Builder
		start := -1
		flush := func(end int) {
			if start >= 0 {
				tok := s[start:end]
				if declaredTypes[tok] {
					tok = name(tok)
				}
				sb.WriteString(tok)
				start = -1
			}
		}
		for i := 0; i < len(s); i++ {
			c := s[i]
			if c == '_' || ('a' <= c && c <= 'z') || ('A' <= c && c <= 'Z') || ('0' <= c && c <= '9') {
				if start < 0 {
					start = i
				}
			} else {
				flush(i)
				sb.WriteByte(c)
			}
		}
		flush(len(s))
		return sb.String()
	}
	var walk func(n Node)
	var walkAll func(stmts []Node)
	walkAll = func(stmts []Node) {
		for _, s := range stmts {
			walk(s)
		}
	}
	walk = func(n Node) {
		switch x := n.(type) {
		case *Let:
			x.Name = name(x.Name)
			x.Type = typeName(x.Type)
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
			x.Var = name(x.Var)
			walk(x.Iter)
			walkAll(x.Body)
		case *Fn:
			x.Name = name(x.Name)
			for i, p := range x.Params {
				x.Params[i] = name(p)
			}
			for i, tp := range x.TypeParams {
				x.TypeParams[i] = name(tp)
			}
			for i, pt := range x.ParamTypes {
				x.ParamTypes[i] = typeName(pt)
			}
			x.ReturnType = typeName(x.ReturnType)
			// 💡 定義クラス名も改名に追随させる（private 解決の参照先）
			x.DefiningClass = name(x.DefiningClass)
			walkAll(x.Body)
		case *Class:
			x.Name = name(x.Name)
			x.Parent = name(x.Parent)
			for i, p := range x.Parents {
				x.Parents[i] = name(p)
			}
			for i, tp := range x.TypeParams {
				x.TypeParams[i] = name(tp)
			}
			for i, args := range x.ParentTypeArgs {
				for j, a := range args {
					x.ParentTypeArgs[i][j] = typeName(a)
				}
			}
			for _, f := range x.Fields {
				f.Type = typeName(f.Type)
				if f.Val != nil {
					walk(f.Val)
				}
			}
			for _, f := range x.StaticFields {
				f.Type = typeName(f.Type)
				if f.Val != nil {
					walk(f.Val)
				}
			}
			for _, m := range x.Methods {
				// 💡 メソッド名は属性・ディスパッチ文字列として出すため改名しない
				saved := m.Name
				walk(m)
				m.Name = saved
			}
		case *Return:
			walk(x.Val)
		case *Throw:
			walk(x.Val)
		case *Try:
			x.CatchVar = name(x.CatchVar)
			walkAll(x.Body)
			walkAll(x.Catch)
			walkAll(x.Finally)
		case *Ident:
			x.Name = name(x.Name)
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
			if !builtinNames[x.Name] {
				x.Name = name(x.Name)
			}
			for i, a := range x.TypeArgs {
				x.TypeArgs[i] = typeName(a)
			}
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
			for i, a := range x.TypeArgs {
				x.TypeArgs[i] = typeName(a)
			}
			for _, a := range x.Args {
				walk(a)
			}
		case *Await:
			walk(x.Val)
		case *Unary:
			walk(x.V)
		}
	}
	walkAll(prog.Stmts)
	return prog
}

// 💡 cloneProgram は生成前の改名で元ASTを壊さないための深い複製
func cloneProgram(prog *Program) *Program {
	out := &Program{Stmts: cloneStmts(prog.Stmts)}
	return out
}

func cloneStmts(stmts []Node) []Node {
	if stmts == nil {
		return nil
	}
	out := make([]Node, len(stmts))
	for i, s := range stmts {
		out[i] = cloneNode(s)
	}
	return out
}

func cloneNode(n Node) Node {
	switch x := n.(type) {
	case nil:
		return nil
	case *Let:
		return &Let{Name: x.Name, Val: cloneNode(x.Val), Type: x.Type, Global: x.Global}
	case *Assign:
		return &Assign{cloneNode(x.Target), cloneNode(x.Val)}
	case *ExprStmt:
		return &ExprStmt{cloneNode(x.Val)}
	case *If:
		return &If{cloneNode(x.Cond), cloneStmts(x.Then), cloneStmts(x.Else)}
	case *While:
		return &While{cloneNode(x.Cond), cloneStmts(x.Body)}
	case *For:
		return &For{x.Var, cloneNode(x.Iter), cloneStmts(x.Body)}
	case *Fn:
		return &Fn{
			Name: x.Name, Params: append([]string{}, x.Params...),
			Body: cloneStmts(x.Body), Async: x.Async,
			TypeParams: append([]string{}, x.TypeParams...),
			Static:     x.Static, Visibility: x.Visibility,
			ParamTypes: append([]string{}, x.ParamTypes...),
			ReturnType: x.ReturnType,
			// 💡 メソッド内ラムダの定義クラス（private 解決用）も引き継ぐ
			DefiningClass: x.DefiningClass,
		}
	case *Class:
		out := &Class{
			Name: x.Name, Parent: x.Parent,
			Parents:        append([]string{}, x.Parents...),
			TypeParams:     append([]string{}, x.TypeParams...),
			ParentTypeArgs: make([][]string, len(x.ParentTypeArgs)),
		}
		for i, args := range x.ParentTypeArgs {
			out.ParentTypeArgs[i] = append([]string{}, args...)
		}
		for _, f := range x.Fields {
			out.Fields = append(out.Fields, &InstanceField{
				Name: f.Name, Val: cloneNode(f.Val),
				Visibility: f.Visibility, Type: f.Type,
			})
		}
		for _, f := range x.StaticFields {
			out.StaticFields = append(out.StaticFields, &StaticField{
				Name: f.Name, Val: cloneNode(f.Val),
				Visibility: f.Visibility, Type: f.Type,
			})
		}
		for _, m := range x.Methods {
			out.Methods = append(out.Methods, cloneNode(m).(*Fn))
		}
		return out
	case *Return:
		return &Return{cloneNode(x.Val)}
	case *Throw:
		return &Throw{cloneNode(x.Val)}
	case *Try:
		return &Try{
			Body: cloneStmts(x.Body), CatchVar: x.CatchVar,
			Catch: cloneStmts(x.Catch), Finally: cloneStmts(x.Finally),
			HasCatch: x.HasCatch,
		}
	case *Break:
		return &Break{}
	case *Continue:
		return &Continue{}
	case *Num:
		return &Num{x.V}
	case *Str:
		return &Str{x.V}
	case *Bool:
		return &Bool{x.V}
	case *Null:
		return &Null{}
	case *Ident:
		return &Ident{x.Name}
	case *List:
		elems := make([]Node, len(x.Elems))
		for i, e := range x.Elems {
			elems[i] = cloneNode(e)
		}
		return &List{elems}
	case *Dict:
		vals := make([]Node, len(x.Vals))
		for i, v := range x.Vals {
			vals[i] = cloneNode(v)
		}
		return &Dict{append([]string{}, x.Keys...), vals}
	case *Index:
		return &Index{cloneNode(x.Obj), cloneNode(x.Idx)}
	case *Call:
		args := make([]Node, len(x.Args))
		for i, a := range x.Args {
			args[i] = cloneNode(a)
		}
		return &Call{Name: x.Name, Args: args, TypeArgs: append([]string{}, x.TypeArgs...)}
	case *Binary:
		return &Binary{x.Op, cloneNode(x.L), cloneNode(x.R)}
	case *Member:
		return &Member{cloneNode(x.Obj), x.Name}
	case *MethodCall:
		args := make([]Node, len(x.Args))
		for i, a := range x.Args {
			args[i] = cloneNode(a)
		}
		return &MethodCall{
			Obj: cloneNode(x.Obj), Name: x.Name, Args: args,
			TypeArgs: append([]string{}, x.TypeArgs...),
		}
	case *Await:
		return &Await{cloneNode(x.Val)}
	case *Unary:
		return &Unary{x.Op, cloneNode(x.V)}
	}
	return n
}
