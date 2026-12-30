<?php
$name = "UniLang";
$scores = [80, 90, 100];
function total($xs) {
    $sum = 0;
    foreach ($xs as $x) {
        $sum = ($sum + $x);
    }
    return $sum;
}
echo ("Hello, " + $name) . "\n";
echo total($scores) . "\n";
echo count($scores) . "\n";
if ((total($scores) >= 270)) {
    echo "excellent" . "\n";
} else {
    echo "keep going" . "\n";
}
$i = 0;
while (($i < 3)) {
    echo $i . "\n";
    $i = ($i + 1);
}
