## Comparing and hashing

Three built-in traits decide how values are compared and hashed:

| Trait | Method | What it gives a type |
|---|---|---|
| `Eq` | `eq(&self, other: &Self) -> bool` | `==`, `!=`, and `contains` on a vector |
| `Ord` | `cmp(&self, other: &Self) -> Ordering` | `<`, `<=`, `>`, `>=` |
| `Hash` | `hash(&self) -> uint` | a number for finding a value in a table, the same for equal values |

Your own structs and enums have none of them until you say so. An empty `impl` is enough:

```ferro
type Point struct { x: int, y: int }

impl Eq for Point {}
impl Ord for Point {}
impl Hash for Point {}

fn main() {
    let (a, b) = (Point { x: 1, y: 5 }, Point { x: 2, y: 0 })
    println("{} {} {}", a == b, a != b, a < b)          // false true true
    println("{}", vec[a, b].contains(&Point { x: 2, y: 0 }))   // true
}
```

An empty `impl` selects the compiler's version, which works part by part:

- **Structs and tuples** are compared field by field, in the order of their declaration. The first field that differs decides.
- **Enums** are compared by variant first: one that is declared earlier is less. Two values of the same variant are compared by their fields. So `None` is less than every `Some`, and every `Ok` is less than every `Err`.
- **Vectors** are compared like words in a dictionary: `vec[1, 2]` is less than `vec[1, 2, 0]` and less than `vec[2]`.
- **Strings** are compared byte by byte, which is also the order of their characters: `"Zoe" < "ann"`, since capital letters come first.
- **Boxes and `Rc`s** are compared by what they hold, and hash like it. [`Rc.ptr_eq`](18-rc.md) asks whether two handles share one value.

Every field must have the trait too, or the `impl` is E0241 and names the field. For a generic type, that takes a bound: `impl[T: Eq] Eq for Pair[T] {}`.

These built-in types have the traits already:

| Type | `Eq` | `Ord` | `Hash` |
|---|---|---|---|
| integers, `bool`, `char`, `String`, `Ordering` | yes | yes | yes |
| `f32`, `f64` | yes | yes | no |
| `()` | yes | no | yes |
| tuples, `Option`, `Result`, `Vec`, `Box`, `Rc` | if their parts do | if their parts do | if their parts do |

A comparison on any other type is E0219. The message names the part that is missing the trait:

```console
error[E0219]: cannot apply operator `==` to type `Vec[(i64, Point)]`
 --> main.fe:5:19
  |
5 |     println("{}", v == w)
  |                   ^^^^^^
  = note: because `Point`, a part of `Vec[(i64, Point)]`, doesn't implement `Eq`
  = hint: add `impl Eq for Point {}`
```

Comparing never moves anything: both sides are only borrowed. They must have the same type, and operators don't look through references, so compare `*r == p` if `r` is a `&Point`.

### Writing your own version

Write the method to compare in another way. It then runs wherever a value of the type is compared, also inside other values: comparing two `Vec[Task]` calls the `eq` of `Task` for each pair of elements.

`cmp` returns an `Ordering`, a built-in enum with the variants `Less`, `Equal` and `Greater`:

```ferro
type Task struct { name: String, priority: int }

// The most urgent task first, then by name.
impl Ord for Task {
    fn cmp(&self, other: &Self) -> Ordering {
        match other.priority.cmp(&self.priority) {
            Equal => self.name.cmp(&other.name)
            different => different
        }
    }
}

fn main() {
    let sleep = Task { name: "sleep", priority: 1 }
    let eat = Task { name: "eat", priority: 3 }
    println("{} {:?}", eat < sleep, sleep.cmp(&eat))        // true Greater
    println("{}", vec[eat] <= vec[sleep])                   // true
}
```

`<`, `<=`, `>` and `>=` all come from `cmp`, and `!=` is the opposite of `eq`. `Eq` and `Ord` are separate: the compiler doesn't check that they agree, and a type can have either one alone.

The methods can be called on every type that has the trait, and as `Eq.eq(&a, &b)`, `Ord.cmp(&a, &b)` and `Hash.hash(&a)`. A method of the type itself with the same name comes first in `a.eq(..)`, but the operators only use the one in the `impl` of `Eq`.

