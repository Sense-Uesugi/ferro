# Ferro Plan 9: Traits

**Goal:** Programs can declare traits, implement them for their own types and the built-in ones, and use them as bounds. The built-in traits `Clone`, `Eq`, `Ord`, `Hash`, `Display` and `Drop` can be implemented, and then decide what `.clone()`, `==`, `<`, `contains`, `{}` and drops do.

**Spec:** [v0.2 design](../specs/2026-12-24-ferro-v0.2-design.md), sections 3, 7 and 8. **Reasoning, code locations and attack programs:** [traits notes](../specs/2026-12-24-ferro-v0.2-notes/traits.md). The spec wins where they differ. `dyn` types are plan 11; they are parsed and refused (E0272).

## Constraints

- Every valid program without traits gives the same diagnostics, exit status and generated C as before. Only messages that mention traits differ: for unknown bounds, unmet bounds, `impl` blocks for built-in types, `Self` in the wrong place, and what can stand at the top of a file.
- `TyCtx::find_impl` is the only answer to "does this type have that trait?". `satisfies` asks it. Nothing looks into `impls` to decide that by itself.
- Bodies are checked once, before specialization. A call of a trait's method is a call of the function in the trait, with the type that is `Self` as its type argument, whatever that type is. `mono` finds the impl.
- An impl of a built-in trait is refused (`Op::pending`, E0272) until everything that runs the operation asks for the program's version. So a half-finished task can't be wrong, only incomplete.
- No built-in code may trust a user's `eq`, `cmp`, `hash` or `clone` for the safety of memory (attack A18).
- No third-party crates. Clippy and fmt clean at every commit. ISO C11 output, clean under ASan and UBSan with gcc and clang. Builds with Rust 1.88.
- Codes: E0260 to E0263, E0265 to E0267, E0270 and E0272 in task 1; E0271 and E0312 in task 3.
- Matches on `Bound`, `Op`, `TyKind`, `MethodRes`, `Callee` and similar enums that decide whether something is safe are exhaustive.

## Shared names

```rust
// ferro_syntax::ast
// Item::Trait(TraitDecl { name, fns, incomplete, span })
// ImplDecl.trait_name: Option<Ident>     `impl Trait for Type`; then `ty` is any type
// FnDecl.body: Option<Block>             `None` only in a trait
// TypeExprKind::Dyn(Ident)

// ferro_sema::traits
pub struct TraitId(pub u32);
pub struct ImplId(pub u32);
pub enum Bound { Copy, Clone, Eq, Ord, Hash, Display, Drop, User(TraitId) }
pub enum Op { Clone, Eq, Ord, Hash, Display, Drop }      // what a built-in trait lets a type define
pub struct TraitDef { pub name: String, pub span: Span, pub self_param: ParamId, pub methods: Vec<TraitMethod> }
pub struct TraitMethod { pub name: Symbol, pub func: FnId, pub default: bool }
pub struct ImplDef { pub bound: Bound, pub params: Vec<ParamId>, pub ty: Ty, pub span: Span, pub methods: Vec<Option<FnId>> }
pub enum TyCtor { Plain(Ty), Tuple(usize), Box, Rc, Vec, Adt(AdtId), Template(TemplateId) }   // a new kind of type goes here
pub enum ImplSource { Written(ImplId, Vec<Ty>), Builtin, Param }
pub struct Missing { pub bound: Bound, pub ty: Ty }      // the part of the type that is to blame
pub enum OpImpl { User(FnId, Vec<Ty>), Builtin }

TyCtx::find_impl(&self, b: Bound, ty: Ty) -> Result<ImplSource, Missing>
TyCtx::trait_fn(&self, t: TraitId, n: usize, ty: Ty) -> (FnId, Vec<Ty>)   // what method `n` runs for `ty`
TyCtx::op_impl(&self, op: Op, ty: Ty) -> OpImpl                           // what `op` runs for `ty`
TyCtx::op_parts(&self, op: Op, ty: Ty) -> Vec<Ty>                         // where the compiler's version goes on
TyCtx::op_sig(&mut self, op: Op, ty: Ty) -> FnSig
TyCtx::ordering(&mut self) -> Ty

// ferro_sema::tables
// FnInfo.trait_item: Option<TraitItem>   TraitItem::{Decl(TraitId, usize), Impl(ImplId)}
// MethodRes::Method(f) and MethodRes::Assoc(f), with `f` in a trait and Tables.type_args[call] = [Self]
// MethodRes::Op(Op, Ty)                  `x.cmp(&y)`: the receiver, then `op_sig`'s other parameters
// MethodRes::OpFn(Op, Ty)                `Ord.cmp(&x, &y)`: all of `op_sig`'s parameters
// `x.clone()` stays MethodRes::Clone and Rvalue::Clone

// ferro_fir
// FirFn.trait_method: Option<(TraitId, usize)>
// Callee::Op(Op, Ty)                     becomes Callee::Fn if the program defines the operation
// FirModule.ops: HashMap<(Op, Ty), Option<usize>>
FirModule::user_op(&self, op: Op, ty: Ty) -> Option<&FirFn>   // the one question of the C generator
ferro_fir::ops::ops_of(tcx: &TyCtx, f: &FirFn) -> Vec<(Op, Ty, Span)>
```

