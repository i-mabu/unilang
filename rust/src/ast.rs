// 📌 UniLang AST（中間表現）
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub stmts: Vec<Node>,
}

#[derive(Clone, Debug, Default)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<Node>,
    pub async_: bool,
    pub type_params: Vec<String>,
    pub static_: bool,
    pub visibility: String,
    pub param_types: Vec<String>,
    pub return_type: String,
    // 💡 defining_class はメソッド内ラムダを lifting した関数の定義クラス名
    pub defining_class: String,
}

impl FnDecl {
    pub fn is_private(&self) -> bool {
        self.visibility == "private"
    }
}

#[derive(Clone, Debug, Default)]
pub struct StaticField {
    pub name: String,
    pub val: Option<Box<Node>>,
    pub visibility: String,
    pub type_: String,
}

// 💡 InstanceField はクラス内 let によるインスタンスフィールド宣言。
// val が None の場合は初期値なし（null）で生成される。
#[derive(Clone, Debug, Default)]
pub struct InstanceField {
    pub name: String,
    pub val: Option<Box<Node>>,
    pub visibility: String,
    pub type_: String,
}

impl InstanceField {
    pub fn is_private(&self) -> bool {
        self.visibility == "private"
    }
}

#[derive(Clone, Debug, Default)]
pub struct ClassDecl {
    pub name: String,
    pub methods: Vec<Rc<FnDecl>>,
    // 💡 fields は let 宣言によるインスタンスフィールドの一覧
    pub fields: Vec<Rc<InstanceField>>,
    pub parent: String,
    pub type_params: Vec<String>,
    pub parents: Vec<String>,
    pub parent_type_args: Vec<Vec<String>>,
    pub static_fields: Vec<Rc<StaticField>>,
}

impl ClassDecl {
    pub fn parent_names(&self) -> Vec<String> {
        if !self.parents.is_empty() {
            return self.parents.clone();
        }
        if !self.parent.is_empty() {
            return vec![self.parent.clone()];
        }
        Vec::new()
    }
}

#[derive(Clone, Debug)]
pub enum Node {
    Let {
        name: String,
        val: Box<Node>,
        type_: String,
        global: bool,
    },
    Assign {
        target: Box<Node>,
        val: Box<Node>,
    },
    ExprStmt {
        val: Box<Node>,
    },
    If {
        cond: Box<Node>,
        then: Vec<Node>,
        else_: Vec<Node>,
    },
    While {
        cond: Box<Node>,
        body: Vec<Node>,
    },
    For {
        var: String,
        iter: Box<Node>,
        body: Vec<Node>,
    },
    Fn(Rc<FnDecl>),
    Return {
        val: Option<Box<Node>>,
    },
    Break,
    Continue,
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
    Ident(String),
    List(Vec<Node>),
    Dict {
        keys: Vec<String>,
        vals: Vec<Node>,
    },
    Index {
        obj: Box<Node>,
        idx: Box<Node>,
    },
    Call {
        name: String,
        args: Vec<Node>,
        type_args: Vec<String>,
    },
    Binary {
        op: String,
        l: Box<Node>,
        r: Box<Node>,
    },
    Unary {
        op: String,
        v: Box<Node>,
    },
    Await(Box<Node>),
    Class(Rc<ClassDecl>),
    Throw(Box<Node>),
    Try {
        body: Vec<Node>,
        catch_var: String,
        catch: Vec<Node>,
        // 💡 finally は catch の有無によらず必ず実行する後処理
        finally: Vec<Node>,
        has_catch: bool,
    },
    Member {
        obj: Box<Node>,
        name: String,
    },
    MethodCall {
        obj: Box<Node>,
        name: String,
        args: Vec<Node>,
        type_args: Vec<String>,
    },
    // 💡 Lambda はインラインラムダ式（let 束縛以外でも一般の式値として使える）
    Lambda {
        name: String,
        params: Vec<String>,
        param_types: Vec<String>,
        return_type: String,
        body: Vec<Node>,
        async_: bool,
    },
    // 💡 CallExpr は値（ラムダ等）の呼び出し f(args) / fs[0](args)
    CallExpr {
        fn_: Box<Node>,
        args: Vec<Node>,
    },
}

// 💡 逆変換などで使う簡易コンストラクタ
pub fn ident(name: &str) -> Node {
    Node::Ident(name.to_string())
}
pub fn str_node(s: &str) -> Node {
    Node::Str(s.to_string())
}
pub fn num_node(v: f64) -> Node {
    Node::Num(v)
}
