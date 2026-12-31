// 📌 クラス lowering（辞書＋メソッドディスパッチ）と構文チェック
use crate::ast::{ClassDecl, FnDecl, Node, Program, StaticField};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

// 💡 collect_classes はトップレベルのクラス定義を集める
pub fn collect_classes(prog: &Program) -> Vec<Rc<ClassDecl>> {
    let mut out = Vec::new();
    for s in &prog.stmts {
        if let Node::Class(c) = s {
            out.push(c.clone());
        }
    }
    out
}

// 💡 LowerCtx は lowering 中のクラス表（静的メンバー解決用）
#[derive(Clone, Debug, Default)]
pub struct LowerCtx {
    pub classes: HashMap<String, Rc<ClassDecl>>,
}

impl LowerCtx {
    // 💡 クラス表を指定して LowerCtx を作る
    pub fn new(classes: HashMap<String, Rc<ClassDecl>>) -> Self {
        Self { classes }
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

// 💡 effective_methods は線形化順に平坦化したメソッド一覧を返す（先勝ち＝子・左の親が優先）
pub fn effective_methods(
    c: &Rc<ClassDecl>,
    by_name: &HashMap<String, Rc<ClassDecl>>,
) -> Vec<Rc<FnDecl>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for cls in class_chain_of(c, by_name) {
        for m in &cls.methods {
            if seen.insert(m.name.clone()) {
                out.push(m.clone());
            }
        }
    }
    out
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

// 💡 check_native_class_features はネイティブクラス構文で生成するターゲット向けの明示エラー
// 💡 ネイティブ構文で static/private/多重継承を出すまでは黙って落とさずここで止める
pub fn check_native_class_features(prog: &Program, target: &str) -> Result<(), String> {
    for c in collect_classes(prog) {
        let parents = c.parent_names();
        if parents.len() > 1 {
            return Err(format!(
                "{}変換では多重継承（class {} extends [{}]）は未対応です",
                target,
                c.name,
                parents.join(" ")
            ));
        }
        if !c.static_fields.is_empty() {
            return Err(format!(
                "{}変換では静的フィールド（class {} の static let）は未対応です",
                target, c.name
            ));
        }
        for m in &c.methods {
            if m.static_ {
                return Err(format!(
                    "{}変換では静的メソッド（{}.{}）は未対応です",
                    target, c.name, m.name
                ));
            }
            if m.is_private() {
                return Err(format!(
                    "{}変換では private メソッド（{}.{}）は未対応です",
                    target, c.name, m.name
                ));
            }
        }
    }
    Ok(())
}

// 💡 has_static_fields は静的フィールド宣言があるか返す（生成側のグローバル変数対応判定用）
pub fn has_static_fields(prog: &Program) -> bool {
    collect_classes(prog)
        .iter()
        .any(|c| !c.static_fields.is_empty())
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
        let methods = effective_methods(c, &ctx.classes);
        let mut init: Option<Rc<FnDecl>> = None;
        for m in &methods {
            if m.name == "init" && !m.static_ {
                init = Some(m.clone());
            }
        }
        let mut params: Vec<String> = Vec::new();
        let mut body: Vec<Node> = vec![Node::Let {
            name: "_this".to_string(),
            val: Box::new(Node::Dict {
                keys: vec!["__class".to_string()],
                vals: vec![Node::Str(c.name.clone())],
            }),
            type_: String::new(),
            global: false,
        }];
        if let Some(init) = &init {
            params = init.params.clone();
            body.extend(lower_stmts_ctx(&init.body, &ctx));
        }
        body.push(Node::Return {
            val: Some(Box::new(Node::Ident("_this".to_string()))),
        });
        out.stmts.push(Node::Fn(Rc::new(FnDecl {
            name: c.name.clone(),
            params,
            body,
            ..Default::default()
        })));
        for m in &methods {
            if m.name == "init" {
                continue;
            }
            // 💡 静的メソッドも _this 付きで生成し、ClassName.m() は _this=null で呼ぶ
            // 💡 ディスパッチ表が obj を渡してもそのまま通る後方互換形にする
            let mut method_params = vec!["_this".to_string()];
            method_params.extend(m.params.iter().cloned());
            out.stmts.push(Node::Fn(Rc::new(FnDecl {
                name: format!("{}_{}", c.name, m.name),
                params: method_params,
                body: lower_stmts_ctx(&m.body, &ctx),
                async_: m.async_,
                type_params: m.type_params.clone(),
                static_: m.static_,
                visibility: m.visibility.clone(),
                param_types: m.param_types.clone(),
                return_type: m.return_type.clone(),
            })));
        }
    }
    for stmt in &prog.stmts {
        if let Node::Class(c) = stmt {
            // 💡 静的フィールド初期化はクラス定義の位置で let として残す（実行順を保つ）
            for f in &c.static_fields {
                // 💡 初期値が無い宣言は Go 版の nil に相当するため Null として出す
                let val = match &f.val {
                    Some(v) => lower_expr_ctx(v, &ctx),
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
            body: lower_stmts_ctx(&n.body, ctx),
            async_: n.async_,
            type_params: n.type_params.clone(),
            static_: n.static_,
            visibility: n.visibility.clone(),
            param_types: n.param_types.clone(),
            return_type: n.return_type.clone(),
        })),
        Node::Return { val } => Node::Return {
            val: val
                .as_ref()
                .map(|v| Box::new(lower_expr_ctx(v, ctx))),
        },
        Node::Throw(val) => Node::Throw(Box::new(lower_expr_ctx(val, ctx))),
        Node::Try {
            body,
            catch_var,
            catch,
        } => Node::Try {
            body: lower_stmts_ctx(body, ctx),
            catch_var: catch_var.clone(),
            catch: lower_stmts_ctx(catch, ctx),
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
                Node::Try { body, catch, .. } => {
                    walk_stmts(body, true, target)?;
                    walk_stmts(catch, in_try, target)?;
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
                Node::Try { body, catch, .. } => {
                    walk(body, seen, fields);
                    walk(catch, seen, fields);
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
            methods: c
                .methods
                .iter()
                .map(|m| Rc::new((**m).clone()))
                .collect(),
            parent: c.parent.clone(),
            type_params: c.type_params.clone(),
            parents: c.parents.clone(),
            parent_type_args: c.parent_type_args.clone(),
            static_fields: c.static_fields.clone(),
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
            if let Node::MethodCall { obj, name, args, .. } = &**val {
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
        Node::Let { name, val, type_, .. } => Node::Let {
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
        } => Node::Try {
            body: rewrite_super_stmts(body, c, by_name),
            catch_var: catch_var.clone(),
            catch: rewrite_super_stmts(catch, c, by_name),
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
                let parent_name = c
                    .parent_names()
                    .into_iter()
                    .next()
                    .unwrap_or_default();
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
        Node::List(elems) => {
            Node::List(elems.iter().map(|e| rewrite_super_expr(e, c, by_name)).collect())
        }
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
            Node::Binary { l, r, .. } => walk_expr(l) || walk_expr(r),
            Node::Unary { v, .. } => walk_expr(v),
            Node::Index { obj, idx } => walk_expr(obj) || walk_expr(idx),
            Node::Member { obj, .. } => walk_expr(obj),
            Node::MethodCall { obj, args, .. } => {
                walk_expr(obj) || args.iter().any(walk_expr)
            }
            Node::Call { args, .. } => args.iter().any(walk_expr),
            Node::List(elems) => elems.iter().any(walk_expr),
            Node::Dict { vals, .. } => vals.iter().any(walk_expr),
            _ => false,
        }
    }
    fn walk_stmts(stmts: &[Node]) -> bool {
        stmts.iter().any(|s| match s {
            Node::Fn(n) => n.async_ || walk_stmts(&n.body),
            Node::Class(c) => c
                .methods
                .iter()
                .any(|m| m.async_ || walk_stmts(&m.body)),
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
            Node::Try { body, catch, .. } => walk_stmts(body) || walk_stmts(catch),
            _ => false,
        })
    }
    walk_stmts(&prog.stmts)
}

// 💡 ends_with_exit は末尾が return/throw（または両分岐とも）で終わるか返す
// 💡 async 本体の末尾に到達不能な戻り値を足さないために使う
pub fn ends_with_exit(stmts: &[Node]) -> bool {
    match stmts.last() {
        Some(Node::Return { .. }) | Some(Node::Throw(_)) => true,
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
                    return Err(format!(
                        "{}変換では async な init は未対応です",
                        target
                    ));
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
            flat.methods = effective_methods(c, &by_name);
            Rc::new(flat)
        })
        .collect()
}
