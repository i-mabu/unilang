// 📌 ジェネリクス実行時検査と生成用型情報
use crate::ast::{ClassDecl, Node, Program};
use crate::interp::{EvalError, Instance, Value};
use crate::typecheck::{is_numeric, normalize_type, num_type, subst_type, type_base_args, type_param_set, unify_elem};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub type Classes = HashMap<String, Rc<ClassDecl>>;

// 💡 runtime_type_name は実行時値の型名を返す（検査エラーメッセージ用）
pub fn runtime_type_name(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(_) => "bool".to_string(),
        Value::Num(x) => {
            if *x == x.trunc() && !x.is_infinite() {
                "int".to_string()
            } else {
                "float".to_string()
            }
        }
        Value::Str(_) => "string".to_string(),
        Value::List(_) => "list".to_string(),
        Value::Map(_) => "dict".to_string(),
        Value::Instance(inst) => {
            let args = inst.type_args.borrow();
            if !args.is_empty() {
                format!("{}<{}>", inst.class.name, args.join(","))
            } else {
                inst.class.name.clone()
            }
        }
        Value::Task(_) => "task".to_string(),
        Value::Super(_) => "*main.SuperRef".to_string(),
    }
}

// 💡 type_contains_param は型中に未解決の型パラメータが含まれるか返す
pub fn type_contains_param(t: &str, type_params: &HashSet<String>) -> bool {
    let (base, args) = type_base_args(t);
    if type_params.contains(&base) {
        return true;
    }
    args.iter().any(|a| type_contains_param(a, type_params))
}

// 💡 all_type_params はプログラム中の全型パラメータ名を集める
pub fn all_type_params(prog: &Program) -> HashSet<String> {
    let mut out = HashSet::new();
    for s in &prog.stmts {
        match s {
            Node::Fn(f) => {
                for p in &f.type_params {
                    out.insert(p.clone());
                }
            }
            Node::Class(c) => {
                for p in &c.type_params {
                    out.insert(p.clone());
                }
                for m in &c.methods {
                    for p in &m.type_params {
                        out.insert(p.clone());
                    }
                }
            }
            _ => {}
        }
    }
    out
}

// 💡 class_bindings_for はインスタンスから対象クラスの型パラメータ束縛を求める。
// 継承時は親への型引数（extends Box<int> 等）を辿って置換する。
pub fn class_bindings_for(
    inst: &Instance,
    target: &str,
    classes: &Classes,
) -> Option<HashMap<String, String>> {
    let mut start: HashMap<String, String> = HashMap::new();
    {
        let args = inst.type_args.borrow();
        for (i, tp) in inst.class.type_params.iter().enumerate() {
            if i < args.len() && !args[i].is_empty() {
                start.insert(tp.clone(), normalize_type(&args[i]));
            }
        }
    }
    let mut queue: Vec<(Rc<ClassDecl>, HashMap<String, String>)> =
        vec![(inst.class.clone(), start)];
    let mut seen: HashSet<String> = HashSet::new();
    while !queue.is_empty() {
        let (cls, bindings) = queue.remove(0);
        if seen.contains(&cls.name) {
            continue;
        }
        seen.insert(cls.name.clone());
        if cls.name == target {
            return Some(bindings);
        }
        for (i, parent_name) in cls.parent_names().iter().enumerate() {
            let parent = match classes.get(parent_name) {
                Some(p) => p.clone(),
                None => continue,
            };
            let mut pb: HashMap<String, String> = HashMap::new();
            if i < cls.parent_type_args.len() {
                for (j, tp) in parent.type_params.iter().enumerate() {
                    if j < cls.parent_type_args[i].len() {
                        pb.insert(
                            tp.clone(),
                            subst_type(&cls.parent_type_args[i][j], &bindings),
                        );
                    }
                }
            }
            queue.push((parent, pb));
        }
    }
    None
}

