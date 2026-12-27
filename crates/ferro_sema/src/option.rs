//! `Option` and `Result`: the prelude variants `Some`, `None`, `Ok` and
//! `Err` written without an expected enum type, the `?` operator, and the
//! methods of the two enums.
//!
//! Both are ordinary enums (see `BuiltinEnum`), so patterns, printing,
//! drops and moves need nothing special. Their types are inferred only
//! locally: `Some(e)` is an `Option` of whatever `e` is, and the other
//! variants need an expected type from their context (E0237).

use ferro_diag::{Diagnostic, Span};
use ferro_syntax::Symbol;
use ferro_syntax::ast::*;

use crate::check::{Checker, Generic};
use crate::generics::TypeRef;
use crate::{BuiltinEnum, EnumFn, FnTy, MethodRes, Ty, TyCtx};

impl Checker<'_> {
    /// `Some`, `None`, `Ok` or `Err` (called with `args`, or bare), where
    /// no local or function of that name exists and the expected type is
    /// not an enum with that variant.
    pub(crate) fn prelude_variant(
        &mut self,
        e: ExprId,
        sym: Symbol,
        args: Option<&[ExprId]>,
        expected: Option<Ty>,
        span: Span,
    ) -> Ty {
        let which = BuiltinEnum::of_variant(sym).expect("a prelude variant");
        let variant = self.name(sym).to_string();
        if sym == Symbol::SOME {
            // `Some(x)` is an `Option` of whatever `x` is.
            if let Some(&[arg]) = args {
                let inner = self.expr(arg);
                if inner == Ty::ERROR {
                    return Ty::ERROR;
                }
                let ty = self.t.tcx.option(inner);
                self.t.variant.insert(e, (ty, BuiltinEnum::SOME));
                return ty;
            }
            // `Some` without arguments, or with too many: the errors for
            // an `Option` that was expected.
            let ty = self.t.tcx.option(Ty::ERROR);
            self.variant_ctor(e, TypeRef::Ty(ty), BuiltinEnum::SOME, args, span, None);
            return Ty::ERROR;
        }
        if let Some(args) = args {
            self.check_args_only(args);
        }
        match expected {
            Some(Ty::ERROR) => {}
            Some(t) if t != Ty::NEVER => {
                let found = match which {
                    BuiltinEnum::Option => "Option[_]",
                    BuiltinEnum::Result => "Result[_, _]",
                };
                let msg = format!("expected `{}`, found `{found}`", self.ty_name(t));
                self.err(
                    Diagnostic::error("E0202", "mismatched types")
                        .primary(span, msg)
                        .note(format!(
                            "`{variant}` is a variant of the built-in `{}`",
                            which.name()
                        )),
                );
            }
            _ => {
                let arg_ty = |cx: &Self| {
                    args.and_then(|a| a.first())
                        .map(|a| cx.t.ty(*a))
                        .filter(|t| *t != Ty::ERROR && *t != Ty::NEVER)
                        .map(|t| cx.ty_name(t))
                };
                let example = match sym {
                    Symbol::NONE => "`let x: Option[int] = None`".to_string(),
                    Symbol::OK => format!(
                        "`let r: Result[{}, E] = Ok(...)`, with the error type for `E`",
                        arg_ty(self).unwrap_or_else(|| "T".to_string())
                    ),
                    _ => format!(
                        "`let r: Result[T, {}] = Err(...)`, with the value type for `T`",
                        arg_ty(self).unwrap_or_else(|| "E".to_string())
                    ),
                };
                let d = Diagnostic::error("E0237", "type annotations needed")
                    .primary(span, format!("can't tell which `{}` this is", which.name()))
                    .hint(format!("give the value a type, e.g. {example}"));
                let d = match (self.returns_open(), which) {
                    (false, _) => d,
                    (true, BuiltinEnum::Option) => d.hint("if the closure returns it, write its result type, e.g. `fn(..) -> Option[int] { ... }`"),
                    (true, BuiltinEnum::Result) => d.hint("if the closure returns it, write its result type, e.g. `fn(..) -> Result[int, String] { ... }`"),
                };
                let d = self.variant_hint(d, sym);
                self.err(d);
            }
        }
        Ty::ERROR
    }

    /// `a?`: the value inside the `Ok` or `Some` that `a` holds. On `Err`
    /// or `None`, the function returns it, so it must return a `Result`
    /// with the same error type, or an `Option` (E0238).
    pub(crate) fn try_expr(&mut self, e: ExprId, a: ExprId) -> Ty {
        let ty = self.expr(a);
        if matches!(ty, Ty::ERROR | Ty::NEVER) {
            return ty;
        }
        let span = self.span(e);
        let Some(which) = self.t.tcx.builtin_enum_of(ty) else {
            let msg = "the `?` operator can only be applied to an `Option` or a `Result`";
            let d = Diagnostic::error("E0238", msg)
                .primary(span, format!("this is a `{}`", self.ty_name(ty)));
            let d = if self.around_rc_deref(a).is_some() {
                d.hint("the value in an `Rc` may have other owners, so `?` can't take it apart; match on a reference to it, or use `?` on a copy")
            } else if self
                .t
                .tcx
                .builtin_enum_of(self.t.tcx.auto_deref(ty))
                .is_some()
            {
                d.hint("`?` takes the value apart, so it needs the value itself, not a reference to it or a box of it")
            } else {
                d
            };
            self.err(d);
            return Ty::ERROR;
        };
        let value = self
            .t
            .tcx
            .builtin_payload(ty, which.success())
            .expect("`Some` and `Ok` hold a value");
        if self.returns_open() {
            self.unknown_try_result(span, which, ty);
            return value;
        }
        let ret = self.ret_ty;
        if ret == Ty::ERROR {
            return value;
        }
        let closure = !self.closures.is_empty();
        let function = if closure { "closure" } else { "function" };
        let returns = format!("this {function} returns `{}`", self.ty_name(ret));
        if self.t.tcx.builtin_enum_of(ret) != Some(which) {
            let (exits, hint) = match which {
                BuiltinEnum::Option => (
                    "`None`".to_string(),
                    format!(
                        "make the {function} return an `Option`, or handle `None` here with `match` or `unwrap_or`"
                    ),
                ),
                BuiltinEnum::Result => {
                    let err = self.t.tcx.builtin_payload(ty, BuiltinEnum::ERR).unwrap();
                    (
                        "the `Err`".to_string(),
                        format!(
                            "make the {function} return a `Result[_, {}]`, or handle the error here with `match`",
                            self.ty_name(err)
                        ),
                    )
                }
            };
            let msg = format!(
                "the `?` operator on {} can only be used in a {function} that returns {}",
                Generic::of(which).a_value(),
                Generic::of(which).a_value()
            );
            let ret_span = self.ret_span;
            self.err(
                Diagnostic::error("E0238", msg)
                    .primary(span, format!("returns {exits} early"))
                    .secondary(ret_span, returns)
                    .hint(hint),
            );
            return value;
        }
        if which == BuiltinEnum::Result {
            let err = self.t.tcx.builtin_payload(ty, BuiltinEnum::ERR).unwrap();
            let ret_err = self.t.tcx.builtin_payload(ret, BuiltinEnum::ERR).unwrap();
            if err != ret_err {
                let msg = format!(
                    "`?` can't return an error of type `{}` from a {function} whose errors are `{}`",
                    self.ty_name(err),
                    self.ty_name(ret_err)
                );
                let ret_span = self.ret_span;
                self.err(
                    Diagnostic::error("E0238", msg)
                        .primary(span, format!("the error here is a `{}`", self.ty_name(err)))
                        .secondary(ret_span, returns)
                        .note("`?` returns the error as it is: error types are never converted")
                        .hint(format!(
                            "handle the error with `match`, and return `Err(...)` with a `{}` yourself",
                            self.ty_name(ret_err)
                        )),
                );
            }
        }
        value
    }

    /// A method call on a value of the built-in enum `ty` (reached through
    /// any references and boxes).
    pub(crate) fn builtin_enum_method(
        &mut self,
        e: ExprId,
        ty: Ty,
        which: BuiltinEnum,
        name: Ident,
        args: &[ExprId],
        expected: Option<Ty>,
    ) -> Ty {
        let method = self.name(name.sym).to_string();
        if let Some(m) = EnumFn::named(which, &method) {
            return self.enum_fn(e, ty, which, m, args, expected);
        }
        let value = self
            .t
            .tcx
            .builtin_payload(ty, which.success())
            .expect("`Some` and `Ok` hold a value");
        let (res, params, ret) = match (which, method.as_str()) {
            (BuiltinEnum::Option, "is_some") => {
                (MethodRes::IsVariant(BuiltinEnum::SOME), vec![], Ty::BOOL)
            }
            (BuiltinEnum::Option, "is_none") => {
                (MethodRes::IsVariant(BuiltinEnum::NONE), vec![], Ty::BOOL)
            }
            (BuiltinEnum::Result, "is_ok") => {
                (MethodRes::IsVariant(BuiltinEnum::OK), vec![], Ty::BOOL)
            }
            (BuiltinEnum::Result, "is_err") => {
                (MethodRes::IsVariant(BuiltinEnum::ERR), vec![], Ty::BOOL)
            }
            (_, "unwrap") => (MethodRes::Unwrap, vec![], value),
            (_, "unwrap_or") => (MethodRes::UnwrapOr, vec![value], value),
            (BuiltinEnum::Result, "ok" | "err") => {
                let vi = if method == "ok" {
                    BuiltinEnum::OK
                } else {
                    BuiltinEnum::ERR
                };
                let held = self.t.tcx.builtin_payload(ty, vi).unwrap();
                let ret = self.t.tcx.option(held);
                (MethodRes::VariantToOption(vi), vec![], ret)
            }
            _ => {
                self.check_args_only(args);
                let msg = format!(
                    "no method named `{method}` found for type `{}`",
                    self.ty_name(ty)
                );
                let names: &[&str] = match which {
                    BuiltinEnum::Option => &["is_some", "is_none", "unwrap", "unwrap_or"],
                    BuiltinEnum::Result => &["is_ok", "is_err", "unwrap", "unwrap_or", "ok", "err"],
                };
                let with_fns = EnumFn::of(which).iter().map(|m| m.name());
                let names: Vec<&str> = names.iter().copied().chain(with_fns).collect();
                let names = [&names[..], &["clone"]].concat();
                let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
                let (last, rest) = quoted.split_last().unwrap();
                let methods = format!("{} and {last}", rest.join(", "));
                let d = Diagnostic::error("E0225", msg).primary(name.span, "method not found");
                let d = self.similar_name_hint(d, name.sym, names.iter().copied());
                self.err(d.hint(format!("{} has {methods}", Generic::of(which).a_value())));
                return Ty::ERROR;
            }
        };
        self.check_call_args(e, &format!("method `{method}`"), &params, args);
        self.t.method.insert(e, res);
        ret
    }

    /// The call `e` of the method `m`, which takes a function, on a value of
    /// the built-in enum `ty`. `expected` is only a hint.
    fn enum_fn(
        &mut self,
        e: ExprId,
        ty: Ty,
        which: BuiltinEnum,
        m: EnumFn,
        args: &[ExprId],
        expected: Option<Ty>,
    ) -> Ty {
        self.t.method.insert(e, MethodRes::EnumFn(m));
        let what = format!("method `{}`", m.name());
        // The count is all that matters of the parameters.
        if !self.check_arg_count(e, &what, &[ty], args) {
            self.check_args_only(args);
            return Ty::ERROR;
        }
        let tcx = &mut self.t.tcx;
        let payload = |tcx: &TyCtx, ty, vi| tcx.builtin_payload(ty, vi);
        let value = payload(tcx, ty, which.success()).expect("`Some` and `Ok` hold a value");
        let error = |tcx: &TyCtx, ty| match which {
            BuiltinEnum::Option => None,
            BuiltinEnum::Result => payload(tcx, ty, BuiltinEnum::ERR),
        };
        let err = error(tcx, ty);
        let params = payload(tcx, ty, m.called_on(which)).into_iter().collect();
        // The same enum with other contents.
        let with = |tcx: &mut TyCtx, value, err: Option<Ty>| match err {
            Some(err) => tcx.result(value, err),
            None => tcx.option(value),
        };
        let expected = expected.filter(|&ty| tcx.builtin_enum_of(ty) == Some(which));
        let wanted = |tcx: &TyCtx, vi| expected.and_then(|ty| payload(tcx, ty, vi));
        let ret = match m {
            EnumFn::Map => wanted(tcx, which.success()).unwrap_or(Ty::ERROR),
            EnumFn::MapErr => wanted(tcx, BuiltinEnum::ERR).unwrap_or(Ty::ERROR),
            EnumFn::AndThen => {
                let value = wanted(tcx, which.success()).unwrap_or(Ty::ERROR);
                with(tcx, value, err)
            }
            EnumFn::UnwrapOrElse => value,
        };
        let Some(f) = self.callback(args[0], params, ret, true) else {
            return Ty::ERROR;
        };
        if self.t.ty(args[0]) == Ty::NEVER {
            return Ty::NEVER;
        }
        let tcx = &mut self.t.tcx;
        match m {
            EnumFn::Map => with(tcx, f.ret, err),
            EnumFn::MapErr => with(tcx, value, Some(f.ret)),
            EnumFn::UnwrapOrElse => value,
            EnumFn::AndThen => {
                let new = payload(tcx, f.ret, which.success());
                let same = tcx.builtin_enum_of(f.ret) == Some(which) && error(tcx, f.ret) == err;
                if !same {
                    self.not_and_then(args[0], which, f, ret);
                    return Ty::ERROR;
                }
                with(tcx, new.expect("`Some` and `Ok` hold a value"), err)
            }
        }
    }

    /// E0202 for the argument `a` of `and_then`: it is a function like `f`,
    /// and its result isn't a `ret`.
    fn not_and_then(&mut self, a: ExprId, which: BuiltinEnum, f: FnTy, ret: Ty) {
        let wanted = self.t.tcx.intern_fn(FnTy { ret, ..f.clone() });
        let hint = match self.t.tcx.builtin_enum_of(f.ret) {
            None => format!(
                "`map` takes a function that returns the value itself; `and_then` takes one that returns {}",
                Generic::of(which).a_value()
            ),
            Some(found) if found == which => {
                "`and_then` returns an error as it is: error types are never converted".to_string()
            }
            Some(_) => format!("the function must return {}", Generic::of(which).a_value()),
        };
        let outer = std::mem::replace(&mut self.open_types, true);
        self.mismatch(self.t.ty(a), wanted, self.span(a), Some(hint));
        self.open_types = outer;
    }
}
