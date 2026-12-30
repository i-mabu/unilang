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
	g := &gen{target: target}
	switch target {
	case "python", "javascript", "typescript", "ruby", "php":
		if target == "php" {
			g.line("<?php")
		}
		for _, s := range prog.Stmts {
			if err := g.stmt(s); err != nil {
				return "", err
			}
		}
	case "go":
		g.sb.WriteString(goPrelude)
		var fns []*Fn
		for _, s := range prog.Stmts {
			if f, ok := s.(*Fn); ok {
				fns = append(fns, f)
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
			if err := g.stmt(s); err != nil {
				return "", err
			}
		}
		g.indent--
		g.line("}")
	case "rust", "java", "csharp":
		return generateTyped(prog, target)
	default:
		return "", fmt.Errorf("未対応の変換先です: %s", target)
	}
	return g.sb.String(), nil
}

func (g *gen) ident(name string) string {
	if g.target == "php" {
		return "$" + name
	}
	return name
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
			g.line("def " + n.Name + "(" + strings.Join(n.Params, ", ") + "):")
			return g.block(n.Body)
		case "ruby":
			g.line("def " + n.Name + "(" + strings.Join(n.Params, ", ") + ")")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("end")
		case "php":
			params := make([]string, len(n.Params))
			for i, p := range n.Params {
				params[i] = "$" + p
			}
			g.line("function " + n.Name + "(" + strings.Join(params, ", ") + ") {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
		case "go":
			params := make([]string, len(n.Params))
			for i, p := range n.Params {
				params[i] = p + " any"
			}
			g.line("func " + n.Name + "(" + strings.Join(params, ", ") + ") any {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("    return nil")
			g.line("}")
		case "typescript":
			params := make([]string, len(n.Params))
			for i, p := range n.Params {
				params[i] = p + ": any"
			}
			g.line("function " + n.Name + "(" + strings.Join(params, ", ") + "): any {")
			if err := g.block(n.Body); err != nil {
				return err
			}
			g.line("}")
		default:
			g.line("function " + n.Name + "(" + strings.Join(n.Params, ", ") + ") {")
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
	default:
		return fmt.Errorf("変換未対応の構文です: %T", s)
	}
	return nil
}

func (g *gen) expr(n Node) (string, error) {
	switch x := n.(type) {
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
		return x.Name + "(" + joined + ")", nil
	}
	return "", fmt.Errorf("変換未対応の式です: %T", n)
}
