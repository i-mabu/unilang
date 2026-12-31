// 📌 生成コード用実行時型検査ヘルパー（静的型付けターゲット）
// 💡 uniCheckType(value, "list<int>", "") 形式で呼び出し境界を検査する。
// 第3引数はクラス型の場合の許可クラス名（対象＋サブクラス、CSV）。
// 型引数付きクラスは __typeArgs へ記録し、以降の境界で照合する。

pub const GO_CHECK_HELPER: &str = r##"func uniTypeParts(t string) (string, []string) {
	i := strings.Index(t, "<")
	if i < 0 || !strings.HasSuffix(t, ">") {
		return t, nil
	}
	inner := t[i+1 : len(t)-1]
	var args []string
	depth := 0
	start := 0
	for j, r := range inner {
		switch r {
		case '<':
			depth++
		case '>':
			depth--
		case ',':
			if depth == 0 {
				args = append(args, strings.TrimSpace(inner[start:j]))
				start = j + 1
			}
		}
	}
	args = append(args, strings.TrimSpace(inner[start:]))
	return t[:i], args
}
func uniActualType(v any) string {
	switch x := v.(type) {
	case nil:
		return "null"
	case bool:
		return "bool"
	case float64:
		if x == math.Trunc(x) {
			return "int"
		}
		return "float"
	case int:
		return "int"
	case string:
		return "string"
	case []any:
		return "list"
	case map[string]any:
		if cls, ok := x["__class"].(string); ok {
			if tags, ok := x["__typeArgs"].([]any); ok && len(tags) > 0 {
				parts := make([]string, len(tags))
				for i, tag := range tags {
					parts[i] = uniStr(tag)
				}
				return cls + "<" + strings.Join(parts, ",") + ">"
			}
			return cls
		}
		return "dict"
	}
	return fmt.Sprintf("%T", v)
}
func uniTypeNameCompatible(want, got string) bool {
	if want == got || want == "unknown" || got == "unknown" || want == "any" || got == "any" {
		return true
	}
	if want == "float" && got == "int" {
		return true
	}
	wb, wa := uniTypeParts(want)
	gb, ga := uniTypeParts(got)
	if wb != gb || len(wa) != len(ga) {
		return false
	}
	for i := range wa {
		if !uniTypeNameCompatible(wa[i], ga[i]) {
			return false
		}
	}
	return true
}
func uniCheckType(v any, want string, allowed string) any {
	base, args := uniTypeParts(want)
	ok := true
	switch base {
	case "any", "unknown":
		return v
	case "int":
		f, isNum := v.(float64)
		if iv, isInt := v.(int); isInt {
			f, isNum = float64(iv), true
		}
		ok = isNum && f == math.Trunc(f)
	case "float":
		_, ok = v.(float64)
		if _, isInt := v.(int); isInt {
			ok = true
		}
	case "string":
		_, ok = v.(string)
	case "bool":
		_, ok = v.(bool)
	case "null", "void":
		ok = v == nil
	case "list":
		xs, isList := v.([]any)
		ok = isList
		if ok && len(args) > 0 {
			for _, e := range xs {
				uniCheckType(e, args[0], "")
			}
		}
	case "dict":
		m, isDict := v.(map[string]any)
		ok = isDict
		if ok && len(args) > 1 {
			for k, e := range m {
				if k == "__class" || k == "__typeArgs" {
					continue
				}
				uniCheckType(e, args[1], "")
			}
		}
	default:
		if allowed == "" {
			return v
		}
		m, isDict := v.(map[string]any)
		ok = isDict
		if ok {
			cls, _ := m["__class"].(string)
			ok = false
			for _, name := range strings.Split(allowed, ",") {
				if cls == name {
					ok = true
				}
			}
			if ok && len(args) > 0 {
				if tags, has := m["__typeArgs"].([]any); has {
					if len(tags) != len(args) {
						ok = false
					} else {
						for i, tag := range tags {
							if !uniTypeNameCompatible(args[i], uniStr(tag)) {
								ok = false
							}
						}
					}
				} else {
					tags := make([]any, len(args))
					for i, a := range args {
						tags[i] = a
					}
					m["__typeArgs"] = tags
				}
			}
		}
	}
	if !ok {
		panic("型検査エラー: 期待 " + want + "、実際 " + uniActualType(v))
	}
	return v
}

"##;

pub const TS_CHECK_HELPER: &str = r##"function uniTypeParts(t: string): [string, string[]] {
    const i = t.indexOf("<");
    if (i < 0 || !t.endsWith(">")) return [t, []];
    const inner = t.slice(i + 1, -1);
    const args: string[] = [];
    let depth = 0;
    let start = 0;
    for (let j = 0; j < inner.length; j++) {
        const c = inner[j];
        if (c === "<") depth++;
        else if (c === ">") depth--;
        else if (c === "," && depth === 0) {
            args.push(inner.slice(start, j).trim());
            start = j + 1;
        }
    }
    args.push(inner.slice(start).trim());
    return [t.slice(0, i), args];
}
function uniActualType(v: any): string {
    if (v === null || v === undefined) return "null";
    if (typeof v === "boolean") return "bool";
    if (typeof v === "number") return Number.isInteger(v) ? "int" : "float";
    if (typeof v === "string") return "string";
    if (Array.isArray(v)) return "list";
    if (typeof v === "object") {
        const cls = v.__class ?? v.constructor?.name;
        if (cls && cls !== "Object") {
            if (Array.isArray(v.__typeArgs) && v.__typeArgs.length > 0) {
                return cls + "<" + v.__typeArgs.join(",") + ">";
            }
            return cls;
        }
        return "dict";
    }
    return typeof v;
}
function uniTypeNameCompatible(want: string, got: string): boolean {
    if (want === got || want === "unknown" || got === "unknown" || want === "any" || got === "any") return true;
    if (want === "float" && got === "int") return true;
    const [wb, wa] = uniTypeParts(want);
    const [gb, ga] = uniTypeParts(got);
    if (wb !== gb || wa.length !== ga.length) return false;
    return wa.every((a, i) => uniTypeNameCompatible(a, ga[i]));
}
function uniCheckType(v: any, want: string, allowed: string): any {
    const [base, args] = uniTypeParts(want);
    let ok = true;
    switch (base) {
        case "any":
        case "unknown":
            return v;
        case "int":
            ok = typeof v === "number" && Number.isInteger(v);
            break;
        case "float":
            ok = typeof v === "number";
            break;
        case "string":
            ok = typeof v === "string";
            break;
        case "bool":
            ok = typeof v === "boolean";
            break;
        case "null":
        case "void":
            ok = v === null || v === undefined;
            break;
        case "list":
            ok = Array.isArray(v);
            if (ok && args.length > 0) {
                for (const e of v) uniCheckType(e, args[0], "");
            }
            break;
        case "dict":
            ok = typeof v === "object" && v !== null && !Array.isArray(v);
            if (ok && args.length > 1) {
                for (const k of Object.keys(v)) {
                    if (k === "__class" || k === "__typeArgs") continue;
                    uniCheckType(v[k], args[1], "");
                }
            }
            break;
        default: {
            if (allowed === "") return v;
            const cls = (typeof v === "object" && v !== null) ? (v.__class ?? v.constructor?.name) : undefined;
            ok = typeof cls === "string" && allowed.split(",").includes(cls);
            if (ok && args.length > 0) {
                if (Array.isArray(v.__typeArgs)) {
                    ok = v.__typeArgs.length === args.length &&
                        args.every((a, i) => uniTypeNameCompatible(a, String(v.__typeArgs[i])));
                } else {
                    Object.defineProperty(v, "__typeArgs", {
                        value: [...args], enumerable: false, writable: true, configurable: true,
                    });
                }
            }
        }
    }
    if (!ok) throw "型検査エラー: 期待 " + want + "、実際 " + uniActualType(v);
    return v;
}

