// 📌 ラムダ・クロージャと try/finally の共通 lowering
// 💡 Go版 transform.go と同じ意味論・同じ生成ASTにする:
// キャプチャ変数は箱（{"__uni_box": 値}）で参照共有し、ラムダ本体は
// トップレベル関数へ lifting して値は {"__uni_lambda": id, "__uni_env": {...}}
// という辞書で表す。finally 跨ぎは状態辞書＋番兵例外へ展開する。
use crate::ast::{ClassDecl, FnDecl, InstanceField, Node, Program, StaticField};
use crate::lower::{
    class_chain_of, collect_classes, effective_methods_origin, field_init_order_of,
    is_private_method_of, resolve_static_field,
};
use crate::typecheck::{normalize_type, type_base_args};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub const LAMBDA_KEY: &str = "__uni_lambda";
pub const ENV_KEY: &str = "__uni_env";
pub const BOX_KEY: &str = "__uni_box";
const FLOW_KEY: &str = "__uni_flow";
const RET_KEY: &str = "__uni_ret";
const THROW_KEY: &str = "__uni_throw";
const FLOW_SENTINEL: &str = "__uni_flow_sentinel__";

// 💡 LambdaEntry は uniCallValue の振り分け先1件
#[derive(Clone, Debug, Default)]
pub struct LambdaEntry {
    pub id: String,
    pub fn_name: String,
    pub params: Vec<String>,
    pub kind: String,
    pub async_: bool,
    pub type_params: Vec<String>,
    pub param_types: Vec<String>,
    pub return_type: String,
}

// 💡 LambdaInfo は生成側が uniCallValue / uniCallMember を出すための情報
#[derive(Clone, Debug, Default)]
pub struct LambdaInfo {
    pub call_name: String,
    pub member_name: String,
    pub display_name: String,
    pub len_name: String,
    pub typed_name: String,
    pub subst_name: String,
    pub entries: Vec<LambdaEntry>,
    pub needed: bool,
    pub member_needed: bool,
    pub boxed_top: Vec<String>,
    pub temp_names: Vec<String>,
}

type BindingRef = Rc<RefCell<Binding>>;

// 💡 Binding は変換時の変数束縛
struct Binding {
    name: String,
    kind: String,
    boxed: bool,
    global: bool,
    top: bool,
    scope_id: usize,
    decl_class: String,
    redecl: bool,
    decl_path: String,
    prev_top: Option<BindingRef>,
}

impl Binding {
    // 💡 束縛を新規作成する
    fn new(name: &str, kind: &str, scope_id: usize) -> BindingRef {
        Rc::new(RefCell::new(Binding {
            name: name.to_string(),
            kind: kind.to_string(),
            boxed: false,
            global: false,
            top: false,
            scope_id,
            decl_class: String::new(),
            redecl: false,
            decl_path: String::new(),
            prev_top: None,
        }))
    }
}

// 💡 Scope は解析時のスコープ（id で参照し、親を辿る）
struct Scope {
    parent: Option<usize>,
    vars: RefCell<HashMap<String, BindingRef>>,
}

struct LambdaFrame {
    key: String,
    scope_id: usize,
    creation_kind: String,
    creation_static: bool,
}

struct InitFrame {
    binding: BindingRef,
    prev: Option<BindingRef>,
    lambda_depth: usize,
    let_key: String,
}

#[derive(Clone)]
struct Actx {
    scope_id: usize,
    kind: String,
    class: Option<Rc<ClassDecl>>,
    in_static: bool,
    path: String,
}

struct Analyzer {
    top_fns: HashMap<String, Rc<FnDecl>>,
    top_classes: HashMap<String, Rc<ClassDecl>>,
    scopes: Vec<Rc<Scope>>,
    top_scope_id: usize,
    fn_top_scope_id: usize,
    decl_binding: HashMap<String, BindingRef>,
    param_bindings: HashMap<String, Vec<BindingRef>>,
    captures: HashMap<String, Vec<BindingRef>>,
    this_captures: HashMap<String, bool>,
    implicit: HashMap<String, BindingRef>,
    self_init: HashMap<String, bool>,
    body_scope: HashMap<String, usize>,
    lambda_stack: Vec<LambdaFrame>,
    init_stack: Vec<InitFrame>,
    err: Option<String>,
    path_counter: usize,
    dynamic_fields: Vec<String>,
}

impl Analyzer {
    // 💡 新しいスコープを作って id を返す
    fn new_scope(&mut self, parent: Option<usize>) -> usize {
        self.scopes.push(Rc::new(Scope {
            parent,
            vars: RefCell::new(HashMap::new()),
        }));
        self.scopes.len() - 1
    }

    // 💡 スコープ自身の vars から束縛を引く
    fn scope_get(&self, scope_id: usize, name: &str) -> Option<BindingRef> {
        self.scopes[scope_id].vars.borrow().get(name).cloned()
    }

    // 💡 スコープ自身の vars へ束縛を入れる
    fn scope_set(&self, scope_id: usize, name: &str, b: BindingRef) {
        self.scopes[scope_id]
            .vars
            .borrow_mut()
            .insert(name.to_string(), b);
    }

    // 💡 親スコープを辿って束縛を引く
    fn lookup(&self, scope_id: usize, name: &str) -> Option<BindingRef> {
        let mut cur = Some(scope_id);
        while let Some(id) = cur {
            if let Some(b) = self.scope_get(id, name) {
                return Some(b);
            }
            cur = self.scopes[id].parent;
        }
        None
    }

    // 💡 scope_id が anc 自身かその子孫スコープか返す
    fn is_descendant_of(&self, scope_id: usize, anc: usize) -> bool {
        let mut cur = Some(scope_id);
        while let Some(id) = cur {
            if id == anc {
                return true;
            }
            cur = self.scopes[id].parent;
        }
        false
    }

    // 💡 束縛への参照を記録し、キャプチャ・箱付け・グローバル化を判定する
    fn ref_binding(&mut self, b: &BindingRef, ctx: &Actx) {
        if self.lambda_stack.is_empty() {
            let mut bb = b.borrow_mut();
            if bb.top && bb.kind == "let" && (ctx.kind == "fn" || ctx.in_static) {
                bb.global = true;
            }
            return;
        }
        let frames: Vec<(String, usize, String, bool)> = self
            .lambda_stack
            .iter()
            .map(|fr| {
                (
                    fr.key.clone(),
                    fr.scope_id,
                    fr.creation_kind.clone(),
                    fr.creation_static,
                )
            })
            .collect();
        for (key, scope_id, creation_kind, creation_static) in frames {
            if self.is_descendant_of(b.borrow().scope_id, scope_id) {
                continue;
            }
            let caps = self.captures.entry(key).or_default();
            if !caps.iter().any(|c| Rc::ptr_eq(c, b)) {
                caps.push(b.clone());
            }
            let mut bb = b.borrow_mut();
            if matches!(bb.kind.as_str(), "let" | "param" | "for" | "catch" | "nestedfn") {
                bb.boxed = true;
            }
            if bb.top && bb.kind == "let" && (creation_kind == "fn" || creation_static) {
                bb.global = true;
            }
        }
    }

    // 💡 this への参照を記録する
    fn ref_this(&mut self) {
        for fr in &self.lambda_stack {
            self.this_captures.insert(fr.key.clone(), true);
        }
    }

    // 💡 resolve は名前を束縛へ解決する（let 初期化子中の自己参照の扱いを含む）
    fn resolve(&mut self, scope_id: usize, name: &str) -> Option<BindingRef> {
        let b = self.lookup(scope_id, name)?;
        for i in (0..self.init_stack.len()).rev() {
            if Rc::ptr_eq(&b, &self.init_stack[i].binding) {
                if self.lambda_stack.len() == self.init_stack[i].lambda_depth {
                    return self.init_stack[i].prev.clone();
                }
                let key = self.init_stack[i].let_key.clone();
                self.self_init.insert(key, true);
                return Some(b);
            }
        }
        Some(b)
    }
}

// 💡 transform_program はラムダ・値呼び出し・try/finally を共通形へ lowering する
pub fn transform_program(prog: &Program) -> Result<(Program, LambdaInfo), String> {
    let mut a = Analyzer {
        top_fns: HashMap::new(),
        top_classes: HashMap::new(),
        scopes: Vec::new(),
        top_scope_id: 0,
        fn_top_scope_id: 0,
        decl_binding: HashMap::new(),
        param_bindings: HashMap::new(),
        captures: HashMap::new(),
        this_captures: HashMap::new(),
        implicit: HashMap::new(),
        self_init: HashMap::new(),
        body_scope: HashMap::new(),
        lambda_stack: Vec::new(),
        init_stack: Vec::new(),
        err: None,
        path_counter: 0,
        dynamic_fields: Vec::new(),
    };
    a.top_scope_id = a.new_scope(None);
    a.fn_top_scope_id = a.new_scope(None);
    let top_scope_id = a.top_scope_id;
    let fn_top_scope_id = a.fn_top_scope_id;
    // 💡 トップレベルの関数・クラス・let を先に集める
    let mut top_lets: Vec<(String, String)> = Vec::new();
    for (i, s) in prog.stmts.iter().enumerate() {
        match s {
            Node::Fn(f) => {
                a.top_fns.insert(f.name.clone(), f.clone());
                let b = Binding::new(&f.name, "fn", top_scope_id);
                b.borrow_mut().top = true;
                a.scope_set(top_scope_id, &f.name, b.clone());
                a.scope_set(fn_top_scope_id, &f.name, b);
            }
            Node::Class(c) => {
                a.top_classes.insert(c.name.clone(), c.clone());
                let b = Binding::new(&c.name, "class", top_scope_id);
                b.borrow_mut().top = true;
                a.scope_set(top_scope_id, &c.name, b.clone());
                a.scope_set(fn_top_scope_id, &c.name, b);
            }
            Node::Let { name, .. } => {
                top_lets.push((format!("/{}", i), name.clone()));
            }
            _ => {}
        }
    }
    for (key, name) in &top_lets {
        let b = Binding::new(name, "let", top_scope_id);
        {
            let mut bb = b.borrow_mut();
            bb.top = true;
            bb.prev_top = a.scope_get(top_scope_id, name);
            if let Some(prev) = &bb.prev_top {
                if prev.borrow().kind != "let" {
                    bb.prev_top = None;
                }
            }
        }
        a.decl_binding.insert(key.clone(), b.clone());
        a.scope_set(fn_top_scope_id, name, b.clone());
        a.scope_set(top_scope_id, name, b);
    }
    a.walk_stmts(
        &prog.stmts,
        "",
        &Actx {
            scope_id: top_scope_id,
            kind: "top".to_string(),
            class: None,
            in_static: false,
            path: String::new(),
        },
    );
    if let Some(e) = a.err.clone() {
        return Err(e);
    }
    let mut r = Rewriter {
        a,
        used_names: collect_names(prog),
        info: LambdaInfo::default(),
        lifted: Vec::new(),
        entries: Vec::new(),
        counter: 0,
        has_lambda: program_has_lambda(prog),
        display_needed: false,
        len_needed: false,
        typed_needed: false,
        member_names: Vec::new(),
    };
    r.info.call_name = r.fresh_name("uniCallValue");
    r.info.member_name = r.fresh_name("uniCallMember");
    r.info.display_name = r.fresh_name("uniDisplayValue");
    r.info.len_name = r.fresh_name("uniLenValue");
    r.info.typed_name = r.fresh_name("uniCallValueTyped");
    r.info.subst_name = r.fresh_name("uniSubstType");
    let top = Rc::new(RScope {
        analysis: top_scope_id,
        parent: None,
        vars: RefCell::new(
            r.a.scopes[top_scope_id]
                .vars
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        ),
    });
    let stmts = r.stmts(
        &prog.stmts,
        "",
        &Rctx {
            scope: top,
            kind: "top".to_string(),
            class: None,
            in_static: false,
            lambda_key: None,
            lambda_scope_id: None,
            lambda_id: String::new(),
            env_name: String::new(),
            init_binding: None,
            init_prev: None,
            init_lambda: None,
        },
    );
    let mut out = Program { stmts: Vec::new() };
    out.stmts.append(&mut r.lifted);
    if r.info.needed || r.info.member_needed {
        r.info.needed = true;
        // 💡 振り分け先は lifting 済みラムダ＋全トップレベル関数・クラス
        let mut entries = r.entries.clone();
        for s in &prog.stmts {
            match s {
                Node::Fn(f) => entries.push(LambdaEntry {
                    id: f.name.clone(),
                    fn_name: f.name.clone(),
                    params: f.params.clone(),
                    kind: "fn".to_string(),
                    async_: f.async_,
                    type_params: f.type_params.clone(),
                    param_types: f.param_types.clone(),
                    return_type: f.return_type.clone(),
                }),
                Node::Class(c) => {
                    let mut params: Vec<String> = Vec::new();
                    let mut param_types: Vec<String> = Vec::new();
                    for m in &c.methods {
                        if m.name == "init" && !m.static_ {
                            params = m.params.clone();
                            param_types = m.param_types.clone();
                        }
                    }
                    let mut ret_type = c.name.clone();
                    if !c.type_params.is_empty() {
                        ret_type = format!("{}<{}>", ret_type, c.type_params.join(","));
                    }
                    entries.push(LambdaEntry {
                        id: c.name.clone(),
                        fn_name: c.name.clone(),
                        params,
                        kind: "class".to_string(),
                        async_: false,
                        type_params: c.type_params.clone(),
                        param_types,
                        return_type: ret_type,
                    });
                }
                _ => {}
            }
        }
        // 💡 同名の関数・クラス再宣言は最後の定義を振り分け先にする
        let mut deduped: Vec<LambdaEntry> = Vec::new();
        let mut pos: HashMap<String, usize> = HashMap::new();
        for e in entries {
            if let Some(&i) = pos.get(&e.id) {
                deduped[i] = e;
            } else {
                pos.insert(e.id.clone(), deduped.len());
                deduped.push(e);
            }
        }
        r.info.entries = deduped;
        let call_helper = r.call_helper();
        out.stmts.push(call_helper);
        if r.typed_needed {
            let subst = r.subst_helper();
            let typed = r.typed_call_helper();
            out.stmts.push(subst);
            out.stmts.push(typed);
        }
        if r.info.member_needed {
            let member = r.member_helper(prog);
            out.stmts.push(member);
        }
        if r.display_needed {
            let display = r.display_helper();
            out.stmts.push(display);
        }
        if r.len_needed {
            let len_helper = r.len_helper();
            out.stmts.push(len_helper);
        }
    }
    // 💡 箱付けトップレベル変数は先に箱を作る
    let mut seen_boxed: HashSet<String> = HashSet::new();
    for (key, name) in &top_lets {
        if let Some(b) = r.a.decl_binding.get(key).cloned() {
            let (boxed, global) = {
                let bb = b.borrow();
                (bb.boxed, bb.global)
            };
            if boxed && seen_boxed.insert(name.clone()) {
                r.info.boxed_top.push(name.clone());
                out.stmts.push(Node::Let {
                    name: name.clone(),
                    val: Box::new(box_dict(Node::Null)),
                    type_: String::new(),
                    global,
                });
            }
        }
    }
    out.stmts.extend(stmts);
    Ok((out, r.info))
}