**One table.** `ops_of` lists the operations in a function: `Rvalue::Clone`, comparisons, `StatementKind::Drop`, `{}`, `contains`, `clear`, `Callee::Op`. `mono` follows them through `op_impl` and `op_parts`, asks for the instances and fills `FirModule.ops`. The growth check follows the same three functions. The C generator asks `user_op` wherever it writes code for an operation. A new way to run an operation goes into `ops_of`, a new kind of type into `op_parts` and `ctor`; then all three agree. For an `Rc`, a clone has no parts: it is another handle, so an `Rc[T]` is `Clone` whatever `T` is.

**Limits.** An impl's function counts as itself in the limits on copies, not as the trait's function that the program calls. The span of an operation is there for that error: `queue_op` passes it on to `target`.

**Symbols.** `i{impl}_{name}` for a function of an impl, `t{trait}_{name}` in a trait before it is specialized, `g{n}_{name}` for an instance.

## Tasks

| # | Task | Owns | After |
|---|---|---|---|
| 1 | **Core.** Syntax and site highlighting; tables of traits and impls; coherence, signatures, default methods; traits of the program as bounds; method lookup, qualified and associated calls; trait calls in FIR, `mono` and the growth check | everything | plan 7 |
| 2 | **`Eq`, `Ord`, `Hash`.** The built-in versions, field by field; `==`, `!=`, `<`, `<=`, `>`, `>=` and `contains` on every type that has them; `.eq()`, `.cmp()`, `.hash()` | new `ferro_codegen_c/src/ops.rs`, `vec.rs`, the operator parts of `expr.rs`, `lower.rs` and `validate.rs` | 1 |
| 3 | **`Clone` and `Drop`.** Written impls run for parts; types that lose the automatic clone; E0271, E0312 | `ty.rs` (`needs_drop`), `own.rs`, the clone and drop glue in `ferro_codegen_c/src/types.rs` | 1 |
| 4 | **`Display` and `format`.** `{}` and `.to_string()` on every type that has `Display`; `format("..", args)` | `format.rs`, the printing parts of `expr.rs`, `lower.rs` and `ferro_codegen_c`, `ferro_rt` | 1 |

Tasks 2, 3 and 4 run in parallel.

### What tasks 2 to 4 fill in

| Place | 2 | 3 | 4 |
|---|---|---|---|
| `Op::pending` in `traits.rs`: set the line to `false` last | `Eq`, `Ord`, `Hash` | `Clone`, `Drop` | `Display` |
| Types with the compiler's version, in `traits.rs` | `has_eq`, `has_ord`, `has_hash` | `not_clone` | `has_display` |
| Where that version goes on: `op_parts` | `Eq`, `Ord`, `Hash` | `Clone`, `Drop` | `Display` |
| `op_value` in `ferro_codegen_c/src/types.rs` | three arms | `Clone` | `Display` |
| Fail test that turns into run tests | `trait_eq_ord_hash.fe` | `trait_clone_drop.fe` | `trait_display.fe` |
| Attack programs | A7, A13, A18 | A4, A5, A8, A9, A17, A19 | A14 |

**Task 2**