"##;

pub const RUST_CHECK_HELPER: &str = r##"fn uni_type_parts(t: &str) -> (String, Vec<String>) {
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

"##;

pub const JAVA_CHECK_HELPER: &str = r##"    static String[] uniTypeParts(String t) {
        int i = t.indexOf('<');
        if (i < 0 || !t.endsWith(">")) return new String[]{t};
        String inner = t.substring(i + 1, t.length() - 1);
        List<String> args = new ArrayList<>();
        int depth = 0;
        int start = 0;
        for (int j = 0; j < inner.length(); j++) {
            char c = inner.charAt(j);
            if (c == '<') depth++;
            else if (c == '>') depth--;
            else if (c == ',' && depth == 0) {
                args.add(inner.substring(start, j).trim());
                start = j + 1;
            }
        }
        args.add(inner.substring(start).trim());
        List<String> out = new ArrayList<>();
        out.add(t.substring(0, i));
        out.addAll(args);
        return out.toArray(new String[0]);
    }
    static String uniActualType(Object v) {
        if (v == null) return "null";
        if (v instanceof Boolean) return "bool";
        if (v instanceof Number) return num(v) == Math.floor(num(v)) ? "int" : "float";
        if (v instanceof String) return "string";
        if (v instanceof List) return "list";
        if (v instanceof Map) {
            Map<?, ?> m = (Map<?, ?>) v;
            Object cls = m.get("__class");
            if (cls instanceof String) {
                Object tags = m.get("__typeArgs");
                if (tags instanceof List && !((List<?>) tags).isEmpty()) {
                    List<String> parts = new ArrayList<>();
                    for (Object tag : (List<?>) tags) parts.add(s(tag));
                    return cls + "<" + String.join(",", parts) + ">";
                }
                return (String) cls;
            }
            return "dict";
        }
        return v.getClass().getSimpleName();
    }
    static boolean uniTypeNameCompatible(String want, String got) {
        if (want.equals(got) || want.equals("unknown") || got.equals("unknown") || want.equals("any") || got.equals("any")) return true;
        if (want.equals("float") && got.equals("int")) return true;
        String[] wp = uniTypeParts(want);
        String[] gp = uniTypeParts(got);
        if (!wp[0].equals(gp[0]) || wp.length != gp.length) return false;
        for (int i = 1; i < wp.length; i++) {
            if (!uniTypeNameCompatible(wp[i], gp[i])) return false;
        }
        return true;
    }
    static Object uniCheckType(Object v, Object wantObj, Object allowedObj) {
        String want = s(wantObj);
        String allowed = s(allowedObj);
        String[] parts = uniTypeParts(want);
        String base = parts[0];
        boolean ok = true;
        switch (base) {
            case "any":
            case "unknown":
                return v;
            case "int":
                ok = v instanceof Number && num(v) == Math.floor(num(v));
                break;
            case "float":
                ok = v instanceof Number;
                break;
            case "string":
                ok = v instanceof String;
                break;
            case "bool":
                ok = v instanceof Boolean;
                break;
            case "null":
            case "void":
                ok = v == null;
                break;
            case "list":
                ok = v instanceof List;
                if (ok && parts.length > 1) {
                    for (Object e : (List<?>) v) uniCheckType(e, parts[1], "");
                }
                break;
            case "dict":
                ok = v instanceof Map;
                if (ok && parts.length > 2) {
                    for (Map.Entry<?, ?> e : ((Map<?, ?>) v).entrySet()) {
                        String k = s(e.getKey());
                        if (k.equals("__class") || k.equals("__typeArgs")) continue;
                        uniCheckType(e.getValue(), parts[2], "");
                    }
                }
                break;
            default: {
                if (allowed.isEmpty()) return v;
                ok = v instanceof Map;
                if (ok) {
                    Map<String, Object> m = (Map<String, Object>) v;
                    String cls = s(m.get("__class"));
                    ok = false;
                    for (String name : allowed.split(",")) {
                        if (cls.equals(name)) ok = true;
                    }
                    if (ok && parts.length > 1) {
                        Object tags = m.get("__typeArgs");
                        if (tags instanceof List) {
                            List<?> tagList = (List<?>) tags;
                            if (tagList.size() != parts.length - 1) {
                                ok = false;
                            } else {
                                for (int i = 0; i < tagList.size(); i++) {
                                    if (!uniTypeNameCompatible(parts[i + 1], s(tagList.get(i)))) ok = false;
                                }
                            }
                        } else {
                            List<Object> tagList = new ArrayList<>();
                            for (int i = 1; i < parts.length; i++) tagList.add(parts[i]);
                            m.put("__typeArgs", tagList);
                        }
                    }
                }
            }
        }
        if (!ok) throw new RuntimeException("型検査エラー: 期待 " + want + "、実際 " + uniActualType(v));
        return v;
    }
"##;

