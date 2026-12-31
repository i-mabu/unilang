import java.util.*;
public class Main {
    static String s(Object v) {
        if (v == null) return "null";
        if (v instanceof Double) { double d = (Double) v; return d == Math.floor(d) ? String.valueOf((long) d) : String.valueOf(d); }
        if (v instanceof List) { List<?> xs = (List<?>) v; List<String> p = new ArrayList<>(); for (Object e : xs) p.add(s(e)); return "[" + String.join(", ", p) + "]"; }
        if (v instanceof Map) { Map<?, ?> m = (Map<?, ?>) v; List<String> p = new ArrayList<>(); for (Map.Entry<?, ?> e : m.entrySet()) { if (!String.valueOf(e.getKey()).startsWith("_uni_priv_")) p.add(e.getKey() + ": " + s(e.getValue())); } return "{" + String.join(", ", p) + "}"; }
        return String.valueOf(v);
    }
    static double num(Object v) { return v instanceof Number ? ((Number) v).doubleValue() : Double.parseDouble(String.valueOf(v)); }
    static boolean truthy(Object v) { if (v == null) return false; if (v instanceof Boolean) return (Boolean) v; if (v instanceof Number) return num(v) != 0; if (v instanceof String) return !((String) v).isEmpty(); return true; }
    static Object printv(Object... args) { List<String> p = new ArrayList<>(); for (Object a : args) p.add(s(a)); System.out.println(String.join(" ", p)); return null; }
    static Object add(Object a, Object b) { if (a instanceof String || b instanceof String) return s(a) + s(b); return num(a) + num(b); }
    static Object sub(Object a, Object b) { return num(a) - num(b); }
    static Object mul(Object a, Object b) { return num(a) * num(b); }
    static Object div(Object a, Object b) { return num(a) / num(b); }
    static Object modv(Object a, Object b) { return num(a) % num(b); }
    static Object neg(Object a) { return -num(a); }
    static Object eq(Object a, Object b) { return s(a).equals(s(b)); }
    static Object ne(Object a, Object b) { return !s(a).equals(s(b)); }
    static Object lt(Object a, Object b) { return num(a) < num(b); }
    static Object le(Object a, Object b) { return num(a) <= num(b); }
    static Object gt(Object a, Object b) { return num(a) > num(b); }
    static Object ge(Object a, Object b) { return num(a) >= num(b); }
    static Object lenv(Object a) { if (a instanceof List) return (double) ((List<?>) a).size(); if (a instanceof String) return (double) ((String) a).length(); if (a instanceof Map) return (double) ((Map<?, ?>) a).size(); return 0.0; }
    static Object rangev(Object a) { List<Object> o = new ArrayList<>(); for (int i = 0; i < num(a); i++) o.add((double) i); return o; }
    static List<Object> list(Object a) { return a instanceof List ? (List<Object>) a : new ArrayList<>(); }
    static List<Object> listOf(Object... xs) { return new ArrayList<>(Arrays.asList(xs)); }
    static Object index(Object a, Object i) { if (a instanceof List) return ((List<?>) a).get((int) num(i)); if (a instanceof String) return String.valueOf(((String) a).charAt((int) num(i))); if (a instanceof Map) return ((Map<?, ?>) a).get(s(i)); return null; }
    static Object strv(Object a) { return s(a); }
    static Object intv(Object a) { return Math.floor(num(a)); }
    static Object pushv(Object a, Object b) { List<Object> o = new ArrayList<>(list(a)); o.add(b); return o; }
    static Object dictOf(Object... kv) { Map<String, Object> m = new LinkedHashMap<>(); for (int i = 0; i + 1 < kv.length; i += 2) m.put(s(kv[i]), kv[i + 1]); return m; }
    static void setindex(Object a, Object i, Object v) { if (a instanceof List) ((List<Object>) a).set((int) num(i), v); else if (a instanceof Map) ((Map<String, Object>) a).put(s(i), v); }
static Object total(Object xs) {
    Object sum = 0.0;
    for (Object x : list(xs)) {
        sum = add(sum, x);
    }
    return sum;
}
public static void main(String[] args) {
    Object name = "UniLang";
    Object scores = listOf(80.0, 90.0, 100.0);
    printv(add("Hello, ", name));
    printv(total(scores));
    printv(lenv(scores));
    if (truthy(ge(total(scores), 270.0))) {
        printv("excellent");
    } else {
        printv("keep going");
    }
    Object i = 0.0;
    while (truthy(lt(i, 3.0))) {
        printv(i);
        i = add(i, 1.0);
    }
}
}
