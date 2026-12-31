<?php
function uni_str($v) {
    if ($v === null) { return "null"; }
    if (is_bool($v)) { return $v ? "true" : "false"; }
    if ($v instanceof ArrayObject) { $v = $v->getArrayCopy(); }
    if (is_array($v) && isset($v["__uni_lambda"]) && isset($v["__uni_env"])) { return "<lambda>"; }
    if (is_float($v)) {
        if (is_nan($v)) { return "NaN"; }
        if (is_infinite($v)) { return $v > 0 ? "+Inf" : "-Inf"; }
        if (floor($v) === $v && abs($v) < 1e15) { return (string)(int)$v; }
        return (string)$v;
    }
    if (is_array($v)) {
        $parts = [];
        foreach ($v as $k => $x) { $parts[] = is_int($k) ? uni_str($x) : $k . ": " . uni_str($x); }
        $isList = $v === [] || array_keys($v) === range(0, count($v) - 1);
        return $isList ? "[" . implode(", ", $parts) . "]" : "{" . implode(", ", $parts) . "}";
    }
    if (is_object($v)) {
        if (method_exists($v, "__toString")) { return (string)$v; }
        $parts = [];
        foreach (get_object_vars($v) as $k => $x) {
            if (str_starts_with($k, "_uni_priv_")) { continue; }
            $parts[] = $k . ": " . uni_str($x);
        }
        return "{" . implode(", ", $parts) . "}";
    }
    return (string)$v;
}
function uni_print(...$args) {
    echo implode(" ", array_map("uni_str", $args)) . "\n";
    return null;
}
function uni_len($v) {
    if ($v instanceof ArrayObject) { $v = $v->getArrayCopy(); }
    if (is_string($v)) {
        $n = preg_match_all("/./us", $v);
        return $n === false ? strlen($v) : $n;
    }
    if (is_array($v)) { return count($v); }
    if (is_object($v) && !($v instanceof UniTask)) {
        $n = 0;
        foreach (get_object_vars($v) as $k => $x) {
            if (!str_starts_with($k, "_uni_priv_")) { $n++; }
        }
        return $n;
    }
    throw new TypeError("len: 対象外の型です");
}
function uni_add($a, $b) {
    if (is_string($a) || is_string($b)) { return uni_str($a) . uni_str($b); }
    return $a + $b;
}

$name = "UniLang";
$scores = [80, 90, 100];
function total($xs) {
    $sum = 0;
    foreach ($xs as $x) {
        $sum = uni_add($sum, $x);
    }
    return $sum;
}
uni_print(uni_add("Hello, ", $name));
uni_print(total($scores));
uni_print(uni_len($scores));
if ((total($scores) >= 270)) {
    uni_print("excellent");
} else {
    uni_print("keep going");
}
$i = 0;
while (($i < 3)) {
    uni_print($i);
    $i = uni_add($i, 1);
}
