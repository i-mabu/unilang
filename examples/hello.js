let name = "UniLang";
let scores = [80, 90, 100];
function total(xs) {
    let sum = 0;
    for (let x of xs) {
        sum = (sum + x);
    }
    return sum;
}
console.log(("Hello, " + name));
console.log(total(scores));
console.log((scores).length);
if ((total(scores) >= 270)) {
    console.log("excellent");
} else {
    console.log("keep going");
}
let i = 0;
while ((i < 3)) {
    console.log(i);
    i = (i + 1);
}
