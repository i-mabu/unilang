// 📌 生成時の実行時検査挿入と自然な型付け用解析
use crate::ast::{ClassDecl, FnDecl, Node, Program};
use crate::interp::Instance;
use crate::lower::ends_with_exit;
use crate::runtimecheck::{all_type_params, class_bindings_for, type_contains_param};
use crate::typecheck::{
    infer_field_types, infer_return_types, infer_types, normalize_type, subst_type, type_base_args,
    type_param_set,
};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

// 💡 GuaranteedType は型と、その保証が依存する引数・トップ変数キー
#[derive(Clone, Default)]
pub struct GuaranteedType {
    pub typ: String,
    pub deps: HashSet<String>,
}

pub fn merge_deps(dst: &mut HashSet<String>, src: &HashSet<String>) {
    for k in src {
        dst.insert(k.clone());
    }
}

// 💡 TypedInfo は生成器が共有する型情報と解析結果
pub struct TypedInfo {
    pub prog: Program,
    pub checker: crate::typecheck::Checker,
    pub inferred: HashMap<String, String>,
    pub returns: HashMap<String, String>,
    pub fields: HashMap<String, String>,
    pub fns: HashMap<String, Rc<FnDecl>>,
    pub classes: HashMap<String, Rc<ClassDecl>>,
    pub class_order: Vec<String>,
    // 💡 local_candidates は "qual.name"→型（qual は "" / fn / Class.method）
    pub local_candidates: HashMap<String, String>,
    pub local_deps: HashMap<String, HashSet<String>>,
    pub local_invalid: HashSet<String>,
    // 💡 param_calls は qual→呼び出しごとの実引数保証型
    pub param_calls: HashMap<String, Vec<HashMap<usize, GuaranteedType>>>,
    // 💡 return_exprs は qual→return 式の保証型
    pub return_exprs: HashMap<String, Vec<GuaranteedType>>,
    pub return_count: HashMap<String, usize>,
    // 💡 top_candidates はトップレベル変数の候補型（local_candidates に同居）
    pub top_deps: HashMap<String, HashSet<String>>,
    pub top_invalid: HashSet<String>,
    // 💡 param_typed / return_typed は解析後の確定結果
    pub param_typed: HashMap<String, Vec<bool>>,
    pub return_typed: HashSet<String>,
    pub top_typed: HashSet<String>,
    pub local_typed: HashSet<String>,
}

pub fn build_typed_info(prog: &Program) -> TypedInfo {
    let mut checker = crate::typecheck::Checker::new(prog);
    let _ = checker.check(prog);
    let mut info = TypedInfo {
        prog: prog.clone(),
        checker,
        inferred: infer_types(prog),
        returns: infer_return_types(prog),
        fields: infer_field_types(prog),
        fns: HashMap::new(),
        classes: HashMap::new(),
        class_order: Vec::new(),
        local_candidates: HashMap::new(),
        local_deps: HashMap::new(),
        local_invalid: HashSet::new(),
        param_calls: HashMap::new(),
        return_exprs: HashMap::new(),
        return_count: HashMap::new(),
        top_deps: HashMap::new(),
        top_invalid: HashSet::new(),
        param_typed: HashMap::new(),
        return_typed: HashSet::new(),
        top_typed: HashSet::new(),
        local_typed: HashSet::new(),
    };
    for s in &prog.stmts {
        match s {
            Node::Fn(f) => {
                info.fns.insert(f.name.clone(), f.clone());
            }
            Node::Class(c) => {
                if !info.classes.contains_key(&c.name) {
                    info.class_order.push(c.name.clone());
                }
                info.classes.insert(c.name.clone(), c.clone());
            }
            _ => {}
        }
    }
    info
}

impl TypedInfo {
    // 💡 chain は checker のクラス表で線形化する
    pub fn chain(&self, cls: &Rc<ClassDecl>) -> Vec<Rc<ClassDecl>> {
        self.checker.chain(cls)
    }

