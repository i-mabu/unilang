class Animal:
    def __init__(self, name):
        self.name = name
    def speak(self):
        return (self.name + " speaks")
class Dog(Animal):
    def __init__(self, name):
        super().__init__(name)
    def speak(self):
        return (super().speak() + " (wan)")
def identity(x):
    return x
class Box:
    def __init__(self, v):
        self.v = v
    def get(self):
        return self.v
d = Dog("Pochi")
print(d.speak())
print(identity(42))
print(Box("hi").get())
