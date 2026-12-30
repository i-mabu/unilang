async function fetch(x) {
    return (x * 2);
}
async function main2() {
    let a = (await fetch(21));
    console.log(a);
    return (a + 1);
}
(async () => {
    console.log((await main2()));
})();
