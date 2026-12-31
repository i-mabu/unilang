#[derive(Clone, Debug)]
enum V { Null, Bool(bool), Num(f64), Str(String), List(std::rc::Rc<std::cell::RefCell<Vec<V>>>), Dict(std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, V>>>) }
fn s(v: &V) -> String {
    match v {
        V::Null => "null".to_string(),
        V::Bool(b) => b.to_string(),
        V::Num(n) => if n.fract() == 0.0 { format!("{}", *n as i64) } else { format!("{}", n) },
        V::Str(x) => x.clone(),
        V::List(xs) => format!("[{}]", xs.borrow().iter().map(|e| s(e)).collect::<Vec<_>>().join(", ")),
        V::Dict(m) => if m.borrow().contains_key("__uni_lambda") && m.borrow().contains_key("__uni_env") { "<lambda>".to_string() } else { format!("{{{}}}", m.borrow().iter().filter(|(k, _)| !k.starts_with("_uni_priv_")).map(|(k, e)| format!("{}: {}", k, s(e))).collect::<Vec<_>>().join(", ")) },
    }
}
fn num(v: &V) -> f64 { match v { V::Num(n) => *n, V::Str(x) => x.parse().unwrap_or(0.0), _ => 0.0 } }
fn truthy(v: &V) -> bool { match v { V::Null => false, V::Bool(b) => *b, V::Num(n) => *n != 0.0, V::Str(x) => !x.is_empty(), _ => true } }
fn printv(args: Vec<V>) -> V { println!("{}", args.iter().map(|a| s(a)).collect::<Vec<_>>().join(" ")); V::Null }
fn add(a: V, b: V) -> V { if matches!(a, V::Str(_)) || matches!(b, V::Str(_)) { V::Str(s(&a) + &s(&b)) } else { V::Num(num(&a) + num(&b)) } }
fn sub(a: V, b: V) -> V { V::Num(num(&a) - num(&b)) }
fn mul(a: V, b: V) -> V { V::Num(num(&a) * num(&b)) }
fn div(a: V, b: V) -> V { V::Num(num(&a) / num(&b)) }
fn modv(a: V, b: V) -> V { V::Num(num(&a) % num(&b)) }
fn neg(a: V) -> V { V::Num(-num(&a)) }
fn eq(a: V, b: V) -> V { V::Bool(s(&a) == s(&b)) }
fn ne(a: V, b: V) -> V { V::Bool(s(&a) != s(&b)) }
fn lt(a: V, b: V) -> V { V::Bool(num(&a) < num(&b)) }
fn le(a: V, b: V) -> V { V::Bool(num(&a) <= num(&b)) }
fn gt(a: V, b: V) -> V { V::Bool(num(&a) > num(&b)) }
fn ge(a: V, b: V) -> V { V::Bool(num(&a) >= num(&b)) }
fn lenv(a: V) -> V { V::Num(match &a { V::List(xs) => xs.borrow().len() as f64, V::Str(x) => x.chars().count() as f64, V::Dict(m) => m.borrow().len() as f64, _ => 0.0 }) }
fn rangev(a: V) -> V { V::List(std::rc::Rc::new(std::cell::RefCell::new((0..num(&a) as i64).map(|i| V::Num(i as f64)).collect()))) }
fn list(a: V) -> Vec<V> { match a { V::List(xs) => xs.borrow().clone(), _ => vec![] } }
fn index(a: V, i: V) -> V { match a { V::List(xs) => xs.borrow()[num(&i) as usize].clone(), V::Str(x) => V::Str(x.chars().nth(num(&i) as usize).unwrap().to_string()), V::Dict(m) => m.borrow().get(&s(&i)).cloned().unwrap_or(V::Null), _ => V::Null } }
fn setindex(a: V, i: V, v: V) { match a { V::List(xs) => { xs.borrow_mut()[num(&i) as usize] = v; } V::Dict(m) => { m.borrow_mut().insert(s(&i), v); } _ => {} } }
fn strv(a: V) -> V { V::Str(s(&a)) }
fn intv(a: V) -> V { V::Num(num(&a).trunc()) }
fn pushv(a: V, b: V) -> V { let mut xs = list(a); xs.push(b); V::List(std::rc::Rc::new(std::cell::RefCell::new(xs))) }

