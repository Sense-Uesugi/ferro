# Ferro Plan 10: Function values and closures

**Goal:** Functions are values: `apply(double, 4)`, `Shape.area` in a `Vec`, a callback in a struct. Closure literals, `fn(x) => x + n`, capture what they use, and `Option`, `Result` and `Vec` get methods that take them.

**Spec:** [v0.2 design](../specs/2026-12-24-ferro-v0.2-design.md), section 4. **Reasoning, code locations and attack programs:** [closures notes](../specs/2026-12-24-ferro-v0.2-notes/closures.md). The spec wins where they differ.

## Constraints

- Programs without function values give the same diagnostics, exit status and generated C as before. Exceptions: E0207 for a named function and E0214 for calling an expression, which are no longer errors in general, and new hints under E0102.
- **A borrowed function never escapes its call.** It can't be stored, returned, cloned, swapped or become a type argument. `&fn(..)` is its own kind of type, `FnRef`, never `Ref(_, Fn)`.
- **`&mut fn` never becomes `&fn`,** and a `mut fn` is never called through `&`. Otherwise a closure could run while it is running.
- Until tasks 5 and 6 are both in, a program with a closure literal is rejected after type checking (E0207, if it has no other error). Neither task may remove that error alone.
- No third-party crates and no unsafe. Clippy and fmt clean at every commit. ISO C11 output, clean under ASan and UBSan with gcc and clang. Clang also checks the type of every call through a pointer. Builds with Rust 1.88 (no `if let` match guards).
- Matches on `TyKind`, `MethodRes`, `CallRes`, `Callee`, `Rvalue` and similar enums that decide whether something is safe are exhaustive.
- New codes: E0311 (task 5). E0241 widens to `.clone()` on a type that holds a function.

## Shared names

```rust
// ferro_syntax::ast
TypeExprKind::Fn { mutable: bool, params: Vec<TypeExpr>, ret: Option<Box<TypeExpr>> }
    // `fn(A) -> B`, `mut fn(A)`. `&fn(..)` and `&mut fn(..)` are `Ref(_, Fn { mutable: false, .. })`
ExprKind::Closure(Closure)
pub struct Closure { pub params: Vec<ClosureParam>, pub ret: Option<TypeExpr>, pub body: ExprId }
pub struct ClosureParam { pub name: Option<Ident>, pub ty: Option<TypeExpr>, pub span: Span }  // no name: `_`

// ferro_sema::ty
TyKind::Fn { mutable: bool, sig: Vec<Ty> }      // owned. `sig`: the parameters, then the result
TyKind::FnRef { mutable: bool, sig: Vec<Ty> }   // `&fn(..)`, `&mut fn(..)`: Copy, contains_ref, no pointee
pub struct FnTy { pub mutable: bool, pub borrowed: bool, pub params: Vec<Ty>, pub ret: Ty }
TyCtx::fn_ty(&self, ty: Ty) -> Option<FnTy>     // for either kind, not through references
TyCtx::same_fn(&self, from: Ty, to: Ty) -> bool // `fn` used as `mut fn`, `&fn` as `&mut fn`: the same value in C

// ferro_sema::tables
pub struct Tables { ..
    pub fn_values: HashMap<ExprId, FnId>,       // `double`, `id[int]`, `Shape.area` used as a value;
                                                // its type arguments are in `type_args` under the same expression
    pub closures: HashMap<ExprId, ClosureInfo>, // by the literal
}
MethodRes::Field { index: u32, mutable: bool }
                            // `h.cb(x)`: calls the function in field `cb` of `h`, looking through references and boxes;
                            // `mutable` for a `mut fn`, so that the aliasing rules see it without the types
LocalInfo.depth: u32        // the number of closures around the declaration
Coercion.to                 // may be a `FnRef`: `&f`, or a reference to a function, passed as a borrowed function

pub struct ClosureInfo {
    pub params: Vec<LocalId>,       // one for each parameter; a `_` has one too, without a use
    pub ret: Ty,
    pub mutable: bool,              // the body changes something reached from a capture, or may
    pub mode: ClosureMode,
    pub captures: Vec<Capture>,     // in the order of first use in the body
    pub depth: u32,                 // a local declared at a smaller depth is captured, not the closure's own
}
pub enum ClosureMode {
    Borrow,                         // directly an argument for `&fn` or `&mut fn`
    Own,                            // anywhere else
    // Task 7 adds `Once`: directly an argument of a method that calls it at most once.
}
pub struct Capture {
    pub local: LocalId,             // the variable outside
    pub by: CaptureBy,
    pub span: Span,                 // the first use; for `RefMut`, the first change
}
pub enum CaptureBy {
    Copy,                           // the value is copied in: Copy and only read, or a reference or borrowed function
    Ref,                            // Borrow and Once: a `&` to the variable
    RefMut,                         // Borrow and Once: a `&mut` to the variable
    Move,                           // Own: not Copy, or Copy and changed. Task 5 turns a capture that a `Once`
                                    // closure moves out into a `Move`
}

// ferro_fir
Rvalue::FnValue { func: usize, args: Vec<Ty>, ty: Ty }   // a named function as a value of type `ty`, a `Fn` or `FnRef`
Rvalue::FnRef(bool, Place)                               // the owned function at the place, borrowed (`&f`, `&mut f`)
Callee::Value(Place)                                     // a `Fn` or `FnRef`, read after the arguments. Lowering borrows an
                                                         // owned function with `FnRef` first, so that E0301 and a bad index
                                                         // point at the function and not at the whole call

// C
struct ferro_fn<N> { R (*call)(void *, A..); void *env; void (*drop)(void *); }  // Fn
struct ferro_fnref<N> { R (*call)(void *, A..); void *env; }                     // FnRef
static R v_<symbol>(void *env, A..)      // calls the named function; made only for functions used as values.
                                         // A prefix: `f_a_v` would also be the function `a_v`
```

