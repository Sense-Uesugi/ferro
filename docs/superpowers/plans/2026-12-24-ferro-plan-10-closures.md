# Ferro Plan 10: Function values and closures

**Goal:** Functions are values: `apply(double, 4)`, `Shape.area` in a `Vec`, a callback in a struct. Closure literals, `fn(x) => x + n`, capture what they use, and `Option`, `Result` and `Vec` get methods that take them.

**Spec:** [v0.2 design](../specs/2026-12-24-ferro-v0.2-design.md), section 4. **Reasoning, code locations and attack programs:** [closures notes](../specs/2026-12-24-ferro-v0.2-notes/closures.md). The spec wins where they differ.

## Constraints

- Programs without function values give the same diagnostics, exit status and generated C as before. Exceptions: E0207 for a named function and E0214 for calling an expression, which are no longer errors in general, and new hints under E0102.
- **A borrowed function never escapes its call.** It can't be stored, returned, cloned, swapped or become a type argument. `&fn(..)` is its own kind of type, `FnRef`, never `Ref(_, Fn)`.
- **`&mut fn` never becomes `&fn`,** and a `mut fn` is never called through `&`. Otherwise a closure could run while it is running.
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
    Once,                           // directly an argument of a method that calls it at most once: borrows, but
                                    // its body may move captures out. Nothing sets it until task 7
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
    Move,                           // Own: not Copy, or Copy and changed. Once: moved out by the body
}

TyKind::Env(Vec<Ty>)        // what a closure captured, its *environment*. Shown as `captures(..)`, never written by a
                            // program. Like a tuple, but without a printer and a clone

// ferro_fir
Rvalue::FnValue { func: usize, args: Vec<Ty>, ty: Ty }   // a named function, or a closure without captures, as a value of
                                                         // type `ty`, a `Fn` or `FnRef`
Rvalue::Closure { func: usize, args: Vec<Ty>, env: Operand, ty: Ty }
                                                         // a closure. `env` is a reference to its environment for a
                                                         // `FnRef`, and the environment, which moves to the heap, for a `Fn`
FirFn::takes_env(&self, tcx) -> bool                     // the body of such a closure: its first parameter is a reference
                                                         // to the environment. The bodies come after the program's
                                                         // functions in `FirModule::fns`, as `parent.closure`, with the
                                                         // type parameters of the parent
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

- **A borrowing closure's environment is a local of the function around it,** so it outlives the call. The first C parameter of every function that is called through a value is really `void *`.
- **A capture is a place.** `FnLowerer::local_map` maps a `LocalId` to a `Place`, which is behind the environment in the body of a closure.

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

Tasks 1 to 4 are one person's work, in order. Tasks 5 and 6 were built together after them. Then 7a and 7b run in parallel. They meet only in the `MethodRes` list.

**What tasks 5 and 6 did.** `Uses::closure` in `own/alias.rs` counts what the body of a borrowing closure does, place by place, for the call that the closure is passed to; so `map(&self.items, fn(x) { self.total += *x })` is fine. An owning closure reads or moves its captures when it is made. `MoveCheck` in `own.rs` reports a move out of a closure that can run again (E0311). The borrow checker sees captures as ordinary reads, borrows and moves, so E0301 after a closure took something needs only its own notes.

**What tasks 7a and 7b find.** `Checker::closure` takes a function type as a hint whose unknown parts are `Ty::ERROR`, and says itself what it still needs (E0237). So a method can ask for `fn(T) -> <unknown>` and read the result from the type of the literal. `infer.rs` does this for generic functions (`partial_fn`). For the methods that call their closure at most once:

- `check_body` in `closure.rs` chooses the mode; it must choose `Once` for them. The ownership rules and `Capture::by` handle `Once` already.
- Lowering calls `closure_env` instead of lowering the argument, and then the body as `Callee::Fn(func, args)` with `Operand::Move(env)` as its first argument, if there is an environment. On the paths without the call the environment is dropped like any temporary. The test `called_once` in `lower/closure.rs` does this.
- Other methods, like `sort_by`, take an ordinary `&fn` or `&mut fn`, and call it with `Callee::Value`.
- Attacks 21, 23 and 24 of the notes, and 1 and 2 with the methods of `Vec`, become tests then. The others are in `tests/fail/closure_*.fe` and `tests/run/closure_*.fe`.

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
