fun uniStr(v: Any?): String {
    return when (v) {
        null -> "null"
        is Boolean -> v.toString()
        is Double -> if (v == Math.floor(v)) v.toLong().toString() else v.toString()
        is String -> v
        is List<*> -> "[" + v.joinToString(", ") { uniStr(it) } + "]"
        is Map<*, *> -> "{" + v.entries.filter { !it.key.toString().startsWith("_uni_priv_") }.joinToString(", ") { it.key.toString() + ": " + uniStr(it.value) } + "}"
        else -> v.toString()
    }
}
fun uniNum(v: Any?): Double = when (v) {
    is Double -> v
    is Number -> v.toDouble()
    is String -> v.toDoubleOrNull() ?: 0.0
    else -> 0.0
}
fun uniTruthy(v: Any?): Boolean = when (v) {
    null -> false
    is Boolean -> v
    is Double -> v != 0.0
    is String -> v.isNotEmpty()
    else -> true
}
fun uniPrint(vararg args: Any?): Any? { println(args.joinToString(" ") { uniStr(it) }); return null }
fun uniAdd(a: Any?, b: Any?): Any? = if (a is String || b is String) uniStr(a) + uniStr(b) else uniNum(a) + uniNum(b)
fun uniSub(a: Any?, b: Any?): Any? = uniNum(a) - uniNum(b)
fun uniMul(a: Any?, b: Any?): Any? = uniNum(a) * uniNum(b)
fun uniDiv(a: Any?, b: Any?): Any? = uniNum(a) / uniNum(b)
fun uniMod(a: Any?, b: Any?): Any? = uniNum(a) % uniNum(b)
fun uniNeg(a: Any?): Any? = -uniNum(a)
fun uniEq(a: Any?, b: Any?): Any? = uniStr(a) == uniStr(b)
fun uniNe(a: Any?, b: Any?): Any? = uniStr(a) != uniStr(b)
fun uniLt(a: Any?, b: Any?): Any? = uniNum(a) < uniNum(b)
fun uniLe(a: Any?, b: Any?): Any? = uniNum(a) <= uniNum(b)
fun uniGt(a: Any?, b: Any?): Any? = uniNum(a) > uniNum(b)
fun uniGe(a: Any?, b: Any?): Any? = uniNum(a) >= uniNum(b)
fun uniLen(a: Any?): Any? = when (a) {
    is List<*> -> a.size.toDouble()
    is String -> a.length.toDouble()
    is Map<*, *> -> a.size.toDouble()
    else -> 0.0
}
fun uniRange(a: Any?): Any? = (0 until uniNum(a).toInt()).map { it.toDouble() }.toMutableList()
fun uniList(a: Any?): MutableList<Any?> = if (a is MutableList<*>) @Suppress("UNCHECKED_CAST") (a as MutableList<Any?>) else mutableListOf()
fun uniGet(a: Any?, idx: Any?): Any? = when (a) {
    is List<*> -> a[uniNum(idx).toInt()]
    is String -> a[uniNum(idx).toInt()].toString()
    is Map<*, *> -> a[uniStr(idx)]
    else -> null
}
fun uniSet(a: Any?, idx: Any?, v: Any?) {
    when (a) {
        is MutableList<*> -> @Suppress("UNCHECKED_CAST") (a as MutableList<Any?>)[uniNum(idx).toInt()] = v
        is MutableMap<*, *> -> @Suppress("UNCHECKED_CAST") (a as MutableMap<String, Any?>)[uniStr(idx)] = v
    }
}
fun uniStrV(a: Any?): Any? = uniStr(a)
fun uniInt(a: Any?): Any? = Math.floor(uniNum(a))
fun uniPush(a: Any?, b: Any?): Any? { val o = uniList(a).toMutableList(); o.add(b); return o }

fun total(xs: Any?): Any? {
    var sum: Any? = 0.0
    for (_item1 in uniList(xs)) {
        var x: Any? = _item1
        sum = uniAdd(sum, x)
    }
    return sum
}
fun main() {
    var name: Any? = "UniLang"
    var scores: Any? = mutableListOf<Any?>(80.0, 90.0, 100.0)
    uniPrint(uniAdd("Hello, ", name))
    uniPrint(total(scores))
    uniPrint(uniLen(scores))
    if (uniTruthy(uniGe(total(scores), 270.0))) {
        uniPrint("excellent")
    } else {
        uniPrint("keep going")
    }
    var i: Any? = 0.0
    while (uniTruthy(uniLt(i, 3.0))) {
        uniPrint(i)
        i = uniAdd(i, 1.0)
    }
}