    // 💡 find_method は線形化順にメソッドと定義クラスを探す
    pub fn find_method(
        &self,
        cls: &Rc<ClassDecl>,
        name: &str,
    ) -> Option<(Rc<FnDecl>, Rc<ClassDecl>)> {
        self.checker.find_method(cls, name)
    }

    // 💡 fn_qual は生成される関数名から解析キー（qual）を求める
    pub fn fn_qual(&self, f: &FnDecl) -> String {
        if self.fns.contains_key(&f.name) {
            return f.name.clone();
        }
        if self.classes.contains_key(&f.name) {
            return format!("{}.init", f.name);
        }
        // 💡 lowering 済みメソッド Class_method
        for class_name in &self.class_order {
            let cls = &self.classes[class_name];
            if let Some(method) = f.name.strip_prefix(&format!("{}_", class_name)) {
                for m in &cls.methods {
                    if m.name == method {
                        return format!("{}.{}", class_name, method);
                    }
                }
                // 💡 継承で平坦化されたメソッドは定義クラス側の qual を探す
                for other_name in &self.class_order {
                    let other = &self.classes[other_name];
                    for m in &other.methods {
                        if m.name == method {
                            return format!("{}.{}", other.name, method);
                        }
                    }
                }
                return format!("{}.{}", class_name, method);
            }
        }
        f.name.clone()
    }

    // 💡 source_fn は qual に対応する元の関数・メソッドを返す
    pub fn source_fn(&self, qual: &str) -> (Option<Rc<FnDecl>>, Option<Rc<ClassDecl>>) {
        if let Some(f) = self.fns.get(qual) {
            return (Some(f.clone()), None);
        }
        if let Some(i) = qual.rfind('.') {
            if i > 0 {
                if let Some(cls) = self.classes.get(&qual[..i]) {
                    for x in self.chain(cls) {
                        for m in &x.methods {
                            if m.name == &qual[i + 1..] {
                                return (Some(m.clone()), Some(x.clone()));
                            }
                        }
                    }
                }
            }
        }
        (None, None)
    }
}

#[derive(Clone, Default)]
pub struct FnSig {
    pub qual: String,
    // 💡 param_types は型付けする引数の UniLang 型（しない引数は ""）
    pub param_types: Vec<String>,
    // 💡 return_type は型付けする戻り値型（しない場合は ""）
    pub return_type: String,
    // 💡 type_params はシグネチャへ出す型パラメータ（使用分のみ）
    pub type_params: Vec<String>,
    // 💡 raw_params は注釈・推定を含む全引数型（検査・推定用）
    pub raw_params: Vec<String>,
    pub raw_return: String,
}

impl TypedInfo {
    // 💡 raw_signature は注釈・推定による引数・戻り値型を返す（lowering 済み関数用）
    pub fn raw_signature(
        &self,
        f: &FnDecl,
    ) -> (String, Vec<String>, String, Vec<String>) {
        let qual = self.fn_qual(f);
        let (src, cls) = self.source_fn(&qual);
        let mut raw_params = vec![String::new(); f.params.len()];
        for i in 0..f.params.len() {
            if i < f.param_types.len() && !f.param_types[i].is_empty() {
                raw_params[i] = normalize_type(&f.param_types[i]);
            }
        }
        if let Some(src) = &src {
            let offset = f.params.len().saturating_sub(src.params.len());
            for (i, p) in src.params.iter().enumerate() {
                let idx = i + offset;
                if idx >= raw_params.len() {
                    continue;
                }
                if raw_params[idx].is_empty() {
                    if i < src.param_types.len() && !src.param_types[i].is_empty() {
                        raw_params[idx] = normalize_type(&src.param_types[i]);
                    } else if let Some(t) = self.inferred.get(&format!("{}.{}", qual, p)) {
                        raw_params[idx] = t.clone();
                    }
                }
            }
            if offset > 0 {
                if let Some(cls) = &cls {
                    // 💡 _this はインスタンス辞書型
                    raw_params[0] = cls.name.clone();
                    if !cls.type_params.is_empty() {
                        raw_params[0] += &format!("<{}>", cls.type_params.join(","));
                    }
                }
            }
            let mut raw_return = String::new();
            if !src.return_type.is_empty() {
                raw_return = normalize_type(&src.return_type);
            } else if let Some(t) = self.returns.get(&qual) {
                raw_return = t.clone();
            }
            let mut type_params = f.type_params.clone();
            if let Some(cls) = &cls {
                for tp in &cls.type_params {
                    if !type_params.contains(tp) {
                        type_params.push(tp.clone());
                    }
                }
            }
            if qual == format!("{}.init", cls_name_of(&qual)) {
                if let Some(cls) = &cls {
                    raw_return = cls.name.clone();
                    if !cls.type_params.is_empty() {
                        raw_return += &format!("<{}>", cls.type_params.join(","));
                    }
                }
            }
            return (qual, raw_params, raw_return, type_params);
        }
        let raw_return = if !f.return_type.is_empty() {
            normalize_type(&f.return_type)
        } else {
            String::new()
        };
        (qual, raw_params, raw_return, f.type_params.clone())
    }