pub const CSHARP_CHECK_HELPER: &str = r##"    static string[] UniTypeParts(string t) {
        int i = t.IndexOf('<');
        if (i < 0 || !t.EndsWith(">")) return new string[]{t};
        string inner = t.Substring(i + 1, t.Length - i - 2);
        var args = new List<string>();
        int depth = 0;
        int start = 0;
        for (int j = 0; j < inner.Length; j++) {
            char c = inner[j];
            if (c == '<') depth++;
            else if (c == '>') depth--;
            else if (c == ',' && depth == 0) {
                args.Add(inner.Substring(start, j - start).Trim());
                start = j + 1;
            }
        }
        args.Add(inner.Substring(start).Trim());
        var outList = new List<string>();
        outList.Add(t.Substring(0, i));
        outList.AddRange(args);
        return outList.ToArray();
    }
    static string UniActualType(object v) {
        if (v == null) return "null";
        if (v is bool) return "bool";
        if (v is double) return Num(v) == Math.Floor(Num(v)) ? "int" : "float";
        if (v is string) return "string";
        if (v is List<object>) return "list";
        if (v is Dictionary<string, object>) {
            var m = (Dictionary<string, object>)v;
            object cls;
            if (m.TryGetValue("__class", out cls) && cls is string) {
                object tags;
                if (m.TryGetValue("__typeArgs", out tags) && tags is List<object> && ((List<object>)tags).Count > 0) {
                    var parts = new List<string>();
                    foreach (var tag in (List<object>)tags) parts.Add(S(tag));
                    return cls + "<" + string.Join(",", parts) + ">";
                }
                return (string)cls;
            }
            return "dict";
        }
        return v.GetType().Name;
    }
    static bool UniTypeNameCompatible(string want, string got) {
        if (want == got || want == "unknown" || got == "unknown" || want == "any" || got == "any") return true;
        if (want == "float" && got == "int") return true;
        string[] wp = UniTypeParts(want);
        string[] gp = UniTypeParts(got);
        if (wp[0] != gp[0] || wp.Length != gp.Length) return false;
        for (int i = 1; i < wp.Length; i++) {
            if (!UniTypeNameCompatible(wp[i], gp[i])) return false;
        }
        return true;
    }
    static object uniCheckType(object v, object wantObj, object allowedObj) {
        string want = S(wantObj);
        string allowed = S(allowedObj);
        string[] parts = UniTypeParts(want);
        string baseName = parts[0];
        bool ok = true;
        switch (baseName) {
            case "any":
            case "unknown":
                return v;
            case "int":
                ok = v is double && Num(v) == Math.Floor(Num(v));
                break;
            case "float":
                ok = v is double;
                break;
            case "string":
                ok = v is string;
                break;
            case "bool":
                ok = v is bool;
                break;
            case "null":
            case "void":
                ok = v == null;
                break;
            case "list":
                ok = v is List<object>;
                if (ok && parts.Length > 1) {
                    foreach (var e in (List<object>)v) uniCheckType(e, parts[1], "");
                }
                break;
            case "dict":
                ok = v is Dictionary<string, object>;
                if (ok && parts.Length > 2) {
                    foreach (var kv in (Dictionary<string, object>)v) {
                        if (kv.Key == "__class" || kv.Key == "__typeArgs") continue;
                        uniCheckType(kv.Value, parts[2], "");
                    }
                }
                break;
            default: {
                if (allowed.Length == 0) return v;
                ok = v is Dictionary<string, object>;
                if (ok) {
                    var m = (Dictionary<string, object>)v;
                    object clsObj;
                    string cls = m.TryGetValue("__class", out clsObj) ? S(clsObj) : "";
                    ok = false;
                    foreach (string name in allowed.Split(',')) {
                        if (cls == name) ok = true;
                    }
                    if (ok && parts.Length > 1) {
                        object tags;
                        if (m.TryGetValue("__typeArgs", out tags) && tags is List<object>) {
                            var tagList = (List<object>)tags;
                            if (tagList.Count != parts.Length - 1) {
                                ok = false;
                            } else {
                                for (int i = 0; i < tagList.Count; i++) {
                                    if (!UniTypeNameCompatible(parts[i + 1], S(tagList[i]))) ok = false;
                                }
                            }
                        } else {
                            var tagList = new List<object>();
                            for (int i = 1; i < parts.Length; i++) tagList.Add(parts[i]);
                            m["__typeArgs"] = tagList;
                        }
                    }
                }
                break;
            }
        }
        if (!ok) throw new Exception("型検査エラー: 期待 " + want + "、実際 " + UniActualType(v));
        return v;
    }
"##;

pub const KOTLIN_CHECK_HELPER: &str = r##"fun uniTypeParts(t: String): List<String> {
    val i = t.indexOf('<')
    if (i < 0 || !t.endsWith(">")) return listOf(t)
    val inner = t.substring(i + 1, t.length - 1)
    val args = mutableListOf<String>()
    var depth = 0
    var start = 0
    for (j in inner.indices) {
        when (inner[j]) {
            '<' -> depth++
            '>' -> depth--
            ',' -> if (depth == 0) {
                args.add(inner.substring(start, j).trim())
                start = j + 1
            }
        }
    }
    args.add(inner.substring(start).trim())
    return listOf(t.substring(0, i)) + args
}
fun uniActualType(v: Any?): String = when (v) {
    null -> "null"
    is Boolean -> "bool"
    is Number -> if (uniNum(v) == Math.floor(uniNum(v))) "int" else "float"
    is String -> "string"
    is List<*> -> "list"
    is Map<*, *> -> {
        val cls = v["__class"] as? String
        if (cls != null) {
            val tags = v["__typeArgs"] as? List<*>
            if (!tags.isNullOrEmpty()) cls + "<" + tags.joinToString(",") { uniStr(it) } + ">" else cls
        } else "dict"
    }
    else -> v.javaClass.simpleName
}
fun uniTypeNameCompatible(want: String, got: String): Boolean {
    if (want == got || want == "unknown" || got == "unknown" || want == "any" || got == "any") return true
    if (want == "float" && got == "int") return true
    val wp = uniTypeParts(want)
    val gp = uniTypeParts(got)
    if (wp[0] != gp[0] || wp.size != gp.size) return false
    for (i in 1 until wp.size) {
        if (!uniTypeNameCompatible(wp[i], gp[i])) return false
    }
    return true
}
fun uniCheckType(v: Any?, wantObj: Any?, allowedObj: Any?): Any? {
    val want = uniStr(wantObj)
    val allowed = uniStr(allowedObj)
    val parts = uniTypeParts(want)
    var ok = true
    when (parts[0]) {
        "any", "unknown" -> return v
        "int" -> ok = v is Number && uniNum(v) == Math.floor(uniNum(v))
        "float" -> ok = v is Number
        "string" -> ok = v is String
        "bool" -> ok = v is Boolean
        "null", "void" -> ok = v == null
        "list" -> {
            ok = v is List<*>
            if (ok && parts.size > 1) {
                for (e in v as List<*>) uniCheckType(e, parts[1], "")
            }
        }
        "dict" -> {
            ok = v is Map<*, *>
            if (ok && parts.size > 2) {
                for ((k, e) in v as Map<*, *>) {
                    if (k == "__class" || k == "__typeArgs") continue
                    uniCheckType(e, parts[2], "")
                }
            }
        }
        else -> {
            if (allowed.isEmpty()) return v
            ok = v is MutableMap<*, *>
            if (ok) {
                @Suppress("UNCHECKED_CAST")
                val m = v as MutableMap<String, Any?>
                val cls = uniStr(m["__class"])
                ok = allowed.split(",").contains(cls)
                if (ok && parts.size > 1) {
                    val tags = m["__typeArgs"] as? List<*>
                    if (tags != null) {
                        ok = tags.size == parts.size - 1 &&
                            (1 until parts.size).all { uniTypeNameCompatible(parts[it], uniStr(tags[it - 1])) }
                    } else {
                        m["__typeArgs"] = parts.drop(1).toMutableList<Any?>()
                    }
                }
            }
        }
    }
    if (!ok) throw Exception("型検査エラー: 期待 " + want + "、実際 " + uniActualType(v))
    return v
}

