# Ferro Plan 11: `dyn Trait` and the finish line

**Goal:** Values of different types with one trait in common can be used side by side: `Vec[Box[dyn Shape]]`, `fn show(s: &dyn Shape)`, `Rc[dyn Shape]`. Then the examples and the website that finish v0.2.

**Spec:** [v0.2 design](../specs/2026-12-24-ferro-v0.2-design.md), sections 5 to 9. **Reasoning, layout in C and attack programs:** [traits notes](../specs/2026-12-24-ferro-v0.2-notes/traits.md), sections 6 to 8. The spec wins where they differ.

## Constraints

- Programs without `dyn` give the same diagnostics, exit status and generated C as before. Exceptions: E0272 for `dyn X`, and the hint of E0260 for a trait used as a type.
- **A `dyn` type never stands alone.** It is only ever the direct contents of a `Box`, an `Rc` or a reference (E0269), so no value, field, type argument, `swap` or assignment can have its size. The one exception is `Self` in a call of a trait's method.
- **A conversion keeps the pointer and adds a table.** Nothing converts back, and no container converts as a whole.
- Tables hold small wrapper functions, never cast pointers: clang's sanitizer checks the type of every call.
- No third-party crates and no unsafe. ISO C11 output, clean under ASan and UBSan with gcc and clang. Builds with Rust 1.88.
- Matches on `TyKind`, `MethodRes`, `CallRes`, `Callee`, `Rvalue` and similar enums that decide whether something is safe are exhaustive.
- New codes: E0268, E0269. E0241 widens to conversions and to `.clone()` of a `Box[dyn T]`.

## Shared names

```rust
// ferro_sema::ty
TyKind::Dyn(Bound)          // `dyn Shape`, `dyn Display`, `dyn Hash`: not Copy, needs dropping, no parts, no clone.
                            // Its own trait is an impl of the compiler's (`Impl::Builtin`); it has no others
TyCtx::dyn_of(&self, ty: Ty) -> Option<Bound>   // the trait, if `ty` itself is a `dyn` type
TyCtx::dyn_inside(&self, ty: Ty) -> Option<Ty>  // the `dyn` type that a `Box`, an `Rc` or a reference holds directly

// ferro_sema::tables
pub struct Tables { ..
    pub dyn_values: HashMap<ExprId, Ty>,        // a `Box[C]` or `Rc[C]` that becomes this `Box[dyn T]` or `Rc[dyn T]`.
                                                // `expr_ty` keeps the type before: that is what is moved
}
Tables::value_ty(&self, e: ExprId) -> Ty        // the type after such a conversion
Coercion.to                 // may be a `&dyn T`: then the place that `boxes` reaches can have another type,
                            // which is converted

// ferro_fir
Rvalue::Dyn(Operand, Ty)    // the `Box[C]`, `Rc[C]`, `&C` or `&mut C` as the `dyn` type `Ty`: the same pointer with
                            // the table for `C`
Callee::Dyn(TraitId, usize) // a method through the table of the first argument, a `&dyn T` or `&mut dyn T`.
                            // `mono::specialize` makes it of a call of the trait's method with a `dyn` type as `Self`
FirModule.dyn_fns: HashMap<(TraitId, Ty), Vec<usize>>   // for each converted type, the functions in its table
```

`Rvalue::Dyn` counts as an operation in `ops_of`: it drops the concrete value, and for `dyn Display` and `dyn Hash` prints or hashes it. In C, `Box[dyn T]`, `Rc[dyn T]` and both references are one struct, `{ void *data; const ferro_vt *vt; }`, and the "lvalue" of a `dyn` place is the struct that points to it.

## Tasks

| Task | What | Main files |
|---|---|---|
| 1 | The type: `TyKind::Dyn`, every type query, where it may be written (E0268, E0269), the hint of E0260, impls, bounds and type arguments | `ferro_sema/src/{ty,traits,check,generics,infer,endless}.rs` |
| 2 | Conversions: `dyn_values` in `expr_with`, call arguments in `ref_coercion`, inference with a `dyn` in the expected type, E0241 and E0202 with hints; functions that need the size (E0269) | `ferro_sema/src/{expr,infer,rc,vec,hints}.rs` |
| 3 | Method calls, default methods, `Shape.area(d)`; aliasing, moves and writes like the static case; `clone` | `ferro_sema/src/{trait_call,method,own}.rs` |
| 4 | Lowering, validation, the growth check, specialization | `ferro_fir`, `ferro_borrowck` |
| 5 | Tables, wrappers, drop, `{:?}`, `{}` and `hash` in C | new `ferro_codegen_c/src/dyn_.rs`, `types.rs`, `ops.rs`, `lib.rs` |
| 6 | Attack tests, a test for each error, run tests, random programs under the sanitizers | `tests` |
| 7 | The guide and an example | `web/src/content/docs/docs`, `README.md`, `examples` |
| 8 | `examples/hashmap.fe` with a generic map; `examples/wordfreq.fe` with the same map and `sort_by` | `examples`, `bench` |
| 9 | The website: landing page, comparison, roadmap, highlighting, new benchmark numbers | `web`, `bench` |

Tasks 1 to 7 are one person's work, in order. Tasks 8 and 9 are done separately.

## Done when

- [ ] The attack programs of the notes that use `dyn` are tests with the verdicts given there, and so are those on `Rc`.
- [ ] E0268 and E0269 have tests for every place where a `dyn` type can be written or inferred.
- [ ] `dyn` values in structs, enums, vectors, tuples, generic types and closures run clean under the sanitizers with gcc and clang.
- [ ] A comparison with the previous branch shows no change for programs without `dyn`.
- [ ] The guide explains `dyn`, and every snippet runs.
- [ ] The hash map and wordfreq examples use a generic map, and wordfreq prints what it printed before.
- [ ] The checks of section 9 of the spec pass.
