class Animal {
    constructor(name) {
        this.name = name;
    }
    speak() {
        return (this.name + " speaks");
    }
}
class Dog extends Animal {
    constructor(name) {
        super(name);
    }
    speak() {
        return (super.speak() + " (wan)");
    }
}
function identity(x) {
    return x;
}
class Box {
    constructor(v) {
        this.v = v;
    }
    get() {
        return this.v;
    }
}
let d = new Dog("Pochi");
console.log(d.speak());
console.log(identity(42));
console.log(new Box("hi").get());