"##;

pub const SWIFT_CHECK_HELPER: &str = r##"func uniTypeParts(_ t: String) -> [String] {
    guard let i = t.firstIndex(of: "<"), t.hasSuffix(">") else { return [t] }
    let inner = String(t[t.index(after: i)..<t.index(before: t.endIndex)])
    var args: [String] = []
    var depth = 0
    var start = inner.startIndex
    var j = inner.startIndex
    while j < inner.endIndex {
        let c = inner[j]
        if c == "<" { depth += 1 }
        else if c == ">" { depth -= 1 }
        else if c == "," && depth == 0 {
            args.append(String(inner[start..<j]).trimmingCharacters(in: .whitespaces))
            start = inner.index(after: j)
        }
        j = inner.index(after: j)
    }
    args.append(String(inner[start...]).trimmingCharacters(in: .whitespaces))
    return [String(t[..<i])] + args
}
func uniActualType(_ v: V) -> String {
    if v == nil { return "null" }
    if v is Bool { return "bool" }
    if let d = v as? Double { return d == floor(d) ? "int" : "float" }
    if v is String { return "string" }
    if v is UniList { return "list" }
    if let m = v as? UniDict {
        if let cls = m.map["__class"] as? String {
            if let tags = m.map["__typeArgs"] as? UniList, !tags.items.isEmpty {
                return cls + "<" + tags.items.map { uniStr($0) }.joined(separator: ",") + ">"
            }
            return cls
        }
        return "dict"
    }
    return String(describing: type(of: v!))
}
func uniTypeNameCompatible(_ want: String, _ got: String) -> Bool {
    if want == got || want == "unknown" || got == "unknown" || want == "any" || got == "any" { return true }
    if want == "float" && got == "int" { return true }
    let wp = uniTypeParts(want)
    let gp = uniTypeParts(got)
    if wp[0] != gp[0] || wp.count != gp.count { return false }
    for i in 1..<wp.count {
        if !uniTypeNameCompatible(wp[i], gp[i]) { return false }
    }
    return true
}
func uniCheckType(_ v: V, _ wantObj: V, _ allowedObj: V) throws -> V {
    let want = uniStr(wantObj)
    let allowed = uniStr(allowedObj)
    let parts = uniTypeParts(want)
    var ok = true
    switch parts[0] {
    case "any", "unknown":
        return v
    case "int":
        if let d = v as? Double { ok = d == floor(d) } else { ok = false }
    case "float":
        ok = v is Double
    case "string":
        ok = v is String
    case "bool":
        ok = v is Bool
    case "null", "void":
        ok = v == nil
    case "list":
        if let xs = v as? UniList {
            if parts.count > 1 {
                for e in xs.items { _ = try uniCheckType(e, parts[1], "") }
            }
        } else { ok = false }
    case "dict":
        if let m = v as? UniDict {
            if parts.count > 2 {
                for (k, e) in m.map {
                    if k == "__class" || k == "__typeArgs" { continue }
                    _ = try uniCheckType(e, parts[2], "")
                }
            }
        } else { ok = false }
    default:
        if allowed.isEmpty { return v }
        if let m = v as? UniDict {
            let cls = uniStr(m.map["__class"] ?? nil)
            ok = allowed.split(separator: ",").map(String.init).contains(cls)
            if ok && parts.count > 1 {
                if let tags = m.map["__typeArgs"] as? UniList {
                    ok = tags.items.count == parts.count - 1 &&
                        (1..<parts.count).allSatisfy { uniTypeNameCompatible(parts[$0], uniStr(tags.items[$0 - 1])) }
                } else {
                    m.map["__typeArgs"] = UniList(Array(parts.dropFirst()).map { $0 as V })
                }
            }
        } else { ok = false }
    }
    if !ok { throw UniThrow(value: "型検査エラー: 期待 " + want + "、実際 " + uniActualType(v)) }
    return v
}
func uniAsDouble(_ v: V) throws -> Double {
    if let d = v as? Double { return d }
    throw UniThrow(value: "型検査エラー: 期待 float、実際 " + uniActualType(v))
}
func uniAsString(_ v: V) throws -> String {
    if let s = v as? String { return s }
    throw UniThrow(value: "型検査エラー: 期待 string、実際 " + uniActualType(v))
}
func uniAsBool(_ v: V) throws -> Bool {
    if let b = v as? Bool { return b }
    throw UniThrow(value: "型検査エラー: 期待 bool、実際 " + uniActualType(v))
}
func uniAsList(_ v: V) throws -> UniList {
    if let xs = v as? UniList { return xs }
    throw UniThrow(value: "型検査エラー: 期待 list、実際 " + uniActualType(v))
}
func uniAsDict(_ v: V) throws -> UniDict {
    if let m = v as? UniDict { return m }
    throw UniThrow(value: "型検査エラー: 期待 dict、実際 " + uniActualType(v))
}

"##;

