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
	// 💡 callerClass は実行中メソッドの定義クラス（private 検査用、クラス外は nil）
	callerClass *Class
	// 💡 statics はクラス名→静的フィールド値（定義クラス側に保持し全環境で共有）
	statics map[string]*OrderedMap
	// 💡 varTypes は注釈で強制される変数型（代入時に実行時検査する）
	varTypes map[string]string
	// 💡 knownTypes は推定で分かる変数型（添字代入・push の検査用、再代入で更新）
	knownTypes map[string]string
	// 💡 typeBindings は実行中ジェネリクスの型パラメータ束縛
	typeBindings map[string]string
	// 💡 returnType は実行中関数・メソッドの戻り値型（束縛置換済み）
	returnType string
}

func newEnv(out *strings.Builder) *Env {
	return &Env{
		vars: map[string]interface{}{}, fns: map[string]*Fn{},
		classes: map[string]*Class{}, statics: map[string]*OrderedMap{}, out: out,
	}
}

// 💡 childEnv は関数・メソッド呼び出し用の子環境を作る（定義表と静的領域は共有）
func (e *Env) childEnv() *Env {
	return &Env{
		vars:    map[string]interface{}{},
		parent:  e,
		fns:     e.fns,
		classes: e.classes,
		statics: e.statics,
		out:     e.out,
	}
}

func (e *Env) setVarType(name, t string) {
	if e.varTypes == nil {
		e.varTypes = map[string]string{}
	}
	e.varTypes[name] = t
}

func (e *Env) setKnownType(name, t string) {
	if e.knownTypes == nil {
		e.knownTypes = map[string]string{}
	}
	e.knownTypes[name] = t
}

// 💡 evalArgs は引数列を順に評価する
func (e *Env) evalArgs(args []Node) ([]interface{}, error) {
	if len(args) == 0 {
		return nil, nil
	}
	out := make([]interface{}, len(args))
	for i, a := range args {
		v, err := e.eval(a)
		if err != nil {
			return nil, err
		}
		out[i] = v
	}
	return out, nil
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
	return e.assignEnv(name, v) != nil
}

func (e *Env) assignEnv(name string, v interface{}) *Env {
	for env := e; env != nil; env = env.parent {
		if _, ok := env.vars[name]; ok {
			env.vars[name] = v
			return env
		}
	}
	return nil
}

// 💡 lookupVarType は強制型・推定型を親環境まで探す
func (e *Env) lookupVarType(name string) (string, bool) {
	for env := e; env != nil; env = env.parent {
		if t, ok := env.varTypes[name]; ok {
			return t, true
		}
	}
	return "", false
}

func (e *Env) lookupKnownType(name string) string {
	for env := e; env != nil; env = env.parent {
		if t, ok := env.knownTypes[name]; ok {
			return t
		}
		if t, ok := env.varTypes[name]; ok {
			return t
		}
	}
	return ""
}

// 💡 resolveType は型名中の型パラメータを現在の束縛で解決する
func (e *Env) resolveType(t string) string {
	return substType(t, e.typeBindings)
}

// 💡 checkResolved は解決済み型で値を検査する（未解決型パラメータは通す）
func (e *Env) checkResolved(v interface{}, want string) error {
	if want == "" {
		return nil
	}
	return checkValueType(v, want, e.classes, e.allTypeParamSet())
}

func (e *Env) allTypeParamSet() map[string]bool {
	out := map[string]bool{}
	for _, cls := range e.classes {
		for _, tp := range cls.TypeParams {
			out[tp] = true
		}
		for _, m := range cls.Methods {
			for _, tp := range m.TypeParams {
				out[tp] = true
			}
		}
	}
	for _, fn := range e.fns {
		for _, tp := range fn.TypeParams {
			out[tp] = true
		}
	}
	return out
}

