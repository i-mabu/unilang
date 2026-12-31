<?php
function uni_str($v) {
    if ($v === null) { return "null"; }
    if (is_bool($v)) { return $v ? "true" : "false"; }
    if ($v instanceof ArrayObject) { $v = $v->getArrayCopy(); }
    if (is_array($v) && isset($v["__uni_lambda"]) && isset($v["__uni_env"])) { return "<lambda>"; }
    if (is_array($v)) {
        $parts = [];
        foreach ($v as $k => $x) { $parts[] = is_int($k) ? uni_str($x) : $k . ": " . uni_str($x); }
        $isList = array_keys($v) === range(0, count($v) - 1);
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
echo uni_str(uni_add("Hello, ", $name)) . "\n";
echo uni_str(total($scores)) . "\n";
echo uni_str(count($scores)) . "\n";
if ((total($scores) >= 270)) {
    echo uni_str("excellent") . "\n";
} else {
    echo uni_str("keep going") . "\n";
}
$i = 0;
while (($i < 3)) {
    echo uni_str($i) . "\n";
    $i = uni_add($i, 1);
}
