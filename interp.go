// 📌 インタプリタ
package main

import (
	"fmt"
	"math"
	"strconv"
	"strings"
)

type Env struct {
	vars    map[string]interface{}
	order   []string
	parent  *Env
	fns     map[string]*Fn
	classes map[string]*Class
	out     *strings.Builder
}

func newEnv(out *strings.Builder) *Env {
	return &Env{vars: map[string]interface{}{}, fns: map[string]*Fn{}, classes: map[string]*Class{}, out: out}
}

func (e *Env) set(name string, v interface{}) {
	if _, ok := e.vars[name]; !ok {
		e.order = append(e.order, name)
	}
	e.vars[name] = v
}
func (e *Env) get(name string) (interface{}, bool) {
	if v, ok := e.vars[name]; ok {
		return v, true
	}
	if e.parent != nil {
		return e.parent.get(name)
	}
	return nil, false
}
func (e *Env) assign(name string, v interface{}) bool {
	if _, ok := e.vars[name]; ok {
		e.vars[name] = v
		return true
	}
	if e.parent != nil {
		return e.parent.assign(name, v)
	}
	return false
}

type flow int

const (
	flowNormal flow = iota
	flowBreak
	flowContinue
	flowReturn
	flowThrow
)

type Instance struct {
	Class  *Class
	Fields *OrderedMap
}

// 💡 Task は async 関数の遅延実行を表す。await で初めて実行され、
// 結果はキャッシュされる（決定的・逐次意味論）。
type Task struct {
	run  func() (interface{}, error)
	done bool
	val  interface{}
	err  error
}

func (t *Task) await() (interface{}, error) {
	if !t.done {
		t.val, t.err = t.run()
		t.done = true
	}
	return t.val, t.err
}

// 💡 SuperRef は super 参照（親クラスのメソッド解決起点）
type SuperRef struct {
	Inst  *Instance
	Class *Class // このクラスの親から解決する
}

func truthy(v interface{}) bool {
	switch x := v.(type) {
	case nil:
		return false
	case bool:
		return x
	case float64:
		return x != 0
	case string:
		return x != ""
	}
	return true
}

func stringify(v interface{}) string {
	switch x := v.(type) {
	case nil:
		return "null"
	case bool:
		if x {
			return "true"
		}
		return "false"
	case float64:
		if x == math.Trunc(x) && !math.IsInf(x, 0) {
			return strconv.FormatInt(int64(x), 10)
		}
		return strconv.FormatFloat(x, 'g', -1, 64)
	case string:
		return x
	case []interface{}:
		parts := make([]string, len(x))
		for i, e := range x {
			parts[i] = stringify(e)
		}
		return "[" + strings.Join(parts, ", ") + "]"
	case *OrderedMap:
		parts := []string{}
		for _, k := range x.Keys {
			parts = append(parts, k+": "+stringify(x.Vals[k]))
		}
		return "{" + strings.Join(parts, ", ") + "}"
	case *Instance:
		return stringify(x.Fields)
	case *Task:
		return "<task>"
	}
	return fmt.Sprintf("%v", v)
}

type OrderedMap struct {
	Keys []string
	Vals map[string]interface{}
}

func (e *Env) exec(stmts []Node) (flow, interface{}, error) {
	for _, s := range stmts {
		f, v, err := e.execOne(s)
		if err != nil || f != flowNormal {
			return f, v, err
		}
	}
	return flowNormal, nil, nil
}

