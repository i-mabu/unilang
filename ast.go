// 📌 UniLang AST（中間表現）
package main

type Node interface{ node() }

type Program struct{ Stmts []Node }

type Let struct {
	Name string
	Val  Node
}
type Assign struct {
	Target Node // Ident or Index
	Val    Node
}
type ExprStmt struct{ Val Node }
type If struct {
	Cond Node
	Then []Node
	Else []Node
}
type While struct {
	Cond Node
	Body []Node
}
type For struct {
	Var  string
	Iter Node
	Body []Node
}
type Fn struct {
	Name       string
	Params     []string
	Body       []Node
	Async      bool
	TypeParams []string
}
type Return struct{ Val Node }
type Class struct {
	Name       string
	Methods    []*Fn
	Parent     string
	TypeParams []string
}
type Throw struct{ Val Node }
type Try struct {
	Body     []Node
	CatchVar string
	Catch    []Node
}
type Break struct{}
type Continue struct{}

type Num struct{ V float64 }
type Str struct{ V string }
type Bool struct{ V bool }
type Null struct{}
type Ident struct{ Name string }
type List struct{ Elems []Node }
type Dict struct {
	Keys []string
	Vals []Node
}
type Index struct {
	Obj Node
	Idx Node
}
type Call struct {
	Name string
	Args []Node
}
type Binary struct {
	Op   string
	L, R Node
}
type Member struct {
	Obj  Node
	Name string
}
type MethodCall struct {
	Obj  Node
	Name string
	Args []Node
}
type Await struct{ Val Node }
type Unary struct {
	Op string
	V  Node
}

func (*Let) node()        {}
func (*Assign) node()     {}
func (*ExprStmt) node()   {}
func (*If) node()         {}
func (*While) node()      {}
func (*For) node()        {}
func (*Fn) node()         {}
func (*Return) node()     {}
func (*Break) node()      {}
func (*Continue) node()   {}
func (*Num) node()        {}
func (*Str) node()        {}
func (*Bool) node()       {}
func (*Null) node()       {}
func (*Ident) node()      {}
func (*List) node()       {}
func (*Dict) node()       {}
func (*Index) node()      {}
func (*Call) node()       {}
func (*Binary) node()     {}
func (*Unary) node()      {}
func (*Await) node()      {}
func (*Class) node()      {}
func (*Throw) node()      {}
func (*Try) node()        {}
func (*Member) node()     {}
func (*MethodCall) node() {}