- **`fn` and `mut fn` of one signature share one C struct**, as do `&fn` and `&mut fn`. So using a `fn` as a `mut fn` needs no conversion in FIR; the validator accepts it by `TyCtx::same_fn`.
- **A closure body names the variables outside by their own `LocalId`s**, so `res`, `place_mutability` and the messages work as in any block. Whether a name is a capture follows from `LocalInfo.depth < ClosureInfo.depth`.
- **Captures of an inner closure from outside the outer one are captures of the outer one too.**
- **There is no reference to a borrowed function:** `&f` with `f: &fn()` is E0310. Through one, `*p = g` or `std.mem.swap(p, q)` could replace a borrowed function, and `match &mut {f}` would give a `&mut fn` a second name.
- **`TyCtx::borrow_mutability`** says whether a type is a reference or a borrowed function, and which kind. The ownership checks use it instead of `pointee`.

For tasks 5 and 6, and free to change as long as both agree:

```rust
// ferro_sema::ty, ferro_fir
TyKind::Env(EnvId)          // the captures of one closure; never written by a program. Not a tuple: tuples get printers and clones
Rvalue::Closure { func: usize, args: Vec<Ty>, captures: Vec<Operand>, ty: Ty }
```

A borrowing closure's captures live in the caller's frame, so they need a local of the environment type that outlives the call. The wrapper's first C parameter must really be `void *`.

## Tasks

