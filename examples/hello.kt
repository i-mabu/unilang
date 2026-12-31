fun uniStr(v: Any?): String {
    return when (v) {
        null -> "null"
        is Boolean -> v.toString()
        is Double -> if (v == Math.floor(v)) v.toLong().toString() else v.toString()
        is String -> v
        is List<*> -> "[" + v.joinToString(", ") { uniStr(it) } + "]"
        is Map<*, *> -> if (v.containsKey("__uni_lambda") && v.containsKey("__uni_env")) "<lambda>" else "{" + v.entries.filter { !it.key.toString().startsWith("_uni_priv_") }.joinToString(", ") { it.key.toString() + ": " + uniStr(it.value) } + "}"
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

fun uniTypeParts(t: String): List<String> {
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