// 💡 program_has_lambda は表示・長さヘルパーの要否判定用にラムダ有無を返す
fn program_has_lambda(prog: &Program) -> bool {
    fn walk_expr(n: &Node, found: &mut bool) {
        match n {
            Node::Lambda { body, .. } => {
                *found = true;
                walk_stmts(body, found);
            }
            Node::CallExpr { fn_, args } => {
                *found = true;
                walk_expr(fn_, found);
                for a in args {
                    walk_expr(a, found);
                }
            }
            Node::List(elems) => {
                for e in elems {
                    walk_expr(e, found);
                }
            }
            Node::Dict { vals, .. } => {
                for v in vals {
                    walk_expr(v, found);
                }
            }
            Node::Index { obj, idx } => {
                walk_expr(obj, found);
                walk_expr(idx, found);
            }
            Node::Call { args, .. } => {
                for a in args {
                    walk_expr(a, found);
                }
            }
            Node::Binary { l, r, .. } => {
                walk_expr(l, found);
                walk_expr(r, found);
            }
            Node::Unary { v, .. } => walk_expr(v, found),
            Node::Await(v) => walk_expr(v, found),
            Node::Member { obj, .. } => walk_expr(obj, found),
            Node::MethodCall { obj, args, .. } => {
                walk_expr(obj, found);
                for a in args {
                    walk_expr(a, found);
                }
            }
            _ => {}
        }
    }
    fn walk_stmts(stmts: &[Node], found: &mut bool) {
        for s in stmts {
            match s {
                Node::Let { val, .. } => walk_expr(val, found),
                Node::Assign { target, val } => {
                    walk_expr(target, found);
                    walk_expr(val, found);
                }
                Node::ExprStmt { val } => walk_expr(val, found),
                Node::If { cond, then, else_ } => {
                    walk_expr(cond, found);
                    walk_stmts(then, found);
                    walk_stmts(else_, found);
                }
                Node::While { cond, body } => {
                    walk_expr(cond, found);
                    walk_stmts(body, found);
                }
                Node::For { iter, body, .. } => {
                    walk_expr(iter, found);
                    walk_stmts(body, found);
                }
                Node::Fn(f) => walk_stmts(&f.body, found),
                Node::Class(c) => {
                    for m in &c.methods {
                        walk_stmts(&m.body, found);
                    }
                    for f in &c.fields {
                        if let Some(v) = &f.val {
                            walk_expr(v, found);
                        }
                    }
                    for f in &c.static_fields {
                        if let Some(v) = &f.val {
                            walk_expr(v, found);
                        }
                    }
                }
                Node::Return { val } => {
                    if let Some(v) = val {
                        walk_expr(v, found);
                    }
                }
                Node::Throw(v) => walk_expr(v, found),
                Node::Try {
                    body,
                    catch,
                    finally,
                    ..
                } => {
                    walk_stmts(body, found);
                    walk_stmts(catch, found);
                    walk_stmts(finally, found);
                }
                _ => {}
            }
        }
    }
    let mut found = false;
    walk_stmts(&prog.stmts, &mut found);
    found
}

// 💡 collect_names はプログラム中の全識別子名を集める（生成名の衝突回避用）
fn collect_names(prog: &Program) -> HashSet<String> {
    fn walk_expr(n: &Node, names: &mut HashSet<String>) {
        match n {
            Node::Ident(name) => {
                names.insert(name.clone());
            }
            Node::List(elems) => {
                for e in elems {
                    walk_expr(e, names);
                }
            }
            Node::Dict { vals, .. } => {
                for v in vals {
                    walk_expr(v, names);
                }
            }
            Node::Index { obj, idx } => {
                walk_expr(obj, names);
                walk_expr(idx, names);
            }
            Node::Call { name, args, .. } => {
                names.insert(name.clone());
                for a in args {
                    walk_expr(a, names);
                }
            }
            Node::CallExpr { fn_, args } => {
                walk_expr(fn_, names);
                for a in args {
                    walk_expr(a, names);
                }
            }
            Node::Binary { l, r, .. } => {
                walk_expr(l, names);
                walk_expr(r, names);
            }
            Node::Unary { v, .. } => walk_expr(v, names),
            Node::Await(v) => walk_expr(v, names),
            Node::Member { obj, name } => {
                walk_expr(obj, names);
                names.insert(name.clone());
            }
            Node::MethodCall { obj, name, args, .. } => {
                walk_expr(obj, names);
                names.insert(name.clone());
                for a in args {
                    walk_expr(a, names);
                }
            }
            Node::Lambda {
                name, params, body, ..
            } => {
                names.insert(name.clone());
                for p in params {
                    names.insert(p.clone());
                }
                walk_stmts(body, names);
            }
            _ => {}
        }
    }
    fn walk_stmts(stmts: &[Node], names: &mut HashSet<String>) {
        for s in stmts {
            match s {
                Node::Let { name, val, .. } => {
                    names.insert(name.clone());
                    walk_expr(val, names);
                }
                Node::Assign { target, val } => {
                    walk_expr(target, names);
                    walk_expr(val, names);
                }
                Node::ExprStmt { val } => walk_expr(val, names),
                Node::If { cond, then, else_ } => {
                    walk_expr(cond, names);
                    walk_stmts(then, names);
                    walk_stmts(else_, names);
                }
                Node::While { cond, body } => {
                    walk_expr(cond, names);
                    walk_stmts(body, names);
                }
                Node::For { var, iter, body } => {
                    names.insert(var.clone());
                    walk_expr(iter, names);
                    walk_stmts(body, names);
                }
                Node::Fn(f) => {
                    names.insert(f.name.clone());
                    for p in &f.params {
                        names.insert(p.clone());
                    }
                    walk_stmts(&f.body, names);
                }
                Node::Class(c) => {
                    names.insert(c.name.clone());
                    for m in &c.methods {
                        names.insert(m.name.clone());
                        for p in &m.params {
                            names.insert(p.clone());
                        }
                        walk_stmts(&m.body, names);
                    }
                    for f in &c.fields {
                        names.insert(f.name.clone());
                        if let Some(v) = &f.val {
                            walk_expr(v, names);
                        }
                    }
                    for f in &c.static_fields {
                        names.insert(f.name.clone());
                        if let Some(v) = &f.val {
                            walk_expr(v, names);
                        }
                    }
                }
                Node::Return { val } => {
                    if let Some(v) = val {
                        walk_expr(v, names);
                    }
                }
                Node::Throw(v) => walk_expr(v, names),
                Node::Try {
                    body,
                    catch_var,
                    catch,
                    finally,
                    ..
                } => {
                    walk_stmts(body, names);
                    names.insert(catch_var.clone());
                    walk_stmts(catch, names);
                    walk_stmts(finally, names);
                }
                _ => {}
            }
        }
    }
    let mut names = HashSet::new();
    walk_stmts(&prog.stmts, &mut names);
    names.remove("");
    names
}

// 📌 解析（束縛・キャプチャ・箱付け・グローバル化の判定）
impl Analyzer {
    // 💡 文列を解析する
    fn walk_stmts(&mut self, stmts: &[Node], prefix: &str, ctx: &Actx) {
        for (i, s) in stmts.iter().enumerate() {
            self.walk_stmt(s, &format!("{}/{}", prefix, i), ctx);
        }
    }