| # | Task | Owns | After |
|---|---|---|---|
| 1 | Syntax: literals, function types, recovery, hints, dump, site highlighting | `ferro_syntax`, `web/src/syntax` | |
| 2 | Types `Fn` and `FnRef`: every type query, where they may be written, conversions, E0241, `{:?}` | `ferro_sema/src/{ty,check,generics,own,hints}.rs`, `ferro_codegen_c/src/types.rs` | 1 |
| 3 | Named functions, methods and generic functions as values; calls through values; rules C2 and C3 of the notes; FIR, borrowck, growth, specialization, C | `ferro_sema/src/{expr,method,infer,tables}.rs`, `own/alias.rs`, `ferro_fir`, `ferro_borrowck`, `ferro_codegen_c` | 2 |
| 4 | Type checking of literals into `ClosureInfo`: parameters, result, captures, kind, `return`, `?`, `break`; literals as arguments of generic functions; rejected afterwards | new `ferro_sema/src/closure.rs`, `{expr,check,infer,option}.rs` | 3 |
| 5 | Ownership of closures: rules C1 and C4 to C6, moves into a closure and out of one (E0311), moves inside the body | `ferro_sema/src/own.rs`, `own/alias.rs` | 4 |
| 6 | Lowering and C for closures: captures, owned, borrowed, call-once; the note of E0301 for a captured number | new `ferro_fir/src/lower/closure.rs`, `lower.rs`, `lower/pat.rs`, `mono.rs`, `validate.rs`, `ferro_codegen_c`, the message in `ferro_borrowck/src/check.rs` | 4 |
| 7a | `map`, `and_then`, `unwrap_or_else`, `map_err` on `Option` and `Result` | `ferro_sema/src/option.rs`, `ferro_fir/src/lower/option.rs` | 5, 6 |
| 7b | `Vec.map`, `filter`, `retain`, `sort_by` with a merge sort | `ferro_sema/src/vec.rs`, `ferro_fir/src/lower/vec.rs`, `ferro_codegen_c/src/types.rs` | 5, 6 |
| 8 | The rest of the attack tests, guide chapters, an example, a sort benchmark | `tests`, `web`, `examples`, `bench` | grows with 5 to 7 |

Tasks 1 to 4 are one person's work, in order. Then 5 and 6 run in parallel, and are merged together; the person who merges removes `Checker::reject_closures`, which reports the "not supported yet" error. Then 7a and 7b run in parallel. They meet only in the `MethodRes` list.

**What task 5 finds.** `escapes` in `own.rs` looks into the body of a closure, and reports a borrowing closure that isn't directly an argument (E0310); `MoveCheck` doesn't look into it. `Uses::captures` in `own/alias.rs` turns the `ClosureInfo` of a literal into accesses of the call it is passed to, so attacks 1 to 4, 16 and 17 are E0303 and E0304 already. It counts a capture as the whole variable: rule C1 compares the exact paths, so `map(&self.items, fn(x) { self.total += x })` is refused until then. The calls inside a body are checked like any others. The type checker has already reported an owning closure that captures a reference and a closure whose result is one (both E0310), and a body that changes something where `fn` or `&fn` is wanted (E0302).

**What task 6 finds.** Lowering owns a `TyCtx` it can add types to. `FnLowerer::local_map` maps a `LocalId` to a `Local`; a capture needs a `Place`.

**What tasks 7a and 7b find.** `Checker::closure` takes a function type as a hint whose unknown parts are `Ty::ERROR`, and says itself what it still needs (E0237). So a method can ask for `fn(T) -> <unknown>` and read the result from the type of the literal. `infer.rs` does this for generic functions (`partial_fn`).

## Guide chapters to change

Written in task 8, when closures run:

- New chapter on functions as values and closures: the four types, captures, what `mut` means, E0310 and E0311.
- 01 lexical structure: `=>` in literals. 04 functions: a function is a value; calls through a value. 05 printing: `{:?}` prints `<fn>`.
- 07 structs and methods: a field that holds a function, `h.cb(x)`, `Shape.area` as a value.
- 10 ownership: borrowed functions, captures, the function being called is borrowed.
- 12 option and result, 14 vectors: the new methods; 12 says that they are planned.
- 17 errors: E0102, E0202, E0203, E0207, E0209, E0212, E0214, E0225, E0237, E0238, E0241, E0301 to E0304, E0308, E0310, new E0311. `index.md`: the row "Traits, generics, closures".

## Done when

- [ ] All attack programs of the notes are tests with the verdicts given there.
- [ ] Function values in structs, enums, vectors, boxes and generic types run clean under the sanitizers with gcc and clang.
- [ ] A comparison with the previous branch shows no change for programs without function values.
- [ ] Sorting with `sort_by` is measured against Go and Rust.
- [ ] The guide has a chapter on closures.