    // 💡 signature_for は対象ターゲットで型付けするシグネチャを返す
    pub fn signature_for(&self, f: &FnDecl, target: &str) -> FnSig {
        let qual = self.fn_qual(f);
        self.signature_for_qual(f, &qual, target)
    }

    pub fn signature_for_qual(&self, f: &FnDecl, qual: &str, target: &str) -> FnSig {
        let (_, mut raw_params, mut raw_return, mut type_params) = self.raw_signature(f);
        // 💡 qual 指定時は元の関数・メソッドから型を取り直す
        let (src, cls) = self.source_fn(qual);
        if let Some(src) = &src {
            let offset = f.params.len().saturating_sub(src.params.len());
            for (i, param) in src.params.iter().enumerate() {
                let idx = i + offset;
                if idx >= raw_params.len() {
                    continue;
                }
                if i < src.param_types.len() && !src.param_types[i].is_empty() {
                    raw_params[idx] = normalize_type(&src.param_types[i]);
                } else if let Some(t) = self.inferred.get(&format!("{}.{}", qual, param)) {
                    raw_params[idx] = t.clone();
                }
            }
            if offset > 0 {
                if let Some(cls) = &cls {
                    raw_params[0] = cls.name.clone();
                    if !cls.type_params.is_empty() {
                        raw_params[0] += &format!("<{}>", cls.type_params.join(","));
                    }
                }
            }
            if !src.return_type.is_empty() {
                raw_return = normalize_type(&src.return_type);
            } else if let Some(t) = self.returns.get(qual) {
                raw_return = t.clone();
            }
            if qual.ends_with(".init") {
                if let Some(cls) = &cls {
                    raw_return = cls.name.clone();
                    if !cls.type_params.is_empty() {
                        raw_return += &format!("<{}>", cls.type_params.join(","));
                    }
                }
            }
            type_params = f.type_params.clone();
            if let Some(cls) = &cls {
                for tp in &cls.type_params {
                    if !tp_set_contains(&type_params, tp) {
                        type_params.push(tp.clone());
                    }
                }
            }
        }
        let mut sig = FnSig {
            qual: qual.to_string(),
            raw_params: raw_params.clone(),
            raw_return: raw_return.clone(),
            ..Default::default()
        };
        sig.param_types = vec![String::new(); raw_params.len()];
        let offset = match &src {
            Some(src) => f.params.len().saturating_sub(src.params.len()),
            None => 0,
        };
        let generic_ok = self.generic_eligible(f, qual, target, &type_params);
        for (i, t) in raw_params.iter().enumerate() {
            if t.is_empty() {
                continue;
            }
            let mut typed = false;
            if i < offset {
                typed = true; // 💡 _this
            } else if let Some(src) = &src {
                let src_idx = i - offset;
                if src_idx < src.param_types.len() && !src.param_types[src_idx].is_empty() {
                    typed = true;
                } else if let Some(typed_list) = self.param_typed.get(qual) {
                    if src_idx < typed_list.len() && typed_list[src_idx] {
                        typed = true;
                    }
                }
            } else if i < f.param_types.len() && !f.param_types[i].is_empty() {
                typed = true;
            }
            if typed && self.target_eligible(target, t, &type_params, generic_ok) {
                sig.param_types[i] = t.clone();
            }
        }
        // 💡 戻り値は fallthrough（null 返し）がある場合は汎用型へ戻す
        if !raw_return.is_empty() && ends_with_exit(&f.body) {
            let mut typed = false;
            if let Some(src) = &src {
                if !src.return_type.is_empty() {
                    typed = true;
                }
            }
            if self.return_typed.contains(qual) {
                typed = true;
            }
            if qual.ends_with(".init") {
                typed = true;
            }
            if typed && self.target_eligible(target, &raw_return, &type_params, generic_ok) {
                sig.return_type = raw_return.clone();
            }
        }
        // 💡 使用されている型パラメータだけをシグネチャへ出す
        if generic_ok {
            let mut used: HashSet<String> = HashSet::new();
            for t in &sig.param_types {
                for tp in &type_params {
                    let mut set = HashSet::new();
                    set.insert(tp.clone());
                    if type_contains_param(t, &set) {
                        used.insert(tp.clone());
                    }
                }
            }
            for tp in &type_params {
                let mut set = HashSet::new();
                set.insert(tp.clone());
                if type_contains_param(&sig.return_type, &set) {
                    used.insert(tp.clone());
                }
            }
            for tp in &type_params {
                if used.contains(tp) {
                    sig.type_params.push(tp.clone());
                }
            }
        }
        sig
    }

