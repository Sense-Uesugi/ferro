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