pub const C_CHECK_HELPER: &str = r##"static int uniTypeParts(const char* t, char* base, char args[][128], int maxArgs) {
    const char* lt = strchr(t, '<');
    if (!lt || t[strlen(t) - 1] != '>') {
        strncpy(base, t, 127); base[127] = 0;
        return 0;
    }
    size_t blen = (size_t)(lt - t);
    if (blen > 127) blen = 127;
    memcpy(base, t, blen); base[blen] = 0;
    const char* inner = lt + 1;
    size_t innerLen = strlen(inner) - 1;
    int depth = 0;
    int count = 0;
    size_t start = 0;
    for (size_t j = 0; j <= innerLen; j++) {
        char c = j < innerLen ? inner[j] : ',';
        if (c == '<') depth++;
        else if (c == '>') depth--;
        else if (c == ',' && depth == 0) {
            if (count < maxArgs) {
                size_t len = j - start;
                if (len > 127) len = 127;
                memcpy(args[count], inner + start, len);
                args[count][len] = 0;
                count++;
            }
            start = j + 1;
        }
    }
    return count;
}
static void uniActualType(V v, char* out, size_t cap) {
    switch (v.p->t) {
        case 0: snprintf(out, cap, "null"); return;
        case 1: snprintf(out, cap, "bool"); return;
        case 2: snprintf(out, cap, "%s", v.p->n == floor(v.p->n) ? "int" : "float"); return;
        case 3: snprintf(out, cap, "string"); return;
        case 4: snprintf(out, cap, "list"); return;
        case 5: {
            V cls = uniGet(v, vstr("__class"));
            if (cls.p->t == 3) {
                V tags = uniGet(v, vstr("__typeArgs"));
                if (tags.p->t == 4 && tags.p->len > 0) {
                    char joined[256] = "";
                    for (int i = 0; i < tags.p->len; i++) {
                        if (i) strcat(joined, ",");
                        char* part = uniToStr(tags.p->items[i]);
                        strcat(joined, part);
                        free(part);
                    }
                    snprintf(out, cap, "%s<%s>", cls.p->s, joined);
                } else {
                    snprintf(out, cap, "%s", cls.p->s);
                }
                return;
            }
            snprintf(out, cap, "dict");
            return;
        }
    }
    snprintf(out, cap, "unknown");
}
static int uniTypeNameCompatible(const char* want, const char* got) {
    if (strcmp(want, got) == 0) return 1;
    if (strcmp(want, "unknown") == 0 || strcmp(got, "unknown") == 0) return 1;
    if (strcmp(want, "any") == 0 || strcmp(got, "any") == 0) return 1;
    if (strcmp(want, "float") == 0 && strcmp(got, "int") == 0) return 1;
    char wb[128], gb[128];
    char wa[8][128], ga[8][128];
    int wn = uniTypeParts(want, wb, wa, 8);
    int gn = uniTypeParts(got, gb, ga, 8);
    if (strcmp(wb, gb) != 0 || wn != gn) return 0;
    for (int i = 0; i < wn; i++) {
        if (!uniTypeNameCompatible(wa[i], ga[i])) return 0;
    }
    return 1;
}
static V uniCheckType(V v, V wantObj, V allowedObj) {
    char* want = uniToStr(wantObj);
    char* allowed = uniToStr(allowedObj);
    char base[128];
    char args[8][128];
    int argc = uniTypeParts(want, base, args, 8);
    int ok = 1;
    if (strcmp(base, "any") == 0 || strcmp(base, "unknown") == 0) {
        free(want); free(allowed);
        return v;
    } else if (strcmp(base, "int") == 0) {
        ok = v.p->t == 2 && v.p->n == floor(v.p->n);
    } else if (strcmp(base, "float") == 0) {
        ok = v.p->t == 2;
    } else if (strcmp(base, "string") == 0) {
        ok = v.p->t == 3;
    } else if (strcmp(base, "bool") == 0) {
        ok = v.p->t == 1;
    } else if (strcmp(base, "null") == 0 || strcmp(base, "void") == 0) {
        ok = v.p->t == 0;
    } else if (strcmp(base, "list") == 0) {
        ok = v.p->t == 4;
        if (ok && argc > 0) {
            for (int i = 0; i < v.p->len; i++) uniCheckType(v.p->items[i], vstr(args[0]), vstr(""));
        }
    } else if (strcmp(base, "dict") == 0) {
        ok = v.p->t == 5;
        if (ok && argc > 1) {
            for (int i = 0; i < v.p->mlen; i++) {
                if (strcmp(v.p->keys[i], "__class") == 0 || strcmp(v.p->keys[i], "__typeArgs") == 0) continue;
                uniCheckType(v.p->vals[i], vstr(args[1]), vstr(""));
            }
        }
    } else {
        if (allowed[0] == 0) {
            free(want); free(allowed);
            return v;
        }
        ok = v.p->t == 5;
        if (ok) {
            V cls = uniGet(v, vstr("__class"));
            ok = 0;
            char allowedCopy[512];
            strncpy(allowedCopy, allowed, 511); allowedCopy[511] = 0;
            char* save = NULL;
            for (char* name = strtok_r(allowedCopy, ",", &save); name; name = strtok_r(NULL, ",", &save)) {
                if (cls.p->t == 3 && strcmp(cls.p->s, name) == 0) ok = 1;
            }
            if (ok && argc > 0) {
                V tags = uniGet(v, vstr("__typeArgs"));
                if (tags.p->t == 4) {
                    if (tags.p->len != argc) {
                        ok = 0;
                    } else {
                        for (int i = 0; i < argc; i++) {
                            char* tag = uniToStr(tags.p->items[i]);
                            if (!uniTypeNameCompatible(args[i], tag)) ok = 0;
                            free(tag);
                        }
                    }
                } else {
                    V tagList = vmake(4);
                    tagList.p->cap = argc > 8 ? argc : 8;
                    tagList.p->len = argc;
                    tagList.p->items = (V*)calloc(tagList.p->cap, sizeof(V));
                    for (int i = 0; i < argc; i++) tagList.p->items[i] = vstr(args[i]);
                    uniSet(v, vstr("__typeArgs"), tagList);
                }
            }
        }
    }
    if (!ok) {
        char actual[256];
        uniActualType(v, actual, sizeof(actual));
        char msg[640];
        snprintf(msg, sizeof(msg), "型検査エラー: 期待 %s、実際 %s", want, actual);
        free(want); free(allowed);
        uniThrow(vstr(msg));
    }
    free(want); free(allowed);
    return v;
}
static double uniAsDouble(V v) {
    if (v.p->t == 2) return v.p->n;
    char actual[256]; uniActualType(v, actual, sizeof(actual));
    char msg[512]; snprintf(msg, sizeof(msg), "型検査エラー: 期待 float、実際 %s", actual);
    uniThrow(vstr(msg));
    return 0;
}
static char* uniAsString(V v) {
    if (v.p->t == 3) return v.p->s;
    char actual[256]; uniActualType(v, actual, sizeof(actual));
    char msg[512]; snprintf(msg, sizeof(msg), "型検査エラー: 期待 string、実際 %s", actual);
    uniThrow(vstr(msg));
    return NULL;
}
static bool uniAsBool(V v) {
    if (v.p->t == 1) return v.p->b;
    char actual[256]; uniActualType(v, actual, sizeof(actual));
    char msg[512]; snprintf(msg, sizeof(msg), "型検査エラー: 期待 bool、実際 %s", actual);
    uniThrow(vstr(msg));
    return false;
}

"##;