    // 💡 target_eligible は型を対象ターゲットの自然な型で表せるか返す
    pub fn target_eligible(
        &self,
        target: &str,
        t: &str,
        type_params: &[String],
        generic_ok: bool,
    ) -> bool {
        let t = normalize_type(t);
        if t.is_empty() || t == "unknown" || t == "any" {
            return false;
        }
        let (base, args) = type_base_args(&t);
        let tp_set = type_param_set(type_params);
        if tp_set.contains(&base) {
            return generic_ok && target != "c";
        }
        match base.as_str() {
            "int" | "float" | "string" | "bool" => true,
            "null" | "void" => target == "typescript",
            "list" => match target {
                "typescript" | "go" | "java" | "csharp" | "kotlin" | "swift" => {
                    if args.is_empty() {
                        return true;
                    }
                    self.target_eligible(target, &args[0], type_params, generic_ok)
                        || args[0] == "unknown"
                        || args[0] == "any"
                }
                _ => false,
            },
            "dict" => match target {
                "typescript" | "go" | "java" | "csharp" | "kotlin" | "swift" => {
                    if args.len() < 2 {
                        return true;
                    }
                    self.target_eligible(target, &args[1], type_params, generic_ok)
                        || args[1] == "unknown"
                        || args[1] == "any"
                }
                _ => false,
            },
            _ => {
                if self.classes.contains_key(&base) {
                    return matches!(
                        target,
                        "typescript" | "go" | "java" | "csharp" | "kotlin" | "swift"
                    );
                }
                false
            }
        }
    }

