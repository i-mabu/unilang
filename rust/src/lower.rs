// 📌 クラス lowering（辞書＋メソッドディスパッチ）と構文チェック
use crate::ast::{ClassDecl, FnDecl, InstanceField, Node, Program, StaticField};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

// 💡 collect_classes はトップレベルのクラス定義を集める
pub fn collect_classes(prog: &Program) -> Vec<Rc<ClassDecl>> {
    let mut out: Vec<Rc<ClassDecl>> = Vec::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for s in &prog.stmts {
        if let Node::Class(c) = s {
            if let Some(&idx) = by_name.get(&c.name) {
                let mut merged = (*out[idx]).clone();
                merge_class_into(&mut merged, c);
                out[idx] = Rc::new(merged);
                continue;
            }
            by_name.insert(c.name.clone(), out.len());
            out.push(Rc::new((**c).clone()));
        }
    }
    out
}

// 💡 merge_class_into は同名クラス再オープン（struct+impl 等）を統合する
pub fn merge_class_into(dst: &mut ClassDecl, src: &ClassDecl) {
    if dst.parents.is_empty() {
        dst.parents = src.parents.clone();
    }
    if dst.type_params.is_empty() {
        dst.type_params = src.type_params.clone();
    }
    let seen_m: HashSet<String> = dst.methods.iter().map(|m| m.name.clone()).collect();
    for m in &src.methods {
        if !seen_m.contains(&m.name) {
            dst.methods.push(m.clone());
        }
    }
    let seen_f: HashSet<String> = dst.fields.iter().map(|f| f.name.clone()).collect();
    for f in &src.fields {
        if !seen_f.contains(&f.name) {
            dst.fields.push(f.clone());
        }
    }
    let seen_s: HashSet<String> = dst.static_fields.iter().map(|f| f.name.clone()).collect();
    for f in &src.static_fields {
        if !seen_s.contains(&f.name) {
            dst.static_fields.push(f.clone());
        }
    }
}

// 💡 LowerCtx は lowering 中のクラス表（静的メンバー解決用）。
// defining は処理中メソッド・初期化子の定義クラス（private 解決用）。
#[derive(Clone, Debug, Default)]
pub struct LowerCtx {
    pub classes: HashMap<String, Rc<ClassDecl>>,
    pub defining: Option<Rc<ClassDecl>>,
}

impl LowerCtx {
    // 💡 クラス表を指定して LowerCtx を作る
    pub fn new(classes: HashMap<String, Rc<ClassDecl>>) -> Self {
        Self {
            classes,
            defining: None,
        }
    }

    // 💡 定義クラス文脈を差し替えた LowerCtx を返す
    pub fn with_defining(&self, defining: &Rc<ClassDecl>) -> Self {
        Self {
            classes: self.classes.clone(),
            defining: Some(defining.clone()),
        }
    }
}

