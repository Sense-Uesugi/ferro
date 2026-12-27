---
title: Traits
description: "Methods that several types share: declaring traits, implementing them, bounds, and printing your own types."
sidebar:
  label: 20. Traits
---

A **trait** is a list of methods that a type can have. Types with the same trait can be used by the same [generic](19-generics.md) code, however different they are inside. Some traits are built in. Implementing them tells the compiler what to do with your types, for example how `{}` prints them.

## Declaring and implementing

A trait names its methods and leaves out their bodies. `impl Trait for Type` supplies them for one type:

```ferro
trait Shape {
    fn area(&self) -> f64
    fn scale(&mut self, by: f64)
}

type Circle struct { r: f64 }
type Rect struct { w: f64, h: f64 }

impl Shape for Circle {
    fn area(&self) -> f64 { 3.0 * self.r * self.r }
    fn scale(&mut self, by: f64) { self.r *= by }
}

impl Shape for Rect {
    fn area(&self) -> f64 { self.w * self.h }
    fn scale(&mut self, by: f64) {
        self.w *= by
        self.h *= by
    }
}

fn main() {
    var r = Rect { w: 2.0, h: 3.0 }
    r.scale(2.0)
    println("{} {}", r.area(), Circle { r: 1.0 }.area())    // 24 3
}
```

An impl must fit its trait exactly:

- **Every method without a body in the trait must be there** (E0261), and no others (E0262). Methods that only the type has go into an ordinary block, `impl Circle { .. }`.
- **The signatures must be the same** (E0263): the receiver, the types of the parameters and the result. Parameter names may differ.

A trait can't have the name of a type or of another trait (E0212). A trait isn't a type either: `fn f(s: Shape)` is E0260. To accept any type with the trait, use a bound.

## Traits as bounds