func (e *Env) execOne(s Node) (flow, interface{}, error) {
	switch n := s.(type) {
	case *Let:
		v, err := e.eval(n.Val)
		if err != nil {
			return flowNormal, nil, err
		}
		e.set(n.Name, v)
	case *Assign:
		v, err := e.eval(n.Val)
		if err != nil {
			return flowNormal, nil, err
		}
		switch t := n.Target.(type) {
		case *Ident:
			if !e.assign(t.Name, v) {
				e.set(t.Name, v)
			}
		case *Index:
			obj, err := e.eval(t.Obj)
			if err != nil {
				return flowNormal, nil, err
			}
			idx, err := e.eval(t.Idx)
			if err != nil {
				return flowNormal, nil, err
			}
			switch o := obj.(type) {
			case []interface{}:
				o[int(idx.(float64))] = v
			case *OrderedMap:
				k := stringify(idx)
				if _, ok := o.Vals[k]; !ok {
					o.Keys = append(o.Keys, k)
				}
				o.Vals[k] = v
			default:
				return flowNormal, nil, fmt.Errorf("添字代入できない値です")
			}
		case *Member:
			obj, err := e.eval(t.Obj)
			if err != nil {
				return flowNormal, nil, err
			}
			switch o := obj.(type) {
			case *Instance:
				if _, ok := o.Fields.Vals[t.Name]; !ok {
					o.Fields.Keys = append(o.Fields.Keys, t.Name)
				}
				o.Fields.Vals[t.Name] = v
			case *OrderedMap:
				if _, ok := o.Vals[t.Name]; !ok {
					o.Keys = append(o.Keys, t.Name)
				}
				o.Vals[t.Name] = v
			default:
				return flowNormal, nil, fmt.Errorf("メンバー代入できない値です")
			}
		}
	case *ExprStmt:
		_, err := e.eval(n.Val)
		return flowNormal, nil, err
	case *If:
		c, err := e.eval(n.Cond)
		if err != nil {
			return flowNormal, nil, err
		}
		if truthy(c) {
			return e.exec(n.Then)
		}
		return e.exec(n.Else)
	case *While:
		for {
			c, err := e.eval(n.Cond)
			if err != nil {
				return flowNormal, nil, err
			}
			if !truthy(c) {
				break
			}
			f, v, err := e.exec(n.Body)
			if err != nil || f == flowReturn || f == flowThrow {
				return f, v, err
			}
			if f == flowBreak {
				break
			}
		}
	case *For:
		iter, err := e.eval(n.Iter)
		if err != nil {
			return flowNormal, nil, err
		}
		list, ok := iter.([]interface{})
		if !ok {
			return flowNormal, nil, fmt.Errorf("forで回せるのはリストです")
		}
		for _, item := range list {
			e.set(n.Var, item)
			f, v, err := e.exec(n.Body)
			if err != nil || f == flowReturn || f == flowThrow {
				return f, v, err
			}
			if f == flowBreak {
				break
			}
		}
	case *Fn:
		e.fns[n.Name] = n
	case *Class:
		e.classes[n.Name] = n
	case *Throw:
		v, err := e.eval(n.Val)
		if err != nil {
			return flowNormal, nil, err
		}
		return flowThrow, v, nil
	case *Try:
		f, v, err := e.exec(n.Body)
		if err != nil {
			if te, ok := err.(*thrownError); ok {
				f, v, err = flowThrow, te.v, nil
			} else {
				return f, v, err
			}
		}
		if f == flowThrow {
			if n.CatchVar != "" {
				e.set(n.CatchVar, v)
			}
			return e.exec(n.Catch)
		}
		return f, v, nil
	case *Return:
		v, err := e.eval(n.Val)
		return flowReturn, v, err
	case *Break:
		return flowBreak, nil, nil
	case *Continue:
		return flowContinue, nil, nil
	}
	return flowNormal, nil, nil
}