    // 💡 文を解析する
    fn walk_stmt(&mut self, s: &Node, key: &str, ctx: &Actx) {
        match s {
            Node::Let { name, val, .. } => {
                let b = match self.decl_binding.get(key).cloned() {
                    Some(b) => b,
                    None => {
                        let b = Binding::new(name, "let", ctx.scope_id);
                        self.decl_binding.insert(key.to_string(), b.clone());
                        b
                    }
                };
                if let Node::Call { name: call_name, .. } = &**val {
                    if self.top_classes.contains_key(call_name)
                        && self.lookup(ctx.scope_id, call_name).is_none()
                    {
                        b.borrow_mut().decl_class = call_name.clone();
                    }
                }
                let mut prev = self.scope_get(ctx.scope_id, name);
                if let Some(p) = &prev {
                    if Rc::ptr_eq(p, &b) {
                        prev = b.borrow().prev_top.clone();
                    }
                }
                if let Some(p) = &prev {
                    let pb = p.borrow();
                    if pb.scope_id == ctx.scope_id && pb.decl_path == ctx.path {
                        drop(pb);
                        b.borrow_mut().redecl = true;
                    }
                }
                b.borrow_mut().decl_path = ctx.path.clone();
                self.scope_set(ctx.scope_id, name, b.clone());
                self.init_stack.push(InitFrame {
                    binding: b,
                    prev,
                    lambda_depth: self.lambda_stack.len(),
                    let_key: key.to_string(),
                });
                self.walk_expr(val, &format!("{}/val", key), ctx);
                self.init_stack.pop();
            }
            Node::Assign { target, val } => {
                if let Node::Member { name, .. } = &**target {
                    if !self.dynamic_fields.iter().any(|n| n == name) {
                        self.dynamic_fields.push(name.clone());
                    }
                }
                self.walk_expr(val, &format!("{}/val", key), ctx);
                match &**target {
                    Node::Ident(name) => {
                        if name == "this" || name == "super" {
                            return;
                        }
                        let b = match self.resolve(ctx.scope_id, name) {
                            Some(b) => {
                                self.ref_binding(&b, ctx);
                                b
                            }
                            None => {
                                let b = Binding::new(name, "let", ctx.scope_id);
                                b.borrow_mut().decl_path = ctx.path.clone();
                                self.scope_set(ctx.scope_id, name, b.clone());
                                self.implicit.insert(key.to_string(), b.clone());
                                self.decl_binding.insert(key.to_string(), b.clone());
                                b
                            }
                        };
                        if let Node::Call { name: call_name, .. } = &**val {
                            if self.top_classes.contains_key(call_name) {
                                b.borrow_mut().decl_class = call_name.clone();
                            }
                        }
                    }
                    _ => self.walk_expr(target, &format!("{}/target", key), ctx),
                }
            }
            Node::ExprStmt { val } => self.walk_expr(val, &format!("{}/val", key), ctx),
            Node::If { cond, then, else_ } => {
                self.walk_expr(cond, &format!("{}/cond", key), ctx);
                self.path_counter += 1;
                let mut child = ctx.clone();
                child.path = format!("{}/then#{}", ctx.path, self.path_counter);
                self.walk_stmts(then, &format!("{}/then", key), &child);
                child.path = format!("{}/else#{}", ctx.path, self.path_counter);
                self.walk_stmts(else_, &format!("{}/else", key), &child);
            }
            Node::While { cond, body } => {
                self.walk_expr(cond, &format!("{}/cond", key), ctx);
                self.path_counter += 1;
                let mut child = ctx.clone();
                child.path = format!("{}/while#{}", ctx.path, self.path_counter);
                self.walk_stmts(body, &format!("{}/body", key), &child);
            }
            Node::For { var, iter, body } => {
                self.walk_expr(iter, &format!("{}/iter", key), ctx);
                self.path_counter += 1;
                let mut child = ctx.clone();
                child.path = format!("{}/for#{}", ctx.path, self.path_counter);
                let b = Binding::new(var, "for", ctx.scope_id);
                b.borrow_mut().decl_path = child.path.clone();
                if let Some(prev) = self.scope_get(ctx.scope_id, var) {
                    let pb = prev.borrow();
                    if pb.scope_id == ctx.scope_id && pb.decl_path == child.path {
                        drop(pb);
                        b.borrow_mut().redecl = true;
                    }
                }
                self.scope_set(ctx.scope_id, var, b.clone());
                self.decl_binding.insert(key.to_string(), b);
                self.body_scope.insert(key.to_string(), ctx.scope_id);
                self.walk_stmts(body, &format!("{}/body", key), &child);
            }
            Node::Fn(f) => {
                if ctx.kind == "top" && ctx.scope_id == self.top_scope_id {
                    let fn_ctx = Actx {
                        scope_id: self.fn_top_scope_id,
                        kind: "fn".to_string(),
                        class: None,
                        in_static: false,
                        path: String::new(),
                    };
                    self.walk_fn_body(f, key, &fn_ctx);
                    return;
                }
                // 💡 入れ子関数はラムダとして扱う
                let b = Binding::new(&f.name, "nestedfn", ctx.scope_id);
                b.borrow_mut().decl_path = ctx.path.clone();
                if let Some(prev) = self.scope_get(ctx.scope_id, &f.name) {
                    let pb = prev.borrow();
                    if pb.scope_id == ctx.scope_id && pb.decl_path == ctx.path {
                        drop(pb);
                        b.borrow_mut().redecl = true;
                    }
                }
                self.scope_set(ctx.scope_id, &f.name, b.clone());
                self.decl_binding.insert(key.to_string(), b);
                let body_scope = self.new_scope(Some(ctx.scope_id));
                self.body_scope.insert(key.to_string(), body_scope);
                let params = self.make_params(&f.params, body_scope);
                self.param_bindings.insert(key.to_string(), params);
                self.lambda_stack.push(LambdaFrame {
                    key: key.to_string(),
                    scope_id: body_scope,
                    creation_kind: ctx.kind.clone(),
                    creation_static: ctx.in_static,
                });
                let mut child = ctx.clone();
                child.scope_id = body_scope;
                child.kind = "lambda".to_string();
                child.path = String::new();
                self.walk_stmts(&f.body, &format!("{}/body", key), &child);
                self.lambda_stack.pop();
            }
            Node::Class(c) => {
                if ctx.kind != "top" || ctx.scope_id != self.top_scope_id {
                    if self.err.is_none() {
                        self.err = Some(format!("class はトップレベルでのみ宣言できます: {}", c.name));
                    }
                    return;
                }
                for (i, f) in c.static_fields.iter().enumerate() {
                    if let Some(v) = &f.val {
                        let sctx = Actx {
                            scope_id: self.top_scope_id,
                            kind: "top".to_string(),
                            class: Some(c.clone()),
                            in_static: true,
                            path: String::new(),
                        };
                        self.walk_expr(v, &format!("{}/static{}/val", key, i), &sctx);
                    }
                }
                for (i, f) in c.fields.iter().enumerate() {
                    if let Some(v) = &f.val {
                        let fctx = Actx {
                            scope_id: self.fn_top_scope_id,
                            kind: "fn".to_string(),
                            class: Some(c.clone()),
                            in_static: false,
                            path: String::new(),
                        };
                        self.walk_expr(v, &format!("{}/field{}/val", key, i), &fctx);
                    }
                }
                for (i, m) in c.methods.iter().enumerate() {
                    let mctx = Actx {
                        scope_id: self.fn_top_scope_id,
                        kind: "fn".to_string(),
                        class: Some(c.clone()),
                        in_static: m.static_,
                        path: String::new(),
                    };
                    self.walk_fn_body(m, &format!("{}/method{}", key, i), &mctx);
                }
            }
            Node::Return { val } => {
                if let Some(v) = val {
                    self.walk_expr(v, &format!("{}/val", key), ctx);
                }
            }
            Node::Throw(v) => self.walk_expr(v, &format!("{}/val", key), ctx),
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                ..
            } => {
                self.path_counter += 1;
                let counter = self.path_counter;
                let mut child = ctx.clone();
                child.path = format!("{}/try#{}", ctx.path, counter);
                self.body_scope.insert(key.to_string(), ctx.scope_id);
                self.walk_stmts(body, &format!("{}/body", key), &child);
                let mut catch_ctx = ctx.clone();
                catch_ctx.path = format!("{}/catch#{}", ctx.path, counter);
                if !catch_var.is_empty() {
                    let b = Binding::new(catch_var, "catch", ctx.scope_id);
                    b.borrow_mut().decl_path = catch_ctx.path.clone();
                    self.scope_set(ctx.scope_id, catch_var, b.clone());
                    self.decl_binding.insert(key.to_string(), b);
                }
                self.walk_stmts(catch, &format!("{}/catch", key), &catch_ctx);
                let mut fin_ctx = ctx.clone();
                fin_ctx.path = format!("{}/finally#{}", ctx.path, counter);
                self.walk_stmts(finally, &format!("{}/finally", key), &fin_ctx);
            }
            _ => {}
        }
    }

    // 💡 引数束縛を作る
    fn make_params(&mut self, params: &[String], scope_id: usize) -> Vec<BindingRef> {
        let mut out = Vec::new();
        for p in params {
            let b = Binding::new(p, "param", scope_id);
            self.scope_set(scope_id, p, b.clone());
            out.push(b);
        }
        out
    }

    // 💡 関数・メソッド本体を解析する
    fn walk_fn_body(&mut self, f: &FnDecl, key: &str, ctx: &Actx) {
        let body_scope = self.new_scope(Some(ctx.scope_id));
        self.body_scope.insert(key.to_string(), body_scope);
        let params = self.make_params(&f.params, body_scope);
        self.param_bindings.insert(key.to_string(), params);
        let mut child = ctx.clone();
        child.scope_id = body_scope;
        child.path = String::new();
        self.walk_stmts(&f.body, &format!("{}/body", key), &child);
    }

    // 💡 式を解析する
    fn walk_expr(&mut self, n: &Node, key: &str, ctx: &Actx) {
        match n {
            Node::Ident(name) => match name.as_str() {
                "this" => self.ref_this(),
                "super" => {}
                _ => {
                    if let Some(b) = self.resolve(ctx.scope_id, name) {
                        if b.borrow().kind != "fn" && b.borrow().kind != "class" {
                            self.ref_binding(&b, ctx);
                        }
                    }
                }
            },
            Node::List(elems) => {
                for (i, e) in elems.iter().enumerate() {
                    self.walk_expr(e, &format!("{}/{}", key, i), ctx);
                }
            }
            Node::Dict { vals, .. } => {
                for (i, v) in vals.iter().enumerate() {
                    self.walk_expr(v, &format!("{}/{}", key, i), ctx);
                }
            }
            Node::Index { obj, idx } => {
                self.walk_expr(obj, &format!("{}/obj", key), ctx);
                self.walk_expr(idx, &format!("{}/idx", key), ctx);
            }
            Node::Call { name, args, .. } => {
                if let Some(b) = self.resolve(ctx.scope_id, name) {
                    if b.borrow().kind != "fn" && b.borrow().kind != "class" {
                        self.ref_binding(&b, ctx);
                    }
                }
                for (i, a) in args.iter().enumerate() {
                    self.walk_expr(a, &format!("{}/arg{}", key, i), ctx);
                }
            }
            Node::CallExpr { fn_, args } => {
                self.walk_expr(fn_, &format!("{}/fn", key), ctx);
                for (i, a) in args.iter().enumerate() {
                    self.walk_expr(a, &format!("{}/arg{}", key, i), ctx);
                }
            }
            Node::Binary { l, r, .. } => {
                self.walk_expr(l, &format!("{}/l", key), ctx);
                self.walk_expr(r, &format!("{}/r", key), ctx);
            }
            Node::Unary { v, .. } => self.walk_expr(v, &format!("{}/v", key), ctx),
            Node::Await(v) => self.walk_expr(v, &format!("{}/v", key), ctx),
            Node::Member { obj, .. } => self.walk_expr(obj, &format!("{}/obj", key), ctx),
            Node::MethodCall { obj, args, .. } => {
                self.walk_expr(obj, &format!("{}/obj", key), ctx);
                for (i, a) in args.iter().enumerate() {
                    self.walk_expr(a, &format!("{}/arg{}", key, i), ctx);
                }
            }
            Node::Lambda {
                name, params, body, ..
            } => {
                let body_scope = self.new_scope(Some(ctx.scope_id));
                self.body_scope.insert(key.to_string(), body_scope);
                if !name.is_empty() {
                    let b = Binding::new(name, "self", body_scope);
                    self.scope_set(body_scope, name, b);
                }
                let bindings = self.make_params(params, body_scope);
                self.param_bindings.insert(key.to_string(), bindings);
                self.lambda_stack.push(LambdaFrame {
                    key: key.to_string(),
                    scope_id: body_scope,
                    creation_kind: ctx.kind.clone(),
                    creation_static: ctx.in_static,
                });
                let mut child = ctx.clone();
                child.scope_id = body_scope;
                child.kind = "lambda".to_string();
                child.path = String::new();
                self.walk_stmts(body, &format!("{}/body", key), &child);
                self.lambda_stack.pop();
            }
            _ => {}
        }
    }
}

// 📌 書き換え

struct RScope {
    analysis: usize,
    parent: Option<Rc<RScope>>,
    vars: RefCell<HashMap<String, BindingRef>>,
}

impl RScope {
    // 💡 親を辿って束縛を引く
    fn lookup(&self, name: &str) -> Option<BindingRef> {
        if let Some(b) = self.vars.borrow().get(name).cloned() {
            return Some(b);
        }
        self.parent.as_ref().and_then(|p| p.lookup(name))
    }
}

#[derive(Clone)]
struct Rctx {
    scope: Rc<RScope>,
    kind: String,
    class: Option<Rc<ClassDecl>>,
    in_static: bool,
    lambda_key: Option<String>,
    lambda_scope_id: Option<usize>,
    lambda_id: String,
    env_name: String,
    init_binding: Option<BindingRef>,
    init_prev: Option<BindingRef>,
    init_lambda: Option<String>,
}

struct Rewriter {
    a: Analyzer,
    used_names: HashSet<String>,
    info: LambdaInfo,
    lifted: Vec<Node>,
    entries: Vec<LambdaEntry>,
    counter: usize,
    has_lambda: bool,
    display_needed: bool,
    len_needed: bool,
    typed_needed: bool,
    member_names: Vec<String>,
}

// 💡 識別子ノードを作る
fn ident(name: &str) -> Node {
    Node::Ident(name.to_string())
}

// 💡 文字列ノードを作る
fn strn(s: &str) -> Node {
    Node::Str(s.to_string())
}

// 💡 数値ノードを作る
fn num(v: f64) -> Node {
    Node::Num(v)
}

// 💡 箱辞書を作る
fn box_dict(val: Node) -> Node {
    Node::Dict {
        keys: vec![BOX_KEY.to_string()],
        vals: vec![val],
    }
}

// 💡 箱の中身への添字式を作る
fn box_index(obj: Node) -> Node {
    Node::Index {
        obj: Box::new(obj),
        idx: Box::new(strn(BOX_KEY)),
    }
}

// 💡 let 文を作る
fn letn(name: &str, val: Node) -> Node {
    Node::Let {
        name: name.to_string(),
        val: Box::new(val),
        type_: String::new(),
        global: false,
    }
}

// 💡 代入文を作る
fn assign(target: Node, val: Node) -> Node {
    Node::Assign {
        target: Box::new(target),
        val: Box::new(val),
    }
}

// 💡 添字式を作る
fn index(obj: Node, idx: Node) -> Node {
    Node::Index {
        obj: Box::new(obj),
        idx: Box::new(idx),
    }
}

// 💡 二項演算式を作る
fn binary(op: &str, l: Node, r: Node) -> Node {
    Node::Binary {
        op: op.to_string(),
        l: Box::new(l),
        r: Box::new(r),
    }
}

// 💡 関数呼び出し式を作る
fn call(name: &str, args: Vec<Node>) -> Node {
    Node::Call {
        name: name.to_string(),
        args,
        type_args: Vec::new(),
    }
}

// 💡 if 文を作る
fn ifn(cond: Node, then: Vec<Node>, else_: Vec<Node>) -> Node {
    Node::If {
        cond: Box::new(cond),
        then,
        else_,
    }
}

// 💡 return 文を作る
fn returnn(val: Node) -> Node {
    Node::Return {
        val: Some(Box::new(val)),
    }
}

// 💡 try 文を作る
fn tryn(body: Vec<Node>, catch_var: &str, catch: Vec<Node>) -> Node {
    Node::Try {
        body,
        catch_var: catch_var.to_string(),
        catch,
        finally: Vec::new(),
        has_catch: true,
    }
}