A trait works as a [bound](19-generics.md#bounds) on a type parameter. The body can then call the trait's methods:

```ferro
trait Shape {
    fn area(&self) -> f64
}

type Square struct { side: f64 }

impl Shape for Square {
    fn area(&self) -> f64 { self.side * self.side }
}

impl Shape for f64 {
    fn area(&self) -> f64 { 0.0 }
}

fn total[T: Shape](shapes: &Vec[T]) -> f64 {
    var sum = 0.0
    for s in shapes {
        sum += s.area()
    }
    sum
}

fn larger[T: Shape + Copy](a: T, b: T) -> T {
    if b.area() > a.area() { b } else { a }
}

fn main() {
    println("{}", total(&vec[Square { side: 1.0 }, Square { side: 2.0 }]))    // 5
    println("{}", larger(1.5, 2.5))                                           // 1.5
}
```

A type that lacks the trait is E0241 at the call. A call of a method that no bound of `T` offers is E0225, and the hint names the bound that would allow it. As with all generic code, each type gets its own copy of the function, so a call through a bound costs no more than a direct one.

All elements of a `Vec[T]` have the same type `T`, so `total` can't add up a mixed list of squares and circles. An enum with a variant for each shape can.

## Default methods

A method that has a body in the trait is a default. An impl can replace it or leave it out:

```ferro
trait Animal {
    fn name(&self) -> String
    fn sound(&self) -> String { "..." }
    fn speak(&self) -> String { self.name() + " says " + self.sound() }
}

type Fish struct {}
type Dog struct { name: String }

impl Animal for Fish {
    fn name(&self) -> String { "The fish" }
}

impl Animal for Dog {
    fn name(&self) -> String { self.name.clone() }
    fn sound(&self) -> String { "woof" }
}

fn main() {
    println("{}", Fish {}.speak())                  // The fish says ...
    println("{}", Dog { name: "Rex" }.speak())      // Rex says woof
}
```

A default method is checked once, for every type that may implement the trait. All it knows about `self` is the trait itself. So it can't use fields, and it treats `*self` as a value that moves: `fn copy(&self) -> Self { *self }` is E0305, even if every type with the trait is a number.

## `Self` and associated functions

In a trait, `Self` stands for the type that implements it. A function without a `self` parameter is an associated function, and is called on the type:

```ferro
trait Unit {
    fn unit() -> Self
    fn combine(self, other: Self) -> Self
}

impl Unit for int {
    fn unit() -> Self { 0 }
    fn combine(self, other: Self) -> Self { self + other }
}

impl Unit for String {
    fn unit() -> Self { "" }
    fn combine(self, other: Self) -> Self { self + other }
}

fn fold[T: Unit](items: Vec[T]) -> T {
    var items = items
    var all = T.unit()
    while let Some(x) = items.pop() {
        all = x.combine(all)
    }
    all
}

fn main() {
    println("{}", fold(vec[1, 2, 3]))           // 6
    println("{}", fold(vec["a", "b", "c"]))     // abc
    let zero: int = Unit.unit()
    println("{} {}", int.unit(), zero)          // 0 0
}
```

`T.unit()` and `int.unit()` say which type is meant. `Unit.unit()` leaves that to the expected type, and is E0237 if there is none.

## Generic impls

An impl can cover every instance of a generic type. Bounds on its parameters say for which arguments it holds:

```ferro
trait Size {
    fn size(&self) -> int
}

impl Size for String {
    fn size(&self) -> int { self.len() }
}

impl[T: Size] Size for Vec[T] {
    fn size(&self) -> int {
        var sum = 0
        for x in self { sum += x.size() }
        sum
    }
}

impl[A: Size, B: Size] Size for (A, B) {
    fn size(&self) -> int { self.0.size() + self.1.size() }
}

fn main() {
    println("{}", vec[("ab", "c"), ("d", "")].size())    // 4
}
```

Here `Vec[(String, String)]` has the trait, but `Vec[int]` doesn't: calling `size` on one is E0241, with a note that the `int` is to blame.

## How a method is found

In `x.name()`, references to `x` don't matter. The compiler tries the type of `x`, then what is inside if that is a box or an `Rc`, and so on. The first type that has a method called `name` decides. In each type, its own methods come before those of traits:

```ferro
trait Greet {
    fn greet(&self) -> String
}

type Cat struct {}

impl Cat {
    fn greet(&self) -> String { "purr" }
}

impl Greet for Cat {
    fn greet(&self) -> String { "hello from a cat" }
}

fn meet[T: Greet](x: &T) -> String { x.greet() }

fn main() {
    let c = Box.new(Cat {})
    println("{}", c.greet())            // purr
    println("{}", Greet.greet(&*c))     // hello from a cat
    println("{}", meet(&*c))            // hello from a cat
}
```

`Greet.greet(&*c)` names the trait, so the type's own method is out of the question. The receiver becomes the first argument, written the way the method takes it: `&x`, `&mut x`, or `x` for a method with `self`. Generic code sees only the trait, so it runs the trait's method too.

## Two traits with one name

If two traits of a type have a method with the same name, `x.name()` is E0267. Name the trait instead:

```ferro
trait Pilot { fn call(&self) -> String }
trait Sailor { fn call(&self) -> String }

type Ann struct {}

impl Pilot for Ann { fn call(&self) -> String { "mayday" } }
impl Sailor for Ann { fn call(&self) -> String { "ahoy" } }

fn main() {
    let ann = Ann {}
    println("{} {}", Pilot.call(&ann), Sailor.call(&ann))    // mayday ahoy
    println("{}", ann.call())                                // error[E0267]: `Ann` has more than one `call`
}
```

## Which impls are allowed

A type implements a trait at most once (E0265), so there is never a choice between two impls. All instances of a generic type count as one type here. These rules follow, and breaking them is E0266:

| Impl | |
|---|---|
| `impl Show for int`, `impl Show for Point` | Allowed. A trait of your own can be implemented for any type, built-in ones included |
| `impl[T] Show for Vec[T]`, `impl[T: Show] Show for Vec[T]` | Allowed: every type argument is a parameter of its own |
| `impl Show for Vec[int]`, `impl[T] Show for (T, T)` | Not allowed: only some vectors, or some pairs. Wrap the type in a struct |
| `impl[T: Other] Show for T` | Not allowed: every type at once |
| `impl Show for &int` | Not allowed. Implement it for `int`; calls look through references |
| `impl Display for int`, `impl[T] Display for Vec[T]` | Not allowed: a built-in trait for a built-in type. Wrap the type in a struct |
| `impl Copy for Point` | Not allowed: only [scalars and tuples of them](10-ownership.md#moves) are copied |

A type argument can't be a reference, and neither can `Self`: with `n: &int`, `n.show()` uses the impl for `int`.

## Printing your own types

`{}` works for types that have the built-in trait `Display`. Numbers, `bool`, `char` and `String` have it. For your own types, write the one method it wants, `to_string`:

```ferro
type Point struct { x: int, y: int }

impl Display for Point {
    fn to_string(&self) -> String {
        format("({}, {})", self.x, self.y)
    }
}

type Path struct { points: Vec[Point] }

impl Display for Path {
    fn to_string(&self) -> String {
        var s = ""
        for p in &self.points {
            if !s.is_empty() { s += " -> " }
            s += p.to_string()
        }
        s
    }
}

fn main() {
    let a = Point { x: 1, y: 2 }
    println("{} {:?}", a, a)                    // (1, 2) Point { x: 1, y: 2 }
    let path = Path { points: vec[a, Point { x: 3, y: 4 }] }
    println("{}", path)                         // (1, 2) -> (3, 4)
    println("{}", path.to_string().len())       // 16
}
```

[`format`](05-printing-panics-and-overflow.md#format) makes a `String` by the rules of `println`, which is usually the easiest way to write `to_string`.

- **`{}` calls `to_string`** in `print`, `println`, `eprintln` and `format`, and drops the string once it is printed. It looks through references, boxes and `Rc`s, so a `Box[Point]` prints like the `Point` in it.
- **`x.to_string()` works on every type with `Display`**, so `42.to_string()` is `"42"`.
- **`{:?}` needs no trait** and never calls `to_string`. It always shows what a value is made of.
- **Tuples, vectors, `Option`, `Result` and `()` have no `Display`.** There is no one obvious way to print them for people, so choose one: wrap the value in a struct, or build the text where you print it.

`Display` is also a bound. A generic type has it if its impl says so:

```ferro
type Labelled[T] struct { label: String, value: T }

impl[T: Display] Display for Labelled[T] {
    fn to_string(&self) -> String { format("{}: {}", self.label, self.value) }
}

fn boxed[T: Display](x: &T) -> String {
    format("[{}]", x)
}

fn main() {
    println("{}", boxed(&5))                                            // [5]
    println("{}", boxed(&Labelled { label: "size", value: 2.5 }))       // [size: 2.5]
}
```

All arguments of `println` are evaluated first, from left to right. Then `to_string` runs for each `{}` that needs it, and only then is anything printed. If a `to_string` prints something itself, that comes out before the line, not in the middle of it. If one [panics](05-printing-panics-and-overflow.md#panic), nothing of the line is printed.

Printing a type without `Display` is E0218, and calling its `to_string` is E0225. The hint shows the impl to write.

## Comparing and hashing

*Planned:* `Eq`, `Ord` and `Hash` for your own types.

## Cloning and dropping

*Planned:* your own `Clone` and `Drop`.

## Not supported yet

The compiler recognizes these and says so (E0272):

- **Traits that build on others**, `trait Child: Base`. Ask for both where you need them: `[T: Child + Base]`.
- **Traits with type parameters**, `trait Into[T]`, and methods with type parameters of their own in a trait.
- **Types and constants in traits**, `type Item` and `let size: int`. An associated function without parameters can stand in for a constant.
- **`dyn Trait`**, a value of any type that has the trait. It is planned for v0.2.

There are no traits for operators, so `+` can't be defined for your own types, and no bound allows arithmetic on a `T`.

## Example

[`examples/traits.fe`](../../../../../examples/traits.fe) prints lists of different types as tables with aligned columns, through one trait that says what the rows of a table look like.