// 💡 type_name_compatible は型名同士の代入互換（実行時束縛の照合用）
pub fn type_name_compatible(want: &str, got: &str, classes: &Classes) -> bool {
    let want = normalize_type(want);
    let got = normalize_type(got);
    if want.is_empty()
        || got.is_empty()
        || want == "unknown"
        || got == "unknown"
        || want == "any"
        || got == "any"
    {
        return true;
    }
    if want == got {
        return true;
    }
    if want == "float" && got == "int" {
        return true;
    }
    let (wb, wa) = type_base_args(&want);
    let (gb, ga) = type_base_args(&got);
    if wb == gb {
        if wa.is_empty() || ga.is_empty() {
            return true;
        }
        if wa.len() != ga.len() {
            return false;
        }
        return wa
            .iter()
            .zip(ga.iter())
            .all(|(a, b)| type_name_compatible(a, b, classes));
    }
    if let Some(got_cls) = classes.get(&gb) {
        // 💡 サブクラス→親クラスは可（型引数は親束縛で照合する）
        let inst = Instance::new(got_cls.clone());
        if !ga.is_empty() {
            *inst.type_args.borrow_mut() = ga.clone();
        }
        if let Some(bindings) = class_bindings_for(&inst, &wb, classes) {
            if wa.is_empty() {
                return true;
            }
            let parent = match classes.get(&wb) {
                Some(p) => p,
                None => return false,
            };
            if wa.len() != parent.type_params.len() {
                return false;
            }
            for (i, tp) in parent.type_params.iter().enumerate() {
                if let Some(bound) = bindings.get(tp) {
                    if !bound.is_empty()
                        && bound != "unknown"
                        && !type_name_compatible(&wa[i], bound, classes)
                    {
                        return false;
                    }
                }
            }
            return true;
        }
    }
    false
}

// 💡 value_matches_type は実行時値が型に一致するか返す。
// 未解決の型パラメータ・unknown・any は通す（消去された範囲）。
pub fn value_matches_type(
    v: &Value,
    want: &str,
    classes: &Classes,
    type_params: &HashSet<String>,
) -> bool {
    let want = normalize_type(want);
    if want.is_empty() || want == "unknown" || want == "any" {
        return true;
    }
    let (base, args) = type_base_args(&want);
    if type_params.contains(&base) {
        return true;
    }
    match base.as_str() {
        "int" => match v {
            Value::Num(f) => *f == f.trunc() && !f.is_infinite(),
            _ => false,
        },
        "float" => matches!(v, Value::Num(_)),
        "string" => matches!(v, Value::Str(_)),
        "bool" => matches!(v, Value::Bool(_)),
        "null" | "void" => matches!(v, Value::Null),
        "list" => match v {
            Value::List(xs) => {
                if args.is_empty() {
                    return true;
                }
                xs.borrow()
                    .iter()
                    .all(|e| value_matches_type(e, &args[0], classes, type_params))
            }
            _ => false,
        },
        "dict" => {
            // 💡 インスタンスは辞書としても扱える（フィールド参照と同等）
            let map = match v {
                Value::Map(m) => m.clone(),
                Value::Instance(inst) => inst.fields.clone(),
                _ => return false,
            };
            if args.len() < 2 {
                return true;
            }
            let m = map.borrow();
            m.keys.iter().all(|k| {
                let val = m.vals.get(k).cloned().unwrap_or(Value::Null);
                value_matches_type(&val, &args[1], classes, type_params)
            })
        }
        _ => {
            // 💡 クラス型: インスタンスのクラス（サブクラス含む）と型引数束縛を照合する
            let inst = match v {
                Value::Instance(inst) => inst,
                _ => return false,
            };
            let bindings = match class_bindings_for(inst, &base, classes) {
                Some(b) => b,
                None => return false,
            };
            if args.is_empty() {
                return true;
            }
            let cls = match classes.get(&base) {
                Some(c) => c,
                None => return false,
            };
            if args.len() != cls.type_params.len() {
                return false;
            }
            for (i, tp) in cls.type_params.iter().enumerate() {
                match bindings.get(tp) {
                    // 💡 束縛不明（型引数なし生成等）は通す
                    None => continue,
                    Some(bound) if bound.is_empty() || bound == "unknown" => continue,
                    Some(bound) => {
                        if !type_name_compatible(&args[i], bound, classes) {
                            return false;
                        }
                    }
                }
            }
            true
        }
    }
}

