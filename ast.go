// 📌 UniLang AST（中間表現）
package main

type Node interface{ node() }

type Program struct{ Stmts []Node }

type Let struct {
	Name string
	Val  Node
	// 💡 Type は let x: int = ... の型注釈（無ければ ""、検査・推論用）
	Type string
	// 💡 Global は lowering が静的フィールド用に立てる印。生成側は関数から
	// 参照できるグローバル／静的変数として出すこと（main 内ローカルでは不可）。
	Global bool
}
type Assign struct {
	Target Node // 💡 Ident または Index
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
	// 💡 Static はクラス内 static fn（インスタンスなしで ClassName.method() 呼び出し）
	Static bool
	// 💡 Visibility は ""（既定 public）/ "public" / "private"
	Visibility string
	// 💡 ParamTypes は Params と同順の型注釈（無注釈は ""、検査・推論用）
	ParamTypes []string
	// 💡 ReturnType は fn f(x): int { ... } の戻り値型注釈（無ければ ""）
	ReturnType string
	// 💡 DefiningClass はメソッド内で定義されたラムダを lifting した関数の
	// 定義クラス名（private 解決用、通常の関数は ""）
	DefiningClass string
}
type Return struct{ Val Node }

// 💡 StaticField はクラス内 static let による静的フィールド宣言
type StaticField struct {
	Name string
	Val  Node
	// 💡 Visibility は ""（既定 public）/ "public" / "private"
	Visibility string
	// 💡 Type は static let count: int = 0 の型注釈（無ければ ""）
	Type string
}

// 💡 InstanceField はクラス内 let によるインスタンスフィールド宣言。
// Val が nil の場合は初期値なし（null）で生成される。
type InstanceField struct {
	Name string
	Val  Node
	// 💡 Visibility は ""（既定 public）/ "public" / "private"
	Visibility string
	// 💡 Type は let count: int = 0 の型注釈（無ければ ""）
	Type string
}

type Class struct {
	Name    string
	Methods []*Fn
	// 💡 Fields は let 宣言によるインスタンスフィールドの一覧
	Fields []*InstanceField
	// 💡 Parent は後方互換用の第一親クラス名（Parents[0] と同じ、無ければ ""）
	Parent     string
	TypeParams []string
	// 💡 Parents は extends に書かれた全親クラス名（多重継承時は複数、単一継承でも1件）
	Parents []string
	// 💡 ParentTypeArgs は Parents と同順の親への型引数（無ければ nil 要素）
	ParentTypeArgs [][]string
	// 💡 StaticFields は static let 宣言の一覧
	StaticFields []*StaticField
}

// 💡 ParentNames は全親クラス名を返す（旧ASTで Parent のみの場合も拾う）
func (c *Class) ParentNames() []string {
	if c == nil {
		return nil
	}
	if len(c.Parents) > 0 {
		return c.Parents
	}
	if c.Parent != "" {
		return []string{c.Parent}
	}
	return nil
}

// 💡 IsPrivate は private 宣言かどうかを返す
func (f *Fn) IsPrivate() bool { return f != nil && f.Visibility == "private" }

// 💡 IsPrivate は private フィールド宣言かどうかを返す
func (f *InstanceField) IsPrivate() bool { return f != nil && f.Visibility == "private" }

type Throw struct{ Val Node }
type Try struct {
	Body     []Node
	CatchVar string
	Catch    []Node
	// 💡 Finally は catch の有無によらず必ず実行する後処理
	Finally  []Node
	HasCatch bool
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
	// 💡 TypeArgs は identity<int>(...) / Box<string>(...) の型引数（実行時消去、検査用に保持）
	TypeArgs []string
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
	// 💡 TypeArgs は obj.method<int>(...) の型引数（実行時消去、検査用に保持）
	TypeArgs []string
}
type Await struct{ Val Node }

// 💡 Lambda はインラインラムダ式（let 束縛以外でも一般の式値として使える）。
// クロージャ意味論は transformProgram が全ターゲット共通に lowering する:
// キャプチャ変数は参照共有（箱）で、作成後の外側の代入もラムダ内の代入も
// 互いに見える。for 変数は反復ごとに新しい束縛をキャプチャする。
type Lambda struct {
	// 💡 Name は fn fact(n) { ... } 形式の自己参照名（無ければ ""）
	Name       string
	Params     []string
	ParamTypes []string
	ReturnType string
	Body       []Node
	Async      bool
}

// 💡 CallExpr は値（ラムダ等）の呼び出し f(args) / fs[0](args) / (lambda(x) x)(1)
type CallExpr struct {
	Fn   Node
	Args []Node
}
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
func (*Lambda) node()     {}
func (*CallExpr) node()   {}