pub const CPP_CHECK_HELPER: &str = r##"static std::vector<std::string> uniTypeParts(const std::string& t) {
    size_t i = t.find('<');
    if (i == std::string::npos || t.empty() || t.back() != '>') return {t};
    std::string inner = t.substr(i + 1, t.size() - i - 2);
    std::vector<std::string> args;
    int depth = 0;
    size_t start = 0;
    for (size_t j = 0; j < inner.size(); j++) {
        char c = inner[j];
        if (c == '<') depth++;
        else if (c == '>') depth--;
        else if (c == ',' && depth == 0) {
            args.push_back(inner.substr(start, j - start));
            start = j + 1;
        }
    }
    args.push_back(inner.substr(start));
    std::vector<std::string> out;
    out.push_back(t.substr(0, i));
    for (auto& a : args) out.push_back(a);
    return out;
}
static std::string uniActualType(const V& v) {
    switch (v.t) {
        case 0: return "null";
        case 1: return "bool";
        case 2: return v.n == std::floor(v.n) ? "int" : "float";
        case 3: return "string";
        case 4: return "list";
        case 5: {
            V cls = uniGet(v, vstr("__class"));
            if (cls.t == 3) {
                V tags = uniGet(v, vstr("__typeArgs"));
                if (tags.t == 4 && !tags.items->empty()) {
                    std::string joined;
                    for (size_t i = 0; i < tags.items->size(); i++) {
                        if (i) joined += ",";
                        joined += uniToStr((*tags.items)[i]);
                    }
                    return cls.s + "<" + joined + ">";
                }
                return cls.s;
            }
            return "dict";
        }
    }
    return "unknown";
}
static bool uniTypeNameCompatible(const std::string& want, const std::string& got) {
    if (want == got || want == "unknown" || got == "unknown" || want == "any" || got == "any") return true;
    if (want == "float" && got == "int") return true;
    auto wp = uniTypeParts(want);
    auto gp = uniTypeParts(got);
    if (wp[0] != gp[0] || wp.size() != gp.size()) return false;
    for (size_t i = 1; i < wp.size(); i++) {
        if (!uniTypeNameCompatible(wp[i], gp[i])) return false;
    }
    return true;
}
static V uniCheckType(const V& v, const V& wantObj, const V& allowedObj) {
    std::string want = uniToStr(wantObj);
    std::string allowed = uniToStr(allowedObj);
    auto parts = uniTypeParts(want);
    bool ok = true;
    if (parts[0] == "any" || parts[0] == "unknown") {
        return v;
    } else if (parts[0] == "int") {
        ok = v.t == 2 && v.n == std::floor(v.n);
    } else if (parts[0] == "float") {
        ok = v.t == 2;
    } else if (parts[0] == "string") {
        ok = v.t == 3;
    } else if (parts[0] == "bool") {
        ok = v.t == 1;
    } else if (parts[0] == "null" || parts[0] == "void") {
        ok = v.t == 0;
    } else if (parts[0] == "list") {
        ok = v.t == 4;
        if (ok && parts.size() > 1) {
            for (auto& e : *v.items) uniCheckType(e, vstr(parts[1]), vstr(""));
        }
    } else if (parts[0] == "dict") {
        ok = v.t == 5;
        if (ok && parts.size() > 2) {
            for (auto& kv : *v.map) {
                if (kv.first == "__class" || kv.first == "__typeArgs") continue;
                uniCheckType(kv.second, vstr(parts[2]), vstr(""));
            }
        }
    } else {
        if (allowed.empty()) return v;
        ok = v.t == 5;
        if (ok) {
            V cls = uniGet(v, vstr("__class"));
            ok = false;
            size_t start = 0;
            while (start <= allowed.size()) {
                size_t comma = allowed.find(',', start);
                std::string name = allowed.substr(start, comma == std::string::npos ? std::string::npos : comma - start);
                if (cls.t == 3 && cls.s == name) ok = true;
                if (comma == std::string::npos) break;
                start = comma + 1;
            }
            if (ok && parts.size() > 1) {
                V tags = uniGet(v, vstr("__typeArgs"));
                if (tags.t == 4) {
                    if (tags.items->size() != parts.size() - 1) {
                        ok = false;
                    } else {
                        for (size_t i = 0; i < tags.items->size(); i++) {
                            if (!uniTypeNameCompatible(parts[i + 1], uniToStr((*tags.items)[i]))) ok = false;
                        }
                    }
                } else {
                    V tagList;
                    tagList.t = 4;
                    tagList.items = std::make_shared<std::vector<V>>();
                    for (size_t i = 1; i < parts.size(); i++) tagList.items->push_back(vstr(parts[i]));
                    uniSet(v, vstr("__typeArgs"), tagList);
                }
            }
        }
    }
    if (!ok) throw vstr("型検査エラー: 期待 " + want + "、実際 " + uniActualType(v));
    return v;
}
static double uniAsDouble(const V& v) {
    if (v.t == 2) return v.n;
    throw vstr("型検査エラー: 期待 float、実際 " + uniActualType(v));
}
static std::string uniAsString(const V& v) {
    if (v.t == 3) return v.s;
    throw vstr("型検査エラー: 期待 string、実際 " + uniActualType(v));
}
static bool uniAsBool(const V& v) {
    if (v.t == 1) return v.b;
    throw vstr("型検査エラー: 期待 bool、実際 " + uniActualType(v));
}

"##;

pub const PYTHON_CHECK_HELPER: &str = r#"def uni_type_parts(t):
    i = t.find("<")
    if i < 0 or not t.endswith(">"):
        return t, []
    inner = t[i + 1:-1]
    args = []
    depth = 0
    start = 0
    for j, c in enumerate(inner):
        if c == "<":
            depth += 1
        elif c == ">":
            depth -= 1
        elif c == "," and depth == 0:
            args.append(inner[start:j].strip())
            start = j + 1
    args.append(inner[start:].strip())
    return t[:i], args
def uni_actual_type(v):
    if v is None:
        return "null"
    if isinstance(v, bool):
        return "bool"
    if isinstance(v, int):
        return "int"
    if isinstance(v, float):
        return "int" if v == int(v) else "float"
    if isinstance(v, str):
        return "string"
    if isinstance(v, list):
        return "list"
    if isinstance(v, dict):
        cls = v.get("__class")
        if isinstance(cls, str):
            tags = v.get("__typeArgs")
            if isinstance(tags, list) and tags:
                return cls + "<" + ",".join(str(x) for x in tags) + ">"
            return cls
        return "dict"
    tags = getattr(v, "_uni_type_args", None)
    if isinstance(tags, list) and tags:
        return type(v).__name__ + "<" + ",".join(str(x) for x in tags) + ">"
    return type(v).__name__
def uni_type_name_compatible(want, got):
    if want == got or want in ("unknown", "any") or got in ("unknown", "any"):
        return True
    if want == "float" and got == "int":
        return True
    wb, wa = uni_type_parts(want)
    gb, ga = uni_type_parts(got)
    if wb != gb or len(wa) != len(ga):
        return False
    return all(uni_type_name_compatible(a, b) for a, b in zip(wa, ga))