// 💡 check_value_type は不一致時に捕捉可能な型検査エラーを返す
pub fn check_value_type(
    v: &Value,
    want: &str,
    classes: &Classes,
    type_params: &HashSet<String>,
) -> Result<(), EvalError> {
    if value_matches_type(v, want, classes, type_params) {
        return Ok(());
    }
    Err(EvalError::Thrown(Value::Str(format!(
        "型検査エラー: 期待 {}、実際 {}",
        normalize_type(want),
        runtime_type_name(v)
    ))))
}

// 💡 infer_type_from_value は実行時値から型名を推定する（束縛推定用）
pub fn infer_type_from_value(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(_) => "bool".to_string(),
        Value::Num(x) => num_type(*x),
        Value::Str(_) => "string".to_string(),
        Value::List(xs) => {
            let mut elem = String::new();
            for e in xs.borrow().iter() {
                elem = unify_elem(&elem, &infer_type_from_value(e));
            }
            if elem.is_empty() || elem == "unknown" || elem == "null" {
                "list".to_string()
            } else {
                format!("list<{}>", elem)
            }
        }
        Value::Map(m) => {
            let m = m.borrow();
            let mut elem = String::new();
            for k in &m.keys {
                let val = m.vals.get(k).cloned().unwrap_or(Value::Null);
                elem = unify_elem(&elem, &infer_type_from_value(&val));
            }
            if elem.is_empty() || elem == "unknown" || elem == "null" {
                "dict".to_string()
            } else {
                format!("dict<string,{}>", elem)
            }
        }
        Value::Instance(inst) => {
            let args = inst.type_args.borrow();
            if !args.is_empty() {
                format!("{}<{}>", inst.class.name, args.join(","))
            } else {
                inst.class.name.clone()
            }
        }
        _ => "unknown".to_string(),
    }
}