    // 💡 generic_eligible はジェネリクスシグネチャを出せるか返す。
    // Rust/C++ は型パラメータ変数の汎用値としての使用を制限する。
    pub fn generic_eligible(
        &self,
        f: &FnDecl,
        qual: &str,
        target: &str,
        type_params: &[String],
    ) -> bool {
        if type_params.is_empty() {
            return true;
        }
        if target == "c" {
            return false;
        }
        if target != "rust" && target != "cpp" {
            return true;
        }
        // 💡 型パラメータ型の変数は return・同型代入・同型引数でのみ使える
        let (src, _) = self.source_fn(qual);
        let src: Rc<FnDecl> = match src {
            Some(s) => s,
            None => Rc::new(f.clone()),
        };
        let tp_set = type_param_set(type_params);
        let mut tp_vars: HashMap<String, String> = HashMap::new();
        for (i, p) in src.params.iter().enumerate() {
            if i < src.param_types.len() {
                let nt = normalize_type(&src.param_types[i]);
                if tp_set.contains(&nt) {
                    tp_vars.insert(p.clone(), nt);
                }
            }
        }
        let mut ok = true;
        fn walk_expr(
            info: &TypedInfo,
            n: &Node,
            allowed: bool,
            tp_vars: &HashMap<String, String>,
            ok: &mut bool,
        ) {
            match n {
                Node::Ident(name) => {
                    if tp_vars.contains_key(name) && !allowed {
                        *ok = false;
                    }
                }
                Node::Call { name, args, .. } => {
                    // 💡 同じ型パラメータ引数への受け渡しだけ許可する
                    let callee = info.fns.get(name);
                    for (i, a) in args.iter().enumerate() {
                        let mut arg_allowed = false;
                        if let Some(callee) = callee {
                            if i < callee.param_types.len() {
                                if let Node::Ident(id) = a {
                                    if let Some(tp) = tp_vars.get(id) {
                                        if !tp.is_empty()
                                            && normalize_type(&callee.param_types[i]) == *tp
                                        {
                                            arg_allowed = true;
                                        }
                                    }
                                }
                            }
                        }
                        walk_expr(info, a, arg_allowed, tp_vars, ok);
                    }
                }
                Node::Binary { l, r, .. } => {
                    walk_expr(info, l, false, tp_vars, ok);
                    walk_expr(info, r, false, tp_vars, ok);
                }
                Node::Unary { v, .. } => walk_expr(info, v, false, tp_vars, ok),
                Node::Index { obj, idx } => {
                    walk_expr(info, obj, false, tp_vars, ok);
                    walk_expr(info, idx, false, tp_vars, ok);
                }
                Node::Member { obj, .. } => walk_expr(info, obj, false, tp_vars, ok),
                Node::MethodCall { obj, args, .. } => {
                    walk_expr(info, obj, false, tp_vars, ok);
                    for a in args {
                        walk_expr(info, a, false, tp_vars, ok);
                    }
                }
                Node::List(elems) => {
                    for e in elems {
                        walk_expr(info, e, false, tp_vars, ok);
                    }
                }
                Node::Dict { vals, .. } => {
                    for v in vals {
                        walk_expr(info, v, false, tp_vars, ok);
                    }
                }
                Node::Await(v) => walk_expr(info, v, false, tp_vars, ok),
                _ => {}
            }
        }
        fn walk_stmts(
            info: &TypedInfo,
            stmts: &[Node],
            src: &FnDecl,
            type_params: &[String],
            tp_vars: &mut HashMap<String, String>,
            ok: &mut bool,
        ) {
            for s in stmts {
                match s {
                    Node::Let {
                        name, val, type_, ..
                    } => {
                        if let Node::Ident(id) = val.as_ref() {
                            if let Some(tp) = tp_vars.get(id).cloned() {
                                if !tp.is_empty() {
                                    tp_vars.insert(name.clone(), tp);
                                    continue;
                                }
                            }
                        }
                        walk_expr(info, val, false, tp_vars, ok);
                        let tp_set = type_param_set(type_params);
                        if tp_set.contains(&normalize_type(type_)) {
                            // 💡 注釈付き T ローカルへの汎用値代入は変換できない
                            *ok = false;
                        }
                    }
                    Node::Assign { target, val } => {
                        let mut handled = false;
                        if let Node::Ident(id) = target.as_ref() {
                            if let Some(tp) = tp_vars.get(id).cloned() {
                                handled = true;
                                match val.as_ref() {
                                    Node::Ident(rhs) => {
                                        if tp_vars.get(rhs) != Some(&tp) {
                                            *ok = false;
                                        }
                                    }
                                    _ => *ok = false,
                                }
                            }
                        }
                        if !handled {
                            walk_expr(info, target, false, tp_vars, ok);
                            walk_expr(info, val, false, tp_vars, ok);
                        }
                    }
                    Node::Return { val } => {
                        let val_node: &Node = match val {
                            Some(v) => v,
                            None => &Node::Null,
                        };
                        if let Node::Ident(id) = val_node {
                            if tp_vars.contains_key(id) {
                                // 💡 そのまま返す形だけ許可
                                continue;
                            }
                        }
                        if let Node::Call { name, .. } = val_node {
                            walk_expr(info, val_node, false, tp_vars, ok);
                            // 💡 戻り値が同じ型パラメータの呼び出しは許可する
                            let allowed = match info.fns.get(name) {
                                Some(callee) => tp_set_contains(
                                    type_params,
                                    &normalize_type(&callee.return_type),
                                ),
                                None => false,
                            };
                            if !allowed
                                && !src.return_type.is_empty()
                                && tp_set_contains(
                                    type_params,
                                    &normalize_type(&src.return_type),
                                )
                            {
                                *ok = false;
                            }
                        } else {
                            walk_expr(info, val_node, false, tp_vars, ok);
                            if !src.return_type.is_empty()
                                && tp_set_contains(
                                    type_params,
                                    &normalize_type(&src.return_type),
                                )
                            {
                                *ok = false;
                            }
                        }
                    }
                    Node::ExprStmt { val } => walk_expr(info, val, false, tp_vars, ok),
                    Node::If { cond, then, else_ } => {
                        walk_expr(info, cond, false, tp_vars, ok);
                        walk_stmts(info, then, src, type_params, tp_vars, ok);
                        walk_stmts(info, else_, src, type_params, tp_vars, ok);
                    }
                    Node::While { cond, body } => {
                        walk_expr(info, cond, false, tp_vars, ok);
                        walk_stmts(info, body, src, type_params, tp_vars, ok);
                    }
                    Node::For { iter, body, .. } => {
                        walk_expr(info, iter, false, tp_vars, ok);
                        walk_stmts(info, body, src, type_params, tp_vars, ok);
                    }
                    Node::Throw(v) => walk_expr(info, v, false, tp_vars, ok),
                    Node::Try {
                        body,
                        catch,
                        finally,
                        ..
                    } => {
                        walk_stmts(info, body, src, type_params, tp_vars, ok);
                        walk_stmts(info, catch, src, type_params, tp_vars, ok);
                        walk_stmts(info, finally, src, type_params, tp_vars, ok);
                    }
                    _ => {}
                }
            }
        }
        walk_stmts(self, &f.body, &src, type_params, &mut tp_vars, &mut ok);
        ok
    }