### Hashing

`hash` makes a `uint` out of a value. It is what a hash map needs from its keys, together with `Eq`:

```ferro
type User struct { name: String, id: int, visits: int }

// Two values are the same user if their ids are.
impl Eq for User { fn eq(&self, other: &Self) -> bool { self.id == other.id } }
impl Hash for User { fn hash(&self) -> uint { self.id.hash() } }

fn main() {
    let before = User { name: "Ada", id: 7, visits: 1 }
    let after = User { name: "Ada", id: 7, visits: 2 }
    println("{} {}", before == after, before.hash() == after.hash())   // true true
    println("{}", ("a", 1).hash() == ("a", 2).hash())                  // false
}
```

- **Equal values must have equal hashes.** The compiler's versions of `Eq` and `Hash` fit together. If you write one of them, write the other: with an empty `impl Hash for User {}` above, equal users would have different hashes, because it also hashes `name` and `visits`. A map would then store both, or not find a user that is there. The compiler doesn't notice this.
- **To combine several fields, hash a tuple** of them: `(self.x, self.y).hash()`. Doing the arithmetic yourself soon overflows, which [panics](05-printing-panics-and-overflow.md#runtime-checks) in debug builds.
- **The hash is the same in every run**, so programs stay repeatable. The other side of that: somebody who chooses the keys can choose ones that all land in one place of a table and make it slow. Don't rely on `Hash` where strangers pick the keys and speed matters.
- **All bits of a hash are usable.** A table whose size is a power of two can take the lowest ones: `(key.hash() & 1023).as_int()`.
- **Floats have no `Hash`**, so they can't be keys: `NaN` isn't equal to itself, and would never be found again.

### Floats

`==` and `<` on two floats work as in other languages: `NaN` isn't equal to anything, and neither less nor greater. That also holds for a `T` that is a float, and `==` on two values that contain a `NaN` is false.

`cmp` has to give an answer for every pair, so it puts `NaN` before all numbers and says `Equal` for two of them. `<` on tuples, structs, vectors and other values with parts goes by `cmp`:

```ferro
let nan = 0.0 / 0.0
println("{} {} {:?}", nan == nan, nan < 1.0, nan.cmp(&1.0))   // false false Less
println("{} {}", vec[nan] == vec[nan], (nan, 1) < (1.0, 1))   // false true
```

### In generic code

As [bounds](19-generics.md#bounds), the traits allow a function to compare and hash values of any type that has them. The program's own versions run here too:

```ferro
fn largest[T: Ord + Clone](v: &Vec[T]) -> Option[T] {
    if v.is_empty() { return None }
    var best = 0
    for i in 1..v.len() {
        if v[i] > v[best] { best = i }
    }
    Some(v[best].clone())
}

fn main() {
    println("{:?} {:?}", largest(&vec["pear", "plum", "fig"]), largest(&vec[(1, 'a'), (1, 'b')]))
    // Some("plum") Some((1, 'b'))
}
```

An `eq`, `cmp` or `hash` that contradicts itself, such as a `cmp` that always answers `Less`, can make a program that relies on it wrong or panic, but never unsafe.

Comparing or hashing a chain of many thousand boxes can run out of stack, as [dropping it](18-rc.md) can.
## Cloning and dropping

`Clone` and `Drop` are the traits for what happens when a value is copied and when it goes away:

| Trait | Method | Runs |
|---|---|---|
| `Clone` | `clone(&self) -> Self` | for `.clone()`, and for each part of a larger value that is cloned |
| `Drop` | `drop(&mut self)` | when the value is [dropped](10-ownership.md#drops), before its fields are |

### Your own `clone`

Every type has a [`.clone()`](10-ownership.md#clone) that copies it field by field, without an impl. Write one if a copy should be something else:

```ferro
type Ticket struct { seat: int, copies: int }

impl Clone for Ticket {
    fn clone(&self) -> Self {
        Ticket { seat: self.seat, copies: self.copies + 1 }
    }
}

type Order struct { name: String, tickets: Vec[Ticket] }

fn twice[T: Clone](x: &T) -> (T, T) {
    (x.clone(), x.clone())
}

fn main() {
    let t = Ticket { seat: 7, copies: 0 }
    println("{:?}", t.clone())              // Ticket { seat: 7, copies: 1 }
    println("{:?}", Some(t.clone()).clone())    // Some(Ticket { seat: 7, copies: 2 })
    let order = Order { name: "Ann", tickets: vec[t] }
    println("{:?}", order.clone())          // Order { name: "Ann", tickets: [Ticket { seat: 7, copies: 1 }] }
    println("{:?}", twice(&order).1.tickets[0].copies)    // 1
}
```

The impl is used wherever a `Ticket` is cloned: in a struct, an enum, a tuple, a vector, a box, and in generic code. Only an [`Rc`](18-rc.md) is different, since its clone is another handle to the same value.

A method called `clone` in an ordinary block, `impl Ticket { .. }`, isn't part of the trait. `t.clone()` still calls it, but nothing else does: a vector of tickets and generic code don't know about it.

### Your own `drop`

`drop` is for cleaning up: giving back what the value stands for, or noting that it is gone.

```ferro
type Room struct { name: String }

impl Drop for Room {
    fn drop(&mut self) {
        println("leaving the {}", self.name)
    }
}

fn enter(name: String) -> Room {
    println("entering the {}", name)
    Room { name }
}

fn main() {
    let hall = enter("hall")
    if true {
        let kitchen = enter("kitchen")
        println("cooking")
    }
    let _ = enter("cellar")
    println("done")
}
```

```console
entering the hall
entering the kitchen
cooking
leaving the kitchen
entering the cellar
leaving the cellar
done
leaving the hall
```

It runs once for every value, at the points that [chapter 10](10-ownership.md#drops) lists: at the end of a block, on an early `return` or `?`, when a variable is overwritten, when a vector is cleared, or with the last handle of an `Rc`. Moving a value doesn't run it. The value may be changed in `drop`, and what is in its fields afterwards is dropped next, in the order of their declaration:

```ferro
type Room struct { name: String }
impl Drop for Room {
    fn drop(&mut self) { println("leaving the {}", self.name) }
}

type House struct { hall: Room, rooms: Vec[Room] }
impl Drop for House {
    fn drop(&mut self) {
        println("closing up")
        // From the last one to the first.
        while let Some(room) = self.rooms.pop() {}
    }
}

fn main() {
    let house = House {
        hall: Room { name: "hall" },
        rooms: vec[Room { name: "kitchen" }, Room { name: "attic" }],
    }
}
```

```console
closing up
leaving the attic
leaving the kitchen
leaving the hall
```

**Nobody calls `drop`.** `room.drop()` and `Drop.drop(&mut room)` are E0270, because the value would be dropped again later. `Drop` can't be a bound either. To drop a value early, move it into a function that does nothing with it:

```ferro
type Room struct { name: String }
impl Drop for Room {
    fn drop(&mut self) { println("leaving the {}", self.name) }
}

fn done[T](x: T) {}

fn main() {
    let room = Room { name: "hall" }
    done(room)                       // leaving the hall
    println("outside")               // outside
}
```

**A value with a `drop` stays whole.** A pattern can't move a part out of it (E0312), because `drop` may need all of it. Patterns that only copy a number, match on a reference, or take the whole value are fine:

```ferro
let Room { name } = room            // error[E0312]
match &room { Room { name } => println("{}", name) }    // fine: `name` is a reference
let name = std.mem.take(&mut room.name)    // fine with `var room`: leaves "" behind
```

**It isn't cloned automatically.** If the compiler copied a value that closes a file, the file would be closed twice. So `room.clone()` is E0241, and so is cloning anything that contains a `Room` other than in an `Rc`. If copies make sense, say how with an impl of `Clone`. An empty one, `impl Clone for Room {}`, asks for the copy field by field.

**For a generic type, the impl covers every instance.** It has the bounds of the type and no others: with `type Stack[T] struct`, write `impl[T] Drop for Stack[T]`. An impl for some instances only, `impl[T: Display] Drop for Stack[T]`, is E0271.

**`drop` is no guarantee.** A [panic](05-printing-panics-and-overflow.md#panic) ends the program at once, without dropping anything.