// 💡 bind_from_value は型パターン（T / list<T> 等）と実行時値から束縛を推定する
pub fn bind_from_value(
    pattern: &str,
    v: &Value,
    bindings: &mut HashMap<String, String>,
    type_params: &HashSet<String>,
    classes: &Classes,
) -> Result<(), EvalError> {
    let pattern = normalize_type(pattern);
    if pattern.is_empty() {
        return Ok(());
    }
    if type_params.contains(&pattern) {
        let got = infer_type_from_value(v);
        if let Some(existing) = bindings.get(&pattern) {
            if !type_name_compatible(existing, &got, classes)
                || !type_name_compatible(&got, existing, classes)
            {
                return Err(EvalError::Thrown(Value::Str(format!(
                    "型検査エラー: 型パラメータ {} の束縛が一致しません: {} と {}",
                    pattern, existing, got
                ))));
            }
            return Ok(());
        }
        bindings.insert(pattern, got);
        return Ok(());
    }
    let (base, args) = type_base_args(&pattern);
    match base.as_str() {
        "list" => {
            if args.len() == 1 {
                if let Value::List(xs) = v {
                    let elems = xs.borrow().clone();
                    for e in &elems {
                        bind_from_value(&args[0], e, bindings, type_params, classes)?;
                    }
                }
            }
        }
        "dict" => {
            if args.len() == 2 {
                if let Value::Map(m) = v {
                    let m = m.borrow();
                    for k in &m.keys {
                        let val = m.vals.get(k).cloned().unwrap_or(Value::Null);
                        bind_from_value(&args[1], &val, bindings, type_params, classes)?;
                    }
                }
            }
        }
        _ => {
            if let Value::Instance(inst) = v {
                if !args.is_empty() {
                    if let Some(cls_bindings) = class_bindings_for(inst, &base, classes) {
                        if let Some(cls) = classes.get(&base) {
                            for (i, tp) in cls.type_params.iter().enumerate() {
                                if i < args.len() {
                                    if let Some(bound) = cls_bindings.get(tp) {
                                        if !bound.is_empty() {
                                            // 💡 Box<T> パターンの T へ実束縛を入れる
                                            if type_params.contains(&args[i]) {
                                                if let Some(existing) = bindings.get(&args[i]) {
                                                    if !type_name_compatible(
                                                        existing, bound, classes,
                                                    ) {
                                                        return Err(EvalError::Thrown(
                                                            Value::Str(format!(
                                                                "型検査エラー: 型パラメータ {} の束縛が一致しません: {} と {}",
                                                                args[i], existing, bound
                                                            )),
                                                        ));
                                                    }
                                                } else {
                                                    bindings
                                                        .insert(args[i].clone(), bound.clone());
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

// 💡 resolve_bindings は型引数・注釈・実引数から型パラメータ束縛を決める。
// caller_bindings で型引数中の型パラメータ（g<T> 等）を解決する。
pub fn resolve_bindings(
    what: &str,
    type_params: &[String],
    type_args: &[String],
    param_types: &[String],
    args: &[Value],
    caller_bindings: &HashMap<String, String>,
    classes: &Classes,
) -> Result<HashMap<String, String>, EvalError> {
    let mut bindings: HashMap<String, String> = HashMap::new();
    if !type_args.is_empty() {
        if type_args.len() != type_params.len() {
            return Err(EvalError::msg(format!(
                "{} の型引数が {} 件ですが、型パラメータは {} 件です",
                what,
                type_args.len(),
                type_params.len()
            )));
        }
        for (i, ta) in type_args.iter().enumerate() {
            bindings.insert(type_params[i].clone(), subst_type(ta, caller_bindings));
        }
        return Ok(bindings);
    }
    let tp_set = type_param_set(type_params);
    for (i, arg) in args.iter().enumerate() {
        if i < param_types.len() && !param_types[i].is_empty() {
            bind_from_value(&param_types[i], arg, &mut bindings, &tp_set, classes)?;
        }
    }
    Ok(bindings)
}

// 💡 check_call_values は引数列を注釈（束縛置換後）と照合する。
// 注釈が無い場合は型引数との位置対応で照合する（静的検査と同じ規則）。
pub fn check_call_values(
    type_params: &[String],
    type_args: &[String],
    param_types: &[String],
    args: &[Value],
    bindings: &HashMap<String, String>,
    classes: &Classes,
) -> Result<(), EvalError> {
    let has_annot = param_types.iter().any(|pt| !pt.is_empty());
    let tp_set = type_param_set(type_params);
    for (i, arg) in args.iter().enumerate() {
        if i < param_types.len() && !param_types[i].is_empty() {
            let want = subst_type(&param_types[i], bindings);
            check_value_type(arg, &want, classes, &tp_set)?;
            continue;
        }
        if !has_annot && !type_args.is_empty() && i < type_args.len() && i < type_params.len() {
            let mut want = subst_type(&type_args[i], bindings);
            // 💡 bindings は type_args 自身から作られるため want は解決済み型引数
            if let Some(bound) = bindings.get(&type_params[i]) {
                want = bound.clone();
            }
            check_value_type(arg, &want, classes, &tp_set)?;
        }
    }
    Ok(())
}

// 💡 enforced_field_types は注釈付き引数から代入されるフィールドの型を返す。
// リテラル等からの推定は動的な再代入を壊すため実行時検査の対象にしない。
pub fn enforced_field_types(cls: &Rc<ClassDecl>, classes: &Classes) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    let mut chain: Vec<Rc<ClassDecl>> = vec![cls.clone()];
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(cls.name.clone());
    let mut i = 0;
    while i < chain.len() {
        for name in chain[i].parent_names() {
            if let Some(parent) = classes.get(&name) {
                if seen.insert(name) {
                    chain.push(parent.clone());
                }
            }
        }
        i += 1;
    }
    // 💡 親から先に集め、子の定義で上書きする
    for c in chain.iter().rev() {
        for m in &c.methods {
            if m.static_ {
                continue;
            }
            let mut params: HashMap<String, String> = HashMap::new();
            for (j, p) in m.params.iter().enumerate() {
                if j < m.param_types.len() && !m.param_types[j].is_empty() {
                    params.insert(p.clone(), normalize_type(&m.param_types[j]));
                }
            }
            fn walk(
                stmts: &[Node],
                params: &HashMap<String, String>,
                out: &mut HashMap<String, String>,
            ) {
                for s in stmts {
                    match s {
                        Node::Assign { target, val } => {
                            if let Node::Member { obj, name } = &**target {
                                if let Node::Ident(id) = &**obj {
                                    if id == "this" {
                                        let t = annotated_expr_type(val, params);
                                        if !t.is_empty() {
                                            out.insert(name.clone(), t);
                                        }
                                    }
                                }
                            }
                        }
                        Node::If { then, else_, .. } => {
                            walk(then, params, out);
                            walk(else_, params, out);
                        }
                        Node::While { body, .. } => walk(body, params, out),
                        Node::For { body, .. } => walk(body, params, out),
                        Node::Try {
                            body,
                            catch,
                            finally,
                            ..
                        } => {
                            walk(body, params, out);
                            walk(catch, params, out);
                            walk(finally, params, out);
                        }
                        _ => {}
                    }
                }
            }
            walk(&m.body, &params, &mut out);
        }
    }
    out
}

// 💡 annotated_expr_type は注釈付き変数を根拠に型が決まる式だけ型を返す
pub fn annotated_expr_type(n: &Node, vars: &HashMap<String, String>) -> String {
    match n {
        Node::Ident(name) => vars.get(name).cloned().unwrap_or_default(),
        Node::Binary { op, l, r } => {
            let lt = annotated_expr_type(l, vars);
            let rt = annotated_expr_type(r, vars);
            match op.as_str() {
                "&&" | "||" | "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                    if !lt.is_empty() || !rt.is_empty() {
                        return "bool".to_string();
                    }
                }
                "+" => {
                    if lt == "string" || rt == "string" {
                        return "string".to_string();
                    }
                    if is_numeric(&lt) && is_numeric(&rt) {
                        return unify_elem(&lt, &rt);
                    }
                    if is_numeric(&lt) {
                        return lt;
                    }
                    if is_numeric(&rt) {
                        return rt;
                    }
                }
                "-" | "*" | "%" => {
                    if is_numeric(&lt) {
                        return lt;
                    }
                    if is_numeric(&rt) {
                        return rt;
                    }
                }
                "/" => {
                    if is_numeric(&lt) || is_numeric(&rt) {
                        return "float".to_string();
                    }
                }
                _ => {}
            }
            String::new()
        }
        Node::Unary { op, v } => {
            if op == "!" {
                if !annotated_expr_type(v, vars).is_empty() {
                    return "bool".to_string();
                }
                return String::new();
            }
            annotated_expr_type(v, vars)
        }
        Node::Index { obj, .. } => {
            let obj_type = annotated_expr_type(obj, vars);
            let (base, args) = type_base_args(&obj_type);
            if base == "list" && !args.is_empty() {
                return args[0].clone();
            }
            if base == "dict" && args.len() > 1 {
                return args[1].clone();
            }
            if base == "string" {
                return "string".to_string();
            }
            String::new()
        }
        _ => String::new(),
    }
}

// 💡 unify_type は推定型同士を統合する（不一致は unknown）
pub fn unify_type(a: &str, b: &str) -> String {
    let a = normalize_type(a);
    let b = normalize_type(b);
    if a.is_empty() || a == "unknown" {
        return b;
    }
    if b.is_empty() || b == "unknown" {
        return a;
    }
    if a == b {
        return a;
    }
    if is_numeric(&a) && is_numeric(&b) {
        return "float".to_string();
    }
    let (ab, aa) = type_base_args(&a);
    let (bb, ba) = type_base_args(&b);
    if ab == bb && aa.len() == ba.len() && !aa.is_empty() {
        let mut args: Vec<String> = Vec::with_capacity(aa.len());
        for i in 0..aa.len() {
            let u = unify_type(&aa[i], &ba[i]);
            if u == "unknown" {
                return "unknown".to_string();
            }
            args.push(u);
        }
        return format!("{}<{}>", ab, args.join(","));
    }
    "unknown".to_string()
}