def uniCheckType(v, want, allowed):
    base, args = uni_type_parts(want)
    ok = True
    if base in ("any", "unknown", ""):
        return v
    elif base == "int":
        ok = (isinstance(v, int) and not isinstance(v, bool)) or (isinstance(v, float) and v == int(v))
    elif base == "float":
        ok = (isinstance(v, (int, float)) and not isinstance(v, bool))
    elif base == "string":
        ok = isinstance(v, str)
    elif base == "bool":
        ok = isinstance(v, bool)
    elif base in ("null", "void"):
        ok = v is None
    elif base == "list":
        ok = isinstance(v, list)
        if ok and args:
            for e in v:
                uniCheckType(e, args[0], "")
    elif base == "dict":
        ok = isinstance(v, dict)
        if ok and len(args) > 1:
            for k, e in v.items():
                if k not in ("__class", "__typeArgs"):
                    uniCheckType(e, args[1], "")
    else:
        if allowed == "":
            return v
        allowed_names = allowed.split(",")
        if isinstance(v, dict):
            cls = v.get("__class")
            ok = cls in allowed_names
            if ok and args:
                tags = v.get("__typeArgs")
                if isinstance(tags, list):
                    ok = len(tags) == len(args) and all(uni_type_name_compatible(a, str(b)) for a, b in zip(args, tags))
                else:
                    v["__typeArgs"] = list(args)
        else:
            ok = type(v).__name__ in allowed_names
            if ok and args:
                tags = getattr(v, "_uni_type_args", None)
                if isinstance(tags, list):
                    ok = len(tags) == len(args) and all(uni_type_name_compatible(a, str(b)) for a, b in zip(args, tags))
                else:
                    try:
                        v._uni_type_args = list(args)
                    except Exception:
                        pass
    if not ok:
        raise Exception("型検査エラー: 期待 " + want + "、実際 " + uni_actual_type(v))
    return v
"#;

pub const JS_CHECK_HELPER: &str = r#"function uniTypeParts(t) {
  const i = t.indexOf("<");
  if (i < 0 || !t.endsWith(">")) return [t, []];
  const inner = t.slice(i + 1, -1);
  const args = [];
  let depth = 0;
  let start = 0;
  for (let j = 0; j < inner.length; j++) {
    const c = inner[j];
    if (c === "<") depth++;
    else if (c === ">") depth--;
    else if (c === "," && depth === 0) { args.push(inner.slice(start, j).trim()); start = j + 1; }
  }
  args.push(inner.slice(start).trim());
  return [t.slice(0, i), args];
}
function uniActualType(v) {
  if (v === null || v === undefined) return "null";
  if (typeof v === "boolean") return "bool";
  if (typeof v === "number") return Number.isInteger(v) ? "int" : "float";
  if (typeof v === "string") return "string";
  if (Array.isArray(v)) return "list";
  if (typeof v === "object") {
    if (typeof v.__class === "string") {
      if (Array.isArray(v.__typeArgs) && v.__typeArgs.length > 0) return v.__class + "<" + v.__typeArgs.join(",") + ">";
      return v.__class;
    }
    const name = v.constructor && v.constructor.name ? v.constructor.name : "dict";
    if (name !== "Object" && Array.isArray(v.__typeArgs) && v.__typeArgs.length > 0) return name + "<" + v.__typeArgs.join(",") + ">";
    return name === "Object" ? "dict" : name;
  }
  return typeof v;
}
function uniTypeNameCompatible(want, got) {
  if (want === got || want === "unknown" || want === "any" || got === "unknown" || got === "any") return true;
  if (want === "float" && got === "int") return true;
  const wp = uniTypeParts(want);
  const gp = uniTypeParts(got);
  if (wp[0] !== gp[0] || wp[1].length !== gp[1].length) return false;
  for (let i = 0; i < wp[1].length; i++) {
    if (!uniTypeNameCompatible(wp[1][i], gp[1][i])) return false;
  }
  return true;
}
function uniCheckType(v, want, allowed) {
  const parts = uniTypeParts(want);
  const base = parts[0];
  const args = parts[1];
  let ok = true;
  if (base === "any" || base === "unknown" || base === "") return v;
  else if (base === "int") ok = typeof v === "number" && Number.isInteger(v);
  else if (base === "float") ok = typeof v === "number";
  else if (base === "string") ok = typeof v === "string";
  else if (base === "bool") ok = typeof v === "boolean";
  else if (base === "null" || base === "void") ok = v === null || v === undefined;
  else if (base === "list") {
    ok = Array.isArray(v);
    if (ok && args.length > 0) for (const e of v) uniCheckType(e, args[0], "");
  } else if (base === "dict") {
    ok = v !== null && typeof v === "object" && !Array.isArray(v);
    if (ok && args.length > 1) {
      for (const k of Object.keys(v)) {
        if (k !== "__class" && k !== "__typeArgs") uniCheckType(v[k], args[1], "");
      }
    }
  } else {
    if (allowed === "") return v;
    const allowedNames = allowed.split(",");
    if (v !== null && typeof v === "object" && typeof v.__class === "string") {
      ok = allowedNames.includes(v.__class);
      if (ok && args.length > 0) {
        if (Array.isArray(v.__typeArgs)) {
          ok = v.__typeArgs.length === args.length && args.every((a, i) => uniTypeNameCompatible(a, String(v.__typeArgs[i])));
        } else {
          v.__typeArgs = args.slice();
        }
      }
    } else if (v !== null && typeof v === "object") {
      const name = v.constructor && v.constructor.name ? v.constructor.name : "";
      ok = allowedNames.includes(name);
      if (ok && args.length > 0) {
        if (Array.isArray(v.__typeArgs)) {
          ok = v.__typeArgs.length === args.length && args.every((a, i) => uniTypeNameCompatible(a, String(v.__typeArgs[i])));
        } else {
          try { Object.defineProperty(v, "__typeArgs", { value: args.slice(), enumerable: false, writable: true }); } catch (e) {}
        }
      }
    } else {
      ok = false;
    }
  }
  if (!ok) throw "型検査エラー: 期待 " + want + "、実際 " + uniActualType(v);
  return v;
}
"#;

pub const RUBY_CHECK_HELPER: &str = r#"def uni_type_parts(t)
  i = t.index("<")
  return [t, []] if i.nil? || !t.end_with?(">")
  inner = t[(i + 1)...-1]
  args = []
  depth = 0
  start = 0
  inner.each_char.with_index do |c, j|
    if c == "<"
      depth += 1
    elsif c == ">"
      depth -= 1
    elsif c == "," && depth == 0
      args << inner[start...j].strip
      start = j + 1
    end
  end
  args << inner[start..].strip
  [t[0...i], args]
