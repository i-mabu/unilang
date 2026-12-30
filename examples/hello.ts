let name: any = "UniLang";
let scores: any = [80, 90, 100];
function total(xs: any): any {
    let sum: any = 0;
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
let i: any = 0;
while ((i < 3)) {
    console.log(i);
    i = (i + 1);
}
