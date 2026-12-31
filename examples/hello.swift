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
    if let m = v as? UniDict { return "{" + m.map.keys.sorted().filter { !$0.hasPrefix("_uni_priv_") }.map { $0 + ": " + uniStr(m.map[$0] ?? nil) }.joined(separator: ", ") + "}" }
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