end
def uni_actual_type(v)
  return "null" if v.nil?
  return "bool" if v == true || v == false
  return "int" if v.is_a?(Integer)
  return v == v.to_i ? "int" : "float" if v.is_a?(Float)
  return "string" if v.is_a?(String)
  return "list" if v.is_a?(Array)
  if v.is_a?(Hash)
    cls = v["__class"]
    if cls.is_a?(String)
      tags = v["__typeArgs"]
      return cls + "<" + tags.join(",") + ">" if tags.is_a?(Array) && !tags.empty?
      return cls
    end
    return "dict"
  end
  tags = v.instance_variable_get(:@_uni_type_args)
  return v.class.name + "<" + tags.join(",") + ">" if tags.is_a?(Array) && !tags.empty?
  v.class.name
end
def uni_type_name_compatible(want, got)
  return true if want == got || %w[unknown any].include?(want) || %w[unknown any].include?(got)
  return true if want == "float" && got == "int"
  wb, wa = uni_type_parts(want)
  gb, ga = uni_type_parts(got)
  return false if wb != gb || wa.length != ga.length
  wa.each_with_index.all? { |a, i| uni_type_name_compatible(a, ga[i]) }
end
def uniCheckType(v, want, allowed)
  base, args = uni_type_parts(want)
  ok = true
  case base
  when "any", "unknown", ""
    return v
  when "int"
    ok = v.is_a?(Integer) || (v.is_a?(Float) && v == v.to_i)
  when "float"
    ok = v.is_a?(Numeric)
  when "string"
    ok = v.is_a?(String)
  when "bool"
    ok = v == true || v == false
  when "null", "void"
    ok = v.nil?
  when "list"
    ok = v.is_a?(Array)
    v.each { |e| uniCheckType(e, args[0], "") } if ok && !args.empty?
  when "dict"
    ok = v.is_a?(Hash)
    if ok && args.length > 1
      v.each { |k, e| uniCheckType(e, args[1], "") unless %w[__class __typeArgs].include?(k) }
    end
  else
    return v if allowed == ""
    allowed_names = allowed.split(",")
    if v.is_a?(Hash)
      ok = allowed_names.include?(v["__class"])
      if ok && !args.empty?
        tags = v["__typeArgs"]
        if tags.is_a?(Array)
          ok = tags.length == args.length && args.each_with_index.all? { |a, i| uni_type_name_compatible(a, tags[i].to_s) }
        else
          v["__typeArgs"] = args.dup
        end
      end
    else
      ok = allowed_names.include?(v.class.name)
      if ok && !args.empty?
        tags = v.instance_variable_get(:@_uni_type_args)
        if tags.is_a?(Array)
          ok = tags.length == args.length && args.each_with_index.all? { |a, i| uni_type_name_compatible(a, tags[i].to_s) }
        else
          v.instance_variable_set(:@_uni_type_args, args.dup)
        end
      end
    end
  end
  raise "型検査エラー: 期待 " + want + "、実際 " + uni_actual_type(v) unless ok
  v
end
"#;

pub const PHP_CHECK_HELPER: &str = r#"function uni_type_parts($t) {
    $i = strpos($t, "<");
    if ($i === false || substr($t, -1) !== ">") { return [$t, []]; }
    $inner = substr($t, $i + 1, -1);
    $args = [];
    $depth = 0;
    $start = 0;
    for ($j = 0; $j < strlen($inner); $j++) {
        $c = $inner[$j];
        if ($c === "<") { $depth++; }
        else if ($c === ">") { $depth--; }
        else if ($c === "," && $depth === 0) { $args[] = trim(substr($inner, $start, $j - $start)); $start = $j + 1; }
    }
    $args[] = trim(substr($inner, $start));
    return [substr($t, 0, $i), $args];
}
function uni_actual_type($v) {
    if ($v === null) { return "null"; }
    if (is_bool($v)) { return "bool"; }
    if (is_int($v)) { return "int"; }
    if (is_float($v)) { return $v == floor($v) ? "int" : "float"; }
    if (is_string($v)) { return "string"; }
    if (is_array($v)) {
        if (isset($v["__class"]) && is_string($v["__class"])) {
            if (isset($v["__typeArgs"]) && is_array($v["__typeArgs"]) && count($v["__typeArgs"]) > 0) {
                return $v["__class"] . "<" . implode(",", $v["__typeArgs"]) . ">";
            }
            return $v["__class"];
        }
        $isList = true;
        foreach (array_keys($v) as $k) { if (!is_int($k)) { $isList = false; } }
        return $isList ? "list" : "dict";
    }
    if (is_object($v)) { return get_class($v); }
    return gettype($v);
}
function uni_type_name_compatible($want, $got) {
    if ($want === $got || $want === "unknown" || $want === "any" || $got === "unknown" || $got === "any") { return true; }
    if ($want === "float" && $got === "int") { return true; }
    $wp = uni_type_parts($want);
    $gp = uni_type_parts($got);
    if ($wp[0] !== $gp[0] || count($wp[1]) !== count($gp[1])) { return false; }
    for ($i = 0; $i < count($wp[1]); $i++) {
        if (!uni_type_name_compatible($wp[1][$i], $gp[1][$i])) { return false; }
    }
    return true;
}
function uniCheckType($v, $want, $allowed) {
    $parts = uni_type_parts($want);
    $base = $parts[0];
    $args = $parts[1];
    $ok = true;
    if ($base === "any" || $base === "unknown" || $base === "") { return $v; }
    else if ($base === "int") { $ok = is_int($v) || (is_float($v) && $v == floor($v)); }
    else if ($base === "float") { $ok = is_int($v) || is_float($v); }
    else if ($base === "string") { $ok = is_string($v); }
    else if ($base === "bool") { $ok = is_bool($v); }
    else if ($base === "null" || $base === "void") { $ok = $v === null; }
    else if ($base === "list") {
        $ok = is_array($v);
        if ($ok) { foreach (array_keys($v) as $k) { if (!is_int($k)) { $ok = false; } } }
        if ($ok && count($args) > 0) { foreach ($v as $e) { uniCheckType($e, $args[0], ""); } }
    } else if ($base === "dict") {
        $ok = is_array($v);
        if ($ok && count($args) > 1) {
            foreach ($v as $k => $e) {
                if ($k !== "__class" && $k !== "__typeArgs") { uniCheckType($e, $args[1], ""); }
            }
        }
    } else {
        if ($allowed === "") { return $v; }
        $allowedNames = explode(",", $allowed);
        if (is_array($v) && isset($v["__class"])) {
            $ok = in_array($v["__class"], $allowedNames, true);
        } else if (is_object($v)) {
            $ok = in_array(get_class($v), $allowedNames, true);
        } else {
            $ok = false;
        }
    }
    if (!$ok) { throw new Exception("型検査エラー: 期待 " . $want . "、実際 " . uni_actual_type($v)); }
    return $v;
}
"#;