impl Rewriter {
    // 💡 衝突しない名前を確保する
    fn fresh_name(&mut self, base: &str) -> String {
        if !self.used_names.contains(base) {
            self.used_names.insert(base.to_string());
            return base.to_string();
        }
        for i in 1.. {
            let name = format!("{}{}", base, i);
            if !self.used_names.contains(&name) {
                self.used_names.insert(name.clone());
                return name;
            }
        }
        unreachable!()
    }

    // 💡 一時変数名を確保する（共通カウンタ）
    fn fresh_temp(&mut self, base: &str) -> String {
        loop {
            self.counter += 1;
            let name = format!("{}{}", base, self.counter);
            if !self.used_names.contains(&name) {
                self.used_names.insert(name.clone());
                self.info.temp_names.push(name.clone());
                return name;
            }
        }
    }

    // 💡 resolve は書き換え時の名前解決（let 初期化子の自己参照を含む）
    fn resolve(&self, ctx: &Rctx, name: &str) -> Option<BindingRef> {
        let b = ctx.scope.lookup(name)?;
        if let Some(init) = &ctx.init_binding {
            if Rc::ptr_eq(&b, init) && ctx.lambda_key == ctx.init_lambda {
                return ctx.init_prev.clone();
            }
        }
        Some(b)
    }

    // 💡 captured は束縛が最内ラムダのキャプチャかどうか返す
    fn captured(&self, ctx: &Rctx, b: &BindingRef) -> bool {
        match ctx.lambda_scope_id {
            Some(scope_id) => !self.a.is_descendant_of(b.borrow().scope_id, scope_id),
            None => false,
        }
    }

    // 💡 ref_expr は束縛の値参照式を作る
    fn ref_expr(&mut self, ctx: &Rctx, b: &BindingRef) -> Node {
        let (name, kind, boxed) = {
            let bb = b.borrow();
            (bb.name.clone(), bb.kind.clone(), bb.boxed)
        };
        if kind == "fn" || kind == "class" {
            self.info.needed = true;
            return Node::Dict {
                keys: vec![LAMBDA_KEY.to_string(), ENV_KEY.to_string()],
                vals: vec![
                    strn(&name),
                    Node::Dict {
                        keys: Vec::new(),
                        vals: Vec::new(),
                    },
                ],
            };
        }
        if kind == "self" && !self.captured(ctx, b) {
            self.info.needed = true;
            return Node::Dict {
                keys: vec![LAMBDA_KEY.to_string(), ENV_KEY.to_string()],
                vals: vec![strn(&ctx.lambda_id), ident(&ctx.env_name)],
            };
        }
        let base = if self.captured(ctx, b) {
            index(ident(&ctx.env_name), strn(&name))
        } else {
            ident(&name)
        };
        if boxed {
            box_index(base)
        } else {
            base
        }
    }

    // 💡 box_ref_expr はキャプチャ用に箱そのものを指す式を作る
    fn box_ref_expr(&mut self, ctx: &Rctx, b: &BindingRef) -> Node {
        let (name, kind) = {
            let bb = b.borrow();
            (bb.name.clone(), bb.kind.clone())
        };
        if kind == "self" {
            return self.ref_expr(ctx, b);
        }
        if self.captured(ctx, b) {
            index(ident(&ctx.env_name), strn(&name))
        } else {
            ident(&name)
        }
    }

    // 💡 文列を書き換える
    fn stmts(&mut self, stmts: &[Node], prefix: &str, ctx: &Rctx) -> Vec<Node> {
        let mut out = Vec::new();
        for (i, s) in stmts.iter().enumerate() {
            out.extend(self.stmt(s, &format!("{}/{}", prefix, i), ctx));
        }
        out
    }

    // 💡 param_prologue は箱付け引数の受け直し文と引数名列を作る
    fn param_prologue(&mut self, key: &str, params: &[String]) -> (Vec<String>, Vec<Node>) {
        let bindings = self.a.param_bindings.get(key).cloned().unwrap_or_default();
        let mut names: Vec<String> = Vec::new();
        let mut prologue: Vec<Node> = Vec::new();
        for (i, p) in params.iter().enumerate() {
            names.push(p.clone());
            if i < bindings.len() && bindings[i].borrow().boxed {
                let arg_name = self.fresh_name(&format!("{}__uni_arg", p));
                names[i] = arg_name.clone();
                prologue.push(letn(p, box_dict(ident(&arg_name))));
            }
        }
        (names, prologue)
    }

    // 💡 fn_body_scope は関数・メソッド本体の書き換えスコープを作る
    fn fn_body_scope(&self, key: &str, params: &[String]) -> Rc<RScope> {
        let fn_top = self.a.fn_top_scope_id;
        let top = Rc::new(RScope {
            analysis: fn_top,
            parent: None,
            vars: RefCell::new(
                self.a.scopes[fn_top]
                    .vars
                    .borrow()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            ),
        });
        let body = Rc::new(RScope {
            analysis: self.a.body_scope.get(key).copied().unwrap_or(fn_top),
            parent: Some(top),
            vars: RefCell::new(HashMap::new()),
        });
        let bindings = self.a.param_bindings.get(key).cloned().unwrap_or_default();
        for (i, p) in params.iter().enumerate() {
            if i < bindings.len() {
                body.vars.borrow_mut().insert(p.clone(), bindings[i].clone());
            }
        }
        body
    }

    // 💡 文を書き換える
    fn stmt(&mut self, s: &Node, key: &str, ctx: &Rctx) -> Vec<Node> {
        match s {
            Node::Let {
                name,
                val,
                type_,
                global: _,
            } => {
                let b = self.a.decl_binding.get(key).cloned().unwrap();
                let mut init_ctx = ctx.clone();
                init_ctx.init_binding = Some(b.clone());
                init_ctx.init_prev = ctx.scope.lookup(name);
                if let Some(prev) = &init_ctx.init_prev {
                    if Rc::ptr_eq(prev, &b) {
                        init_ctx.init_prev = b.borrow().prev_top.clone();
                    }
                }
                init_ctx.init_lambda = ctx.lambda_key.clone();
                let val = self.expr(val, &format!("{}/val", key), &init_ctx);
                ctx.scope
                    .vars
                    .borrow_mut()
                    .insert(name.clone(), b.clone());
                let (top, boxed, redecl, global) = {
                    let bb = b.borrow();
                    (bb.top, bb.boxed, bb.redecl, bb.global)
                };
                let self_init = self.a.self_init.get(key).copied().unwrap_or(false);
                // 💡 型注釈付きの箱付け変数は一時変数で初期値を検査してから箱へ入れる
                let typed_val = |r: &mut Self, val: Node| -> (Vec<Node>, Node) {
                    if type_.is_empty() {
                        (Vec::new(), val)
                    } else {
                        let tmp = r.fresh_temp("__uniVal");
                        (
                            vec![Node::Let {
                                name: tmp.clone(),
                                val: Box::new(val),
                                type_: type_.clone(),
                                global: false,
                            }],
                            ident(&tmp),
                        )
                    }
                };
                if top && boxed {
                    if self_init {
                        let mut out = vec![assign(box_index(ident(name)), val)];
                        if !type_.is_empty() {
                            let tmp = self.fresh_temp("__uniVal");
                            out.push(Node::Let {
                                name: tmp,
                                val: Box::new(box_index(ident(name))),
                                type_: type_.clone(),
                                global: false,
                            });
                        }
                        return out;
                    }
                    let (pre, v) = typed_val(self, val);
                    let mut out = pre;
                    out.push(assign(box_index(ident(name)), v));
                    return out;
                }
                if redecl {
                    if boxed {
                        if self_init {
                            let mut out = vec![
                                assign(ident(name), box_dict(Node::Null)),
                                assign(box_index(ident(name)), val),
                            ];
                            if !type_.is_empty() {
                                let tmp = self.fresh_temp("__uniVal");
                                out.push(Node::Let {
                                    name: tmp,
                                    val: Box::new(box_index(ident(name))),
                                    type_: type_.clone(),
                                    global: false,
                                });
                            }
                            return out;
                        }
                        let (pre, v) = typed_val(self, val);
                        let mut out = pre;
                        out.push(assign(ident(name), box_dict(v)));
                        return out;
                    }
                    let (pre, v) = typed_val(self, val);
                    let mut out = pre;
                    out.push(assign(ident(name), v));
                    return out;
                }
                if boxed {
                    if self_init {
                        let mut out = vec![
                            Node::Let {
                                name: name.clone(),
                                val: Box::new(box_dict(Node::Null)),
                                type_: String::new(),
                                global,
                            },
                            assign(box_index(ident(name)), val),
                        ];
                        if !type_.is_empty() {
                            let tmp = self.fresh_temp("__uniVal");
                            out.push(Node::Let {
                                name: tmp,
                                val: Box::new(box_index(ident(name))),
                                type_: type_.clone(),
                                global: false,
                            });
                        }
                        return out;
                    }
                    let (pre, v) = typed_val(self, val);
                    let mut out = pre;
                    out.push(Node::Let {
                        name: name.clone(),
                        val: Box::new(box_dict(v)),
                        type_: String::new(),
                        global,
                    });
                    return out;
                }
                vec![Node::Let {
                    name: name.clone(),
                    val: Box::new(val),
                    type_: type_.clone(),
                    global,
                }]
            }
            Node::Assign { target, val } => {
                let val = self.expr(val, &format!("{}/val", key), ctx);
                if let Some(b) = self.a.implicit.get(key).cloned() {
                    let (name, boxed) = {
                        let bb = b.borrow();
                        (bb.name.clone(), bb.boxed)
                    };
                    ctx.scope.vars.borrow_mut().insert(name.clone(), b);
                    if boxed {
                        return vec![letn(&name, box_dict(val))];
                    }
                    return vec![letn(&name, val)];
                }
                match &**target {
                    Node::Ident(name) => {
                        if name == "this" || name == "super" {
                            return vec![assign(ident(name), val)];
                        }
                        match self.resolve(ctx, name) {
                            None => vec![assign(ident(name), val)],
                            Some(b) => {
                                let (kind, boxed, bname) = {
                                    let bb = b.borrow();
                                    (bb.kind.clone(), bb.boxed, bb.name.clone())
                                };
                                if kind == "fn" || kind == "class" {
                                    return vec![assign(ident(name), val)];
                                }
                                if boxed {
                                    let base = if self.captured(ctx, &b) {
                                        index(ident(&ctx.env_name), strn(&bname))
                                    } else {
                                        ident(&bname)
                                    };
                                    return vec![assign(box_index(base), val)];
                                }
                                vec![assign(ident(name), val)]
                            }
                        }
                    }
                    Node::Index { obj, idx } => {
                        let obj = self.expr(obj, &format!("{}/target/obj", key), ctx);
                        let idx = self.expr(idx, &format!("{}/target/idx", key), ctx);
                        vec![assign(index(obj, idx), val)]
                    }
                    Node::Member { obj, name } => {
                        let mut obj_node =
                            self.expr(obj, &format!("{}/target/obj", key), ctx);
                        if let Node::Ident(id) = &**obj {
                            if let Some(b) = self.resolve(ctx, id) {
                                let kind = b.borrow().kind.clone();
                                if kind == "fn" || kind == "class" {
                                    obj_node = ident(id);
                                }
                            }
                        }
                        vec![assign(
                            Node::Member {
                                obj: Box::new(obj_node),
                                name: name.clone(),
                            },
                            val,
                        )]
                    }
                    _ => {
                        let t = self.expr(target, &format!("{}/target", key), ctx);
                        vec![assign(t, val)]
                    }
                }
            }
            Node::ExprStmt { val } => {
                vec![Node::ExprStmt {
                    val: Box::new(self.expr(val, &format!("{}/val", key), ctx)),
                }]
            }
            Node::If { cond, then, else_ } => {
                let cond = self.expr(cond, &format!("{}/cond", key), ctx);
                let then = self.stmts(then, &format!("{}/then", key), ctx);
                let else_ = self.stmts(else_, &format!("{}/else", key), ctx);
                vec![ifn(cond, then, else_)]
            }
            Node::While { cond, body } => {
                let cond = self.expr(cond, &format!("{}/cond", key), ctx);
                let body = self.stmts(body, &format!("{}/body", key), ctx);
                vec![Node::While {
                    cond: Box::new(cond),
                    body,
                }]
            }
            Node::For { var, iter, body } => {
                let iter = self.expr(iter, &format!("{}/iter", key), ctx);
                let b = self.a.decl_binding.get(key).cloned();
                if let Some(b) = &b {
                    ctx.scope.vars.borrow_mut().insert(var.clone(), b.clone());
                }
                let body = self.stmts(body, &format!("{}/body", key), ctx);
                if let Some(b) = &b {
                    if b.borrow().boxed {
                        let item_name = self.fresh_temp("__uniItem");
                        let prologue = letn(var, box_dict(ident(&item_name)));
                        let mut new_body = vec![prologue];
                        new_body.extend(body);
                        return vec![Node::For {
                            var: item_name,
                            iter: Box::new(iter),
                            body: new_body,
                        }];
                    }
                }
                vec![Node::For {
                    var: var.clone(),
                    iter: Box::new(iter),
                    body,
                }]
            }
            Node::Fn(f) => {
                if ctx.kind == "top" {
                    let (names, prologue) = self.param_prologue(key, &f.params);
                    let body_ctx = Rctx {
                        scope: self.fn_body_scope(key, &f.params),
                        kind: "fn".to_string(),
                        class: None,
                        in_static: false,
                        lambda_key: None,
                        lambda_scope_id: None,
                        lambda_id: String::new(),
                        env_name: String::new(),
                        init_binding: None,
                        init_prev: None,
                        init_lambda: None,
                    };
                    let mut body = prologue;
                    body.extend(self.stmts(&f.body, &format!("{}/body", key), &body_ctx));
                    let mut nf = (**f).clone();
                    nf.params = names;
                    nf.body = body;
                    nf.defining_class = String::new();
                    return vec![Node::Fn(Rc::new(nf))];
                }
                // 💡 入れ子関数はラムダ値への束縛へ変換する
                let b = self.a.decl_binding.get(key).cloned().unwrap();
                ctx.scope
                    .vars
                    .borrow_mut()
                    .insert(f.name.clone(), b.clone());
                let val = self.lambda_expr(
                    key,
                    "",
                    &f.params,
                    &f.param_types,
                    &f.return_type,
                    &f.body,
                    f.async_,
                    ctx,
                );
                let (boxed, redecl) = {
                    let bb = b.borrow();
                    (bb.boxed, bb.redecl)
                };
                if boxed {
                    if redecl {
                        return vec![
                            assign(ident(&f.name), box_dict(Node::Null)),
                            assign(box_index(ident(&f.name)), val),
                        ];
                    }
                    return vec![
                        letn(&f.name, box_dict(Node::Null)),
                        assign(box_index(ident(&f.name)), val),
                    ];
                }
                if redecl {
                    return vec![assign(ident(&f.name), val)];
                }
                vec![letn(&f.name, val)]
            }
            Node::Class(c) => {
                let mut out = ClassDecl {
                    name: c.name.clone(),
                    parent: c.parent.clone(),
                    parents: c.parents.clone(),
                    parent_type_args: c.parent_type_args.clone(),
                    type_params: c.type_params.clone(),
                    ..Default::default()
                };
                for (i, f) in c.static_fields.iter().enumerate() {
                    let sctx = Rctx {
                        scope: ctx.scope.clone(),
                        kind: "top".to_string(),
                        class: Some(c.clone()),
                        in_static: true,
                        lambda_key: None,
                        lambda_scope_id: None,
                        lambda_id: String::new(),
                        env_name: String::new(),
                        init_binding: None,
                        init_prev: None,
                        init_lambda: None,
                    };
                    let val = f
                        .val
                        .as_ref()
                        .map(|v| self.expr(v, &format!("{}/static{}/val", key, i), &sctx));
                    out.static_fields.push(Rc::new(StaticField {
                        name: f.name.clone(),
                        val: val.map(Box::new),
                        visibility: f.visibility.clone(),
                        type_: f.type_.clone(),
                    }));
                }
                for (i, f) in c.fields.iter().enumerate() {
                    let val = if let Some(v) = &f.val {
                        let fn_top = self.a.fn_top_scope_id;
                        let top = Rc::new(RScope {
                            analysis: fn_top,
                            parent: None,
                            vars: RefCell::new(
                                self.a.scopes[fn_top]
                                    .vars
                                    .borrow()
                                    .iter()
                                    .map(|(k, v)| (k.clone(), v.clone()))
                                    .collect(),
                            ),
                        });
                        let fctx = Rctx {
                            scope: top,
                            kind: "fn".to_string(),
                            class: Some(c.clone()),
                            in_static: false,
                            lambda_key: None,
                            lambda_scope_id: None,
                            lambda_id: String::new(),
                            env_name: String::new(),
                            init_binding: None,
                            init_prev: None,
                            init_lambda: None,
                        };
                        Some(Box::new(
                            self.expr(v, &format!("{}/field{}/val", key, i), &fctx),
                        ))
                    } else {
                        None
                    };
                    out.fields.push(Rc::new(InstanceField {
                        name: f.name.clone(),
                        val,
                        visibility: f.visibility.clone(),
                        type_: f.type_.clone(),
                    }));
                }
                for (i, m) in c.methods.iter().enumerate() {
                    let mkey = format!("{}/method{}", key, i);
                    let (names, prologue) = self.param_prologue(&mkey, &m.params);
                    let body_ctx = Rctx {
                        scope: self.fn_body_scope(&mkey, &m.params),
                        kind: "fn".to_string(),
                        class: Some(c.clone()),
                        in_static: m.static_,
                        lambda_key: None,
                        lambda_scope_id: None,
                        lambda_id: String::new(),
                        env_name: String::new(),
                        init_binding: None,
                        init_prev: None,
                        init_lambda: None,
                    };
                    let mut body = prologue;
                    body.extend(self.stmts(&m.body, &format!("{}/body", mkey), &body_ctx));
                    let mut nm = (**m).clone();
                    nm.params = names;
                    nm.body = body;
                    nm.defining_class = String::new();
                    out.methods.push(Rc::new(nm));
                }
                vec![Node::Class(Rc::new(out))]
            }
            Node::Return { val } => {
                let v = match val {
                    Some(v) => self.expr(v, &format!("{}/val", key), ctx),
                    None => Node::Null,
                };
                vec![returnn(v)]
            }
            Node::Throw(v) => {
                vec![Node::Throw(Box::new(
                    self.expr(v, &format!("{}/val", key), ctx),
                ))]
            }
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                has_catch,
            } => {
                let body = self.stmts(body, &format!("{}/body", key), ctx);
                let mut catch_var_out = catch_var.clone();
                if let Some(b) = self.a.decl_binding.get(key).cloned() {
                    ctx.scope
                        .vars
                        .borrow_mut()
                        .insert(catch_var.clone(), b);
                }
                let mut catch_body = self.stmts(catch, &format!("{}/catch", key), ctx);
                if let Some(b) = self.a.decl_binding.get(key).cloned() {
                    if b.borrow().boxed {
                        let err_name = self.fresh_temp("__uniErr");
                        let prologue = letn(catch_var, box_dict(ident(&err_name)));
                        let mut new_catch = vec![prologue];
                        new_catch.append(&mut catch_body);
                        catch_body = new_catch;
                        catch_var_out = err_name;
                    }
                }
                let finally = self.stmts(finally, &format!("{}/finally", key), ctx);
                self.try_expand(
                    body,
                    &catch_var_out,
                    catch_body,
                    *has_catch || !catch.is_empty(),
                    finally,
                )
            }
            Node::Break => vec![Node::Break],
            Node::Continue => vec![Node::Continue],
            _ => vec![s.clone()],
        }
    }
}