- `has_eq` and its siblings return a `bool` for scalars today. For compound types they must name the part that lacks the trait, as `not_clone` does, and ask `find_impl_in` for each part, with `seen`, so that a recursive type ends.
- Structs and enums of the program have `Eq`, `Ord` and `Hash` only with an impl. `Option` and `Result` have them if their arguments do, and `Ordering` has all three.
- `==` on two places borrows them. `Rvalue::Binary` stays; the C generator picks the user function. `==` on floats keeps its meaning, in generic code too, while `cmp` orders NaN before every number.
- `Ordering` can be named already. `find_variant` leaves its variants out, so `match e { Less => 1 }` still binds a variable where nothing expects an `Ordering`.
- `string_errors.fe` line 20 (`s < fixed`) and two unit tests in `check.rs` turn into valid programs.

**Task 3**

- `needs_drop` is true for a type with a `Drop` impl. The headers of all impls are known before the first field is resolved, and so before `needs_drop` is first asked.
- `not_clone` goes through a type with `clone_params`, which stops at references and at `Rc`. It must also stop at a type with `Drop` and without a `Clone` impl. While types are declared their fields aren't known, so a bound `T: Clone` in a field's type (`x: S[File]`) is answered too early. Keep those questions and ask them again after `finish_decls`. This must not be forgotten: such a type would be cloned bitwise.
- A bitwise copy is a correct clone only if no part needs a drop **and** no part has a written `Clone`. `has_clone_fn`, `owned_parts` and `clone_value` ask only the first.
- `.clone()` on a type with a written impl reaches `Rvalue::Clone`, so `clone_value` is the one place to call the user's function.
- Dropping the last handle of an `Rc` drops the value: `op_parts` says so, and the function that frees an `Rc` must call the written `drop`.
- `drop` runs before the fields are dropped, also for a value that is dropped as a part: at the start of the type's drop function.
- E0271: the parameters of a `Drop` impl have exactly the bounds of the type. Check it in `check_trait_impl`.

**Task 4**

- `ops_of` lists `{}` with the type of the argument, and `op_parts` looks through references, boxes and `Rc`.
- `to_string` takes a pointer. The value strings in `write_value` are C lvalues already.
- The result of `to_string` is a `String` that has to be dropped after printing.

### Docs, with each task

| Task | Chapters in `web/src/content/docs/docs/` |
|---|---|
| 1 | New chapter "Traits": declaring, implementing, bounds, default methods, `Self`, two traits with one name, which impls are allowed. Changes to 7 (methods), the generics chapter (bounds), 17 (E0241, E0260 to E0263, E0265 to E0267, E0270, E0272) and `index.md` |
| 2 | "Traits": `Eq`, `Ord`, `Hash`. Changes to 3 (operators), 6, 7 and 8 (comparing tuples, structs and enums), 13 and 14 (`<`, `contains`) |
| 3 | "Traits": `Clone`, `Drop`. Changes to 10 (clone of parts, when `drop` runs), 11 (boxes) and 17 (E0271, E0312) |
| 4 | "Traits": `Display`. Changes to 5 (printing, `format`) and 13 (making strings) |

Task 1 wrote no docs: its chapter is written with whichever of the others ends first.

## Done when

- [x] Attack programs of the notes that concern the core are tests: A6, A15, A16, and A4 for calls.
- [x] The other attack programs are tests with the verdicts given there, except those on `dyn` and `Rc`.
- [x] No line of `Op::pending` is `true`, and the function is gone.
- [x] Traits on structs, enums, built-in types and generic types run clean under the sanitizers, with gcc and clang.
- [x] A comparison with the previous branch shows no change for programs without traits but in the messages named above.
- [x] The 50,000-line benchmark is no slower (median 295 ms, against 326 ms for v0.1.0).
- [x] The guide has a chapter on traits.

## Results

- `Op::pending` is gone: every built-in trait can be implemented.
- `()` has `Eq` and `Hash` but no `Ord`, as in the notes. `cmp` on floats puts `NaN` first, while `<` on a bare float keeps its usual meaning.
- `panic` still takes one literal. Giving it format arguments would change what `panic("{}")` prints, so that is a decision for later.
- A trait of the program with a method called `to_string` makes `x.to_string()` ambiguous (E0267) on types with `Display`, by the rule for two traits with one name.
