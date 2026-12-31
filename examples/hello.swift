import Foundation
typealias V = Any?
struct UniThrow: Error { var value: V }
final class UniList { var items: [V]; init(_ xs: [V]) { items = xs } }
final class UniDict { var map: [String: V]; init(_ m: [String: V]) { map = m } }
func uniStr(_ v: V) -> String {
    if v == nil { return "null" }
    if let b = v as? Bool { return b ? "true" : "false" }
    if let d = v as? Double { return d == floor(d) ? String(Int64(d)) : String(d) }
    if let s = v as? String { return s }
    if let xs = v as? UniList { return "[" + xs.items.map { uniStr($0) }.joined(separator: ", ") + "]" }
    if let m = v as? UniDict { if m.map["__uni_lambda"] != nil && m.map["__uni_env"] != nil { return "<lambda>" }; return "{" + m.map.keys.sorted().filter { !$0.hasPrefix("_uni_priv_") }.map { $0 + ": " + uniStr(m.map[$0] ?? nil) }.joined(separator: ", ") + "}" }
    return String(describing: v!)
}
func uniNum(_ v: V) -> Double {
    if let d = v as? Double { return d }
    if let s = v as? String { return Double(s) ?? 0 }
    return 0
}
func uniTruthy(_ v: V) -> Bool {
    if v == nil { return false }
    if let b = v as? Bool { return b }
    if let d = v as? Double { return d != 0 }
    if let s = v as? String { return !s.isEmpty }
    return true
}
func uniPrint(_ args: V...) -> V { print(args.map { uniStr($0) }.joined(separator: " ")); return nil }
func uniAdd(_ a: V, _ b: V) -> V { if a is String || b is String { return uniStr(a) + uniStr(b) }; return uniNum(a) + uniNum(b) }
func uniSub(_ a: V, _ b: V) -> V { return uniNum(a) - uniNum(b) }
func uniMul(_ a: V, _ b: V) -> V { return uniNum(a) * uniNum(b) }
func uniDiv(_ a: V, _ b: V) -> V { return uniNum(a) / uniNum(b) }
func uniMod(_ a: V, _ b: V) -> V { return uniNum(a).truncatingRemainder(dividingBy: uniNum(b)) }
func uniNeg(_ a: V) -> V { return -uniNum(a) }
func uniEq(_ a: V, _ b: V) -> V { return uniStr(a) == uniStr(b) }
func uniNe(_ a: V, _ b: V) -> V { return uniStr(a) != uniStr(b) }
func uniLt(_ a: V, _ b: V) -> V { return uniNum(a) < uniNum(b) }
func uniLe(_ a: V, _ b: V) -> V { return uniNum(a) <= uniNum(b) }
func uniGt(_ a: V, _ b: V) -> V { return uniNum(a) > uniNum(b) }
func uniGe(_ a: V, _ b: V) -> V { return uniNum(a) >= uniNum(b) }
func uniLen(_ a: V) -> V {
    if let xs = a as? UniList { return Double(xs.items.count) }
    if let s = a as? String { return Double(s.count) }
    if let m = a as? UniDict { return Double(m.map.count) }
    return 0.0
}
func uniRange(_ a: V) -> V { return UniList((0..<Int(uniNum(a))).map { Double($0) as V }) }
func uniList(_ a: V) -> [V] { return (a as? UniList)?.items ?? [] }
func uniGet(_ a: V, _ idx: V) -> V {
    if let xs = a as? UniList { return xs.items[Int(uniNum(idx))] }
    if let s = a as? String { return String(Array(s)[Int(uniNum(idx))]) }
    if let m = a as? UniDict { return m.map[uniStr(idx)] ?? nil }
    return nil
}
func uniSet(_ a: V, _ idx: V, _ v: V) {
    if let xs = a as? UniList { xs.items[Int(uniNum(idx))] = v; return }
    if let m = a as? UniDict { m.map[uniStr(idx)] = v; return }
}
func uniStrV(_ a: V) -> V { return uniStr(a) }
func uniInt(_ a: V) -> V { return floor(uniNum(a)) }
func uniPush(_ a: V, _ b: V) -> V { var o = uniList(a); o.append(b); return UniList(o) }

func uniTypeParts(_ t: String) -> [String] {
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

func total(_ xs: V) throws -> V {
    var sum: V = 0.0
    for _item1 in uniList(xs) {
        var x: V = _item1
        sum = uniAdd(sum, x)
    }
    return sum
}
do {
    var name: V = "UniLang"
    var scores: V = UniList([80.0, 90.0, 100.0])
    _ = uniPrint(uniAdd("Hello, ", name))
    _ = uniPrint((try total(scores)))
    _ = uniPrint(uniLen(scores))
    if (uniTruthy(uniGe((try total(scores)), 270.0))) {
        _ = uniPrint("excellent")
    } else {
        _ = uniPrint("keep going")
    }
    var i: V = 0.0
    while (uniTruthy(uniLt(i, 3.0))) {
        _ = uniPrint(i)
        i = uniAdd(i, 1.0)
    }
} catch let _ex as UniThrow {
    print("未捕捉の例外: " + uniStr(_ex.value))
} catch {
    print("未捕捉の例外: \(error)")
}