impl Rewriter {
    // 💡 式を書き換える
    fn expr(&mut self, n: &Node, key: &str, ctx: &Rctx) -> Node {
        match n {
            Node::Ident(name) => match name.as_str() {
                "this" => {
                    if ctx.lambda_key.is_some() {
                        index(ident(&ctx.env_name), strn("this"))
                    } else {
                        ident("this")
                    }
                }
                "super" => ident("super"),
                _ => match self.resolve(ctx, name) {
                    None => ident(name),
                    Some(b) => self.ref_expr(ctx, &b),
                },
            },
            Node::List(elems) => {
                let mut out = Vec::new();
                for (i, e) in elems.iter().enumerate() {
                    out.push(self.expr(e, &format!("{}/{}", key, i), ctx));
                }
                Node::List(out)
            }
            Node::Dict { keys, vals } => {
                let mut out = Vec::new();
                for (i, v) in vals.iter().enumerate() {
                    out.push(self.expr(v, &format!("{}/{}", key, i), ctx));
                }
                Node::Dict {
                    keys: keys.clone(),
                    vals: out,
                }
            }
            Node::Index { obj, idx } => {
                let obj = self.expr(obj, &format!("{}/obj", key), ctx);
                let idx = self.expr(idx, &format!("{}/idx", key), ctx);
                index(obj, idx)
            }
            Node::Binary { op, l, r } => {
                let l = self.expr(l, &format!("{}/l", key), ctx);
                let r = self.expr(r, &format!("{}/r", key), ctx);
                binary(op, l, r)
            }
            Node::Unary { op, v } => Node::Unary {
                op: op.clone(),
                v: Box::new(self.expr(v, &format!("{}/v", key), ctx)),
            },
            Node::Await(v) => Node::Await(Box::new(self.expr(v, &format!("{}/v", key), ctx))),
            Node::Call {
                name,
                args,
                type_args,
            } => {
                let mut new_args: Vec<Node> = Vec::new();
                for (i, a) in args.iter().enumerate() {
                    new_args.push(self.expr(a, &format!("{}/arg{}", key, i), ctx));
                }
                if let Some(b) = self.resolve(ctx, name) {
                    let kind = b.borrow().kind.clone();
                    if kind != "fn" && kind != "class" {
                        self.info.needed = true;
                        if !type_args.is_empty() {
                            self.typed_needed = true;
                            let type_arg_nodes: Vec<Node> =
                                type_args.iter().map(|ta| strn(ta)).collect();
                            let typed_name = self.info.typed_name.clone();
                            return call(
                                &typed_name,
                                vec![
                                    self.ref_expr(ctx, &b),
                                    Node::List(new_args),
                                    Node::List(type_arg_nodes),
                                ],
                            );
                        }
                        let call_name = self.info.call_name.clone();
                        return call(
                            &call_name,
                            vec![self.ref_expr(ctx, &b), Node::List(new_args)],
                        );
                    }
                }
                if self.has_lambda && self.resolve(ctx, name).is_none() {
                    match name.as_str() {
                        "print" => {
                            self.info.needed = true;
                            self.display_needed = true;
                            let display_name = self.info.display_name.clone();
                            new_args = new_args
                                .into_iter()
                                .map(|a| call(&display_name, vec![a]))
                                .collect();
                        }
                        "str" => {
                            if new_args.len() == 1 {
                                self.info.needed = true;
                                self.display_needed = true;
                                let display_name = self.info.display_name.clone();
                                let a = new_args.into_iter().next().unwrap();
                                new_args = vec![call(&display_name, vec![a])];
                            }
                        }
                        "len" => {
                            if new_args.len() == 1 {
                                self.info.needed = true;
                                self.len_needed = true;
                                let len_name = self.info.len_name.clone();
                                return call(&len_name, new_args);
                            }
                        }
                        _ => {}
                    }
                }
                Node::Call {
                    name: name.clone(),
                    args: new_args,
                    type_args: type_args.clone(),
                }
            }
            Node::CallExpr { fn_, args } => {
                let mut new_args: Vec<Node> = Vec::new();
                for (i, a) in args.iter().enumerate() {
                    new_args.push(self.expr(a, &format!("{}/arg{}", key, i), ctx));
                }
                self.info.needed = true;
                let fn_node = self.expr(fn_, &format!("{}/fn", key), ctx);
                let call_name = self.info.call_name.clone();
                call(&call_name, vec![fn_node, Node::List(new_args)])
            }
            Node::Member { obj, name } => {
                if let Node::Ident(id) = &**obj {
                    if let Some(b) = self.resolve(ctx, id) {
                        let kind = b.borrow().kind.clone();
                        if kind == "fn" || kind == "class" {
                            return Node::Member {
                                obj: Box::new(ident(id)),
                                name: name.clone(),
                            };
                        }
                    }
                }
                let obj = self.expr(obj, &format!("{}/obj", key), ctx);
                Node::Member {
                    obj: Box::new(obj),
                    name: name.clone(),
                }
            }
            Node::MethodCall {
                obj,
                name,
                args,
                type_args,
            } => {
                let mut new_args: Vec<Node> = Vec::new();
                for (i, a) in args.iter().enumerate() {
                    new_args.push(self.expr(a, &format!("{}/arg{}", key, i), ctx));
                }
                // 💡 静的フィールド保持ラムダは直接値呼び出しにする
                if let Node::Ident(id) = &**obj {
                    let resolved = self.resolve(ctx, id);
                    let is_class_or_none = match &resolved {
                        None => true,
                        Some(b) => b.borrow().kind == "class",
                    };
                    if is_class_or_none {
                        if let Some(cls) = self.a.top_classes.get(id).cloned() {
                            if resolve_static_field(&cls, name, &self.a.top_classes).is_some() {
                                self.info.needed = true;
                                let call_name = self.info.call_name.clone();
                                return call(
                                    &call_name,
                                    vec![
                                        Node::Member {
                                            obj: Box::new(ident(id)),
                                            name: name.clone(),
                                        },
                                        Node::List(new_args),
                                    ],
                                );
                            }
                        }
                    }
                }
                // 💡 既知レシーバの private フィールド保持ラムダは直接値呼び出しにする
                let cls_name = self.receiver_class_name(obj, ctx);
                if !cls_name.is_empty() {
                    if let Some(cls) = self.a.top_classes.get(&cls_name).cloned() {
                        for c in class_chain_of(&cls, &self.a.top_classes) {
                            for f in &c.fields {
                                if &f.name == name && f.is_private() {
                                    self.info.needed = true;
                                    let obj_node =
                                        self.expr(obj, &format!("{}/obj", key), ctx);
                                    let call_name = self.info.call_name.clone();
                                    return call(
                                        &call_name,
                                        vec![
                                            Node::Member {
                                                obj: Box::new(obj_node),
                                                name: name.clone(),
                                            },
                                            Node::List(new_args),
                                        ],
                                    );
                                }
                            }
                        }
                    }
                }
                if self.keep_method_call(obj, name, ctx) {
                    let mut obj_node = self.expr(obj, &format!("{}/obj", key), ctx);
                    if let Node::Ident(id) = &**obj {
                        if let Some(b) = self.resolve(ctx, id) {
                            let kind = b.borrow().kind.clone();
                            if kind == "fn" || kind == "class" {
                                obj_node = ident(id);
                            }
                        }
                    }
                    return Node::MethodCall {
                        obj: Box::new(obj_node),
                        name: name.clone(),
                        args: new_args,
                        type_args: type_args.clone(),
                    };
                }
                self.info.member_needed = true;
                if !self.member_names.iter().any(|n| n == name) {
                    self.member_names.push(name.clone());
                }
                let obj_node = self.expr(obj, &format!("{}/obj", key), ctx);
                let member_name = self.info.member_name.clone();
                call(
                    &member_name,
                    vec![obj_node, strn(name), Node::List(new_args)],
                )
            }
            Node::Lambda {
                name,
                params,
                param_types,
                return_type,
                body,
                async_,
            } => self.lambda_expr(
                key,
                name,
                params,
                param_types,
                return_type,
                body,
                *async_,
                ctx,
            ),
            _ => n.clone(),
        }
    }