    // 💡 local_type_for はローカル変数を型付けする場合の型を返す
    pub fn local_type_for(
        &self,
        qual: &str,
        name: &str,
        target: &str,
        type_params: &[String],
    ) -> String {
        let key = if qual.is_empty() {
            if !self.top_typed.contains(name) {
                return String::new();
            }
            name.to_string()
        } else {
            let key = format!("{}.{}", qual, name);
            if !self.local_typed.contains(&key) {
                return String::new();
            }
            key
        };
        let t = match self.local_candidates.get(&key) {
            Some(t) if !t.is_empty() => t.clone(),
            _ => return String::new(),
        };
        let generic_ok = (target != "c" && target != "rust" && target != "cpp")
            || !type_contains_param(&t, &type_param_set(type_params));
        if self.target_eligible(target, &t, type_params, generic_ok) {
            return t;
        }
        String::new()
    }

    // 💡 global_type_for は静的フィールド用グローバル変数の型を返す
    pub fn global_type_for(&self, name: &str, target: &str) -> String {
        // 💡 Class_field 形式から Class.field を探す
        for class_name in &self.class_order {
            if let Some(field) = name.strip_prefix(&format!("{}_", class_name)) {
                if let Some(t) = self.fields.get(&format!("{}.{}", class_name, field)) {
                    // 💡 注釈由来かどうかは生成側の Let.Type で判定するため候補だけ返す
                    if self.target_eligible(target, t, &[], false) {
                        return t.clone();
                    }
                }
                if let Some(t) = self.inferred.get(&format!("{}.{}", class_name, field)) {
                    if self.target_eligible(target, t, &[], false) {
                        return t.clone();
                    }
                }
            }
        }
        String::new()
    }