func (e *Env) eval(n Node) (interface{}, error) {
	switch x := n.(type) {
	case *Num:
		return x.V, nil
	case *Str:
		return x.V, nil
	case *Bool:
		return x.V, nil
	case *Null:
		return nil, nil
	case *Ident:
		if v, ok := e.get(x.Name); ok {
			return v, nil
		}
		return nil, fmt.Errorf("未定義の変数: %s", x.Name)
	case *List:
		out := []interface{}{}
		for _, el := range x.Elems {
			v, err := e.eval(el)
			if err != nil {
				return nil, err
			}
			out = append(out, v)
		}
		return out, nil
	case *Dict:
		m := &OrderedMap{Vals: map[string]interface{}{}}
		for i, k := range x.Keys {
			v, err := e.eval(x.Vals[i])
			if err != nil {
				return nil, err
			}
			m.Keys = append(m.Keys, k)
			m.Vals[k] = v
		}
		return m, nil
	case *Index:
		obj, err := e.eval(x.Obj)
		if err != nil {
			return nil, err
		}
		idx, err := e.eval(x.Idx)
		if err != nil {
			return nil, err
		}
		switch o := obj.(type) {
		case []interface{}:
			return o[int(idx.(float64))], nil
		case string:
			return string([]rune(o)[int(idx.(float64))]), nil
		case *OrderedMap:
			return o.Vals[stringify(idx)], nil
		}
		return nil, fmt.Errorf("添字参照できない値です")
	case *Unary:
		v, err := e.eval(x.V)
		if err != nil {
			return nil, err
		}
		if x.Op == "-" {
			return -v.(float64), nil
		}
		return !truthy(v), nil
	case *Binary:
		return e.binary(x)
	case *Await:
		v, err := e.eval(x.Val)
		if err != nil {
			return nil, err
		}
		if task, ok := v.(*Task); ok {
			return task.await()
		}
		return v, nil
	case *Call:
		return e.call(x)
	case *Member:
		obj, err := e.eval(x.Obj)
		if sup, ok := obj.(*SuperRef); ok {
			_ = sup
			return nil, fmt.Errorf("super.%s はメソッド呼び出しでのみ使えます", x.Name)
		}
		if err != nil {
			return nil, err
		}
		switch o := obj.(type) {
		case *Instance:
			return o.Fields.Vals[x.Name], nil
		case *OrderedMap:
			return o.Vals[x.Name], nil
		}
		return nil, fmt.Errorf("メンバー参照できない値です: %s", x.Name)
	case *MethodCall:
		obj, err := e.eval(x.Obj)
		if err != nil {
			return nil, err
		}
		if sup, ok := obj.(*SuperRef); ok {
			args := []interface{}{}
			for _, a := range x.Args {
				v, err := e.eval(a)
				if err != nil {
					return nil, err
				}
				args = append(args, v)
			}
			parent, ok := e.parentClass(sup.Class)
			if !ok {
				return nil, fmt.Errorf("親クラスがありません: %s", sup.Class.Name)
			}
			return e.callMethodFrom(sup.Inst, parent, x.Name, args)
		}
		inst, ok := obj.(*Instance)
		if !ok {
			return nil, fmt.Errorf("メソッド呼び出しできない値です: %s", x.Name)
		}
		args := []interface{}{}
		for _, a := range x.Args {
			v, err := e.eval(a)
			if err != nil {
				return nil, err
			}
			args = append(args, v)
		}
		return e.callMethod(inst, x.Name, args)
	}
	return nil, fmt.Errorf("評価できないノードです")
}

func (e *Env) binary(x *Binary) (interface{}, error) {
	if x.Op == "&&" {
		l, err := e.eval(x.L)
		if err != nil || !truthy(l) {
			return false, err
		}
		r, err := e.eval(x.R)
		return truthy(r), err
	}
	if x.Op == "||" {
		l, err := e.eval(x.L)
		if err != nil || truthy(l) {
			return true, err
		}
		r, err := e.eval(x.R)
		return truthy(r), err
	}
	l, err := e.eval(x.L)
	if err != nil {
		return nil, err
	}
	r, err := e.eval(x.R)
	if err != nil {
		return nil, err
	}
	switch x.Op {
	case "+":
		if ls, ok := l.(string); ok {
			return ls + stringify(r), nil
		}
		if rs, ok := r.(string); ok {
			return stringify(l) + rs, nil
		}
		return l.(float64) + r.(float64), nil
	case "-":
		return l.(float64) - r.(float64), nil
	case "*":
		return l.(float64) * r.(float64), nil
	case "/":
		return l.(float64) / r.(float64), nil
	case "%":
		return math.Mod(l.(float64), r.(float64)), nil
	case "==":
		return stringify(l) == stringify(r), nil
	case "!=":
		return stringify(l) != stringify(r), nil
	case "<":
		return l.(float64) < r.(float64), nil
	case "<=":
		return l.(float64) <= r.(float64), nil
	case ">":
		return l.(float64) > r.(float64), nil
	case ">=":
		return l.(float64) >= r.(float64), nil
	}
	return nil, fmt.Errorf("不明な演算子: %s", x.Op)
}