// 💡 estimateKnownType は式の推定型を返す（添字代入・push・別名の検査用）
func (e *Env) estimateKnownType(n Node) string {
	switch x := n.(type) {
	case *Num:
		return numType(x.V)
	case *Str:
		return "string"
	case *Bool:
		return "bool"
	case *Null:
		return "null"
	case *Ident:
		if x.Name == "this" {
			if inst, ok := e.get("this"); ok {
				if i, isInst := inst.(*Instance); isInst {
					return inferTypeFromValue(i)
				}
			}
			return ""
		}
		return e.lookupKnownType(x.Name)
	case *List:
		elem := ""
		for _, el := range x.Elems {
			elem = unifyType(elem, e.estimateKnownType(el))
		}
		if elem == "" || elem == "unknown" {
			return "list"
		}
		return "list<" + elem + ">"
	case *Dict:
		// 💡 辞書リテラルは異種値を持ちうるため値型を推定しない
		return "dict"
	case *Index:
		base, args := typeBaseArgs(e.estimateKnownType(x.Obj))
		if base == "list" && len(args) > 0 {
			return args[0]
		}
		if base == "dict" && len(args) > 1 {
			return args[1]
		}
		if base == "string" {
			return "string"
		}
	case *Member:
		if cls, ok := e.classRef(x.Obj); ok {
			if f, _, found := e.findStaticField(cls, x.Name); found && f.Type != "" {
				return normalizeType(f.Type)
			}
			return ""
		}
		objType := e.estimateKnownType(x.Obj)
		base, args := typeBaseArgs(objType)
		if cls, ok := e.classes[base]; ok {
			bindings := map[string]string{}
			for i, tp := range cls.TypeParams {
				if i < len(args) {
					bindings[tp] = args[i]
				}
			}
			if ft, has := enforcedFieldTypes(cls, e.classes)[x.Name]; has {
				return substType(ft, bindings)
			}
		}
		if base == "dict" && len(args) > 1 {
			return args[1]
		}
	case *Call:
		switch x.Name {
		case "len", "int":
			return "int"
		case "str":
			return "string"
		case "range":
			return "list<int>"
		case "push":
			if len(x.Args) > 0 {
				return e.estimateKnownType(x.Args[0])
			}
		}
		if cls, ok := e.classes[x.Name]; ok {
			if len(cls.TypeParams) == 0 {
				return cls.Name
			}
			args := make([]string, len(cls.TypeParams))
			for i := range args {
				if i < len(x.TypeArgs) {
					args[i] = e.resolveType(x.TypeArgs[i])
				} else {
					args[i] = "unknown"
				}
			}
			return cls.Name + "<" + strings.Join(args, ",") + ">"
		}
		if fn, ok := e.fns[x.Name]; ok && fn.ReturnType != "" {
			bindings := map[string]string{}
			for i, tp := range fn.TypeParams {
				if i < len(x.TypeArgs) {
					bindings[tp] = e.resolveType(x.TypeArgs[i])
				}
			}
			return substType(fn.ReturnType, bindings)
		}
	case *Binary:
		lt := e.estimateKnownType(x.L)
		rt := e.estimateKnownType(x.R)
		switch x.Op {
		case "&&", "||", "==", "!=", "<", "<=", ">", ">=":
			return "bool"
		case "+":
			if lt == "string" || rt == "string" {
				return "string"
			}
			if isNumeric(lt) && isNumeric(rt) {
				return unifyElem(lt, rt)
			}
		case "-", "*", "%":
			if isNumeric(lt) && isNumeric(rt) {
				return unifyElem(lt, rt)
			}
		case "/":
			if isNumeric(lt) && isNumeric(rt) {
				return "float"
			}
		}
	case *Unary:
		if x.Op == "!" {
			return "bool"
		}
		return e.estimateKnownType(x.V)
	case *Await:
		return e.estimateKnownType(x.Val)
	}
	return ""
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
	// 💡 Privates は private インスタンスフィールドの値（キー "定義クラス.名前"）。
	// 公開フィールドと分けることで表示・len へ漏らさず、同名 private の
	// 親子宣言も別スロットとして保持する。
	Privates map[string]interface{}
	// 💡 TypeArgs は生成時の型引数（束縛解決済み、実行時検査用）
	TypeArgs []string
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
		if _, isLambda := x.Vals[lambdaKey]; isLambda {
			if _, hasEnv := x.Vals[envKey]; hasEnv {
				return "<lambda>"
			}
		}
		parts := []string{}
		for _, k := range x.Keys {
			if strings.HasPrefix(k, "_uni_priv_") {
				continue
			}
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
		if n.Type != "" {
			want := e.resolveType(n.Type)
			if err := e.checkResolved(v, want); err != nil {
				return flowNormal, nil, err
			}
			e.setVarType(n.Name, want)
			e.setKnownType(n.Name, want)
		} else {
			delete(e.varTypes, n.Name)
			if known := e.estimateKnownType(n.Val); known != "" {
				e.setKnownType(n.Name, known)
			} else {
				delete(e.knownTypes, n.Name)
			}
		}
		e.set(n.Name, v)
	case *Assign:
		v, err := e.eval(n.Val)
		if err != nil {
			return flowNormal, nil, err
		}
		switch t := n.Target.(type) {
		case *Ident:
			want, enforced := e.lookupVarType(t.Name)
			if enforced {
				if err := e.checkResolved(v, want); err != nil {
					return flowNormal, nil, err
				}
			}
			owner := e.assignEnv(t.Name, v)
			if owner == nil {
				e.set(t.Name, v)
				owner = e
			}
			// 💡 推定型は代入先の環境で更新する（強制型は維持）
			if !enforced {
				if known := e.estimateKnownType(n.Val); known != "" {
					owner.setKnownType(t.Name, known)
				} else {
					delete(owner.knownTypes, t.Name)
				}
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
			if objType := e.estimateKnownType(t.Obj); objType != "" {
				base, args := typeBaseArgs(objType)
				if base == "list" && len(args) > 0 {
					if err := e.checkResolved(v, args[0]); err != nil {
						return flowNormal, nil, err
					}
				}
				if base == "dict" && len(args) > 1 {
					if err := e.checkResolved(v, args[1]); err != nil {
						return flowNormal, nil, err
					}
				}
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
			if cls, ok := e.classRef(t.Obj); ok {
				return flowNormal, nil, e.setStaticField(cls, t.Name, v)
			}
			obj, err := e.eval(t.Obj)
			if err != nil {
				return flowNormal, nil, err
			}
			switch o := obj.(type) {
			case *Instance:
				if ft, has := enforcedFieldTypes(o.Class, e.classes)[t.Name]; has {
					bindings, _ := classBindingsFor(o, o.Class.Name, e.classes)
					// 💡 フィールド型の型パラメータは定義クラス束縛で解決する。
					// 定義クラスが親の場合は親束縛も混ぜる。
					merged := map[string]string{}
					for _, cls := range e.classChain(o.Class) {
						if b, found := classBindingsFor(o, cls.Name, e.classes); found {
							for k, val := range b {
								if _, exists := merged[k]; !exists {
									merged[k] = val
								}
							}
						}
					}
					_ = bindings
					if err := e.checkResolved(v, substType(ft, merged)); err != nil {
						return flowNormal, nil, err
					}
				}
				if f, def, found := e.findInstanceField(o.Class, t.Name); found && f.IsPrivate() {
					if err := e.checkPrivate(def, f.Visibility, t.Name); err != nil {
						return flowNormal, nil, err
					}
					if o.Privates == nil {
						o.Privates = map[string]interface{}{}
					}
					o.Privates[def.Name+"."+t.Name] = v
					return flowNormal, nil, nil
				}
				if _, has := o.Fields.Vals[t.Name]; !has {
					if _, def, isStatic := e.findStaticField(o.Class, t.Name); isStatic {
						return flowNormal, nil, fmt.Errorf("静的フィールド %s.%s へは %s.%s = ... と代入してください", def.Name, t.Name, def.Name, t.Name)
					}
				}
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
		elemType := ""
		if iterType := e.estimateKnownType(n.Iter); iterType != "" {
			if base, args := typeBaseArgs(iterType); base == "list" && len(args) > 0 {
				elemType = args[0]
			}
		}
		for _, item := range list {
			if elemType != "" {
				if err := e.checkResolved(item, elemType); err != nil {
					return flowNormal, nil, err
				}
				e.setKnownType(n.Var, elemType)
			}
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
		if prev, dup := e.classes[n.Name]; dup {
			mergeClassInto(prev, n)
			if err := e.initStatics(n); err != nil {
				return flowNormal, nil, err
			}
			return flowNormal, nil, nil
		}
		e.classes[n.Name] = n
		if err := e.initStatics(n); err != nil {
			return flowNormal, nil, err
		}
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
			} else if len(n.Finally) == 0 {
				return f, v, err
			}
		}
		if err == nil && f == flowThrow && (n.HasCatch || n.Catch != nil) {
			if n.CatchVar != "" {
				delete(e.varTypes, n.CatchVar)
				delete(e.knownTypes, n.CatchVar)
				e.set(n.CatchVar, v)
			}
			f, v, err = e.exec(n.Catch)
		}
		if len(n.Finally) > 0 {
			ff, fv, ferr := e.exec(n.Finally)
			if ferr != nil {
				return ff, fv, ferr
			}
			if ff != flowNormal {
				return ff, fv, nil
			}
		}
		return f, v, err
	case *Return:
		v, err := e.eval(n.Val)
		if err != nil {
			return flowReturn, v, err
		}
		if e.returnType != "" {
			if err := e.checkResolved(v, e.returnType); err != nil {
				return flowNormal, nil, err
			}
		}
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
			if i, ok := idx.(float64); ok && int(i) >= 0 && int(i) < len(o) {
				return o[int(i)], nil
			}
			return nil, nil
		case string:
			runes := []rune(o)
			if i, ok := idx.(float64); ok && int(i) >= 0 && int(i) < len(runes) {
				return string(runes[int(i)]), nil
			}
			return nil, nil
		case *OrderedMap:
			return o.Vals[stringify(idx)], nil
		case *Instance:
			// 💡 メンバー振り分けのフィールド探索用。private は添字経由では見せない
			return o.Fields.Vals[stringify(idx)], nil
		}
		return nil, nil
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
		if cls, ok := e.classRef(x.Obj); ok {
			return e.getStaticField(cls, x.Name)
		}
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
			if f, def, found := e.findInstanceField(o.Class, x.Name); found && f.IsPrivate() {
				if err := e.checkPrivate(def, f.Visibility, x.Name); err != nil {
					return nil, err
				}
				return o.Privates[def.Name+"."+x.Name], nil
			}
			if v, has := o.Fields.Vals[x.Name]; has {
				return v, nil
			}
			if _, def, isStatic := e.findStaticField(o.Class, x.Name); isStatic {
				return nil, fmt.Errorf("静的フィールド %s.%s へは %s.%s と参照してください", def.Name, x.Name, def.Name, x.Name)
			}
			return nil, nil
		case *OrderedMap:
			return o.Vals[x.Name], nil
		}
		return nil, nil
	case *MethodCall:
		// 💡 ClassName.method() は静的メソッド呼び出し（同名変数があればそちら優先）
		if cls, ok := e.classRef(x.Obj); ok {
			args, err := e.evalArgs(x.Args)
			if err != nil {
				return nil, err
			}
			return e.callStatic(cls, x.Name, args, x.TypeArgs)
		}
		obj, err := e.eval(x.Obj)
		if err != nil {
			return nil, err
		}
		if sup, ok := obj.(*SuperRef); ok {
			args, err := e.evalArgs(x.Args)
			if err != nil {
				return nil, err
			}
			parent, ok := e.parentClass(sup.Class)
			if !ok {
				return nil, fmt.Errorf("親クラスがありません: %s", sup.Class.Name)
			}
			if sup.Inst == nil {
				// 💡 静的メソッド内の super.m() は親の静的メソッドを呼ぶ
				return e.callStaticFrom(parent, x.Name, args, x.TypeArgs)
			}
			return e.callMethodFrom(sup.Inst, parent, x.Name, args, x.TypeArgs)
		}
		inst, ok := obj.(*Instance)
		if !ok {
			return nil, fmt.Errorf("メソッド呼び出しできない値です: %s", x.Name)
		}
		args, err := e.evalArgs(x.Args)
		if err != nil {
			return nil, err
		}
		return e.callMethod(inst, x.Name, args, x.TypeArgs)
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
		return valueEq(l, r), nil
	case "!=":
		return !valueEq(l, r), nil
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

// 💡 valueEq は stringify 比較と同等の等価判定を高速経路で行う
func valueEq(l, r interface{}) bool {
	switch a := l.(type) {
	case nil:
		return r == nil
	case bool:
		b, ok := r.(bool)
		return ok && a == b
	case float64:
		if b, ok := r.(float64); ok {
			if math.IsNaN(a) && math.IsNaN(b) {
				return true
			}
			return a == b
		}
	case string:
		if b, ok := r.(string); ok {
			return a == b
		}
	}
	return stringify(l) == stringify(r)
}

func (e *Env) call(x *Call) (interface{}, error) {
	args, err := e.evalArgs(x.Args)
	if err != nil {
		return nil, err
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
		if len(args) != 2 {
			return nil, fmt.Errorf("push の引数が 2 件ですが、%d 件渡されています", len(args))
		}
		if len(x.Args) > 0 {
			if listType := e.estimateKnownType(x.Args[0]); listType != "" {
				if base, targs := typeBaseArgs(listType); base == "list" && len(targs) > 0 {
					if err := e.checkResolved(args[1], targs[0]); err != nil {
						return nil, err
					}
				}
			}
		}
		list := args[0].([]interface{})
		return append(list, args[1]), nil
	}
	if x.Name == "uniCheckType" && len(args) >= 2 {
		want := stringify(args[1])
		allowed := ""
		if len(args) >= 3 {
			allowed = stringify(args[2])
		}
		base, _ := typeBaseArgs(normalizeType(want))
		switch base {
		case "", "unknown", "any", "int", "float", "string", "bool", "null", "void", "list", "dict":
		default:
			// 💡 生成ヘルパーと同じく、許可クラス一覧が空の未知型（型パラメータ等）は通す
			if allowed == "" {
				return args[0], nil
			}
		}
		if err := checkValueType(args[0], want, e.classes, nil); err != nil {
			return nil, err
		}
		return args[0], nil
	}
	if cls, ok := e.lookupClass(x.Name); ok {
		inst := &Instance{
			Class: cls, Fields: &OrderedMap{Vals: map[string]interface{}{}},
			Privates: map[string]interface{}{},
		}
		init, initDef, hasInit := e.findMethodDef(cls, "init")
		if !hasInit && len(args) > 0 {
			return nil, fmt.Errorf("クラス %s には init がありません", x.Name)
		}
		if hasInit {
			if err := e.checkPrivate(initDef, init.Visibility, "init"); err != nil {
				return nil, err
			}
		}
		// 💡 宣言フィールドは継承チェーン全体分を init 本体より前に初期化する
		if err := e.initInstanceFields(inst); err != nil {
			return nil, err
		}
		var paramTypes []string
		if hasInit {
			if len(args) != len(init.Params) {
				return nil, fmt.Errorf("%s の引数が %d 件ですが、%d 件渡されています", cls.Name, len(init.Params), len(args))
			}
			paramTypes = init.ParamTypes
		} else if len(args) > 0 {
			return nil, fmt.Errorf("クラス %s には init がありません", x.Name)
		}
		bindings, err := resolveBindings(cls.Name, cls.TypeParams, x.TypeArgs, paramTypes, args, e.typeBindings, e.classes)
		if err != nil {
			return nil, err
		}
		if err := checkCallValues(cls.TypeParams, x.TypeArgs, paramTypes, args, bindings, e.classes); err != nil {
			return nil, err
		}
		for _, tp := range cls.TypeParams {
			inst.TypeArgs = append(inst.TypeArgs, bindings[tp])
		}
		if hasInit {
			if _, err := e.callMethod(inst, "init", args, nil); err != nil {
				return nil, err
			}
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
	if len(args) != len(fn.Params) {
		return nil, fmt.Errorf("%s の引数が %d 件ですが、%d 件渡されています", fn.Name, len(fn.Params), len(args))
	}
	var bindings map[string]string
	hasPT := hasAnnot(fn.ParamTypes)
	if len(fn.TypeParams) > 0 || len(x.TypeArgs) > 0 || hasPT {
		var err error
		bindings, err = resolveBindings(fn.Name, fn.TypeParams, x.TypeArgs, fn.ParamTypes, args, e.typeBindings, e.classes)
		if err != nil {
			return nil, err
		}
		// 💡 引数検査は呼び出し時点（async でもタスク生成前）に行う
		if err := checkCallValues(fn.TypeParams, x.TypeArgs, fn.ParamTypes, args, bindings, e.classes); err != nil {
			return nil, err
		}
	}
	if fn.Async {
		return &Task{run: func() (interface{}, error) {
			return e.runFnBody(fn, args, bindings, hasPT)
		}}, nil
	}
	return e.runFnBody(fn, args, bindings, hasPT)
}

func (e *Env) runFnBody(fn *Fn, args []interface{}, bindings map[string]string, hasPT bool) (interface{}, error) {
	child := e.childEnv()
	if fn.DefiningClass != "" {
		child.callerClass = e.classes[fn.DefiningClass]
	}
	child.typeBindings = bindings
	if fn.ReturnType != "" {
		child.returnType = substType(fn.ReturnType, bindings)
	}
	for i, p := range fn.Params {
		child.set(p, args[i])
		if hasPT && i < len(fn.ParamTypes) && fn.ParamTypes[i] != "" {
			want := substType(fn.ParamTypes[i], bindings)
			child.setVarType(p, want)
			child.setKnownType(p, want)
		} else if !hasPT && i < len(fn.TypeParams) {
			if bound, ok := bindings[fn.TypeParams[i]]; ok && bound != "" {
				child.setKnownType(p, bound)
			}
		}
	}
	f, v, err := child.exec(fn.Body)
	if err != nil {
		return nil, err
	}
	if f == flowThrow {
		return nil, &thrownError{v}
	}
	if f != flowReturn && child.returnType != "" {
		if err := child.checkResolved(v, child.returnType); err != nil {
			return nil, err
		}
	}
	return v, nil
}

func hasAnnot(paramTypes []string) bool {
	for _, pt := range paramTypes {
		if pt != "" {
			return true
		}
	}
	return false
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

// 💡 parentClass は第一親クラス定義を返す（super の解決先）
func (e *Env) parentClass(cls *Class) (*Class, bool) {
	names := cls.ParentNames()
	if len(names) == 0 {
		return nil, false
	}
	return e.lookupClass(names[0])
}

// 💡 classChain は多重継承の線形化を返す。自クラス→各親（左から深さ優先）で、
// 同名クラスは初出のみ（ダイヤモンド継承でも1回）。メソッド解決はこの順で
// 最初に見つかった定義が勝ち、自クラスの定義が全ての親に優先する。
func (e *Env) classChain(cls *Class) []*Class {
	var out []*Class
	seen := map[string]bool{}
	var walk func(c *Class)
	walk = func(c *Class) {
		if c == nil || seen[c.Name] {
			return
		}
		seen[c.Name] = true
		out = append(out, c)
		for _, name := range c.ParentNames() {
			if parent, ok := e.lookupClass(name); ok {
				walk(parent)
			}
		}
	}
	walk(cls)
	return out
}

// 💡 classRef は式が「変数で上書きされていないクラス名」ならそのクラスを返す
func (e *Env) classRef(n Node) (*Class, bool) {
	id, ok := n.(*Ident)
	if !ok || id.Name == "this" || id.Name == "super" {
		return nil, false
	}
	if _, isVar := e.get(id.Name); isVar {
		return nil, false
	}
	return e.lookupClass(id.Name)
}

// 💡 checkPrivate は private メンバーへのクラス外アクセスを明示エラーにする。
// 同じ定義クラスのメソッド内（別インスタンス経由含む）からのみ許可する。
func (e *Env) checkPrivate(defining *Class, visibility, name string) error {
	if visibility != "private" {
		return nil
	}
	if e.callerClass != nil && e.callerClass.Name == defining.Name {
		return nil
	}
	return fmt.Errorf("private メンバー %s.%s へはクラス外からアクセスできません", defining.Name, name)
}

// 💡 findInstanceField はインスタンスフィールドと定義クラスを線形化順に探す。
// private メソッドと同じく最初に見つかった宣言が勝つ（子で再宣言した
// private フィールドは親メソッドからも見えなくなる）。
func (e *Env) findInstanceField(cls *Class, name string) (*InstanceField, *Class, bool) {
	for _, c := range e.classChain(cls) {
		for _, f := range c.Fields {
			if f.Name == name {
				return f, c, true
			}
		}
	}
	return nil, nil, false
}

// 💡 fieldInitOrder はフィールド初期化順（親を左から再帰的に先に、次に自クラス）。
// ダイヤモンド継承でも同じクラスのフィールドは1回だけ初期化する。
func (e *Env) fieldInitOrder(cls *Class) []*Class {
	var out []*Class
	seen := map[string]bool{}
	var walk func(c *Class)
	walk = func(c *Class) {
		if c == nil || seen[c.Name] {
			return
		}
		seen[c.Name] = true
		for _, name := range c.ParentNames() {
			if parent, ok := e.lookupClass(name); ok {
				walk(parent)
			}
		}
		out = append(out, c)
	}
	walk(cls)
	return out
}

// 💡 initInstanceFields は宣言フィールドの初期化子を評価してインスタンスへ入れる。
// 初期化子内では this と定義クラスの private メンバーを使える。
func (e *Env) initInstanceFields(inst *Instance) error {
	for _, def := range e.fieldInitOrder(inst.Class) {
		for _, f := range def.Fields {
			var v interface{}
			if f.Val != nil {
				child := e.childEnv()
				child.callerClass = def
				child.set("this", inst)
				child.set("super", &SuperRef{Inst: inst, Class: def})
				var err error
				v, err = child.eval(f.Val)
				if err != nil {
					return err
				}
			}
			if f.IsPrivate() {
				inst.Privates[def.Name+"."+f.Name] = v
			} else {
				if _, ok := inst.Fields.Vals[f.Name]; !ok {
					inst.Fields.Keys = append(inst.Fields.Keys, f.Name)
				}
				inst.Fields.Vals[f.Name] = v
			}
		}
	}
	return nil
}

// 💡 findStaticField は静的フィールドと定義クラスを線形化順に探す
func (e *Env) findStaticField(cls *Class, name string) (*StaticField, *Class, bool) {
	for _, c := range e.classChain(cls) {
		for _, f := range c.StaticFields {
			if f.Name == name {
				return f, c, true
			}
		}
	}
	return nil, nil, false
}

// 💡 initStatics はクラス定義時に静的フィールド初期化子を評価する（再定義時は作り直す）
func (e *Env) initStatics(cls *Class) error {
	store := &OrderedMap{Vals: map[string]interface{}{}}
	e.statics[cls.Name] = store
	child := e.childEnv()
	child.callerClass = cls
	for _, f := range cls.StaticFields {
		if _, dup := store.Vals[f.Name]; dup {
			return fmt.Errorf("静的フィールド %s.%s が重複しています", cls.Name, f.Name)
		}
		v, err := child.eval(f.Val)
		if err != nil {
			return err
		}
		if f.Type != "" {
			if err := child.checkResolved(v, normalizeType(f.Type)); err != nil {
				return err
			}
		}
		store.Keys = append(store.Keys, f.Name)
		store.Vals[f.Name] = v
	}
	return nil
}

func (e *Env) staticStore(defining *Class) *OrderedMap {
	store, ok := e.statics[defining.Name]
	if !ok {
		store = &OrderedMap{Vals: map[string]interface{}{}}
		e.statics[defining.Name] = store
	}
	return store
}

// 💡 getStaticField は ClassName.field 参照（継承した静的フィールドは定義側の値を共有）
func (e *Env) getStaticField(cls *Class, name string) (interface{}, error) {
	f, defining, ok := e.findStaticField(cls, name)
	if !ok {
		if m, mDef, isMethod := e.findMethodDef(cls, name); isMethod {
			if m.Static {
				return nil, fmt.Errorf("静的メソッド %s.%s は %s.%s(...) と呼び出してください", mDef.Name, name, cls.Name, name)
			}
			return nil, fmt.Errorf("インスタンスメソッド %s.%s へはインスタンス経由でアクセスしてください", cls.Name, name)
		}
		return nil, fmt.Errorf("未定義の静的フィールド: %s.%s", cls.Name, name)
	}
	if err := e.checkPrivate(defining, f.Visibility, name); err != nil {
		return nil, err
	}
	return e.staticStore(defining).Vals[name], nil
}

// 💡 setStaticField は ClassName.field = ... 代入
func (e *Env) setStaticField(cls *Class, name string, v interface{}) error {
	f, defining, ok := e.findStaticField(cls, name)
	if !ok {
		return fmt.Errorf("未定義の静的フィールド: %s.%s（static let で宣言してください）", cls.Name, name)
	}
	if err := e.checkPrivate(defining, f.Visibility, name); err != nil {
		return err
	}
	if f.Type != "" {
		if err := e.checkResolved(v, normalizeType(f.Type)); err != nil {
			return err
		}
	}
	store := e.staticStore(defining)
	if _, has := store.Vals[name]; !has {
		store.Keys = append(store.Keys, name)
	}
	store.Vals[name] = v
	return nil
}

// 💡 findMethodDef は線形化順にメソッドと定義クラスを探す
func (e *Env) findMethodDef(cls *Class, name string) (*Fn, *Class, bool) {
	for _, c := range e.classChain(cls) {
		for _, m := range c.Methods {
			if m.Name == name {
				return m, c, true
			}
		}
	}
	return nil, nil, false
}

// 💡 findMethod は継承チェーンを辿ってメソッドを返す（後方互換）
func (e *Env) findMethod(cls *Class, name string) (*Fn, bool) {
	m, _, ok := e.findMethodDef(cls, name)
	return m, ok
}

func (e *Env) callMethod(inst *Instance, name string, args []interface{}, typeArgs []string) (interface{}, error) {
	return e.callMethodFrom(inst, inst.Class, name, args, typeArgs)
}

// 💡 methodBindings はクラス束縛とメソッド型引数・実引数から束縛を決め、
// 引数を検査する（呼び出し時点、async でもタスク生成前）。
func (e *Env) methodBindings(
	inst *Instance, defining *Class, m *Fn, args []interface{}, typeArgs []string,
) (map[string]string, error) {
	if len(args) != len(m.Params) {
		return nil, fmt.Errorf("%s.%s の引数が %d 件ですが、%d 件渡されています",
			defining.Name, m.Name, len(m.Params), len(args))
	}
	bindings := map[string]string{}
	if inst != nil {
		if classBindings, found := classBindingsFor(inst, defining.Name, e.classes); found {
			for k, v := range classBindings {
				bindings[k] = v
			}
		}
	}
	methodBindings, err := resolveBindings(defining.Name+"."+m.Name, m.TypeParams, typeArgs, m.ParamTypes, args, e.typeBindings, e.classes)
	if err != nil {
		return nil, err
	}
	for k, v := range methodBindings {
		bindings[k] = v
	}
	// 💡 注釈中のクラス型パラメータも束縛で解決して検査する
	paramTypes := make([]string, len(m.ParamTypes))
	for i, pt := range m.ParamTypes {
		paramTypes[i] = substType(pt, bindings)
	}
	if err := checkCallValues(m.TypeParams, typeArgs, paramTypes, args, bindings, e.classes); err != nil {
		return nil, err
	}
	return bindings, nil
}

// 💡 runMethodBody はメソッド本体を実行する（this/super/callerClass を設定）
func (e *Env) runMethodBody(inst *Instance, defining *Class, m *Fn, args []interface{}, bindings map[string]string) (interface{}, error) {
	run := func() (interface{}, error) {
		child := e.childEnv()
		child.callerClass = defining
		child.typeBindings = bindings
		if m.ReturnType != "" && m.Name != "init" {
			child.returnType = substType(m.ReturnType, bindings)
		}
		if inst != nil {
			child.set("this", inst)
			child.setKnownType("this", inferTypeFromValue(inst))
		}
		child.set("super", &SuperRef{Inst: inst, Class: defining})
		for i, p := range m.Params {
			child.set(p, args[i])
			if i < len(m.ParamTypes) && m.ParamTypes[i] != "" {
				want := substType(m.ParamTypes[i], bindings)
				child.setVarType(p, want)
				child.setKnownType(p, want)
			} else if !hasAnnot(m.ParamTypes) && i < len(m.TypeParams) {
				if bound, ok := bindings[m.TypeParams[i]]; ok && bound != "" {
					child.setKnownType(p, bound)
				}
			}
		}
		f, v, err := child.exec(m.Body)
		if err != nil {
			return nil, err
		}
		if f == flowThrow {
			return nil, &thrownError{v}
		}
		if f != flowReturn && child.returnType != "" {
			if err := child.checkResolved(v, child.returnType); err != nil {
				return nil, err
			}
		}
		return v, nil
	}
	if m.Async {
		return &Task{run: run}, nil
	}
	return run()
}

func (e *Env) callMethodFrom(inst *Instance, start *Class, name string, args []interface{}, typeArgs []string) (interface{}, error) {
	m, defining, ok := e.findMethodDef(start, name)
	if !ok {
		return nil, fmt.Errorf("未定義のメソッド: %s.%s", start.Name, name)
	}
	if m.Static {
		return nil, fmt.Errorf("静的メソッド %s.%s は %s.%s(...) と呼び出してください", defining.Name, name, defining.Name, name)
	}
	if err := e.checkPrivate(defining, m.Visibility, name); err != nil {
		return nil, err
	}
	bindings, err := e.methodBindings(inst, defining, m, args, typeArgs)
	if err != nil {
		return nil, err
	}
	return e.runMethodBody(inst, defining, m, args, bindings)
}

// 💡 callStatic は ClassName.method() 呼び出し
func (e *Env) callStatic(cls *Class, name string, args []interface{}, typeArgs []string) (interface{}, error) {
	return e.callStaticFrom(cls, name, args, typeArgs)
}

func (e *Env) callStaticFrom(start *Class, name string, args []interface{}, typeArgs []string) (interface{}, error) {
	m, defining, ok := e.findMethodDef(start, name)
	if !ok {
		if _, _, isField := e.findStaticField(start, name); isField {
			return nil, fmt.Errorf("静的フィールド %s.%s は呼び出せません", start.Name, name)
		}
		return nil, fmt.Errorf("未定義の静的メソッド: %s.%s", start.Name, name)
	}
	if !m.Static {
		return nil, fmt.Errorf("インスタンスメソッド %s.%s へはインスタンス経由でアクセスしてください", defining.Name, name)
	}
	if err := e.checkPrivate(defining, m.Visibility, name); err != nil {
		return nil, err
	}
	bindings, err := e.methodBindings(nil, defining, m, args, typeArgs)
	if err != nil {
		return nil, err
	}
	return e.runMethodBody(nil, defining, m, args, bindings)
}

func runProgram(prog *Program) (string, *Env, error) {
	transformed, info, err := transformProgram(prog)
	if err != nil {
		return "", newEnv(&strings.Builder{}), err
	}
	var out strings.Builder
	env := newEnv(&out)
	f, v, err := env.exec(transformed.Stmts)
	if err == nil && f == flowThrow {
		err = &thrownError{v}
	}
	// 💡 形式変換へ箱・一時変数・ラムダ内部表現を漏らさない
	for _, name := range info.tempNames {
		delete(env.vars, name)
	}
	for _, name := range info.boxedTop {
		if box, ok := env.vars[name].(*OrderedMap); ok {
			env.vars[name] = box.Vals[boxKey]
		}
	}
	order := env.order[:0]
	for _, name := range env.order {
		if _, exists := env.vars[name]; exists {
			env.vars[name] = sanitizeEnvValue(env.vars[name])
			order = append(order, name)
		}
	}
	env.order = order
	return out.String(), env, err
}

// 💡 sanitizeEnvValue はラムダ辞書を表示用文字列へ置き換えた複製を返す
func sanitizeEnvValue(v interface{}) interface{} {
	switch x := v.(type) {
	case *OrderedMap:
		if _, isLambda := x.Vals[lambdaKey]; isLambda {
			if _, hasEnv := x.Vals[envKey]; hasEnv {
				return "<lambda>"
			}
		}
		out := &OrderedMap{Keys: append([]string{}, x.Keys...), Vals: map[string]interface{}{}}
		for _, k := range x.Keys {
			out.Vals[k] = sanitizeEnvValue(x.Vals[k])
		}
		return out
	case []interface{}:
		out := make([]interface{}, len(x))
		for i, e := range x {
			out[i] = sanitizeEnvValue(e)
		}
		return out
	case *Instance:
		cp := *x
		if fields, ok := sanitizeEnvValue(x.Fields).(*OrderedMap); ok {
			cp.Fields = fields
		}
		return &cp
	}
	return v
}