    // 💡 call_param_types は呼び出し先の型付け引数型を返す（通常関数・コンストラクタ・静的メソッド）。
    // 型パラメータは呼び出し側の型引数・推定で置換し、解決できない分は変換しない。
    pub fn call_param_types(&self, name: &str, target: &str) -> Vec<String> {
        self.call_param_types_for_call(name, &[], &[], &HashMap::new(), target)
    }

    pub fn call_param_types_for_call(
        &self,
        name: &str,
        type_args: &[String],
        args: &[Node],
        vars: &HashMap<String, String>,
        target: &str,
    ) -> Vec<String> {
        let subst = |info: &TypedInfo,
                     param_types: &[String],
                     bindings: &HashMap<String, String>|
         -> Vec<String> {
            let mut out = vec![String::new(); param_types.len()];
            for (i, t) in param_types.iter().enumerate() {
                if t.is_empty() {
                    continue;
                }
                let resolved = subst_type(t, bindings);
                if type_contains_param(&resolved, &all_type_params(&info.prog)) {
                    continue;
                }
                out[i] = resolved;
            }
            out
        };
        if let Some(f) = self.fns.get(name).cloned() {
            let bindings =
                self.static_bindings(&f.type_params, type_args, &f.param_types, args, vars, &HashSet::new());
            return subst(self, &self.signature_for(&f, target).param_types, &bindings);
        }
        if let Some(cls) = self.classes.get(name).cloned() {
            let init = self.find_method(&cls, "init");
            let mut fake = FnDecl {
                name: cls.name.clone(),
                type_params: cls.type_params.clone(),
                return_type: cls.name.clone(),
                ..Default::default()
            };
            let mut param_types: Vec<String> = Vec::new();
            if let Some((init, _)) = &init {
                fake.params = init.params.clone();
                fake.param_types = init.param_types.clone();
                fake.body = init.body.clone();
                param_types = init.param_types.clone();
            }
            let bindings =
                self.static_bindings(&cls.type_params, type_args, &param_types, args, vars, &HashSet::new());
            return subst(
                self,
                &self
                    .signature_for_qual(&fake, &format!("{}.init", cls.name), target)
                    .param_types,
                &bindings,
            );
        }
        // 💡 lowering 済み静的メソッド Class_method
        for class_name in &self.class_order {
            let cls = self.classes[class_name].clone();
            if let Some(method) = name.strip_prefix(&format!("{}_", class_name)) {
                for x in self.chain(&cls) {
                    for m in &x.methods {
                        if m.name == method {
                            let mut params = vec!["_this".to_string()];
                            params.extend(m.params.iter().cloned());
                            let mut param_types = vec![x.name.clone()];
                            param_types.extend(m.param_types.iter().cloned());
                            let fake = FnDecl {
                                name: name.to_string(),
                                params,
                                param_types,
                                return_type: m.return_type.clone(),
                                type_params: m.type_params.clone(),
                                body: m.body.clone(),
                                ..Default::default()
                            };
                            return subst(
                                self,
                                &self
                                    .signature_for_qual(
                                        &fake,
                                        &format!("{}.{}", x.name, method),
                                        target,
                                    )
                                    .param_types,
                                &HashMap::new(),
                            );
                        }
                    }
                }
            }
        }
        Vec::new()
    }