fn uni_type_parts(t: &str) -> (String, Vec<String>) {
    if let Some(i) = t.find('<') {
        if t.ends_with('>') {
            let inner = &t[i + 1..t.len() - 1];
            let mut args = Vec::new();
            let mut depth = 0i32;
            let mut start = 0usize;
            for (j, c) in inner.char_indices() {
                match c {
                    '<' => depth += 1,
                    '>' => depth -= 1,
                    ',' if depth == 0 => {
                        args.push(inner[start..j].trim().to_string());
                        start = j + 1;
                    }
                    _ => {}
                }
            }
            args.push(inner[start..].trim().to_string());
            return (t[..i].to_string(), args);
        }
    }
    (t.to_string(), Vec::new())
}
fn uni_actual_type(v: &V) -> String {
    match v {
        V::Null => "null".to_string(),
        V::Bool(_) => "bool".to_string(),
        V::Num(n) => if n.fract() == 0.0 { "int".to_string() } else { "float".to_string() },
        V::Str(_) => "string".to_string(),
        V::List(_) => "list".to_string(),
        V::Dict(m) => {
            let m = m.borrow();
            if let Some(V::Str(cls)) = m.get("__class") {
                if let Some(V::List(tags)) = m.get("__typeArgs") {
                    let tags = tags.borrow();
                    if !tags.is_empty() {
                        let parts: Vec<String> = tags.iter().map(|tag| s(tag)).collect();
                        return format!("{}<{}>", cls, parts.join(","));
                    }
                }
                return cls.clone();
            }
            "dict".to_string()
        }
    }
}
fn uni_type_name_compatible(want: &str, got: &str) -> bool {
    if want == got || want == "unknown" || got == "unknown" || want == "any" || got == "any" {
        return true;
    }
    if want == "float" && got == "int" {
        return true;
    }
    let (wb, wa) = uni_type_parts(want);
    let (gb, ga) = uni_type_parts(got);
    if wb != gb || wa.len() != ga.len() {
        return false;
    }
    wa.iter().zip(ga.iter()).all(|(a, b)| uni_type_name_compatible(a, b))
}
#[allow(non_snake_case)]
fn uniCheckType(v: V, want: V, allowed: V) -> V {
    let want = s(&want);
    let allowed = s(&allowed);
    let (base, args) = uni_type_parts(&want);
    let mut ok = true;
    match base.as_str() {
        "any" | "unknown" => return v,
        "int" => ok = matches!(&v, V::Num(n) if n.fract() == 0.0),
        "float" => ok = matches!(&v, V::Num(_)),
        "string" => ok = matches!(&v, V::Str(_)),
        "bool" => ok = matches!(&v, V::Bool(_)),
        "null" | "void" => ok = matches!(&v, V::Null),
        "list" => {
            if let V::List(xs) = &v {
                if !args.is_empty() {
                    for e in xs.borrow().iter() {
                        uniCheckType(e.clone(), V::Str(args[0].clone()), V::Str(String::new()));
                    }
                }
            } else {
                ok = false;
            }
        }
        "dict" => {
            if let V::Dict(m) = &v {
                if args.len() > 1 {
                    for (k, e) in m.borrow().iter() {
                        if k == "__class" || k == "__typeArgs" {
                            continue;
                        }
                        uniCheckType(e.clone(), V::Str(args[1].clone()), V::Str(String::new()));
                    }
                }
            } else {
                ok = false;
            }
        }
        _ => {
            if allowed.is_empty() {
                return v;
            }
            if let V::Dict(m) = &v {
                let cls = match m.borrow().get("__class") {
                    Some(V::Str(c)) => c.clone(),
                    _ => String::new(),
                };
                ok = allowed.split(',').any(|name| name == cls);
                if ok && !args.is_empty() {
                    let existing = match m.borrow().get("__typeArgs") {
                        Some(V::List(tags)) => Some(tags.borrow().iter().map(|tag| s(tag)).collect::<Vec<String>>()),
                        _ => None,
                    };
                    if let Some(tags) = existing {
                        ok = tags.len() == args.len()
                            && args.iter().zip(tags.iter()).all(|(a, tag)| uni_type_name_compatible(a, tag));
                    } else {
                        let tags: Vec<V> = args.iter().map(|a| V::Str(a.clone())).collect();
                        m.borrow_mut().insert("__typeArgs".to_string(), V::List(std::rc::Rc::new(std::cell::RefCell::new(tags))));
                    }
                }
            } else {
                ok = false;
            }
        }
    }
    if !ok {
        panic!("型検査エラー: 期待 {}、実際 {}", want, uni_actual_type(&v));
    }
    v
}
fn uni_as_num(v: V) -> f64 {
    match v {
        V::Num(n) => n,
        other => panic!("型検査エラー: 期待 float、実際 {}", uni_actual_type(&other)),
    }
}
fn uni_as_string(v: V) -> String {
    match v {
        V::Str(x) => x,
        other => panic!("型検査エラー: 期待 string、実際 {}", uni_actual_type(&other)),
    }
}
fn uni_as_bool(v: V) -> bool {
    match v {
        V::Bool(b) => b,
        other => panic!("型検査エラー: 期待 bool、実際 {}", uni_actual_type(&other)),
    }
}

fn total(xs: V) -> V {
    let mut sum: V = V::Num(0.0);
    for x in list(xs.clone()) {
        sum = add(sum.clone(), x.clone());
    }
    return sum.clone();
}
fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let mut name: V = V::Str("UniLang".to_string());
    let mut scores: V = V::List(std::rc::Rc::new(std::cell::RefCell::new(vec![V::Num(80.0), V::Num(90.0), V::Num(100.0)])));
    printv(vec![add(V::Str("Hello, ".to_string()), name.clone())]);
    printv(vec![total(scores.clone())]);
    printv(vec![lenv(scores.clone())]);
    if truthy(&ge(total(scores.clone()), V::Num(270.0))) {
        printv(vec![V::Str("excellent".to_string())]);
    } else {
        printv(vec![V::Str("keep going".to_string())]);
    }
    let mut i: V = V::Num(0.0);
    while truthy(&lt(i.clone(), V::Num(3.0))) {
        printv(vec![i.clone()]);
        i = add(i.clone(), V::Num(1.0));
    }
}