    // 💡 receiver_class_name は既知レシーバのクラス名を返す（不明は ""）
    fn receiver_class_name(&self, obj: &Node, ctx: &Rctx) -> String {
        match obj {
            Node::Ident(id) => {
                if id == "this" {
                    if let Some(c) = &ctx.class {
                        return c.name.clone();
                    }
                }
                match self.resolve(ctx, id) {
                    Some(b) => b.borrow().decl_class.clone(),
                    None => String::new(),
                }
            }
            Node::Call { name, .. } => {
                if self.a.top_classes.contains_key(name) {
                    match self.resolve(ctx, name) {
                        None => return name.clone(),
                        Some(b) => {
                            if b.borrow().kind == "class" {
                                return name.clone();
                            }
                        }
                    }
                }
                String::new()
            }
            _ => String::new(),
        }
    }

    // 💡 keep_method_call はメソッド呼び出しをそのまま残せるか判定する
    fn keep_method_call(&self, obj: &Node, name: &str, ctx: &Rctx) -> bool {
        if name == "init" {
            return true;
        }
        if let Node::Ident(id) = obj {
            if id == "super" {
                return true;
            }
            let resolved = self.resolve(ctx, id);
            let is_class_or_none = match &resolved {
                None => true,
                Some(b) => b.borrow().kind == "class",
            };
            if is_class_or_none && self.a.top_classes.contains_key(id) {
                return true;
            }
        }
        if is_private_method_of(ctx.class.as_ref(), name) {
            return true;
        }
        let cls_name = self.receiver_class_name(obj, ctx);
        if !cls_name.is_empty() {
            if let Some(cls) = self.a.top_classes.get(&cls_name).cloned() {
                let mut found_method = false;
                for mo in effective_methods_origin(&cls, &self.a.top_classes) {
                    if mo.fn_.name == name && mo.fn_.name != "init" {
                        found_method = true;
                    }
                }
                if found_method {
                    for c in class_chain_of(&cls, &self.a.top_classes) {
                        for f in &c.fields {
                            if f.name == name {
                                return false;
                            }
                        }
                    }
                    return true;
                }
            }
        }
        false
    }

    // 💡 lambda_expr はラムダを lifting し、クロージャ辞書式を作る
    #[allow(clippy::too_many_arguments)]
    fn lambda_expr(
        &mut self,
        key: &str,
        name: &str,
        params: &[String],
        param_types: &[String],
        return_type: &str,
        body_stmts: &[Node],
        async_: bool,
        ctx: &Rctx,
    ) -> Node {
        self.info.needed = true;
        let id = self.fresh_temp("__uniLambda");
        let env_name = self.fresh_name("__uniEnv");
        let (names, prologue) = self.param_prologue(key, params);
        let body_scope_id = self.a.body_scope.get(key).copied().unwrap_or(0);
        let body_scope = Rc::new(RScope {
            analysis: body_scope_id,
            parent: Some(ctx.scope.clone()),
            vars: RefCell::new(HashMap::new()),
        });
        if !name.is_empty() {
            if let Some(b) = self.a.scope_get(body_scope_id, name) {
                body_scope.vars.borrow_mut().insert(name.to_string(), b);
            }
        }
        let bindings = self.a.param_bindings.get(key).cloned().unwrap_or_default();
        for (i, p) in params.iter().enumerate() {
            if i < bindings.len() {
                body_scope
                    .vars
                    .borrow_mut()
                    .insert(p.clone(), bindings[i].clone());
            }
        }
        let body_ctx = Rctx {
            scope: body_scope,
            kind: "lambda".to_string(),
            class: ctx.class.clone(),
            in_static: ctx.in_static,
            lambda_key: Some(key.to_string()),
            lambda_scope_id: Some(body_scope_id),
            lambda_id: id.clone(),
            env_name: env_name.clone(),
            init_binding: None,
            init_prev: None,
            init_lambda: None,
        };
        let mut body = prologue;
        body.extend(self.stmts(body_stmts, &format!("{}/body", key), &body_ctx));
        let defining = ctx
            .class
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let mut lifted_params = vec![env_name];
        lifted_params.extend(names);
        let mut lifted_param_types = vec![String::new()];
        lifted_param_types.extend(param_types.iter().cloned());
        self.lifted.push(Node::Fn(Rc::new(FnDecl {
            name: id.clone(),
            params: lifted_params,
            body,
            async_,
            param_types: lifted_param_types,
            return_type: return_type.to_string(),
            defining_class: defining,
            ..Default::default()
        })));
        self.entries.push(LambdaEntry {
            id: id.clone(),
            fn_name: id.clone(),
            params: params.to_vec(),
            kind: "lambda".to_string(),
            async_,
            type_params: Vec::new(),
            param_types: param_types.to_vec(),
            return_type: return_type.to_string(),
        });
        // 💡 環境辞書（キャプチャ名 → 箱。this は値そのもの）
        let mut env_keys: Vec<String> = Vec::new();
        let mut env_vals: Vec<Node> = Vec::new();
        let captures = self.a.captures.get(key).cloned().unwrap_or_default();
        for b in &captures {
            env_keys.push(b.borrow().name.clone());
            env_vals.push(self.box_ref_expr(ctx, b));
        }
        if self.a.this_captures.get(key).copied().unwrap_or(false) {
            env_keys.push("this".to_string());
            if ctx.lambda_key.is_some() {
                env_vals.push(index(ident(&ctx.env_name), strn("this")));
            } else {
                env_vals.push(ident("this"));
            }
        }
        Node::Dict {
            keys: vec![LAMBDA_KEY.to_string(), ENV_KEY.to_string()],
            vals: vec![
                strn(&id),
                Node::Dict {
                    keys: env_keys,
                    vals: env_vals,
                },
            ],
        }
    }
}

// 📌 try/finally の状態辞書＋番兵例外への展開

// 💡 flow_kinds は文列から跨ぐフローの種類を集める
fn flow_kinds(stmts: &[Node], loop_depth: usize, out: &mut HashSet<String>) {
    for s in stmts {
        match s {
            Node::Return { .. } => {
                out.insert("return".to_string());
            }
            Node::Break => {
                if loop_depth == 0 {
                    out.insert("break".to_string());
                }
            }
            Node::Continue => {
                if loop_depth == 0 {
                    out.insert("continue".to_string());
                }
            }
            Node::If { then, else_, .. } => {
                flow_kinds(then, loop_depth, out);
                flow_kinds(else_, loop_depth, out);
            }
            Node::While { body, .. } => flow_kinds(body, loop_depth + 1, out),
            Node::For { body, .. } => flow_kinds(body, loop_depth + 1, out),
            Node::Try {
                body,
                catch,
                finally,
                ..
            } => {
                flow_kinds(body, loop_depth, out);
                flow_kinds(catch, loop_depth, out);
                flow_kinds(finally, loop_depth, out);
            }
            _ => {}
        }
    }
}

// 💡 rewrite_flow は跨ぐ return/break/continue を状態記録＋番兵 throw へ置換する
fn rewrite_flow(stmts: &[Node], state: &str, loop_depth: usize) -> Vec<Node> {
    let set_flow = |code: f64| -> Node {
        assign(index(ident(state), strn(FLOW_KEY)), num(code))
    };
    let mut out: Vec<Node> = Vec::new();
    for s in stmts {
        match s {
            Node::Return { val } => {
                let v = val.as_ref().map(|v| (**v).clone()).unwrap_or(Node::Null);
                out.push(assign(index(ident(state), strn(RET_KEY)), v));
                out.push(set_flow(1.0));
                out.push(Node::Throw(Box::new(strn(FLOW_SENTINEL))));
            }
            Node::Break => {
                if loop_depth == 0 {
                    out.push(set_flow(2.0));
                    out.push(Node::Throw(Box::new(strn(FLOW_SENTINEL))));
                } else {
                    out.push(s.clone());
                }
            }
            Node::Continue => {
                if loop_depth == 0 {
                    out.push(set_flow(3.0));
                    out.push(Node::Throw(Box::new(strn(FLOW_SENTINEL))));
                } else {
                    out.push(s.clone());
                }
            }
            Node::If { cond, then, else_ } => {
                out.push(ifn(
                    (**cond).clone(),
                    rewrite_flow(then, state, loop_depth),
                    rewrite_flow(else_, state, loop_depth),
                ));
            }
            Node::While { cond, body } => {
                out.push(Node::While {
                    cond: cond.clone(),
                    body: rewrite_flow(body, state, loop_depth + 1),
                });
            }
            Node::For { var, iter, body } => {
                out.push(Node::For {
                    var: var.clone(),
                    iter: iter.clone(),
                    body: rewrite_flow(body, state, loop_depth + 1),
                });
            }
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                has_catch,
            } => {
                out.push(Node::Try {
                    body: rewrite_flow(body, state, loop_depth),
                    catch_var: catch_var.clone(),
                    catch: rewrite_flow(catch, state, loop_depth),
                    finally: rewrite_flow(finally, state, loop_depth),
                    has_catch: *has_catch,
                });
            }
            _ => out.push(s.clone()),
        }
    }
    out
}

impl Rewriter {
    // 💡 try_expand は try 文を展開する
    fn try_expand(
        &mut self,
        body: Vec<Node>,
        catch_var: &str,
        catch_body: Vec<Node>,
        has_catch: bool,
        finally: Vec<Node>,
    ) -> Vec<Node> {
        let mut kinds: HashSet<String> = HashSet::new();
        flow_kinds(&body, 0, &mut kinds);
        flow_kinds(&catch_body, 0, &mut kinds);
        if has_catch && finally.is_empty() && kinds.is_empty() {
            return vec![Node::Try {
                body,
                catch_var: catch_var.to_string(),
                catch: catch_body,
                finally: Vec::new(),
                has_catch,
            }];
        }
        let state = self.fresh_temp("__uniSt");
        let catch_name = self.fresh_temp("__uniE");
        let flow_is = |code: f64| -> Node {
            binary("==", index(ident(&state), strn(FLOW_KEY)), num(code))
        };
        let sentinel_cond = |name: &str| -> Node {
            binary(
                "&&",
                binary("==", ident(name), strn(FLOW_SENTINEL)),
                binary("!=", index(ident(&state), strn(FLOW_KEY)), num(0.0)),
            )
        };
        let record_throw = |name: &str| -> Vec<Node> {
            vec![
                assign(index(ident(&state), strn(FLOW_KEY)), num(4.0)),
                assign(index(ident(&state), strn(THROW_KEY)), ident(name)),
            ]
        };
        let else_branch: Vec<Node> = if has_catch {
            let catch_name2 = self.fresh_temp("__uniE");
            let mut branch: Vec<Node> = Vec::new();
            if !catch_var.is_empty() {
                branch.push(letn(catch_var, ident(&catch_name)));
            }
            branch.push(tryn(
                rewrite_flow(&catch_body, &state, 0),
                &catch_name2,
                vec![ifn(
                    sentinel_cond(&catch_name2),
                    Vec::new(),
                    record_throw(&catch_name2),
                )],
            ));
            branch
        } else {
            record_throw(&catch_name)
        };
        let mut out: Vec<Node> = vec![
            letn(
                &state,
                Node::Dict {
                    keys: vec![
                        FLOW_KEY.to_string(),
                        RET_KEY.to_string(),
                        THROW_KEY.to_string(),
                    ],
                    vals: vec![num(0.0), Node::Null, Node::Null],
                },
            ),
            tryn(
                rewrite_flow(&body, &state, 0),
                &catch_name,
                vec![ifn(sentinel_cond(&catch_name), Vec::new(), else_branch)],
            ),
        ];
        out.extend(finally);
        if kinds.contains("return") {
            out.push(ifn(
                flow_is(1.0),
                vec![returnn(index(ident(&state), strn(RET_KEY)))],
                Vec::new(),
            ));
        }
        if kinds.contains("break") {
            out.push(ifn(flow_is(2.0), vec![Node::Break], Vec::new()));
        }
        if kinds.contains("continue") {
            out.push(ifn(flow_is(3.0), vec![Node::Continue], Vec::new()));
        }
        out.push(ifn(
            flow_is(4.0),
            vec![Node::Throw(Box::new(index(ident(&state), strn(THROW_KEY))))],
            Vec::new(),
        ));
        out
    }
}

