// 📌 生成コードへの実行時型検査挿入（呼び出し境界で照合する）
use crate::ast::{ClassDecl, FnDecl, InstanceField, Node, Program, StaticField};
use crate::genruntime::{merge_deps, GuaranteedType, TypedInfo};
use crate::interp::Instance;
use crate::runtimecheck::{class_bindings_for, enforced_field_types, type_contains_param, unify_type};
use crate::typecheck::{
    is_numeric, normalize_type, num_type, subst_type, type_base_args, type_param_set,
};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

impl TypedInfo {
    // 💡 estimate_expr_type は生成時解析用の推定型を返す（不明は "unknown"）
    pub fn estimate_expr_type(
        &self,
        n: &Node,
        vars: &HashMap<String, String>,
        type_params: &HashSet<String>,
    ) -> String {
        match n {
            Node::Num(v) => num_type(*v),
            Node::Str(_) => "string".to_string(),
            Node::Bool(_) => "bool".to_string(),
            Node::Null => "null".to_string(),
            Node::Ident(name) => {
                if let Some(t) = vars.get(name) {
                    if !t.is_empty() {
                        return t.clone();
                    }
                }
                if let Some(t) = self.inferred.get(name) {
                    return t.clone();
                }
                "unknown".to_string()
            }
            Node::List(elems) => {
                let mut elem = String::new();
                for e in elems {
                    elem = unify_type(&elem, &self.estimate_expr_type(e, vars, type_params));
                }
                if elem.is_empty() || elem == "unknown" || elem == "null" {
                    "list".to_string()
                } else {
                    format!("list<{}>", elem)
                }
            }
            Node::Dict { vals, .. } => {
                let mut elem = String::new();
                for v in vals {
                    elem = unify_type(&elem, &self.estimate_expr_type(v, vars, type_params));
                }
                if elem.is_empty() || elem == "unknown" || elem == "null" {
                    "dict".to_string()
                } else {
                    format!("dict<string,{}>", elem)
                }
            }
            Node::Index { obj, .. } => {
                let (base, args) =
                    type_base_args(&self.estimate_expr_type(obj, vars, type_params));
                if base == "list" && !args.is_empty() {
                    return args[0].clone();
                }
                if base == "dict" && args.len() > 1 {
                    return args[1].clone();
                }
                if base == "string" {
                    return "string".to_string();
                }
                "unknown".to_string()
            }
            Node::Member { obj, name } => {
                if let Node::Ident(id) = obj.as_ref() {
                    if let Some(cls) = self.classes.get(id) {
                        if !vars.contains_key(id) {
                            if let Some(t) = self.inferred.get(&format!("{}.{}", cls.name, name))
                            {
                                return t.clone();
                            }
                            for f in &cls.static_fields {
                                if &f.name == name && !f.type_.is_empty() {
                                    return normalize_type(&f.type_);
                                }
                            }
                            return "unknown".to_string();
                        }
                    }
                }
                let obj_type = self.estimate_expr_type(obj, vars, type_params);
                let (base, args) = type_base_args(&obj_type);
                if let Some(cls) = self.classes.get(&base) {
                    let mut bindings: HashMap<String, String> = HashMap::new();
                    for (i, tp) in cls.type_params.iter().enumerate() {
                        if i < args.len() {
                            bindings.insert(tp.clone(), args[i].clone());
                        }
                    }
                    if let Some(t) = self.fields.get(&format!("{}.{}", base, name)) {
                        return subst_type(t, &bindings);
                    }
                    // 💡 継承元フィールド
                    for parent in self.chain(cls) {
                        if let Some(t) = self.fields.get(&format!("{}.{}", parent.name, name)) {
                            return subst_type(t, &bindings);
                        }
                    }
                    return "unknown".to_string();
                }
                if base == "dict" && args.len() > 1 {
                    return args[1].clone();
                }
                "unknown".to_string()
            }
            Node::Call {
                name,
                args,
                type_args,
            } => {
                if name == "uniCheckType" && args.len() >= 2 {
                    if let Node::Str(lit) = &args[1] {
                        return normalize_type(lit);
                    }
                    return "unknown".to_string();
                }
                match name.as_str() {
                    "len" | "int" => return "int".to_string(),
                    "str" => return "string".to_string(),
                    "range" => return "list<int>".to_string(),
                    "push" => {
                        if !args.is_empty() {
                            return self.estimate_expr_type(&args[0], vars, type_params);
                        }
                    }
                    "print" => return "null".to_string(),
                    _ => {}
                }
                if let Some(cls) = self.classes.get(name) {
                    let bindings = self.static_bindings(
                        &cls.type_params,
                        type_args,
                        &init_param_types(self, cls),
                        args,
                        vars,
                        type_params,
                    );
                    if cls.type_params.is_empty() {
                        return cls.name.clone();
                    }
                    let mut targs: Vec<String> = Vec::new();
                    for tp in &cls.type_params {
                        match bindings.get(tp) {
                            Some(bound) => targs.push(bound.clone()),
                            None => targs.push("unknown".to_string()),
                        }
                    }
                    return format!("{}<{}>", cls.name, targs.join(","));
                }
                if let Some(f) = self.fns.get(name) {
                    let bindings = self.static_bindings(
                        &f.type_params,
                        type_args,
                        &f.param_types,
                        args,
                        vars,
                        type_params,
                    );
                    let mut ret = f.return_type.clone();
                    if ret.is_empty() {
                        ret = self.returns.get(&f.name).cloned().unwrap_or_default();
                    }
                    if !ret.is_empty() {
                        return subst_type(&ret, &bindings);
                    }
                }
                "unknown".to_string()
            }
            Node::MethodCall { .. } => {
                let (cls, recv_type, defining, m) = self.resolve_method(n, vars, type_params);
                if let Some(m) = &m {
                    let bindings = self.method_static_bindings(
                        cls.as_ref(),
                        &recv_type,
                        defining.as_ref(),
                        m,
                        n,
                        vars,
                        type_params,
                    );
                    let mut ret = m.return_type.clone();
                    if ret.is_empty() {
                        if let Some(defining) = &defining {
                            ret = self
                                .returns
                                .get(&format!("{}.{}", defining.name, m.name))
                                .cloned()
                                .unwrap_or_default();
                        }
                    }
                    if !ret.is_empty() {
                        return subst_type(&ret, &bindings);
                    }
                }
                "unknown".to_string()
            }
            Node::Binary { op, l, r } => {
                let lt = self.estimate_expr_type(l, vars, type_params);
                let rt = self.estimate_expr_type(r, vars, type_params);
                match op.as_str() {
                    "&&" | "||" | "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                        "bool".to_string()
                    }
                    "+" => {
                        if lt == "string" || rt == "string" {
                            "string".to_string()
                        } else if is_numeric(&lt) && is_numeric(&rt) {
                            unify_type(&lt, &rt)
                        } else {
                            "unknown".to_string()
                        }
                    }
                    "-" | "*" | "%" => {
                        if is_numeric(&lt) && is_numeric(&rt) {
                            unify_type(&lt, &rt)
                        } else {
                            "unknown".to_string()
                        }
                    }
                    "/" => {
                        if is_numeric(&lt) && is_numeric(&rt) {
                            "float".to_string()
                        } else {
                            "unknown".to_string()
                        }
                    }
                    _ => "unknown".to_string(),
                }
            }
            Node::Unary { op, v } => {
                if op == "!" {
                    "bool".to_string()
                } else {
                    self.estimate_expr_type(v, vars, type_params)
                }
            }
            Node::Await(v) => self.estimate_expr_type(v, vars, type_params),
            _ => "unknown".to_string(),
        }
    }

    // 💡 static_bindings は型引数・実引数推定型から束縛を求める
    pub fn static_bindings(
        &self,
        type_params: &[String],
        type_args: &[String],
        param_types: &[String],
        args: &[Node],
        vars: &HashMap<String, String>,
        ctx_type_params: &HashSet<String>,
    ) -> HashMap<String, String> {
        let mut bindings: HashMap<String, String> = HashMap::new();
        if !type_args.is_empty() {
            for (i, ta) in type_args.iter().enumerate() {
                if i < type_params.len() {
                    bindings.insert(type_params[i].clone(), normalize_type(ta));
                }
            }
            return bindings;
        }
        let tp_set = type_param_set(type_params);
        for (i, arg) in args.iter().enumerate() {
            if i < param_types.len() && !param_types[i].is_empty() {
                let arg_type = self.estimate_expr_type(arg, vars, ctx_type_params);
                let _ = self
                    .checker
                    .unify_binding(&param_types[i], &arg_type, &mut bindings, &tp_set);
            }
        }
        bindings
    }

    // 💡 resolve_method はメソッド呼び出しのレシーバクラスと定義メソッドを返す
    pub fn resolve_method(
        &self,
        x: &Node,
        vars: &HashMap<String, String>,
        type_params: &HashSet<String>,
    ) -> (
        Option<Rc<ClassDecl>>,
        String,
        Option<Rc<ClassDecl>>,
        Option<Rc<FnDecl>>,
    ) {
        let (obj, name) = match x {
            Node::MethodCall { obj, name, .. } => (obj, name),
            _ => return (None, "unknown".to_string(), None, None),
        };
        // 💡 ClassName.method() 静的呼び出し
        if let Node::Ident(id) = obj.as_ref() {
            if let Some(cls) = self.classes.get(id) {
                if !vars.contains_key(id) {
                    return match self.find_method(cls, name) {
                        Some((m, defining)) => {
                            (Some(cls.clone()), cls.name.clone(), Some(defining), Some(m))
                        }
                        None => (Some(cls.clone()), cls.name.clone(), None, None),
                    };
                }
            }
            if id == "this" || id == "super" {
                if let Some(t) = vars.get(id) {
                    let (base, _) = type_base_args(t);
                    if let Some(cls) = self.classes.get(&base) {
                        if let Some((m, defining)) = self.find_method(cls, name) {
                            return (Some(cls.clone()), t.clone(), Some(defining), Some(m));
                        }
                    }
                }
                return (None, "unknown".to_string(), None, None);
            }
        }
        let recv_type = self.estimate_expr_type(obj, vars, type_params);
        let (base, _) = type_base_args(&recv_type);
        let cls = match self.classes.get(&base) {
            Some(c) => c.clone(),
            None => return (None, recv_type, None, None),
        };
        match self.find_method(&cls, name) {
            Some((m, defining)) => (Some(cls), recv_type, Some(defining), Some(m)),
            None => (Some(cls), recv_type, None, None),
        }
    }

    // 💡 method_static_bindings はレシーバ束縛とメソッド束縛を合わせる
    pub fn method_static_bindings(
        &self,
        cls: Option<&Rc<ClassDecl>>,
        recv_type: &str,
        defining: Option<&Rc<ClassDecl>>,
        m: &FnDecl,
        x: &Node,
        vars: &HashMap<String, String>,
        type_params: &HashSet<String>,
    ) -> HashMap<String, String> {
        let (type_args, args): (&[String], &[Node]) = match x {
            Node::MethodCall {
                type_args, args, ..
            } => (type_args, args),
            _ => (&[], &[]),
        };
        let mut bindings: HashMap<String, String> = HashMap::new();
        if let (Some(cls), Some(defining)) = (cls, defining) {
            let (_, recv_args) = type_base_args(recv_type);
            let inst = Instance::new(cls.clone());
            *inst.type_args.borrow_mut() = recv_args;
            if let Some(class_bindings) =
                class_bindings_for(&inst, &defining.name, &self.classes)
            {
                for (k, v) in class_bindings {
                    bindings.insert(k, v);
                }
            }
        }
        let param_types: Vec<String> = m
            .param_types
            .iter()
            .map(|pt| subst_type(pt, &bindings))
            .collect();
        for (k, v) in
            self.static_bindings(&m.type_params, type_args, &param_types, args, vars, type_params)
        {
            bindings.insert(k, v);
        }
        bindings
    }

    // 💡 guaranteed_expr_type は保証できる場合だけ型と依存を返す
    pub fn guaranteed_expr_type(
        &self,
        n: &Node,
        gvars: &HashMap<String, GuaranteedType>,
        vars: &HashMap<String, String>,
        type_params: &HashSet<String>,
    ) -> Option<GuaranteedType> {
        match n {
            Node::Num(_) | Node::Str(_) | Node::Bool(_) | Node::Null => Some(GuaranteedType {
                typ: self.estimate_expr_type(n, vars, type_params),
                deps: HashSet::new(),
            }),
            Node::Ident(name) => gvars.get(name).cloned(),
            Node::List(elems) => {
                let mut elem = String::new();
                let mut deps: HashSet<String> = HashSet::new();
                for e in elems {
                    let g = self.guaranteed_expr_type(e, gvars, vars, type_params)?;
                    elem = unify_type(&elem, &g.typ);
                    merge_deps(&mut deps, &g.deps);
                }
                if elem.is_empty() || elem == "null" {
                    return Some(GuaranteedType {
                        typ: "list".to_string(),
                        deps,
                    });
                }
                if elem == "unknown" {
                    return None;
                }
                Some(GuaranteedType {
                    typ: format!("list<{}>", elem),
                    deps,
                })
            }
            Node::Dict { vals, .. } => {
                let mut elem = String::new();
                let mut deps: HashSet<String> = HashSet::new();
                for v in vals {
                    let g = self.guaranteed_expr_type(v, gvars, vars, type_params)?;
                    elem = unify_type(&elem, &g.typ);
                    merge_deps(&mut deps, &g.deps);
                }
                if elem.is_empty() || elem == "null" {
                    return Some(GuaranteedType {
                        typ: "dict".to_string(),
                        deps,
                    });
                }
                if elem == "unknown" {
                    return None;
                }
                Some(GuaranteedType {
                    typ: format!("dict<string,{}>", elem),
                    deps,
                })
            }
            Node::Index { obj, .. } => {
                let g = self.guaranteed_expr_type(obj, gvars, vars, type_params)?;
                let (base, args) = type_base_args(&g.typ);
                if base == "list" && !args.is_empty() {
                    return Some(GuaranteedType {
                        typ: args[0].clone(),
                        deps: g.deps,
                    });
                }
                if base == "dict" && args.len() > 1 {
                    return Some(GuaranteedType {
                        typ: args[1].clone(),
                        deps: g.deps,
                    });
                }
                if base == "string" {
                    return Some(GuaranteedType {
                        typ: "string".to_string(),
                        deps: g.deps,
                    });
                }
                None
            }
            Node::Member { obj, name } => {
                // 💡 静的フィールド注釈・強制フィールド型は保証できる
                let est = self.estimate_expr_type(n, vars, type_params);
                if est != "unknown" {
                    if let Node::Ident(id) = obj.as_ref() {
                        if let Some(cls) = self.classes.get(id) {
                            if !vars.contains_key(id) {
                                for f in &cls.static_fields {
                                    if &f.name == name && !f.type_.is_empty() {
                                        return Some(GuaranteedType {
                                            typ: est,
                                            deps: HashSet::new(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                    if let Some(g) = self.guaranteed_expr_type(obj, gvars, vars, type_params) {
                        let (base, _) = type_base_args(&g.typ);
                        if let Some(cls) = self.classes.get(&base) {
                            if enforced_field_types(cls, &self.classes).contains_key(name) {
                                return Some(GuaranteedType {
                                    typ: est,
                                    deps: g.deps,
                                });
                            }
                        }
                    }
                }
                None
            }
            Node::Call {
                name,
                args,
                type_args,
            } => {
                match name.as_str() {
                    "len" | "int" => {
                        return Some(GuaranteedType {
                            typ: "int".to_string(),
                            deps: HashSet::new(),
                        })
                    }
                    "str" => {
                        return Some(GuaranteedType {
                            typ: "string".to_string(),
                            deps: HashSet::new(),
                        })
                    }
                    "range" => {
                        return Some(GuaranteedType {
                            typ: "list<int>".to_string(),
                            deps: HashSet::new(),
                        })
                    }
                    "push" => {
                        if args.len() == 2 {
                            if let Some(g) =
                                self.guaranteed_expr_type(&args[0], gvars, vars, type_params)
                            {
                                if self
                                    .guaranteed_expr_type(&args[1], gvars, vars, type_params)
                                    .is_some()
                                {
                                    return Some(g);
                                }
                            }
                        }
                    }
                    "uniCheckType" => {
                        if args.len() >= 2 {
                            if let Node::Str(lit) = &args[1] {
                                return Some(GuaranteedType {
                                    typ: normalize_type(lit),
                                    deps: HashSet::new(),
                                });
                            }
                        }
                    }
                    _ => {}
                }
                if let Some(cls) = self.classes.get(name) {
                    let est = self.estimate_expr_type(n, vars, type_params);
                    if !est.contains("unknown") {
                        return Some(GuaranteedType {
                            typ: est,
                            deps: HashSet::new(),
                        });
                    }
                    return Some(GuaranteedType {
                        typ: cls.name.clone(),
                        deps: HashSet::new(),
                    });
                }
                if let Some(f) = self.fns.get(name) {
                    if !f.return_type.is_empty() {
                        let bindings = self.static_bindings(
                            &f.type_params,
                            type_args,
                            &f.param_types,
                            args,
                            vars,
                            type_params,
                        );
                        let ret = subst_type(&f.return_type, &bindings);
                        if !type_contains_param(&ret, type_params) && !ret.contains("unknown") {
                            return Some(GuaranteedType {
                                typ: ret,
                                deps: HashSet::new(),
                            });
                        }
                        if type_contains_param(&ret, type_params) {
                            // 💡 呼び出し側型パラメータのままなら保証として扱う
                            return Some(GuaranteedType {
                                typ: ret,
                                deps: HashSet::new(),
                            });
                        }
                    }
                }
                None
            }
            Node::MethodCall { .. } => {
                let (cls, recv_type, defining, m) = self.resolve_method(n, vars, type_params);
                if let Some(m) = &m {
                    if !m.return_type.is_empty() {
                        let bindings = self.method_static_bindings(
                            cls.as_ref(),
                            &recv_type,
                            defining.as_ref(),
                            m,
                            n,
                            vars,
                            type_params,
                        );
                        let ret = subst_type(&m.return_type, &bindings);
                        if !ret.contains("unknown") {
                            return Some(GuaranteedType {
                                typ: ret,
                                deps: HashSet::new(),
                            });
                        }
                    }
                }
                None
            }
            Node::Binary { op, l, r } => {
                let lg = self.guaranteed_expr_type(l, gvars, vars, type_params);
                let rg = self.guaranteed_expr_type(r, gvars, vars, type_params);
                if let (Some(lg), Some(rg)) = (lg, rg) {
                    let est = self.estimate_expr_type(n, vars, type_params);
                    if est != "unknown" {
                        let mut deps: HashSet<String> = HashSet::new();
                        merge_deps(&mut deps, &lg.deps);
                        merge_deps(&mut deps, &rg.deps);
                        return Some(GuaranteedType { typ: est, deps });
                    }
                }
                if matches!(op.as_str(), "&&" | "||" | "==" | "!=" | "<" | "<=" | ">" | ">=") {
                    return Some(GuaranteedType {
                        typ: "bool".to_string(),
                        deps: HashSet::new(),
                    });
                }
                None
            }
            Node::Unary { op, v } => {
                if op == "!" {
                    return Some(GuaranteedType {
                        typ: "bool".to_string(),
                        deps: HashSet::new(),
                    });
                }
                self.guaranteed_expr_type(v, gvars, vars, type_params)
            }
            Node::Await(v) => self.guaranteed_expr_type(v, gvars, vars, type_params),
            _ => None,
        }
    }
}

fn init_param_types(info: &TypedInfo, cls: &Rc<ClassDecl>) -> Vec<String> {
    match info.find_method(cls, "init") {
        Some((init, _)) => init.param_types.clone(),
        None => Vec::new(),
    }
}

// 💡 CheckTransform は検査挿入と解析を同時に行う走査状態
#[derive(Clone, Default)]
struct CheckTransform {
    vars: HashMap<String, String>,
    gvars: HashMap<String, GuaranteedType>,
    enforced: HashMap<String, String>,
    type_params: HashSet<String>,
    return_type: String,
    qual: String,
    cls: Option<Rc<ClassDecl>>,
    has_checks: bool,
}

// 💡 add_runtime_checks は静的型付けターゲット向けに検査呼び出しを挿入した
// プログラムと、検査が挿入されたかどうかを返す。元ASTは変更しない。
pub fn add_runtime_checks(prog: &Program, info: &mut TypedInfo) -> (Program, bool) {
    let mut t = CheckTransform::default();
    let stmts = t.stmts(info, &prog.stmts);
    let out = Program { stmts };
    info.finalize_analysis();
    (out, t.has_checks)
}

impl CheckTransform {
    // 💡 allowed_classes は対象クラスとそのサブクラス名一覧を返す
    fn allowed_classes(&self, info: &TypedInfo, base: &str) -> String {
        let mut names: Vec<String> = Vec::new();
        for name in &info.class_order {
            let cls = &info.classes[name];
            for x in info.chain(cls) {
                if x.name == base {
                    names.push(name.clone());
                    break;
                }
            }
        }
        // 💡 決定的な順序にする（対象クラスを先頭、残りは名前順）
        let mut out: Vec<String> = vec![base.to_string()];
        for name in names {
            if name != base {
                out.push(name);
            }
        }
        out[1..].sort();
        out.join(",")
    }

    // 💡 wrap は必要なら uniCheckType 呼び出しで式を包む
    fn wrap(&mut self, info: &TypedInfo, expr: Node, want: &str, estimate: &str) -> Node {
        let want = normalize_type(want);
        if want.is_empty() || want == "unknown" || want == "any" {
            return expr;
        }
        if type_contains_param(&want, &self.type_params) {
            return expr;
        }
        if !estimate.is_empty() && estimate != "unknown" && estimate != "any" {
            if info.checker.compatible(&want, estimate, &self.type_params) {
                // 💡 型引数付きクラスはタグ付けのため、推定に型引数が無い場合だけ包む
                let (base, args) = type_base_args(&want);
                if !args.is_empty() {
                    if info.classes.contains_key(&base) {
                        let (_, est_args) = type_base_args(estimate);
                        if est_args.is_empty() {
                            // 包む
                        } else {
                            return expr;
                        }
                    } else {
                        return expr;
                    }
                } else {
                    return expr;
                }
            }
        }
        if let Node::Call { name, args, .. } = &expr {
            if name == "uniCheckType" && args.len() >= 2 {
                if let Node::Str(lit) = &args[1] {
                    if normalize_type(lit) == want {
                        return expr;
                    }
                }
            }
        }
        self.has_checks = true;
        let (base, _) = type_base_args(&want);
        let allowed = if info.classes.contains_key(&base) {
            self.allowed_classes(info, &base)
        } else {
            String::new()
        };
        Node::Call {
            name: "uniCheckType".to_string(),
            args: vec![expr, Node::Str(want), Node::Str(allowed)],
            type_args: Vec::new(),
        }
    }

    fn record_call(&self, info: &mut TypedInfo, qual: &str, args: &[Node]) {
        let mut call: HashMap<usize, GuaranteedType> = HashMap::new();
        for (i, arg) in args.iter().enumerate() {
            if let Some(g) = info.guaranteed_expr_type(arg, &self.gvars, &self.vars, &self.type_params)
            {
                call.insert(i, g);
            }
        }
        info.param_calls
            .entry(qual.to_string())
            .or_default()
            .push(call);
    }

    fn stmts(&mut self, info: &mut TypedInfo, stmts: &[Node]) -> Vec<Node> {
        stmts.iter().map(|s| self.stmt(info, s)).collect()
    }

    fn local_key(&self, name: &str) -> String {
        if self.qual.is_empty() {
            name.to_string()
        } else {
            format!("{}.{}", self.qual, name)
        }
    }

    // 💡 note_local_candidate はローカル候補型と依存を記録する
    fn note_local_candidate(
        &self,
        info: &mut TypedInfo,
        name: &str,
        typ: &str,
        deps: &HashSet<String>,
    ) {
        if typ.is_empty() || typ == "unknown" || typ == "any" {
            return;
        }
        let key = self.local_key(name);
        if let Some(existing) = info.local_candidates.get(&key).cloned() {
            let merged = unify_type(&existing, typ);
            if merged == "unknown" {
                info.local_invalid.insert(key);
                return;
            }
            info.local_candidates.insert(key.clone(), merged);
        } else {
            info.local_candidates.insert(key.clone(), typ.to_string());
        }
        merge_deps(info.local_deps.entry(key).or_default(), deps);
        if self.qual.is_empty() {
            merge_deps(info.top_deps.entry(name.to_string()).or_default(), deps);
        }
    }

    fn stmt(&mut self, info: &mut TypedInfo, s: &Node) -> Node {
        match s {
            Node::Let {
                name,
                val,
                type_,
                global,
            } => {
                let estimate = info.estimate_expr_type(val, &self.vars, &self.type_params);
                let mut val = self.expr(info, val);
                if !type_.is_empty() {
                    val = self.wrap(info, val, type_, &estimate);
                    self.vars.insert(name.clone(), normalize_type(type_));
                    self.enforced.insert(name.clone(), normalize_type(type_));
                    self.gvars.insert(
                        name.clone(),
                        GuaranteedType {
                            typ: normalize_type(type_),
                            deps: HashSet::new(),
                        },
                    );
                    self.note_local_candidate(info, name, &normalize_type(type_), &HashSet::new());
                } else {
                    self.enforced.remove(name);
                    self.vars.insert(name.clone(), estimate);
                    // 💡 vars 更新後に保証型を取る（Go版と同じ順序）
                    let orig_val = match s {
                        Node::Let { val, .. } => val,
                        _ => unreachable!(),
                    };
                    match info.guaranteed_expr_type(
                        orig_val,
                        &self.gvars,
                        &self.vars,
                        &self.type_params,
                    ) {
                        Some(g) => {
                            self.note_local_candidate(info, name, &g.typ.clone(), &g.deps.clone());
                            self.gvars.insert(name.clone(), g);
                        }
                        None => {
                            self.gvars.remove(name);
                            if self.qual.is_empty() {
                                info.top_invalid.insert(name.clone());
                            }
                        }
                    }
                }
                Node::Let {
                    name: name.clone(),
                    val: Box::new(val),
                    type_: type_.clone(),
                    global: *global,
                }
            }
            Node::Assign { target, val } => {
                let estimate = info.estimate_expr_type(val, &self.vars, &self.type_params);
                let mut val = self.expr(info, val);
                match target.as_ref() {
                    Node::Ident(name) => {
                        if let Some(want) = self.enforced.get(name).cloned() {
                            val = self.wrap(info, val, &want, &estimate);
                        }
                        // 💡 候補変数への代入は保証型でなければ候補を無効化する
                        let key = self.local_key(name);
                        if let Some(candidate) = info.local_candidates.get(&key).cloned() {
                            let orig_val = match s {
                                Node::Assign { val, .. } => val,
                                _ => unreachable!(),
                            };
                            let g = info.guaranteed_expr_type(
                                orig_val,
                                &self.gvars,
                                &self.vars,
                                &self.type_params,
                            );
                            match g {
                                Some(g)
                                    if info
                                        .checker
                                        .compatible(&candidate, &g.typ, &self.type_params) =>
                                {
                                    self.note_local_candidate(
                                        info,
                                        name,
                                        &candidate.clone(),
                                        &g.deps.clone(),
                                    );
                                    self.gvars.insert(
                                        name.clone(),
                                        GuaranteedType {
                                            typ: candidate,
                                            deps: g.deps,
                                        },
                                    );
                                }
                                _ => {
                                    if !self.enforced.contains_key(name) {
                                        info.local_invalid.insert(key.clone());
                                        if self.qual.is_empty() {
                                            info.top_invalid.insert(name.clone());
                                        }
                                        self.gvars.remove(name);
                                    }
                                }
                            }
                        }
                        if !self.enforced.contains_key(name) {
                            self.vars.insert(name.clone(), estimate);
                            let orig_val = match s {
                                Node::Assign { val, .. } => val,
                                _ => unreachable!(),
                            };
                            if let Some(g) = info.guaranteed_expr_type(
                                orig_val,
                                &self.gvars,
                                &self.vars,
                                &self.type_params,
                            ) {
                                if !info.local_candidates.contains_key(&key) {
                                    self.gvars.insert(name.clone(), g);
                                }
                            }
                        }
                        Node::Assign {
                            target: Box::new(Node::Ident(name.clone())),
                            val: Box::new(val),
                        }
                    }
                    Node::Index { obj, idx } => {
                        let obj_type =
                            info.estimate_expr_type(obj, &self.vars, &self.type_params);
                        let (base, args) = type_base_args(&obj_type);
                        if base == "list" && !args.is_empty() {
                            val = self.wrap(info, val, &args[0].clone(), &estimate);
                        } else if base == "dict" && args.len() > 1 {
                            val = self.wrap(info, val, &args[1].clone(), &estimate);
                        }
                        let obj = self.expr(info, obj);
                        let idx = self.expr(info, idx);
                        Node::Assign {
                            target: Box::new(Node::Index {
                                obj: Box::new(obj),
                                idx: Box::new(idx),
                            }),
                            val: Box::new(val),
                        }
                    }
                    Node::Member { obj, name } => {
                        if let Node::Ident(id) = obj.as_ref() {
                            if let Some(cls) = info.classes.get(id).cloned() {
                                if !self.vars.contains_key(id) {
                                    // 💡 静的フィールド代入
                                    if let Some((f, _)) =
                                        info.checker.find_static_field(&cls, name)
                                    {
                                        if !f.type_.is_empty() {
                                            val = self.wrap(
                                                info,
                                                val,
                                                &f.type_.clone(),
                                                &estimate,
                                            );
                                        }
                                    }
                                    return Node::Assign {
                                        target: Box::new(Node::Member {
                                            obj: Box::new(Node::Ident(id.clone())),
                                            name: name.clone(),
                                        }),
                                        val: Box::new(val),
                                    };
                                }
                            }
                        }
                        let obj_type =
                            info.estimate_expr_type(obj, &self.vars, &self.type_params);
                        let (base, args) = type_base_args(&obj_type);
                        if let Some(cls) = info.classes.get(&base).cloned() {
                            let mut bindings: HashMap<String, String> = HashMap::new();
                            for (i, tp) in cls.type_params.iter().enumerate() {
                                if i < args.len() {
                                    bindings.insert(tp.clone(), args[i].clone());
                                }
                            }
                            if let Some(ft) =
                                enforced_field_types(&cls, &info.classes).get(name).cloned()
                            {
                                val = self.wrap(
                                    info,
                                    val,
                                    &subst_type(&ft, &bindings),
                                    &estimate,
                                );
                            }
                        }
                        let obj = self.expr(info, obj);
                        Node::Assign {
                            target: Box::new(Node::Member {
                                obj: Box::new(obj),
                                name: name.clone(),
                            }),
                            val: Box::new(val),
                        }
                    }
                    _ => {
                        let target = self.expr(info, target);
                        Node::Assign {
                            target: Box::new(target),
                            val: Box::new(val),
                        }
                    }
                }
            }
            Node::ExprStmt { val } => Node::ExprStmt {
                val: Box::new(self.expr(info, val)),
            },
            Node::If { cond, then, else_ } => {
                let cond = self.expr(info, cond);
                let then = self.stmts(info, then);
                let else_ = self.stmts(info, else_);
                Node::If {
                    cond: Box::new(cond),
                    then,
                    else_,
                }
            }
            Node::While { cond, body } => {
                let cond = self.expr(info, cond);
                let body = self.stmts(info, body);
                Node::While {
                    cond: Box::new(cond),
                    body,
                }
            }
            Node::For { var, iter, body } => {
                let iter_type = info.estimate_expr_type(iter, &self.vars, &self.type_params);
                let iter_node = self.expr(info, iter);
                let (base, args) = type_base_args(&iter_type);
                let elem = if base == "list" && !args.is_empty() {
                    args[0].clone()
                } else {
                    "unknown".to_string()
                };
                let old_var = self.vars.get(var).cloned();
                let old_g = self.gvars.get(var).cloned();
                self.vars.insert(var.clone(), elem.clone());
                let orig_iter = match s {
                    Node::For { iter, .. } => iter,
                    _ => unreachable!(),
                };
                match info.guaranteed_expr_type(
                    orig_iter,
                    &self.gvars,
                    &self.vars,
                    &self.type_params,
                ) {
                    Some(g) if elem != "unknown" => {
                        self.note_local_candidate(info, var, &elem.clone(), &g.deps.clone());
                        self.gvars.insert(
                            var.clone(),
                            GuaranteedType {
                                typ: elem,
                                deps: g.deps,
                            },
                        );
                    }
                    _ => {
                        self.gvars.remove(var);
                    }
                }
                let body = self.stmts(info, body);
                match old_var {
                    Some(v) => {
                        self.vars.insert(var.clone(), v);
                    }
                    None => {
                        self.vars.remove(var);
                    }
                }
                match old_g {
                    Some(g) => {
                        self.gvars.insert(var.clone(), g);
                    }
                    None => {
                        self.gvars.remove(var);
                    }
                }
                Node::For {
                    var: var.clone(),
                    iter: Box::new(iter_node),
                    body,
                }
            }
            Node::Fn(f) => self.fn_node(info, f, &f.name.clone(), None),
            Node::Class(cls) => self.class_node(info, cls),
            Node::Return { val } => {
                let (estimate, val_node) = match val {
                    Some(v) => (
                        info.estimate_expr_type(v, &self.vars, &self.type_params),
                        Some(v.as_ref().clone()),
                    ),
                    None => ("unknown".to_string(), None),
                };
                if let Some(v) = &val_node {
                    if let Some(g) =
                        info.guaranteed_expr_type(v, &self.gvars, &self.vars, &self.type_params)
                    {
                        info.return_exprs
                            .entry(self.qual.clone())
                            .or_default()
                            .push(g);
                    }
                }
                *info.return_count.entry(self.qual.clone()).or_insert(0) += 1;
                let mut val = match &val_node {
                    Some(v) => self.expr(info, v),
                    None => Node::Null,
                };
                if !self.return_type.is_empty() {
                    let rt = self.return_type.clone();
                    val = self.wrap(info, val, &rt, &estimate);
                }
                Node::Return {
                    val: Some(Box::new(val)),
                }
            }
            Node::Throw(v) => Node::Throw(Box::new(self.expr(info, v))),
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                has_catch: _,
            } => {
                let body = self.stmts(info, body);
                let old_var = self.vars.get(catch_var).cloned();
                if !catch_var.is_empty() {
                    self.vars.insert(catch_var.clone(), "unknown".to_string());
                    self.gvars.remove(catch_var);
                    self.enforced.remove(catch_var);
                }
                let catch = self.stmts(info, catch);
                if !catch_var.is_empty() {
                    match old_var {
                        Some(v) => {
                            self.vars.insert(catch_var.clone(), v);
                        }
                        None => {
                            self.vars.remove(catch_var);
                        }
                    }
                }
                let finally = self.stmts(info, finally);
                Node::Try {
                    body,
                    catch_var: catch_var.clone(),
                    catch,
                    finally,
                    // 💡 Go版は変換後 Catch が空でも非nilのため catch あり扱いになる
                    has_catch: true,
                }
            }
            Node::Break => Node::Break,
            Node::Continue => Node::Continue,
            _ => s.clone(),
        }
    }

    // 💡 fn_node は関数・メソッド本体を変換する
    fn fn_node(
        &mut self,
        info: &mut TypedInfo,
        f: &Rc<FnDecl>,
        qual: &str,
        cls: Option<Rc<ClassDecl>>,
    ) -> Node {
        let mut child = self.clone();
        child.qual = qual.to_string();
        child.cls = cls.clone();
        child.return_type = normalize_type(&f.return_type);
        child.type_params = HashSet::new();
        if let Some(cls) = &cls {
            for tp in &cls.type_params {
                child.type_params.insert(tp.clone());
            }
        }
        for tp in &f.type_params {
            child.type_params.insert(tp.clone());
        }
        // 💡 トップレベル変数は推定だけ引き継ぎ、強制型は引き継がない
        child.enforced = HashMap::new();
        if let Some(cls) = &cls {
            let mut this_type = cls.name.clone();
            if !cls.type_params.is_empty() {
                this_type += &format!("<{}>", cls.type_params.join(","));
            }
            child.vars.insert("this".to_string(), this_type);
            let names = cls.parent_names();
            if !names.is_empty() {
                let mut parent_type = names[0].clone();
                if !cls.parent_type_args.is_empty() && !cls.parent_type_args[0].is_empty() {
                    parent_type += &format!("<{}>", cls.parent_type_args[0].join(","));
                }
                child.vars.insert("super".to_string(), parent_type);
            }
        }
        for (i, p) in f.params.iter().enumerate() {
            let typ = if i < f.param_types.len() && !f.param_types[i].is_empty() {
                let typ = normalize_type(&f.param_types[i]);
                child.enforced.insert(p.clone(), typ.clone());
                child.gvars.insert(
                    p.clone(),
                    GuaranteedType {
                        typ: typ.clone(),
                        deps: HashSet::new(),
                    },
                );
                typ
            } else if let Some(inferred) = info.inferred.get(&format!("{}.{}", qual, p)) {
                let typ = inferred.clone();
                let mut deps = HashSet::new();
                deps.insert(format!("{}.{}", qual, p));
                child.gvars.insert(
                    p.clone(),
                    GuaranteedType {
                        typ: typ.clone(),
                        deps,
                    },
                );
                typ
            } else {
                child.gvars.remove(p);
                "unknown".to_string()
            };
            child.vars.insert(p.clone(), typ);
        }
        let body = child.stmts(info, &f.body);
        self.has_checks = self.has_checks || child.has_checks;
        Node::Fn(Rc::new(FnDecl {
            name: f.name.clone(),
            params: f.params.clone(),
            body,
            async_: f.async_,
            type_params: f.type_params.clone(),
            static_: f.static_,
            visibility: f.visibility.clone(),
            param_types: f.param_types.clone(),
            return_type: f.return_type.clone(),
            defining_class: f.defining_class.clone(),
        }))
    }

    fn class_node(&mut self, info: &mut TypedInfo, cls: &Rc<ClassDecl>) -> Node {
        // 💡 宣言フィールドも引き継ぐ（フィールド保持ラムダ等の生成に必要）
        let mut out = ClassDecl {
            name: cls.name.clone(),
            methods: Vec::new(),
            fields: Vec::new(),
            parent: cls.parent.clone(),
            type_params: cls.type_params.clone(),
            parents: cls.parents.clone(),
            parent_type_args: cls.parent_type_args.clone(),
            static_fields: Vec::new(),
        };
        for f in &cls.static_fields {
            let mut child = self.clone();
            child.qual = cls.name.clone();
            child.cls = Some(cls.clone());
            child.type_params = type_param_set(&cls.type_params);
            let (estimate, val) = match &f.val {
                Some(v) => {
                    let estimate =
                        info.estimate_expr_type(v, &child.vars, &child.type_params);
                    let mut val = child.expr(info, v);
                    if !f.type_.is_empty() {
                        val = child.wrap(info, val, &f.type_.clone(), &estimate);
                    }
                    (estimate, Some(Box::new(val)))
                }
                None => (String::new(), None),
            };
            let _ = estimate;
            self.has_checks = self.has_checks || child.has_checks;
            out.static_fields.push(Rc::new(StaticField {
                name: f.name.clone(),
                val,
                visibility: f.visibility.clone(),
                type_: f.type_.clone(),
            }));
        }
        for f in &cls.fields {
            let val = match &f.val {
                Some(v) => {
                    let mut child = self.clone();
                    child.qual = cls.name.clone();
                    child.cls = Some(cls.clone());
                    child.type_params = type_param_set(&cls.type_params);
                    child.vars.insert("this".to_string(), cls.name.clone());
                    let estimate =
                        info.estimate_expr_type(v, &child.vars, &child.type_params);
                    let mut val = child.expr(info, v);
                    if !f.type_.is_empty() {
                        val = child.wrap(info, val, &f.type_.clone(), &estimate);
                    }
                    self.has_checks = self.has_checks || child.has_checks;
                    Some(Box::new(val))
                }
                None => None,
            };
            out.fields.push(Rc::new(InstanceField {
                name: f.name.clone(),
                val,
                visibility: f.visibility.clone(),
                type_: f.type_.clone(),
            }));
        }
        for m in &cls.methods {
            let node = self.fn_node(info, m, &format!("{}.{}", cls.name, m.name), Some(cls.clone()));
            if let Node::Fn(f) = node {
                out.methods.push(f);
            }
        }
        let _ = InstanceField::default();
        Node::Class(Rc::new(out))
    }

    // 💡 wrap_call_args は引数列へ注釈・型引数に基づく検査を挿入する
    fn wrap_call_args(
        &mut self,
        info: &TypedInfo,
        args: &[Node],
        mut transformed: Vec<Node>,
        type_params: &[String],
        type_args: &[String],
        param_types: &[String],
        bindings: &HashMap<String, String>,
    ) -> Vec<Node> {
        let has_annot = param_types.iter().any(|pt| !pt.is_empty());
        for i in 0..transformed.len() {
            let estimate = info.estimate_expr_type(&args[i], &self.vars, &self.type_params);
            if i < param_types.len() && !param_types[i].is_empty() {
                let want = subst_type(&param_types[i], bindings);
                let arg = std::mem::replace(&mut transformed[i], Node::Null);
                transformed[i] = self.wrap(info, arg, &want, &estimate);
            } else if !has_annot && !type_args.is_empty() && i < type_args.len() {
                let mut want = normalize_type(&type_args[i]);
                if i < type_params.len() {
                    if let Some(bound) = bindings.get(&type_params[i]) {
                        want = bound.clone();
                    }
                }
                let arg = std::mem::replace(&mut transformed[i], Node::Null);
                transformed[i] = self.wrap(info, arg, &want, &estimate);
            }
        }
        transformed
    }

    fn expr(&mut self, info: &mut TypedInfo, n: &Node) -> Node {
        match n {
            Node::Num(_) | Node::Str(_) | Node::Bool(_) | Node::Null | Node::Ident(_) => {
                n.clone()
            }
            Node::List(elems) => {
                Node::List(elems.iter().map(|e| self.expr(info, e)).collect())
            }
            Node::Dict { keys, vals } => Node::Dict {
                keys: keys.clone(),
                vals: vals.iter().map(|v| self.expr(info, v)).collect(),
            },
            Node::Index { obj, idx } => {
                let obj = self.expr(info, obj);
                let idx = self.expr(info, idx);
                Node::Index {
                    obj: Box::new(obj),
                    idx: Box::new(idx),
                }
            }
            Node::Member { obj, name } => {
                let obj = self.expr(info, obj);
                Node::Member {
                    obj: Box::new(obj),
                    name: name.clone(),
                }
            }
            Node::Unary { op, v } => {
                let v = self.expr(info, v);
                Node::Unary {
                    op: op.clone(),
                    v: Box::new(v),
                }
            }
            Node::Binary { op, l, r } => {
                let l = self.expr(info, l);
                let r = self.expr(info, r);
                Node::Binary {
                    op: op.clone(),
                    l: Box::new(l),
                    r: Box::new(r),
                }
            }
            Node::Await(val) => {
                let inner = self.expr(info, val);
                // 💡 async 呼び出しの戻り値検査は await 時点で行う
                let mut want = String::new();
                match val.as_ref() {
                    Node::Call {
                        name,
                        args,
                        type_args,
                    } => {
                        if let Some(f) = info.fns.get(name) {
                            if f.async_ && !f.return_type.is_empty() {
                                let bindings = info.static_bindings(
                                    &f.type_params,
                                    type_args,
                                    &f.param_types,
                                    args,
                                    &self.vars,
                                    &self.type_params,
                                );
                                want = subst_type(&f.return_type, &bindings);
                            }
                        }
                    }
                    Node::MethodCall { .. } => {
                        let (cls, recv_type, defining, m) =
                            info.resolve_method(val, &self.vars, &self.type_params);
                        if let Some(m) = &m {
                            if m.async_ && !m.return_type.is_empty() {
                                let bindings = info.method_static_bindings(
                                    cls.as_ref(),
                                    &recv_type,
                                    defining.as_ref(),
                                    m,
                                    val,
                                    &self.vars,
                                    &self.type_params,
                                );
                                want = subst_type(&m.return_type, &bindings);
                            }
                        }
                    }
                    _ => {}
                }
                let awaited = Node::Await(Box::new(inner));
                if !want.is_empty() {
                    return self.wrap(info, awaited, &want, "unknown");
                }
                awaited
            }
            Node::Call { .. } => self.call_expr(info, n),
            Node::MethodCall { .. } => self.method_call_expr(info, n),
            _ => n.clone(),
        }
    }

    fn call_expr(&mut self, info: &mut TypedInfo, x: &Node) -> Node {
        let (name, args, type_args) = match x {
            Node::Call {
                name,
                args,
                type_args,
            } => (name.clone(), args.clone(), type_args.clone()),
            _ => return x.clone(),
        };
        let mut targs: Vec<Node> = args.iter().map(|a| self.expr(info, a)).collect();
        match name.as_str() {
            "push" => {
                if targs.len() == 2 {
                    let list_type =
                        info.estimate_expr_type(&args[0], &self.vars, &self.type_params);
                    let (base, ltargs) = type_base_args(&list_type);
                    if base == "list" && !ltargs.is_empty() {
                        let estimate =
                            info.estimate_expr_type(&args[1], &self.vars, &self.type_params);
                        let arg = std::mem::replace(&mut targs[1], Node::Null);
                        targs[1] = self.wrap(info, arg, &ltargs[0].clone(), &estimate);
                    }
                }
                return Node::Call {
                    name,
                    args: targs,
                    type_args,
                };
            }
            "print" | "len" | "range" | "str" | "int" => {
                return Node::Call {
                    name,
                    args: targs,
                    type_args,
                };
            }
            _ => {}
        }
        if let Some(cls) = info.classes.get(&name).cloned() {
            let init = info.find_method(&cls, "init");
            let mut param_types: Vec<String> = Vec::new();
            if let Some((init, defining)) = &init {
                param_types = init.param_types.clone();
                let qual = format!("{}.init", defining.name);
                self.record_call(info, &qual, &args);
            }
            let bindings = info.static_bindings(
                &cls.type_params,
                &type_args,
                &param_types,
                &args,
                &self.vars,
                &self.type_params,
            );
            targs = self.wrap_call_args(
                info,
                &args,
                targs,
                &cls.type_params,
                &type_args,
                &param_types,
                &bindings,
            );
            let call = Node::Call {
                name: name.clone(),
                args: targs,
                type_args: type_args.clone(),
            };
            if !cls.type_params.is_empty() {
                let mut want_args: Vec<String> = Vec::new();
                let mut concrete = true;
                for tp in &cls.type_params {
                    match bindings.get(tp) {
                        Some(bound)
                            if !bound.is_empty()
                                && bound != "unknown"
                                && !type_contains_param(bound, &self.type_params) =>
                        {
                            want_args.push(bound.clone());
                        }
                        _ => {
                            concrete = false;
                            break;
                        }
                    }
                }
                if concrete {
                    return self.wrap(
                        info,
                        call,
                        &format!("{}<{}>", cls.name, want_args.join(",")),
                        &cls.name.clone(),
                    );
                }
            }
            return call;
        }
        if let Some(f) = info.fns.get(&name).cloned() {
            self.record_call(info, &f.name.clone(), &args);
            let bindings = info.static_bindings(
                &f.type_params,
                &type_args,
                &f.param_types,
                &args,
                &self.vars,
                &self.type_params,
            );
            targs = self.wrap_call_args(
                info,
                &args,
                targs,
                &f.type_params,
                &type_args,
                &f.param_types,
                &bindings,
            );
            let call = Node::Call {
                name: name.clone(),
                args: targs,
                type_args: type_args.clone(),
            };
            if !f.return_type.is_empty() && !f.async_ {
                let want = subst_type(&f.return_type, &bindings);
                // 💡 本体 return 検査で足りる具体型は二重に包まない。
                // 型パラメータを含む戻り値は呼び出し側束縛で初めて具体化するため包む。
                if type_contains_param(&f.return_type, &type_param_set(&f.type_params)) {
                    return self.wrap(info, call, &want, "unknown");
                }
            }
            return call;
        }
        Node::Call {
            name,
            args: targs,
            type_args,
        }
    }

    fn method_call_expr(&mut self, info: &mut TypedInfo, x: &Node) -> Node {
        let (obj, name, args, type_args) = match x {
            Node::MethodCall {
                obj,
                name,
                args,
                type_args,
            } => (obj.clone(), name.clone(), args.clone(), type_args.clone()),
            _ => return x.clone(),
        };
        let (cls, recv_type, defining, m) =
            info.resolve_method(x, &self.vars, &self.type_params);
        let obj = self.expr(info, &obj);
        let mut targs: Vec<Node> = args.iter().map(|a| self.expr(info, a)).collect();
        let (m, defining) = match (m, defining) {
            (Some(m), Some(d)) => (m, d),
            _ => {
                return Node::MethodCall {
                    obj: Box::new(obj),
                    name,
                    args: targs,
                    type_args,
                }
            }
        };
        let qual = format!("{}.{}", defining.name, m.name);
        self.record_call(info, &qual, &args);
        let bindings = info.method_static_bindings(
            cls.as_ref(),
            &recv_type,
            Some(&defining),
            &m,
            x,
            &self.vars,
            &self.type_params,
        );
        let param_types: Vec<String> = m
            .param_types
            .iter()
            .map(|pt| subst_type(pt, &bindings))
            .collect();
        targs = self.wrap_call_args(
            info,
            &args,
            targs,
            &m.type_params,
            &type_args,
            &param_types,
            &bindings,
        );
        let call = Node::MethodCall {
            obj: Box::new(obj),
            name,
            args: targs,
            type_args,
        };
        if !m.return_type.is_empty() && !m.async_ {
            let want = subst_type(&m.return_type, &bindings);
            // 💡 クラス・メソッド型パラメータを含む戻り値はレシーバ束縛で包む
            let mut all_tp = type_param_set(&defining.type_params);
            for tp in &m.type_params {
                all_tp.insert(tp.clone());
            }
            if type_contains_param(&m.return_type, &all_tp) {
                return self.wrap(info, call, &want, "unknown");
            }
        }
        call
    }
}

impl TypedInfo {
    // 💡 finalize_analysis は依存関係を解いて型付け可否を確定する
    pub fn finalize_analysis(&mut self) {
        // 💡 引数型付け: 注釈付き、または全呼び出しで保証型が一致する場合
        let mut quals: Vec<String> = Vec::new();
        for qual in self.param_calls.keys() {
            quals.push(qual.clone());
        }
        for s in &self.prog.stmts {
            match s {
                Node::Fn(f) => quals.push(f.name.clone()),
                Node::Class(cls) => {
                    for m in &cls.methods {
                        quals.push(format!("{}.{}", cls.name, m.name));
                    }
                }
                _ => {}
            }
        }
        quals.sort();
        quals.dedup();
        // 💡 依存の有効性（引数キー・トップ変数名）
        let mut valid_dep: HashSet<String> = HashSet::new();
        // 💡 トップ変数は候補があり無効化されていなければ仮に有効
        for name in self.local_candidates.keys() {
            if !name.contains('.')
                && !self.local_invalid.contains(name)
                && !self.top_invalid.contains(name)
            {
                valid_dep.insert(name.clone());
            }
        }
        for _ in 0..10 {
            let mut changed = false;
            for qual in &quals {
                let (src, _) = self.source_fn(qual);
                let src = match src {
                    Some(s) => s,
                    None => continue,
                };
                let mut typed = vec![false; src.params.len()];
                for (i, p) in src.params.iter().enumerate() {
                    if i < src.param_types.len() && !src.param_types[i].is_empty() {
                        typed[i] = true;
                        if valid_dep.insert(format!("{}.{}", qual, p)) {
                            changed = true;
                        }
                        continue;
                    }
                    let inferred = self.inferred.get(&format!("{}.{}", qual, p)).cloned();
                    let calls = self.param_calls.get(qual).cloned().unwrap_or_default();
                    let inferred = match inferred {
                        Some(t) if !calls.is_empty() => t,
                        _ => continue,
                    };
                    let mut ok = true;
                    for call in &calls {
                        match call.get(&i) {
                            Some(g)
                                if self.checker.compatible(
                                    &inferred,
                                    &g.typ,
                                    &HashSet::new(),
                                ) => {}
                            _ => {
                                ok = false;
                                break;
                            }
                        }
                        let g = &call[&i];
                        for dep in &g.deps {
                            if dep == &format!("{}.{}", qual, p) {
                                continue;
                            }
                            if !valid_dep.contains(dep) {
                                ok = false;
                                break;
                            }
                        }
                        if !ok {
                            break;
                        }
                    }
                    typed[i] = ok;
                    if ok && valid_dep.insert(format!("{}.{}", qual, p)) {
                        changed = true;
                    }
                }
                self.param_typed.insert(qual.clone(), typed);
            }
            // 💡 トップ変数の依存が無効なら取り消す
            let names: Vec<String> = valid_dep.iter().cloned().collect();
            for name in names {
                if name.contains('.') {
                    continue;
                }
                if let Some(deps) = self.top_deps.get(&name).cloned() {
                    for dep in &deps {
                        if !valid_dep.contains(dep) {
                            valid_dep.remove(&name);
                            changed = true;
                            break;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let candidate_names: Vec<String> = self.local_candidates.keys().cloned().collect();
        for name in &candidate_names {
            if !name.contains('.') {
                if valid_dep.contains(name)
                    && !self.local_invalid.contains(name)
                    && !self.top_invalid.contains(name)
                {
                    self.top_typed.insert(name.clone());
                } else {
                    self.top_typed.remove(name);
                }
            }
        }
        // 💡 ローカル候補は依存が全て有効な場合だけ型付けする
        for key in &candidate_names {
            if self.local_invalid.contains(key) {
                continue;
            }
            let mut ok = true;
            if let Some(deps) = self.local_deps.get(key) {
                for dep in deps {
                    if !valid_dep.contains(dep) {
                        // 💡 自分自身への依存（sum = sum + x）は候補自体で解ける
                        if dep == key {
                            continue;
                        }
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                self.local_typed.insert(key.clone());
            } else {
                self.local_typed.remove(key);
            }
        }
        // 💡 戻り値型付け: 全 return が保証型で推定型と一致する場合
        let returns: Vec<(String, String)> =
            self.returns.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (qual, ret) in returns {
            let (src, _) = self.source_fn(&qual);
            let src = match src {
                Some(s) if s.return_type.is_empty() => s,
                _ => continue,
            };
            let _ = src;
            let count = self.return_count.get(&qual).cloned().unwrap_or(0);
            let exprs = self.return_exprs.get(&qual).cloned().unwrap_or_default();
            if count == 0 || exprs.len() != count {
                continue;
            }
            let mut ok = true;
            for g in &exprs {
                if !self.checker.compatible(&ret, &g.typ, &HashSet::new()) {
                    ok = false;
                    break;
                }
                for dep in &g.deps {
                    if !valid_dep.contains(dep) && dep != &qual {
                        // 💡 ローカル候補への依存は local_typed で判定する
                        if !self.local_typed.contains(dep) {
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    break;
                }
            }
            if ok {
                self.return_typed.insert(qual);
            } else {
                self.return_typed.remove(&qual);
            }
        }
    }
}