    // 💡 method_param_types は __callMethod 経由メソッドの型付け引数型を返す
    pub fn method_param_types(
        &self,
        obj: &Node,
        method: &str,
        vars: &HashMap<String, String>,
        target: &str,
    ) -> Vec<String> {
        let recv_type = self.estimate_expr_type(obj, vars, &HashSet::new());
        let (base, _) = type_base_args(&recv_type);
        let cls = match self.classes.get(&base) {
            Some(c) => c.clone(),
            None => return Vec::new(),
        };
        let (m, defining) = match self.find_method(&cls, method) {
            Some(found) => found,
            None => return Vec::new(),
        };
        let mut params = vec!["_this".to_string()];
        params.extend(m.params.iter().cloned());
        let mut param_types = vec![defining.name.clone()];
        param_types.extend(m.param_types.iter().cloned());
        let fake = FnDecl {
            name: format!("{}_{}", defining.name, method),
            params,
            param_types,
            return_type: m.return_type.clone(),
            type_params: m.type_params.clone(),
            body: m.body.clone(),
            ..Default::default()
        };
        let sig =
            self.signature_for_qual(&fake, &format!("{}.{}", defining.name, method), target);
        if !sig.param_types.is_empty() {
            let (_, recv_args) = type_base_args(&recv_type);
            let mut bindings: HashMap<String, String> = HashMap::new();
            let inst = Instance::new(cls.clone());
            *inst.type_args.borrow_mut() = recv_args;
            if let Some(class_bindings) =
                class_bindings_for(&inst, &defining.name, &self.classes)
            {
                for (k, v) in class_bindings {
                    bindings.insert(k, v);
                }
            }
            let mut out = vec![String::new(); sig.param_types.len() - 1];
            for (i, t) in sig.param_types[1..].iter().enumerate() {
                if t.is_empty() {
                    continue;
                }
                let resolved = subst_type(t, &bindings);
                if type_contains_param(&resolved, &all_type_params(&self.prog)) {
                    continue;
                }
                out[i] = resolved;
            }
            return out;
        }
        Vec::new()
    }

    // 💡 method_signature はメソッドの型付けシグネチャを返す（ディスパッチ用）
    pub fn method_signature(&self, cls: &ClassDecl, m: &FnDecl, target: &str) -> FnSig {
        let mut params = vec!["_this".to_string()];
        params.extend(m.params.iter().cloned());
        let mut param_types = vec![cls.name.clone()];
        param_types.extend(m.param_types.iter().cloned());
        let fake = FnDecl {
            name: format!("{}_{}", cls.name, m.name),
            params,
            param_types,
            return_type: m.return_type.clone(),
            type_params: m.type_params.clone(),
            body: m.body.clone(),
            ..Default::default()
        };
        // 💡 継承メソッドの推定型は定義クラス側 qual にあるためそちらで引く
        let mut qual = format!("{}.{}", cls.name, m.name);
        if let (_, Some(defining)) = self.source_fn(&qual) {
            qual = format!("{}.{}", defining.name, m.name);
        }
        self.signature_for_qual(&fake, &qual, target)
    }
}

pub fn cls_name_of(qual: &str) -> String {
    if let Some(i) = qual.rfind('.') {
        if i > 0 {
            return qual[..i].to_string();
        }
    }
    qual.to_string()
}

pub fn tp_set_contains(type_params: &[String], t: &str) -> bool {
    type_params.iter().any(|tp| tp == t)
}

// 💡 builtin_type は組み込み型名かどうかを返す
pub fn builtin_type(base: &str) -> bool {
    matches!(
        base,
        "int" | "float" | "string" | "bool" | "null" | "list" | "dict" | "any" | "unknown"
            | "void"
    )
}

impl TypedInfo {
    // 💡 all_type_params はプログラム全体の型パラメータ集合を返す
    pub fn all_type_params(&self) -> std::collections::HashSet<String> {
        crate::runtimecheck::all_type_params(&self.prog)
    }
}