// 📌 値呼び出し・メンバー呼び出し・表示・長さヘルパー（UniLang AST で合成）

// 💡 probe_lambda_id は値がラムダ辞書なら id を取り出す文列を作る
fn probe_lambda_id(value_name: &str, id_name: &str, err_name: &str) -> Vec<Node> {
    probe_lambda_id_decl(value_name, id_name, err_name, true)
}

// 💡 probe_lambda_id_decl は id の宣言有無を指定できる版
fn probe_lambda_id_decl(
    value_name: &str,
    id_name: &str,
    err_name: &str,
    declare: bool,
) -> Vec<Node> {
    let first = if declare {
        letn(id_name, Node::Null)
    } else {
        assign(ident(id_name), Node::Null)
    };
    vec![
        first,
        tryn(
            vec![assign(
                ident(id_name),
                index(ident(value_name), strn(LAMBDA_KEY)),
            )],
            err_name,
            vec![assign(ident(id_name), Node::Null)],
        ),
    ]
}

impl Rewriter {
    // 💡 known_lambda_cond は id が既知の振り分け先のどれかと一致する条件を作る
    fn known_lambda_cond(&self, id_name: &str) -> Node {
        let mut cond: Option<Node> = None;
        for e in &self.info.entries {
            let eq = binary("==", ident(id_name), strn(&e.id));
            cond = Some(match cond {
                None => eq,
                Some(c) => binary("||", c, eq),
            });
        }
        cond.unwrap_or(Node::Bool(false))
    }

    // 💡 call_helper は uniCallValue(f, args) を合成する
    fn call_helper(&mut self) -> Node {
        let f_name = self.fresh_name("__uniF");
        let args_name = self.fresh_name("__uniArgs");
        let id_name = self.fresh_name("__uniId");
        let env_name = self.fresh_name("__uniCallEnv");
        let err_name = self.fresh_name("__uniCallErr");
        let mut body = probe_lambda_id(&f_name, &id_name, &err_name);
        let entries = self.info.entries.clone();
        for e in &entries {
            let mut call_args: Vec<Node> = Vec::new();
            if e.kind == "lambda" {
                call_args.push(ident(&env_name));
            }
            for i in 0..e.params.len() {
                call_args.push(index(ident(&args_name), num(i as f64)));
            }
            let mut inner: Vec<Node> = vec![ifn(
                binary(
                    "!=",
                    call("len", vec![ident(&args_name)]),
                    num(e.params.len() as f64),
                ),
                vec![Node::Throw(Box::new(binary(
                    "+",
                    strn("引数の数が一致しません: "),
                    ident(&id_name),
                )))],
                Vec::new(),
            )];
            if e.kind == "lambda" {
                inner.push(letn(&env_name, Node::Null));
                inner.push(tryn(
                    vec![assign(
                        ident(&env_name),
                        index(ident(&f_name), strn(ENV_KEY)),
                    )],
                    &err_name,
                    vec![assign(ident(&env_name), Node::Null)],
                ));
                inner.push(ifn(
                    binary("==", ident(&env_name), Node::Null),
                    vec![assign(
                        ident(&env_name),
                        Node::Dict {
                            keys: Vec::new(),
                            vals: Vec::new(),
                        },
                    )],
                    Vec::new(),
                ));
            }
            for i in 0..e.params.len() {
                if i < e.param_types.len() && !e.param_types[i].is_empty() {
                    let allowed = self.allowed_classes_csv(&e.param_types[i]);
                    inner.push(Node::ExprStmt {
                        val: Box::new(call(
                            "uniCheckType",
                            vec![
                                index(ident(&args_name), num(i as f64)),
                                strn(&e.param_types[i]),
                                strn(&allowed),
                            ],
                        )),
                    });
                }
            }
            if !e.return_type.is_empty() && !e.async_ {
                let result_name = self.fresh_name("__uniCallResult");
                let allowed = self.allowed_classes_csv(&e.return_type);
                inner.push(letn(&result_name, call(&e.fn_name, call_args)));
                inner.push(Node::ExprStmt {
                    val: Box::new(call(
                        "uniCheckType",
                        vec![
                            ident(&result_name),
                            strn(&e.return_type),
                            strn(&allowed),
                        ],
                    )),
                });
                inner.push(returnn(ident(&result_name)));
            } else {
                inner.push(returnn(call(&e.fn_name, call_args)));
            }
            body.push(ifn(
                binary("==", ident(&id_name), strn(&e.id)),
                inner,
                Vec::new(),
            ));
        }
        body.push(Node::Throw(Box::new(strn("呼び出せない値です"))));
        Node::Fn(Rc::new(FnDecl {
            name: self.info.call_name.clone(),
            params: vec![f_name, args_name],
            body,
            ..Default::default()
        }))
    }

    // 💡 display_helper はラムダ表示を "<lambda>" へ統一する
    fn display_helper(&mut self) -> Node {
        let v_name = self.fresh_name("__uniDisplayV");
        let id_name = self.fresh_name("__uniDisplayId");
        let err_name = self.fresh_name("__uniDisplayErr");
        let mut body = probe_lambda_id(&v_name, &id_name, &err_name);
        body.push(ifn(
            self.known_lambda_cond(&id_name),
            vec![returnn(strn("<lambda>"))],
            Vec::new(),
        ));
        body.push(returnn(ident(&v_name)));
        Node::Fn(Rc::new(FnDecl {
            name: self.info.display_name.clone(),
            params: vec![v_name],
            body,
            ..Default::default()
        }))
    }

    // 💡 len_helper はラムダへの len を明示エラーにする
    fn len_helper(&mut self) -> Node {
        let v_name = self.fresh_name("__uniLenV");
        let id_name = self.fresh_name("__uniLenId");
        let err_name = self.fresh_name("__uniLenErr");
        let mut body = probe_lambda_id(&v_name, &id_name, &err_name);
        body.push(ifn(
            self.known_lambda_cond(&id_name),
            vec![Node::Throw(Box::new(strn(
                "ラムダの長さは取得できません",
            )))],
            Vec::new(),
        ));
        body.push(returnn(call("len", vec![ident(&v_name)])));
        Node::Fn(Rc::new(FnDecl {
            name: self.info.len_name.clone(),
            params: vec![v_name],
            body,
            ..Default::default()
        }))
    }

    // 💡 member_helper は uniCallMember(obj, name, args) を合成する
    fn member_helper(&mut self, prog: &Program) -> Node {
        let obj_name = self.fresh_name("__uniObj");
        let name_name = self.fresh_name("__uniMemberName");
        let args_name = self.fresh_name("__uniMemberArgs");
        let v_name = self.fresh_name("__uniMemberV");
        let id_name = self.fresh_name("__uniMemberId");
        let err_name = self.fresh_name("__uniMemberErr");
        let mut probe_declared = false;
        let call_name = self.info.call_name.clone();
        let member_names = self.member_names.clone();
        let dynamic_fields = self.a.dynamic_fields.clone();
        let probe = |r: &Self, value: Node, probe_declared: &mut bool| -> Vec<Node> {
            let mut out: Vec<Node> = vec![
                assign(ident(&v_name), Node::Null),
                tryn(
                    vec![assign(ident(&v_name), value)],
                    &err_name,
                    vec![assign(ident(&v_name), Node::Null)],
                ),
            ];
            out.extend(probe_lambda_id_decl(
                &v_name,
                &id_name,
                &err_name,
                !*probe_declared,
            ));
            *probe_declared = true;
            out.push(ifn(
                r.known_lambda_cond(&id_name),
                vec![returnn(call(
                    &call_name,
                    vec![ident(&v_name), ident(&args_name)],
                ))],
                Vec::new(),
            ));
            out
        };
        let mut body: Vec<Node> = vec![letn(&v_name, Node::Null)];
        // 💡 辞書・lowering 済みインスタンスのフィールドを添字で探す
        let first_probe = probe(
            self,
            index(ident(&obj_name), ident(&name_name)),
            &mut probe_declared,
        );
        body.extend(first_probe);
        // 💡 ネイティブインスタンスの宣言・動的フィールドを名前ごとに探す
        let mut probe_names: Vec<String> = Vec::new();
        let mut seen_probe: HashSet<String> = HashSet::new();
        let mut add_probe = |name: &str, probe_names: &mut Vec<String>| {
            if seen_probe.contains(name) {
                return;
            }
            if member_names.iter().any(|n| n == name) {
                seen_probe.insert(name.to_string());
                probe_names.push(name.to_string());
            }
        };
        let classes = collect_classes(prog);
        let mut by_name: HashMap<String, Rc<ClassDecl>> = HashMap::new();
        for c in &classes {
            by_name.insert(c.name.clone(), c.clone());
        }
        for c in &classes {
            for fo in field_init_order_of(c, &by_name) {
                if !fo.field.is_private() {
                    add_probe(&fo.field.name.clone(), &mut probe_names);
                }
            }
        }
        for name in &dynamic_fields {
            add_probe(&name.clone(), &mut probe_names);
        }
        for name in &probe_names {
            let inner = probe(
                self,
                Node::Member {
                    obj: Box::new(ident(&obj_name)),
                    name: name.clone(),
                },
                &mut probe_declared,
            );
            body.push(ifn(
                binary("==", ident(&name_name), strn(name)),
                inner,
                Vec::new(),
            ));
        }
        // 💡 インスタンスメソッド振り分け（private / init は除く）
        struct Dispatch {
            name: String,
            arity: usize,
            cls: String,
        }
        let mut instance_dispatch: Vec<Dispatch> = Vec::new();
        let mut seen_instance: HashSet<String> = HashSet::new();
        for c in &classes {
            for mo in effective_methods_origin(c, &by_name) {
                let m = &mo.fn_;
                if m.name == "init" || m.static_ || m.is_private() {
                    continue;
                }
                let key = format!("{}/{}", m.name, m.params.len());
                if !seen_instance.insert(key) {
                    continue;
                }
                instance_dispatch.push(Dispatch {
                    name: m.name.clone(),
                    arity: m.params.len(),
                    cls: String::new(),
                });
            }
        }
        let arg_list = |arity: usize| -> Vec<Node> {
            (0..arity)
                .map(|i| index(ident(&args_name), num(i as f64)))
                .collect()
        };
        let cond_for = |d: &Dispatch| -> Node {
            binary(
                "&&",
                binary("==", ident(&name_name), strn(&d.name)),
                binary(
                    "==",
                    call("len", vec![ident(&args_name)]),
                    num(d.arity as f64),
                ),
            )
        };
        for d in &instance_dispatch {
            body.push(ifn(
                cond_for(d),
                vec![returnn(Node::MethodCall {
                    obj: Box::new(ident(&obj_name)),
                    name: d.name.clone(),
                    args: arg_list(d.arity),
                    type_args: Vec::new(),
                })],
                Vec::new(),
            ));
        }
        // 💡 静的メソッドは名前・引数数が一意な場合だけインスタンス経由でも呼ぶ
        let mut static_count: HashMap<String, usize> = HashMap::new();
        let mut static_dispatch: Vec<Dispatch> = Vec::new();
        let mut seen_static: HashSet<String> = HashSet::new();
        for c in &classes {
            for mo in effective_methods_origin(c, &by_name) {
                let m = &mo.fn_;
                if m.name == "init" || !m.static_ || m.is_private() {
                    continue;
                }
                let key = format!("{}/{}", m.name, m.params.len());
                *static_count.entry(key.clone()).or_insert(0) += 1;
                if seen_static.contains(&key) || seen_instance.contains(&key) {
                    continue;
                }
                seen_static.insert(key);
                static_dispatch.push(Dispatch {
                    name: m.name.clone(),
                    arity: m.params.len(),
                    cls: mo.defining.name.clone(),
                });
            }
        }
        for d in &static_dispatch {
            let key = format!("{}/{}", d.name, d.arity);
            if static_count.get(&key).copied().unwrap_or(0) != 1 {
                continue;
            }
            body.push(ifn(
                cond_for(d),
                vec![returnn(Node::MethodCall {
                    obj: Box::new(ident(&d.cls)),
                    name: d.name.clone(),
                    args: arg_list(d.arity),
                    type_args: Vec::new(),
                })],
                Vec::new(),
            ));
        }
        body.push(Node::Throw(Box::new(binary(
            "+",
            strn("未定義のメソッド: "),
            ident(&name_name),
        ))));
        Node::Fn(Rc::new(FnDecl {
            name: self.info.member_name.clone(),
            params: vec![obj_name, name_name, args_name],
            body,
            ..Default::default()
        }))
    }