// 💡 class_chain_of は多重継承の線形化（自クラス→各親を左から深さ優先、重複は初出のみ）
// 💡 interp の classChain と同じ順序で、メソッド解決は最初に見つかった定義が勝つ
pub fn class_chain_of(
    c: &Rc<ClassDecl>,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Vec<Rc<ClassDecl>> {
    fn walk(
        x: &Rc<ClassDecl>,
        by_name: &HashMap<String, Rc<ClassDecl>>,
        seen: &mut HashSet<String>,
        out: &mut Vec<Rc<ClassDecl>>,
    ) {
        if seen.contains(&x.name) {
            return;
        }
        seen.insert(x.name.clone());
        out.push(x.clone());
        for name in x.parent_names() {
            if let Some(parent) = by_name.get(&name) {
                walk(parent, by_name, seen, out);
            }
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    walk(c, by_name, &mut seen, &mut out);
    out
}

// 💡 MethodOrigin は平坦化したメソッドとその定義クラス
#[derive(Clone, Debug)]
pub struct MethodOrigin {
    pub fn_: Rc<FnDecl>,
    pub defining: Rc<ClassDecl>,
}

// 💡 effective_methods_origin は線形化順に平坦化したメソッド一覧を定義クラス付きで返す
pub fn effective_methods_origin(
    c: &Rc<ClassDecl>,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Vec<MethodOrigin> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for cls in class_chain_of(c, by_name) {
        for m in &cls.methods {
            if seen.insert(m.name.clone()) {
                out.push(MethodOrigin {
                    fn_: m.clone(),
                    defining: cls.clone(),
                });
            }
        }
    }
    out
}

// 💡 effective_methods は線形化順に平坦化したメソッド一覧を返す（先勝ち＝子・左の親が優先）
pub fn effective_methods(
    c: &Rc<ClassDecl>,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Vec<Rc<FnDecl>> {
    effective_methods_origin(c, by_name)
        .into_iter()
        .map(|mo| mo.fn_)
        .collect()
}

// 💡 FieldOrigin は宣言フィールドとその定義クラス
#[derive(Clone, Debug)]
pub struct FieldOrigin {
    pub field: Rc<InstanceField>,
    pub defining: Rc<ClassDecl>,
}

// 💡 field_init_order_of はフィールド初期化順（親を左から再帰的に先に、次に自クラス）
pub fn field_init_order_of(
    c: &Rc<ClassDecl>,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Vec<FieldOrigin> {
    fn walk(
        x: &Rc<ClassDecl>,
        by_name: &HashMap<String, Rc<ClassDecl>>,
        seen: &mut HashSet<String>,
        out: &mut Vec<FieldOrigin>,
    ) {
        if !seen.insert(x.name.clone()) {
            return;
        }
        for name in x.parent_names() {
            if let Some(parent) = by_name.get(&name) {
                walk(parent, by_name, seen, out);
            }
        }
        for f in &x.fields {
            out.push(FieldOrigin {
                field: f.clone(),
                defining: x.clone(),
            });
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    walk(c, by_name, &mut seen, &mut out);
    out
}

// 💡 private_member_name は private メンバーの生成側名前（定義クラスで修飾）
pub fn private_member_name(defining: &ClassDecl, name: &str) -> String {
    format!("_uni_priv_{}_{}", defining.name, name)
}

// 💡 is_private_field_of は defining が private フィールド name を宣言しているか返す
pub fn is_private_field_of(defining: Option<&Rc<ClassDecl>>, name: &str) -> bool {
    match defining {
        Some(d) => d.fields.iter().any(|f| f.name == name && f.is_private()),
        None => false,
    }
}

// 💡 is_private_method_of は defining が private インスタンスメソッド name を宣言しているか返す
pub fn is_private_method_of(defining: Option<&Rc<ClassDecl>>, name: &str) -> bool {
    match defining {
        Some(d) => d
            .methods
            .iter()
            .any(|m| m.name == name && m.is_private() && !m.static_),
        None => false,
    }
}

// 💡 resolve_static_method は ClassName.method の定義クラスとメソッドを返す
pub fn resolve_static_method(
    cls: &Rc<ClassDecl>,
    name: &str,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Option<(Rc<ClassDecl>, Rc<FnDecl>)> {
    for c in class_chain_of(cls, by_name) {
        for m in &c.methods {
            if m.name == name {
                return Some((c.clone(), m.clone()));
            }
        }
    }
    None
}

// 💡 resolve_static_field は ClassName.field の定義クラスと宣言を返す
pub fn resolve_static_field(
    cls: &Rc<ClassDecl>,
    name: &str,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Option<(Rc<ClassDecl>, Rc<StaticField>)> {
    for c in class_chain_of(cls, by_name) {
        for f in &c.static_fields {
            if f.name == name {
                return Some((c.clone(), f.clone()));
            }
        }
    }
    None
}

// 💡 static_field_var は静的フィールドの lowering 先変数名（定義クラス側で共有）
pub fn static_field_var(defining: &ClassDecl, name: &str) -> String {
    format!("{}_{}", defining.name, name)
}

// 💡 class_needs_flat はネイティブクラス生成で平坦化が必要か返す
pub fn class_needs_flat(c: &ClassDecl) -> bool {
    if c.parent_names().len() > 1 || !c.static_fields.is_empty() || !c.fields.is_empty() {
        return true;
    }
    c.methods.iter().any(|m| m.static_ || m.is_private())
}

// 💡 native_flat_classes は平坦化して生成するクラス集合を返す。
// 平坦化が要るクラスと継承でつながるクラス（祖先・子孫）は全て平坦化する。
pub fn native_flat_classes(prog: &Program) -> HashSet<String> {
    let classes = collect_classes(prog);
    let by_name: HashMap<String, Rc<ClassDecl>> = classes
        .iter()
        .map(|c| (c.name.clone(), c.clone()))
        .collect();
    let mut flat: HashSet<String> = classes
        .iter()
        .filter(|c| class_needs_flat(c))
        .map(|c| c.name.clone())
        .collect();
    loop {
        let mut changed = false;
        for c in &classes {
            if flat.contains(&c.name) {
                for parent in c.parent_names() {
                    if by_name.contains_key(&parent) && flat.insert(parent) {
                        changed = true;
                    }
                }
            } else if c.parent_names().iter().any(|p| flat.contains(p)) {
                flat.insert(c.name.clone());
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    flat
}

// 💡 lower_classes はクラスをコンストラクタ関数＋メソッド関数へ変換する
// 💡 インスタンスは {"__class": "Point", ...} という辞書で表す
pub fn lower_classes(prog: &Program) -> Program {
    let classes = collect_classes(prog);
    if classes.is_empty() {
        return Program {
            stmts: lower_stmts(&prog.stmts),
        };
    }
    let mut out = Program::default();
    let mut by_name: HashMap<String, Rc<ClassDecl>> = HashMap::new();
    for c in &classes {
        by_name.insert(c.name.clone(), c.clone());
    }
    let classes = rewrite_super_classes(&classes, &by_name);
    let mut by_name: HashMap<String, Rc<ClassDecl>> = HashMap::new();
    for c in &classes {
        by_name.insert(c.name.clone(), c.clone());
    }
    // 💡 継承はメソッド平坦化で lowering する（多重継承も線形化順にミックスイン）
    let ctx = LowerCtx::new(by_name);
    for c in &classes {
        let methods = effective_methods_origin(c, &ctx.classes);
        let mut init: Option<MethodOrigin> = None;
        for mo in &methods {
            if mo.fn_.name == "init" && !mo.fn_.static_ {
                init = Some(mo.clone());
            }
        }
        let mut params: Vec<String> = Vec::new();
        let mut param_types: Vec<String> = Vec::new();
        let mut body: Vec<Node> = vec![Node::Let {
            name: "_this".to_string(),
            val: Box::new(Node::Dict {
                keys: vec!["__class".to_string()],
                vals: vec![Node::Str(c.name.clone())],
            }),
            type_: String::new(),
            global: false,
        }];
        // 💡 宣言フィールドは継承チェーン全体分を init 本体より前に初期化する
        for fo in field_init_order_of(c, &ctx.classes) {
            let key = if fo.field.is_private() {
                private_member_name(&fo.defining, &fo.field.name)
            } else {
                fo.field.name.clone()
            };
            let val = match &fo.field.val {
                Some(v) => lower_expr_ctx(v, &ctx.with_defining(&fo.defining)),
                None => Node::Null,
            };
            body.push(Node::Assign {
                target: Box::new(Node::Index {
                    obj: Box::new(Node::Ident("_this".to_string())),
                    idx: Box::new(Node::Str(key)),
                }),
                val: Box::new(val),
            });
        }
        if let Some(init) = &init {
            params = init.fn_.params.clone();
            param_types = init.fn_.param_types.clone();
            body.extend(lower_stmts_ctx(
                &init.fn_.body,
                &ctx.with_defining(&init.defining),
            ));
        }
        body.push(Node::Return {
            val: Some(Box::new(Node::Ident("_this".to_string()))),
        });
        let mut ctor_return = c.name.clone();
        if !c.type_params.is_empty() {
            ctor_return += &format!("<{}>", c.type_params.join(","));
        }
        out.stmts.push(Node::Fn(Rc::new(FnDecl {
            name: c.name.clone(),
            params,
            body,
            type_params: c.type_params.clone(),
            param_types,
            return_type: ctor_return,
            ..Default::default()
        })));
        for mo in &methods {
            let m = &mo.fn_;
            if m.name == "init" {
                continue;
            }
            let mut method_params = vec!["_this".to_string()];
            method_params.extend(m.params.iter().cloned());
            let mut method_param_types: Vec<String> = Vec::with_capacity(m.params.len() + 1);
            let mut this_type = c.name.clone();
            if !c.type_params.is_empty() {
                this_type += &format!("<{}>", c.type_params.join(","));
            }
            method_param_types.push(this_type);
            for i in 0..m.params.len() {
                if i < m.param_types.len() {
                    method_param_types.push(m.param_types[i].clone());
                } else {
                    method_param_types.push(String::new());
                }
            }
            let mut method_type_params = c.type_params.clone();
            for tp in &m.type_params {
                if !method_type_params.contains(tp) {
                    method_type_params.push(tp.clone());
                }
            }
            out.stmts.push(Node::Fn(Rc::new(FnDecl {
                name: format!("{}_{}", c.name, m.name),
                params: method_params,
                body: lower_stmts_ctx(&m.body, &ctx.with_defining(&mo.defining)),
                async_: m.async_,
                type_params: method_type_params,
                static_: m.static_,
                visibility: m.visibility.clone(),
                param_types: method_param_types,
                return_type: m.return_type.clone(),
                defining_class: m.defining_class.clone(),
            })));
        }
    }
    for stmt in &prog.stmts {
        if let Node::Class(c) = stmt {
            // 💡 静的フィールド初期化はクラス定義の位置で let として残す（実行順を保つ）
            for f in &c.static_fields {
                // 💡 初期値が無い宣言は Go 版の nil に相当するため Null として出す
                let val = match &f.val {
                    Some(v) => {
                        let sctx = match ctx.classes.get(&c.name) {
                            Some(def) => ctx.with_defining(def),
                            None => ctx.clone(),
                        };
                        lower_expr_ctx(v, &sctx)
                    }
                    None => Node::Null,
                };
                out.stmts.push(Node::Let {
                    name: static_field_var(c, &f.name),
                    val: Box::new(val),
                    type_: f.type_.clone(),
                    global: true,
                });
            }
            continue;
        }
        out.stmts.push(lower_stmt_ctx(stmt, &ctx));
    }
    out
}

// 💡 lower_stmts はクラス表なしで文一覧を lowering する
pub fn lower_stmts(stmts: &[Node]) -> Vec<Node> {
    lower_stmts_ctx(stmts, &LowerCtx::default())
}

// 💡 lower_stmts_ctx はクラス表を使って文一覧を lowering する
pub fn lower_stmts_ctx(stmts: &[Node], ctx: &LowerCtx) -> Vec<Node> {
    stmts.iter().map(|s| lower_stmt_ctx(s, ctx)).collect()
}

// 💡 lower_stmt はクラス表なしで文を lowering する
pub fn lower_stmt(s: &Node) -> Node {
    lower_stmt_ctx(s, &LowerCtx::default())
}

// 💡 lower_stmt_ctx はクラス表を使って文を lowering する
pub fn lower_stmt_ctx(s: &Node, ctx: &LowerCtx) -> Node {
    match s {
        Node::Let {
            name,
            val,
            type_,
            global,
        } => Node::Let {
            name: name.clone(),
            val: Box::new(lower_expr_ctx(val, ctx)),
            type_: type_.clone(),
            global: *global,
        },
        Node::Assign { target, val } => {
            // 💡 ClassName.field = ... は定義クラスの静的変数への代入にする
            if let Node::Member { obj, name } = &**target {
                if let Some(cls) = ctx_class_ref(obj, ctx) {
                    if let Some((defining, _)) = resolve_static_field(&cls, name, &ctx.classes) {
                        return Node::Assign {
                            target: Box::new(Node::Ident(static_field_var(&defining, name))),
                            val: Box::new(lower_expr_ctx(val, ctx)),
                        };
                    }
                }
            }
            Node::Assign {
                target: Box::new(lower_expr_ctx(target, ctx)),
                val: Box::new(lower_expr_ctx(val, ctx)),
            }
        }
        Node::ExprStmt { val } => Node::ExprStmt {
            val: Box::new(lower_expr_ctx(val, ctx)),
        },
        Node::If { cond, then, else_ } => Node::If {
            cond: Box::new(lower_expr_ctx(cond, ctx)),
            then: lower_stmts_ctx(then, ctx),
            else_: lower_stmts_ctx(else_, ctx),
        },
        Node::While { cond, body } => Node::While {
            cond: Box::new(lower_expr_ctx(cond, ctx)),
            body: lower_stmts_ctx(body, ctx),
        },
        Node::For { var, iter, body } => Node::For {
            var: var.clone(),
            iter: Box::new(lower_expr_ctx(iter, ctx)),
            body: lower_stmts_ctx(body, ctx),
        },
        Node::Fn(n) => Node::Fn(Rc::new(FnDecl {
            name: n.name.clone(),
            params: n.params.clone(),
            body: lower_stmts_ctx(
                &n.body,
                &if !n.defining_class.is_empty() {
                    match ctx.classes.get(&n.defining_class) {
                        Some(c) => ctx.with_defining(c),
                        None => ctx.clone(),
                    }
                } else {
                    ctx.clone()
                },
            ),
            async_: n.async_,
            type_params: n.type_params.clone(),
            static_: n.static_,
            visibility: n.visibility.clone(),
            param_types: n.param_types.clone(),
            return_type: n.return_type.clone(),
            defining_class: n.defining_class.clone(),
        })),
        Node::Return { val } => Node::Return {
            val: val.as_ref().map(|v| Box::new(lower_expr_ctx(v, ctx))),
        },
        Node::Throw(val) => Node::Throw(Box::new(lower_expr_ctx(val, ctx))),
        Node::Try {
            body,
            catch_var,
            catch,
            finally,
            has_catch,
        } => Node::Try {
            body: lower_stmts_ctx(body, ctx),
            catch_var: catch_var.clone(),
            catch: lower_stmts_ctx(catch, ctx),
            finally: lower_stmts_ctx(finally, ctx),
            has_catch: *has_catch,
        },
        Node::Class(_) => s.clone(),
        _ => s.clone(),
    }
}

// 💡 ctx_class_ref は式がクラス名参照ならそのクラスを返す（同名変数の上書きは判別しない）
pub fn ctx_class_ref(n: &Node, ctx: &LowerCtx) -> Option<Rc<ClassDecl>> {
    if let Node::Ident(name) = n {
        return ctx.classes.get(name).cloned();
    }
    None
}

// 💡 lower_expr はクラス表なしで式を lowering する
pub fn lower_expr(n: &Node) -> Node {
    lower_expr_ctx(n, &LowerCtx::default())
}

// 💡 lower_expr_ctx はクラス表を使って式を lowering する
pub fn lower_expr_ctx(n: &Node, ctx: &LowerCtx) -> Node {
    match n {
        Node::Ident(name) => {
            if name == "this" {
                Node::Ident("_this".to_string())
            } else {
                n.clone()
            }
        }
        Node::Member { obj, name } => {
            // 💡 ClassName.field は定義クラスの静的変数参照にする
            if let Some(cls) = ctx_class_ref(obj, ctx) {
                if let Some((defining, _)) = resolve_static_field(&cls, name, &ctx.classes) {
                    return Node::Ident(static_field_var(&defining, name));
                }
            }
            // 💡 定義クラスのメソッド内からの private フィールド参照は修飾キーへ
            if is_private_field_of(ctx.defining.as_ref(), name) {
                let defining = ctx.defining.as_ref().unwrap();
                return Node::Index {
                    obj: Box::new(lower_expr_ctx(obj, ctx)),
                    idx: Box::new(Node::Str(private_member_name(defining, name))),
                };
            }
            Node::Index {
                obj: Box::new(lower_expr_ctx(obj, ctx)),
                idx: Box::new(Node::Str(name.clone())),
            }
        }
        Node::MethodCall {
            obj,
            name,
            args,
            type_args,
        } => {
            // 💡 ClassName.method() は定義クラスの静的関数呼び出し（_this=null）にする
            // 💡 インスタンスメソッドをクラス経由で呼ぶ形は typecheck / interp が明示エラーにする
            if let Some(cls) = ctx_class_ref(obj, ctx) {
                if let Some((defining, m)) = resolve_static_method(&cls, name, &ctx.classes) {
                    if m.static_ {
                        let mut call_args = vec![Node::Null];
                        call_args.extend(args.iter().map(|a| lower_expr_ctx(a, ctx)));
                        return Node::Call {
                            name: format!("{}_{}", defining.name, name),
                            args: call_args,
                            type_args: type_args.clone(),
                        };
                    }
                }
            }
            // 💡 定義クラスのメソッド内からの private 呼び出しは定義クラス関数へ直接つなぐ
            if is_private_method_of(ctx.defining.as_ref(), name) {
                let defining = ctx.defining.as_ref().unwrap();
                let mut call_args = vec![lower_expr_ctx(obj, ctx)];
                call_args.extend(args.iter().map(|a| lower_expr_ctx(a, ctx)));
                return Node::Call {
                    name: format!("{}_{}", defining.name, name),
                    args: call_args,
                    type_args: type_args.clone(),
                };
            }
            let mut call_args = vec![lower_expr_ctx(obj, ctx), Node::Str(name.clone())];
            call_args.extend(args.iter().map(|a| lower_expr_ctx(a, ctx)));
            Node::Call {
                name: "__callMethod".to_string(),
                args: call_args,
                type_args: Vec::new(),
            }
        }
        Node::List(elems) => Node::List(elems.iter().map(|e| lower_expr_ctx(e, ctx)).collect()),
        Node::Dict { keys, vals } => Node::Dict {
            keys: keys.clone(),
            vals: vals.iter().map(|v| lower_expr_ctx(v, ctx)).collect(),
        },
        Node::Index { obj, idx } => Node::Index {
            obj: Box::new(lower_expr_ctx(obj, ctx)),
            idx: Box::new(lower_expr_ctx(idx, ctx)),
        },
        Node::Call {
            name,
            args,
            type_args,
        } => Node::Call {
            name: name.clone(),
            args: args.iter().map(|a| lower_expr_ctx(a, ctx)).collect(),
            type_args: type_args.clone(),
        },
        Node::Binary { op, l, r } => Node::Binary {
            op: op.clone(),
            l: Box::new(lower_expr_ctx(l, ctx)),
            r: Box::new(lower_expr_ctx(r, ctx)),
        },
        Node::Unary { op, v } => Node::Unary {
            op: op.clone(),
            v: Box::new(lower_expr_ctx(v, ctx)),
        },
        Node::Await(val) => Node::Await(Box::new(lower_expr_ctx(val, ctx))),
        _ => n.clone(),
    }
}

// 💡 check_try_body は try 本体内の return/break/continue を検出する
// 💡 Go/Rust/C 生成では意味が変わるため明示エラーにする
pub fn check_try_body(prog: &Program, target: &str) -> Result<(), String> {
    fn walk_stmts(stmts: &[Node], in_try: bool, target: &str) -> Result<(), String> {
        for s in stmts {
            match s {
                Node::Try {
                    body,
                    catch,
                    finally,
                    ..
                } => {
                    walk_stmts(body, true, target)?;
                    walk_stmts(catch, in_try, target)?;
                    walk_stmts(finally, in_try, target)?;
                }
                Node::If { then, else_, .. } => {
                    walk_stmts(then, in_try, target)?;
                    walk_stmts(else_, in_try, target)?;
                }
                Node::While { body, .. } => walk_stmts(body, in_try, target)?,
                Node::For { body, .. } => walk_stmts(body, in_try, target)?,
                Node::Fn(n) => walk_stmts(&n.body, false, target)?,
                Node::Class(c) => {
                    for m in &c.methods {
                        walk_stmts(&m.body, false, target)?;
                    }
                }
                Node::Return { .. } | Node::Break | Node::Continue => {
                    if in_try {
                        return Err(format!(
                            "{}変換では try 本体内の return/break/continue は未対応です",
                            target
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    walk_stmts(&prog.stmts, false, target)
}

// 💡 class_fields は this.x 代入からフィールド名を集める（静的メソッドは除く）
pub fn class_fields(c: &ClassDecl) -> Vec<String> {
    fn walk(stmts: &[Node], seen: &mut HashSet<String>, fields: &mut Vec<String>) {
        for s in stmts {
            match s {
                Node::Assign { target, .. } => {
                    if let Node::Member { obj, name } = &**target {
                        if let Node::Ident(id) = &**obj {
                            if id == "this" && seen.insert(name.clone()) {
                                fields.push(name.clone());
                            }
                        }
                    }
                }
                Node::If { then, else_, .. } => {
                    walk(then, seen, fields);
                    walk(else_, seen, fields);
                }
                Node::While { body, .. } => walk(body, seen, fields),
                Node::For { body, .. } => walk(body, seen, fields),
                Node::Try {
                    body,
                    catch,
                    finally,
                    ..
                } => {
                    walk(body, seen, fields);
                    walk(catch, seen, fields);
                    walk(finally, seen, fields);
                }
                _ => {}
            }
        }
    }
    let mut fields = Vec::new();
    let mut seen = HashSet::new();
    for m in &c.methods {
        if m.static_ {
            continue;
        }
        walk(&m.body, &mut seen, &mut fields);
    }
    fields
}

// 💡 ends_with_return は末尾が return かを返す（到達不能コード回避）
pub fn ends_with_return(stmts: &[Node]) -> bool {
    matches!(stmts.last(), Some(Node::Return { .. }))
}

// 💡 rewrite_super_classes はクラス定義内の super 呼び出しを親クラスへの直接呼び出しへ書き換える
// 💡 super.init は親 init 本体の展開、super.m() は Parent_m(_this, ...) になる
pub fn rewrite_super_classes(
    classes: &[Rc<ClassDecl>],
    _by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Vec<Rc<ClassDecl>> {
    // 💡 元ASTを壊さないようコピーして書き換える（複数ターゲット生成のため）
    let mut out: Vec<Rc<ClassDecl>> = Vec::with_capacity(classes.len());
    let mut copied: HashMap<String, Rc<ClassDecl>> = HashMap::new();
    for c in classes {
        let cp = Rc::new(ClassDecl {
            name: c.name.clone(),
            methods: c.methods.iter().map(|m| Rc::new((**m).clone())).collect(),
            parent: c.parent.clone(),
            type_params: c.type_params.clone(),
            parents: c.parents.clone(),
            parent_type_args: c.parent_type_args.clone(),
            static_fields: c.static_fields.clone(),
            fields: c.fields.clone(),
        });
        copied.insert(c.name.clone(), cp.clone());
        out.push(cp);
    }
    for i in 0..out.len() {
        if out[i].parent_names().is_empty() {
            continue;
        }
        for j in 0..out[i].methods.len() {
            let old = out[i].clone();
            let new_body = rewrite_super_stmts(&old.methods[j].body, &old, &copied);
            let mut new_class = (*old).clone();
            let mut new_method = (*old.methods[j]).clone();
            new_method.body = new_body;
            new_class.methods[j] = Rc::new(new_method);
            let new_rc = Rc::new(new_class);
            out[i] = new_rc.clone();
            // 💡 同名クラスが重複する場合は Go 版の map と同じく最後の定義だけが参照先になる
            if let Some(current) = copied.get(&old.name) {
                if Rc::ptr_eq(current, &old) {
                    copied.insert(old.name.clone(), new_rc);
                }
            }
        }
    }
    out
}

// 💡 rewrite_super_stmts は文一覧中の super.init 文を親 init 展開に置き換える
pub fn rewrite_super_stmts(
    stmts: &[Node],
    c: &Rc<ClassDecl>,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Vec<Node> {
    let mut out = Vec::new();
    for s in stmts {
        // 💡 super.init(...) 文は親 init 展開に置き換える
        if let Node::ExprStmt { val } = s {
            if let Node::MethodCall {
                obj, name, args, ..
            } = &**val
            {
                if is_super(obj) && name == "init" {
                    out.extend(expand_parent_init(c, args, by_name));
                    continue;
                }
            }
        }
        out.push(rewrite_super_stmt(s, c, by_name));
    }
    out
}

// 💡 is_super は式が super 識別子かどうかを返す
pub fn is_super(n: &Node) -> bool {
    matches!(n, Node::Ident(name) if name == "super")
}

// 💡 expand_parent_init は第一親の init を展開する（多重継承の他親 init は自動実行しない）
pub fn expand_parent_init(
    c: &Rc<ClassDecl>,
    args: &[Node],
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Vec<Node> {
    let names = c.parent_names();
    if names.is_empty() {
        return Vec::new();
    }
    let mut p = match by_name.get(&names[0]) {
        Some(parent) => parent.clone(),
        None => return Vec::new(),
    };
    // 💡 init を定義する祖先を探す
    loop {
        for m in &p.methods {
            if m.name == "init" {
                let mut out = Vec::new();
                for (i, param) in m.params.iter().enumerate() {
                    if i < args.len() {
                        // 💡 同名の識別子をそのまま渡す場合は再宣言しない
                        if let Node::Ident(id) = &args[i] {
                            if id == param {
                                continue;
                            }
                        }
                        out.push(Node::Let {
                            name: param.clone(),
                            val: Box::new(rewrite_super_expr(&args[i], c, by_name)),
                            type_: String::new(),
                            global: false,
                        });
                    }
                }
                // 💡 親 init 内の super.init は親の文脈で展開済みのはずだが念のため再帰する
                out.extend(rewrite_super_stmts(&m.body, &p, by_name));
                return out;
            }
        }
        let p_names = p.parent_names();
        if p_names.is_empty() {
            return Vec::new();
        }
        match by_name.get(&p_names[0]) {
            Some(next) => p = next.clone(),
            None => return Vec::new(),
        }
    }
}

// 💡 rewrite_super_stmt は文中の super 呼び出しを書き換える
pub fn rewrite_super_stmt(
    s: &Node,
    c: &Rc<ClassDecl>,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Node {
    match s {
        Node::Let {
            name, val, type_, ..
        } => Node::Let {
            name: name.clone(),
            val: Box::new(rewrite_super_expr(val, c, by_name)),
            type_: type_.clone(),
            // 💡 Go 版と同じく global の印はここでは引き継がない
            global: false,
        },
        Node::Assign { target, val } => Node::Assign {
            target: Box::new(rewrite_super_expr(target, c, by_name)),
            val: Box::new(rewrite_super_expr(val, c, by_name)),
        },
        Node::ExprStmt { val } => Node::ExprStmt {
            val: Box::new(rewrite_super_expr(val, c, by_name)),
        },
        Node::If { cond, then, else_ } => Node::If {
            cond: Box::new(rewrite_super_expr(cond, c, by_name)),
            then: rewrite_super_stmts(then, c, by_name),
            else_: rewrite_super_stmts(else_, c, by_name),
        },
        Node::While { cond, body } => Node::While {
            cond: Box::new(rewrite_super_expr(cond, c, by_name)),
            body: rewrite_super_stmts(body, c, by_name),
        },
        Node::For { var, iter, body } => Node::For {
            var: var.clone(),
            iter: Box::new(rewrite_super_expr(iter, c, by_name)),
            body: rewrite_super_stmts(body, c, by_name),
        },
        Node::Return { val } => Node::Return {
            val: val
                .as_ref()
                .map(|v| Box::new(rewrite_super_expr(v, c, by_name))),
        },
        Node::Throw(val) => Node::Throw(Box::new(rewrite_super_expr(val, c, by_name))),
        Node::Try {
            body,
            catch_var,
            catch,
            finally,
            has_catch,
        } => Node::Try {
            body: rewrite_super_stmts(body, c, by_name),
            catch_var: catch_var.clone(),
            catch: rewrite_super_stmts(catch, c, by_name),
            finally: rewrite_super_stmts(finally, c, by_name),
            has_catch: *has_catch,
        },
        _ => s.clone(),
    }
}

// 💡 rewrite_super_expr は式中の super.m() を Parent_m(this, ...) へ書き換える
pub fn rewrite_super_expr(
    n: &Node,
    c: &Rc<ClassDecl>,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Node {
    match n {
        Node::MethodCall {
            obj,
            name,
            args,
            type_args,
        } => {
            let rewritten_args: Vec<Node> = args
                .iter()
                .map(|a| rewrite_super_expr(a, c, by_name))
                .collect();
            if is_super(obj) {
                let parent_name = c.parent_names().into_iter().next().unwrap_or_default();
                let mut call_args = vec![Node::Ident("this".to_string())];
                call_args.extend(rewritten_args);
                return Node::Call {
                    name: format!("{}_{}", parent_name, name),
                    args: call_args,
                    type_args: type_args.clone(),
                };
            }
            Node::MethodCall {
                obj: Box::new(rewrite_super_expr(obj, c, by_name)),
                name: name.clone(),
                args: rewritten_args,
                type_args: type_args.clone(),
            }
        }
        Node::Member { obj, name } => Node::Member {
            obj: Box::new(rewrite_super_expr(obj, c, by_name)),
            name: name.clone(),
        },
        Node::Index { obj, idx } => Node::Index {
            obj: Box::new(rewrite_super_expr(obj, c, by_name)),
            idx: Box::new(rewrite_super_expr(idx, c, by_name)),
        },
        Node::Call {
            name,
            args,
            type_args,
        } => Node::Call {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| rewrite_super_expr(a, c, by_name))
                .collect(),
            type_args: type_args.clone(),
        },
        Node::Binary { op, l, r } => Node::Binary {
            op: op.clone(),
            l: Box::new(rewrite_super_expr(l, c, by_name)),
            r: Box::new(rewrite_super_expr(r, c, by_name)),
        },
        Node::Unary { op, v } => Node::Unary {
            op: op.clone(),
            v: Box::new(rewrite_super_expr(v, c, by_name)),
        },
        Node::Await(val) => Node::Await(Box::new(rewrite_super_expr(val, c, by_name))),
        Node::List(elems) => Node::List(
            elems
                .iter()
                .map(|e| rewrite_super_expr(e, c, by_name))
                .collect(),
        ),
        Node::Dict { keys, vals } => Node::Dict {
            keys: keys.clone(),
            vals: vals
                .iter()
                .map(|v| rewrite_super_expr(v, c, by_name))
                .collect(),
        },
        _ => n.clone(),
    }
}

// 💡 has_async はプログラムに async/await があるか返す
pub fn has_async(prog: &Program) -> bool {
    fn walk_expr(n: &Node) -> bool {
        match n {
            Node::Await(val) => {
                let _ = walk_expr(val);
                true
            }
            Node::Lambda { body, async_, .. } => *async_ || walk_stmts(body),
            Node::CallExpr { fn_, args } => {
                walk_expr(fn_) || args.iter().any(walk_expr)
            }
            Node::Binary { l, r, .. } => walk_expr(l) || walk_expr(r),
            Node::Unary { v, .. } => walk_expr(v),
            Node::Index { obj, idx } => walk_expr(obj) || walk_expr(idx),
            Node::Member { obj, .. } => walk_expr(obj),
            Node::MethodCall { obj, args, .. } => walk_expr(obj) || args.iter().any(walk_expr),
            Node::Call { args, .. } => args.iter().any(walk_expr),
            Node::List(elems) => elems.iter().any(walk_expr),
            Node::Dict { vals, .. } => vals.iter().any(walk_expr),
            _ => false,
        }
    }
    fn walk_stmts(stmts: &[Node]) -> bool {
        stmts.iter().any(|s| match s {
            Node::Fn(n) => n.async_ || walk_stmts(&n.body),
            Node::Class(c) => {
                c.methods.iter().any(|m| m.async_ || walk_stmts(&m.body))
                    || c.fields
                        .iter()
                        .any(|f| f.val.as_ref().map(|v| walk_expr(v)).unwrap_or(false))
                    || c.static_fields
                        .iter()
                        .any(|f| f.val.as_ref().map(|v| walk_expr(v)).unwrap_or(false))
            }
            Node::Let { val, .. } => walk_expr(val),
            Node::Assign { target, val } => walk_expr(target) || walk_expr(val),
            Node::ExprStmt { val } => walk_expr(val),
            Node::If { cond, then, else_ } => {
                walk_expr(cond) || walk_stmts(then) || walk_stmts(else_)
            }
            Node::While { cond, body } => walk_expr(cond) || walk_stmts(body),
            Node::For { iter, body, .. } => walk_expr(iter) || walk_stmts(body),
            Node::Return { val } => val.as_ref().map(|v| walk_expr(v)).unwrap_or(false),
            Node::Throw(val) => walk_expr(val),
            Node::Try {
                body,
                catch,
                finally,
                ..
            } => walk_stmts(body) || walk_stmts(catch) || walk_stmts(finally),
            _ => false,
        })
    }
    walk_stmts(&prog.stmts)
}

// 💡 ends_with_exit は末尾が return/throw（または両分岐とも）で終わるか返す
// 💡 async 本体の末尾に到達不能な戻り値を足さないために使う
pub fn ends_with_exit(stmts: &[Node]) -> bool {
    match stmts.last() {
        Some(Node::Return { .. })
        | Some(Node::Throw(_))
        | Some(Node::Break)
        | Some(Node::Continue) => true,
        Some(Node::If { then, else_, .. }) => {
            !else_.is_empty() && ends_with_exit(then) && ends_with_exit(else_)
        }
        _ => false,
    }
}

// 💡 async_impl_name は async 関数の本体（遅延実行される実体）の名前を返す
// 💡 async 呼び出しはタスクを返すだけにし、本体は await 時まで実行しない
pub fn async_impl_name(name: &str) -> String {
    format!("{}__uni_impl", name)
}

// 💡 check_async_init は async な init を明示エラーにする
// 💡 コンストラクタはインスタンスを返すためタスク遅延実行の意味論と統一できない
pub fn check_async_init(prog: &Program, target: &str) -> Result<(), String> {
    for s in &prog.stmts {
        if let Node::Class(c) = s {
            for m in &c.methods {
                if m.async_ && m.name == "init" {
                    return Err(format!("{}変換では async な init は未対応です", target));
                }
            }
        }
    }
    Ok(())
}

// 💡 effective_classes は継承を平坦化したクラス一覧を返す（ディスパッチ生成用）
// 💡 多重継承・静的メソッドも線形化順に含む（静的メソッドも _this 付き関数のため表に載せてよい）
pub fn effective_classes(prog: &Program) -> Vec<Rc<ClassDecl>> {
    let classes = collect_classes(prog);
    let mut by_name: HashMap<String, Rc<ClassDecl>> = HashMap::new();
    for c in &classes {
        by_name.insert(c.name.clone(), c.clone());
    }
    let classes = rewrite_super_classes(&classes, &by_name);
    let mut by_name: HashMap<String, Rc<ClassDecl>> = HashMap::new();
    for c in &classes {
        by_name.insert(c.name.clone(), c.clone());
    }
    classes
        .iter()
        .map(|c| {
            let mut flat = (**c).clone();
            // 💡 ディスパッチ表には private メソッドを載せない
            flat.methods = effective_methods(c, &by_name)
                .into_iter()
                .filter(|m| !m.is_private())
                .collect();
            Rc::new(flat)
        })
        .collect()
}

// 💡 collect_refs はノード内の識別子参照名を集める
pub fn collect_refs(n: &Node, refs: &mut HashSet<String>) {
    match n {
        Node::Ident(name) => {
            refs.insert(name.clone());
        }
        Node::Let { val, .. } => collect_refs(val, refs),
        Node::Assign { target, val } => {
            collect_refs(target, refs);
            collect_refs(val, refs);
        }
        Node::ExprStmt { val } => collect_refs(val, refs),
        Node::If { cond, then, else_ } => {
            collect_refs(cond, refs);
            for s in then.iter().chain(else_.iter()) {
                collect_refs(s, refs);
            }
        }
        Node::While { cond, body } => {
            collect_refs(cond, refs);
            for s in body {
                collect_refs(s, refs);
            }
        }
        Node::For { iter, body, .. } => {
            collect_refs(iter, refs);
            for s in body {
                collect_refs(s, refs);
            }
        }
        Node::Fn(f) => {
            for s in &f.body {
                collect_refs(s, refs);
            }
        }
        Node::Class(c) => {
            for f in &c.fields {
                if let Some(v) = &f.val {
                    collect_refs(v, refs);
                }
            }
            for m in &c.methods {
                for s in &m.body {
                    collect_refs(s, refs);
                }
            }
        }
        Node::Return { val } => {
            if let Some(v) = val {
                collect_refs(v, refs);
            }
        }
        Node::Throw(v) => collect_refs(v, refs),
        Node::Try {
            body,
            catch,
            finally,
            ..
        } => {
            for s in body.iter().chain(catch.iter()).chain(finally.iter()) {
                collect_refs(s, refs);
            }
        }
        Node::List(elems) => {
            for e in elems {
                collect_refs(e, refs);
            }
        }
        Node::Dict { vals, .. } => {
            for v in vals {
                collect_refs(v, refs);
            }
        }
        Node::Index { obj, idx } => {
            collect_refs(obj, refs);
            collect_refs(idx, refs);
        }
        Node::Call { args, .. } => {
            for a in args {
                collect_refs(a, refs);
            }
        }
        Node::Binary { l, r, .. } => {
            collect_refs(l, refs);
            collect_refs(r, refs);
        }
        Node::Member { obj, .. } => collect_refs(obj, refs),
        Node::MethodCall { obj, args, .. } => {
            collect_refs(obj, refs);
            for a in args {
                collect_refs(a, refs);
            }
        }
        Node::Await(v) => collect_refs(v, refs),
        Node::Unary { v, .. } => collect_refs(v, refs),
        _ => {}
    }
}

// 💡 captured_top_vars は関数・メソッド・フィールド初期化子から参照される
// トップレベル let 変数名を定義順に返す（PHP の global 宣言用）
pub fn captured_top_vars(prog: &Program) -> Vec<String> {
    let mut refs = HashSet::new();
    for s in &prog.stmts {
        if matches!(s, Node::Fn(_) | Node::Class(_)) {
            collect_refs(s, &mut refs);
        }
    }
    let mut out = Vec::new();
    for s in &prog.stmts {
        if let Node::Let { name, .. } = s {
            if refs.contains(name) {
                out.push(name.clone());
            }
        }
    }
    out
}

// 💡 mark_captured_globals は関数等から参照されるトップレベル変数を
// Global にする（Go版 markCapturedGlobals と同範囲）。Ruby は $name 化する。
pub fn mark_captured_globals(prog: &mut Program, target: &str) {
    match target {
        "go" | "rust" | "java" | "csharp" | "kotlin" | "swift" | "c" | "cpp" => {}
        "ruby" => {
            rename_ruby_globals(prog);
            return;
        }
        _ => return,
    }
    let captured: HashSet<String> = captured_top_vars(prog).into_iter().collect();
    for s in prog.stmts.iter_mut() {
        if let Node::Let { name, global, .. } = s {
            if captured.contains(name) {
                *global = true;
            }
        }
    }
}

// 💡 bound_names は関数内で束縛される名前（引数・let・for・catch）
pub fn bound_names(params: &[String], body: &[Node]) -> HashSet<String> {
    let mut bound: HashSet<String> = params.iter().cloned().collect();
    fn walk(n: &Node, bound: &mut HashSet<String>) {
        match n {
            Node::Let { name, val, .. } => {
                bound.insert(name.clone());
                walk(val, bound);
            }
            Node::Assign { target, val } => {
                walk(target, bound);
                walk(val, bound);
            }
            Node::ExprStmt { val } => walk(val, bound),
            Node::If { cond, then, else_ } => {
                walk(cond, bound);
                for s in then.iter().chain(else_.iter()) {
                    walk(s, bound);
                }
            }
            Node::While { cond, body } => {
                walk(cond, bound);
                for s in body {
                    walk(s, bound);
                }
            }
            Node::For { var, iter, body } => {
                bound.insert(var.clone());
                walk(iter, bound);
                for s in body {
                    walk(s, bound);
                }
            }
            Node::Return { val } => {
                if let Some(v) = val {
                    walk(v, bound);
                }
            }
            Node::Throw(v) => walk(v, bound),
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                ..
            } => {
                if !catch_var.is_empty() {
                    bound.insert(catch_var.clone());
                }
                for s in body.iter().chain(catch.iter()).chain(finally.iter()) {
                    walk(s, bound);
                }
            }
            Node::List(elems) => {
                for e in elems {
                    walk(e, bound);
                }
            }
            Node::Dict { vals, .. } => {
                for v in vals {
                    walk(v, bound);
                }
            }
            Node::Index { obj, idx } => {
                walk(obj, bound);
                walk(idx, bound);
            }
            Node::Call { args, .. } => {
                for a in args {
                    walk(a, bound);
                }
            }
            Node::Binary { l, r, .. } => {
                walk(l, bound);
                walk(r, bound);
            }
            Node::Member { obj, .. } => walk(obj, bound),
            Node::MethodCall { obj, args, .. } => {
                walk(obj, bound);
                for a in args {
                    walk(a, bound);
                }
            }
            Node::Await(v) => walk(v, bound),
            Node::Unary { v, .. } => walk(v, bound),
            _ => {}
        }
    }
    for s in body {
        walk(s, &mut bound);
    }
    bound
}

// 💡 rename_ruby_globals は Ruby で def の外のトップレベル変数を参照できるよう
// 捕捉変数を $name（グローバル変数）へ改名する
fn rename_ruby_globals(prog: &mut Program) {
    let captured: HashSet<String> = captured_top_vars(prog).into_iter().collect();
    if captured.is_empty() {
        return;
    }
    fn rename(n: &mut Node, captured: &HashSet<String>, bound: &HashSet<String>) {
        match n {
            Node::Ident(name) => {
                if captured.contains(name) && !bound.contains(name) {
                    *name = format!("${}", name);
                }
            }
            Node::Let { name, val, .. } => {
                rename(val, captured, bound);
                if captured.contains(name) && !bound.contains(name) {
                    *name = format!("${}", name);
                }
            }
            Node::Assign { target, val } => {
                rename(target, captured, bound);
                rename(val, captured, bound);
            }
            Node::ExprStmt { val } => rename(val, captured, bound),
            Node::If { cond, then, else_ } => {
                rename(cond, captured, bound);
                for s in then.iter_mut().chain(else_.iter_mut()) {
                    rename(s, captured, bound);
                }
            }
            Node::While { cond, body } => {
                rename(cond, captured, bound);
                for s in body {
                    rename(s, captured, bound);
                }
            }
            Node::For { iter, body, .. } => {
                rename(iter, captured, bound);
                for s in body {
                    rename(s, captured, bound);
                }
            }
            Node::Fn(f) => {
                let f = Rc::make_mut(f);
                let mut inner = bound_names(&f.params, &f.body);
                inner.extend(bound.iter().cloned());
                for s in f.body.iter_mut() {
                    rename(s, captured, &inner);
                }
            }
            Node::Class(c) => {
                let c = Rc::make_mut(c);
                for f in c.fields.iter_mut() {
                    let f = Rc::make_mut(f);
                    if let Some(v) = &mut f.val {
                        rename(v, captured, &HashSet::new());
                    }
                }
                for f in c.static_fields.iter_mut() {
                    let f = Rc::make_mut(f);
                    if let Some(v) = &mut f.val {
                        rename(v, captured, &HashSet::new());
                    }
                }
                for m in c.methods.iter_mut() {
                    let m = Rc::make_mut(m);
                    let inner = bound_names(&m.params, &m.body);
                    for s in m.body.iter_mut() {
                        rename(s, captured, &inner);
                    }
                }
            }
            Node::Return { val } => {
                if let Some(v) = val {
                    rename(v, captured, bound);
                }
            }
            Node::Throw(v) => rename(v, captured, bound),
            Node::Try {
                body,
                catch,
                finally,
                ..
            } => {
                for s in body
                    .iter_mut()
                    .chain(catch.iter_mut())
                    .chain(finally.iter_mut())
                {
                    rename(s, captured, bound);
                }
            }
            Node::List(elems) => {
                for e in elems {
                    rename(e, captured, bound);
                }
            }
            Node::Dict { vals, .. } => {
                for v in vals {
                    rename(v, captured, bound);
                }
            }
            Node::Index { obj, idx } => {
                rename(obj, captured, bound);
                rename(idx, captured, bound);
            }
            Node::Call { args, .. } => {
                for a in args {
                    rename(a, captured, bound);
                }
            }
            Node::Binary { l, r, .. } => {
                rename(l, captured, bound);
                rename(r, captured, bound);
            }
            Node::Member { obj, .. } => rename(obj, captured, bound),
            Node::MethodCall { obj, args, .. } => {
                rename(obj, captured, bound);
                for a in args {
                    rename(a, captured, bound);
                }
            }
            Node::Await(v) => rename(v, captured, bound),
            Node::Unary { v, .. } => rename(v, captured, bound),
            _ => {}
        }
    }
    let empty = HashSet::new();
    for s in prog.stmts.iter_mut() {
        rename(s, &captured, &empty);
    }
}