func (e *Env) call(x *Call) (interface{}, error) {
	args := []interface{}{}
	for _, a := range x.Args {
		v, err := e.eval(a)
		if err != nil {
			return nil, err
		}
		args = append(args, v)
	}
	switch x.Name {
	case "print":
		parts := make([]string, len(args))
		for i, a := range args {
			parts[i] = stringify(a)
		}
		e.out.WriteString(strings.Join(parts, " ") + "\n")
		return nil, nil
	case "len":
		switch v := args[0].(type) {
		case []interface{}:
			return float64(len(v)), nil
		case string:
			return float64(len([]rune(v))), nil
		case *OrderedMap:
			return float64(len(v.Keys)), nil
		case *Instance:
			return float64(len(v.Fields.Keys)), nil
		}
	case "range":
		n := int(args[0].(float64))
		out := []interface{}{}
		for i := 0; i < n; i++ {
			out = append(out, float64(i))
		}
		return out, nil
	case "str":
		return stringify(args[0]), nil
	case "int":
		switch v := args[0].(type) {
		case float64:
			return math.Trunc(v), nil
		case string:
			f, err := strconv.ParseFloat(v, 64)
			return f, err
		}
	case "push":
		list := args[0].([]interface{})
		return append(list, args[1]), nil
	}
	if cls, ok := e.lookupClass(x.Name); ok {
		inst := &Instance{Class: cls, Fields: &OrderedMap{Vals: map[string]interface{}{}}}
		_, hasInit := e.findMethod(cls, "init")
		if hasInit {
			if _, err := e.callMethod(inst, "init", args); err != nil {
				return nil, err
			}
		} else if len(args) > 0 {
			return nil, fmt.Errorf("クラス %s には init がありません", x.Name)
		}
		return inst, nil
	}
	fn, ok := e.fns[x.Name]
	if !ok && e.parent != nil {
		// 💡 親スコープの関数を探す
		root := e
		for root.parent != nil {
			root = root.parent
		}
		fn, ok = root.fns[x.Name]
	}
	if !ok {
		return nil, fmt.Errorf("未定義の関数: %s", x.Name)
	}
	run := func() (interface{}, error) {
		child := newEnv(e.out)
		child.parent = e
		child.fns = e.fns
		child.classes = e.classes
		for i, p := range fn.Params {
			if i < len(args) {
				child.set(p, args[i])
			}
		}
		f, v, err := child.exec(fn.Body)
		if f == flowThrow {
			return nil, &thrownError{v}
		}
		return v, err
	}
	if fn.Async {
		return &Task{run: run}, nil
	}
	return run()
}

type thrownError struct{ v interface{} }

func (t *thrownError) Error() string { return "未捕捉の例外: " + stringify(t.v) }

func (e *Env) lookupClass(name string) (*Class, bool) {
	if c, ok := e.classes[name]; ok {
		return c, true
	}
	if e.parent != nil {
		return e.parent.lookupClass(name)
	}
	return nil, false
}

// 💡 parentClass は親クラス定義を返す
func (e *Env) parentClass(cls *Class) (*Class, bool) {
	if cls == nil || cls.Parent == "" {
		return nil, false
	}
	return e.lookupClass(cls.Parent)
}

// 💡 findMethod は継承チェーンを辿ってメソッドと定義クラスを返す
func (e *Env) findMethod(cls *Class, name string) (*Fn, bool) {
	for c := cls; c != nil; {
		for _, m := range c.Methods {
			if m.Name == name {
				return m, true
			}
		}
		parent, ok := e.parentClass(c)
		if !ok {
			return nil, false
		}
		c = parent
	}
	return nil, false
}

func (e *Env) callMethod(inst *Instance, name string, args []interface{}) (interface{}, error) {
	return e.callMethodFrom(inst, inst.Class, name, args)
}

func (e *Env) callMethodFrom(inst *Instance, start *Class, name string, args []interface{}) (interface{}, error) {
	for c := start; c != nil; {
		for _, m := range c.Methods {
			if m.Name == name {
				defining := c
				run := func() (interface{}, error) {
					child := newEnv(e.out)
					child.parent = e
					child.fns = e.fns
					child.classes = e.classes
					child.set("this", inst)
					child.set("super", &SuperRef{Inst: inst, Class: defining})
					for i, p := range m.Params {
						if i < len(args) {
							child.set(p, args[i])
						}
					}
					f, v, err := child.exec(m.Body)
					if f == flowThrow {
						return nil, &thrownError{v}
					}
					return v, err
				}
				if m.Async {
					return &Task{run: run}, nil
				}
				return run()
			}
		}
		parent, ok := e.parentClass(c)
		if !ok {
			break
		}
		c = parent
	}
	return nil, fmt.Errorf("未定義のメソッド: %s.%s", start.Name, name)
}

func runProgram(prog *Program) (string, *Env, error) {
	var out strings.Builder
	env := newEnv(&out)
	f, v, err := env.exec(prog.Stmts)
	if err == nil && f == flowThrow {
		err = &thrownError{v}
	}
	return out.String(), env, err
}