    // 💡 allowed_classes_csv はクラス型検査で許可するクラス名一覧を返す
    fn allowed_classes_csv(&self, type_name: &str) -> String {
        let (base, _) = type_base_args(&normalize_type(type_name));
        if !self.a.top_classes.contains_key(&base) {
            return String::new();
        }
        let mut names = vec![base.clone()];
        let mut ordered: Vec<Rc<ClassDecl>> =
            self.a.top_classes.values().cloned().collect();
        ordered.sort_by(|x, y| x.name.cmp(&y.name));
        for c in &ordered {
            if c.name == base {
                continue;
            }
            for anc in class_chain_of(c, &self.a.top_classes) {
                if anc.name == base {
                    names.push(c.name.clone());
                    break;
                }
            }
        }
        names.join(",")
    }

    // 💡 subst_helper は型文字列中の型パラメータ名を置換する関数を合成する
    fn subst_helper(&mut self) -> Node {
        let t_name = self.fresh_name("__uniSubstT");
        let names_name = self.fresh_name("__uniSubstNames");
        let values_name = self.fresh_name("__uniSubstValues");
        let out_name = self.fresh_name("__uniSubstOut");
        let i_name = self.fresh_name("__uniSubstI");
        let j_name = self.fresh_name("__uniSubstJ");
        let k_name = self.fresh_name("__uniSubstK");
        let m_name = self.fresh_name("__uniSubstM");
        let c_name = self.fresh_name("__uniSubstC");
        let word_name = self.fresh_name("__uniSubstWord");
        let repl_name = self.fresh_name("__uniSubstRepl");
        let _start_name = self.fresh_name("__uniSubstStart");
        let alpha = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_";
        let alnum = format!("{}0123456789", alpha);
        let contains = |set: &str, ch: Node| -> Node {
            let mut cond: Option<Node> = None;
            for c in set.chars() {
                let eq = binary("==", ch.clone(), strn(&c.to_string()));
                cond = Some(match cond {
                    None => eq,
                    Some(prev) => binary("||", prev, eq),
                });
            }
            cond.unwrap_or(Node::Bool(false))
        };
        let body: Vec<Node> = vec![
            letn(&out_name, strn("")),
            letn(&i_name, num(0.0)),
            Node::While {
                cond: Box::new(binary(
                    "<",
                    ident(&i_name),
                    call("len", vec![ident(&t_name)]),
                )),
                body: vec![
                    letn(&c_name, index(ident(&t_name), ident(&i_name))),
                    ifn(
                        contains(alpha, ident(&c_name)),
                        vec![
                            letn(&j_name, ident(&i_name)),
                            Node::While {
                                cond: Box::new(binary(
                                    "&&",
                                    binary(
                                        "<",
                                        ident(&j_name),
                                        call("len", vec![ident(&t_name)]),
                                    ),
                                    contains(
                                        &alnum,
                                        index(ident(&t_name), ident(&j_name)),
                                    ),
                                )),
                                body: vec![assign(
                                    ident(&j_name),
                                    binary("+", ident(&j_name), num(1.0)),
                                )],
                            },
                            letn(&word_name, strn("")),
                            letn(&k_name, ident(&i_name)),
                            Node::While {
                                cond: Box::new(binary(
                                    "<",
                                    ident(&k_name),
                                    ident(&j_name),
                                )),
                                body: vec![
                                    assign(
                                        ident(&word_name),
                                        binary(
                                            "+",
                                            ident(&word_name),
                                            index(ident(&t_name), ident(&k_name)),
                                        ),
                                    ),
                                    assign(
                                        ident(&k_name),
                                        binary("+", ident(&k_name), num(1.0)),
                                    ),
                                ],
                            },
                            letn(&repl_name, ident(&word_name)),
                            letn(&m_name, num(0.0)),
                            Node::While {
                                cond: Box::new(binary(
                                    "<",
                                    ident(&m_name),
                                    call("len", vec![ident(&names_name)]),
                                )),
                                body: vec![
                                    ifn(
                                        binary(
                                            "==",
                                            ident(&word_name),
                                            index(ident(&names_name), ident(&m_name)),
                                        ),
                                        vec![assign(
                                            ident(&repl_name),
                                            index(ident(&values_name), ident(&m_name)),
                                        )],
                                        Vec::new(),
                                    ),
                                    assign(
                                        ident(&m_name),
                                        binary("+", ident(&m_name), num(1.0)),
                                    ),
                                ],
                            },
                            assign(
                                ident(&out_name),
                                binary("+", ident(&out_name), ident(&repl_name)),
                            ),
                            assign(ident(&i_name), ident(&j_name)),
                        ],
                        vec![
                            assign(
                                ident(&out_name),
                                binary("+", ident(&out_name), ident(&c_name)),
                            ),
                            assign(
                                ident(&i_name),
                                binary("+", ident(&i_name), num(1.0)),
                            ),
                        ],
                    ),
                ],
            },
            returnn(ident(&out_name)),
        ];
        Node::Fn(Rc::new(FnDecl {
            name: self.info.subst_name.clone(),
            params: vec![t_name, names_name, values_name],
            body,
            ..Default::default()
        }))
    }

    // 💡 typed_call_helper は型引数付き値呼び出しを検査付きで振り分ける
    fn typed_call_helper(&mut self) -> Node {
        let f_name = self.fresh_name("__uniTypedF");
        let args_name = self.fresh_name("__uniTypedArgs");
        let type_args_name = self.fresh_name("__uniTypedTypeArgs");
        let id_name = self.fresh_name("__uniTypedId");
        let env_name = self.fresh_name("__uniTypedEnv");
        let err_name = self.fresh_name("__uniTypedErr");
        let result_name = self.fresh_name("__uniTypedResult");
        let subst_name = self.info.subst_name.clone();
        let mut body = probe_lambda_id(&f_name, &id_name, &err_name);
        let entries = self.info.entries.clone();
        for e in &entries {
            let mut call_args: Vec<Node> = Vec::new();
            if e.kind == "lambda" {
                call_args.push(ident(&env_name));
            }
            for i in 0..e.params.len() {
                call_args.push(index(ident(&args_name), num(i as f64)));
            }
            let mut inner: Vec<Node> = vec![
                ifn(
                    binary(
                        "!=",
                        call("len", vec![ident(&type_args_name)]),
                        num(e.type_params.len() as f64),
                    ),
                    vec![Node::Throw(Box::new(binary(
                        "+",
                        strn("型引数の数が一致しません: "),
                        ident(&id_name),
                    )))],
                    Vec::new(),
                ),
                ifn(
                    binary(
                        "!=",
                        call("len", vec![ident(&args_name)]),
                        num(e.params.len() as f64),
                    ),
                    vec![Node::Throw(Box::new(binary(
                        "+",
                        strn("引数の数が一致しません: "),
                        ident(&id_name),
                    )))],
                    Vec::new(),
                ),
            ];
            let has_annot = e.param_types.iter().any(|pt| !pt.is_empty());
            let type_param_list =
                Node::List(e.type_params.iter().map(|tp| strn(tp)).collect());
            for i in 0..e.params.len() {
                let mut want: Option<Node> = None;
                let mut allowed = String::new();
                if i < e.param_types.len() && !e.param_types[i].is_empty() {
                    want = Some(call(
                        &subst_name,
                        vec![
                            strn(&e.param_types[i]),
                            type_param_list.clone(),
                            ident(&type_args_name),
                        ],
                    ));
                    allowed = self.allowed_classes_csv(&e.param_types[i]);
                } else if !has_annot && i < e.type_params.len() {
                    want = Some(index(ident(&type_args_name), num(i as f64)));
                }
                if let Some(want) = want {
                    inner.push(Node::ExprStmt {
                        val: Box::new(call(
                            "uniCheckType",
                            vec![
                                index(ident(&args_name), num(i as f64)),
                                want,
                                strn(&allowed),
                            ],
                        )),
                    });
                }
            }
            if e.kind == "lambda" {
                inner.push(letn(&env_name, Node::Null));
                inner.push(tryn(
                    vec![assign(
                        ident(&env_name),
                        index(ident(&f_name), strn(ENV_KEY)),
                    )],
                    &err_name,
                    vec![assign(ident(&env_name), Node::Null)],
                ));
                inner.push(ifn(
                    binary("==", ident(&env_name), Node::Null),
                    vec![assign(
                        ident(&env_name),
                        Node::Dict {
                            keys: Vec::new(),
                            vals: Vec::new(),
                        },
                    )],
                    Vec::new(),
                ));
            }
            inner.push(letn(&result_name, call(&e.fn_name, call_args)));
            if !e.return_type.is_empty() && !e.async_ {
                let allowed = self.allowed_classes_csv(&e.return_type);
                inner.push(Node::ExprStmt {
                    val: Box::new(call(
                        "uniCheckType",
                        vec![
                            ident(&result_name),
                            call(
                                &subst_name,
                                vec![
                                    strn(&e.return_type),
                                    type_param_list.clone(),
                                    ident(&type_args_name),
                                ],
                            ),
                            strn(&allowed),
                        ],
                    )),
                });
            }
            inner.push(returnn(ident(&result_name)));
            body.push(ifn(
                binary("==", ident(&id_name), strn(&e.id)),
                inner,
                Vec::new(),
            ));
        }
        body.push(Node::Throw(Box::new(strn("呼び出せない値です"))));
        Node::Fn(Rc::new(FnDecl {
            name: self.info.typed_name.clone(),
            params: vec![f_name, args_name, type_args_name],
            body,
            ..Default::default()
        }))
    }
}

// 💡 program_has_call は指定名の呼び出しがプログラム中にあるか返す
pub fn program_has_call(prog: &Program, name: &str) -> bool {
    fn walk_expr(n: &Node, name: &str, found: &mut bool) {
        if *found {
            return;
        }
        match n {
            Node::Call { name: n2, args, .. } => {
                if n2 == name {
                    *found = true;
                }
                for a in args {
                    walk_expr(a, name, found);
                }
            }
            Node::CallExpr { fn_, args } => {
                walk_expr(fn_, name, found);
                for a in args {
                    walk_expr(a, name, found);
                }
            }
            Node::Lambda { body, .. } => walk_stmts(body, name, found),
            Node::List(elems) => {
                for e in elems {
                    walk_expr(e, name, found);
                }
            }
            Node::Dict { vals, .. } => {
                for v in vals {
                    walk_expr(v, name, found);
                }
            }
            Node::Index { obj, idx } => {
                walk_expr(obj, name, found);
                walk_expr(idx, name, found);
            }
            Node::Member { obj, .. } => walk_expr(obj, name, found),
            Node::MethodCall { obj, args, .. } => {
                walk_expr(obj, name, found);
                for a in args {
                    walk_expr(a, name, found);
                }
            }
            Node::Binary { l, r, .. } => {
                walk_expr(l, name, found);
                walk_expr(r, name, found);
            }
            Node::Unary { v, .. } => walk_expr(v, name, found),
            Node::Await(v) => walk_expr(v, name, found),
            _ => {}
        }
    }
    fn walk_stmts(stmts: &[Node], name: &str, found: &mut bool) {
        for s in stmts {
            if *found {
                return;
            }
            match s {
                Node::Let { val, .. } => walk_expr(val, name, found),
                Node::Assign { target, val } => {
                    walk_expr(target, name, found);
                    walk_expr(val, name, found);
                }
                Node::ExprStmt { val } => walk_expr(val, name, found),
                Node::If { cond, then, else_ } => {
                    walk_expr(cond, name, found);
                    walk_stmts(then, name, found);
                    walk_stmts(else_, name, found);
                }
                Node::While { cond, body } => {
                    walk_expr(cond, name, found);
                    walk_stmts(body, name, found);
                }
                Node::For { iter, body, .. } => {
                    walk_expr(iter, name, found);
                    walk_stmts(body, name, found);
                }
                Node::Fn(f) => walk_stmts(&f.body, name, found),
                Node::Class(c) => {
                    for f in &c.static_fields {
                        if let Some(v) = &f.val {
                            walk_expr(v, name, found);
                        }
                    }
                    for f in &c.fields {
                        if let Some(v) = &f.val {
                            walk_expr(v, name, found);
                        }
                    }
                    for m in &c.methods {
                        walk_stmts(&m.body, name, found);
                    }
                }
                Node::Return { val } => {
                    if let Some(v) = val {
                        walk_expr(v, name, found);
                    }
                }
                Node::Throw(v) => walk_expr(v, name, found),
                Node::Try {
                    body,
                    catch,
                    finally,
                    ..
                } => {
                    walk_stmts(body, name, found);
                    walk_stmts(catch, name, found);
                    walk_stmts(finally, name, found);
                }
                _ => {}
            }
        }
    }
    let mut found = false;
    walk_stmts(&prog.stmts, name, &mut found);
    found
}

// 💡 program_has_call_prefix は指定接頭辞の呼び出しがあるか返す
pub fn program_has_call_prefix(prog: &Program, prefix: &str) -> bool {
    for suffix in ["", "1", "2", "3"] {
        if program_has_call(prog, &format!("{}{}", prefix, suffix)) {
            return true;
        }
    }
    false
}
