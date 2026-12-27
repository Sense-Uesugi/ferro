//! The C functions for the methods of `Vec` that call a function of the
//! program: `map`, `filter`, `retain` and `sort_by`. There is one for each
//! method, vector type and function type that the program uses.
//!
//! While one of them runs, an element can be in two places of the vector or
//! in none. That is safe because nothing sees it. The function can't reach
//! the vector, which is borrowed or moved for the call. And it can't leave
//! in the middle, because a panic ends the program without dropping
//! anything.

use std::collections::BTreeSet;
use std::fmt::Write;

use ferro_fir::*;

use crate::types::{c_type, drop_fn, vec_fn};

/// The name of the C function for the method `m`, called on a `recv` with a
/// function of type `f`.
pub(crate) fn name(m: &FirModule, method: VecFn, recv: Ty, f: Ty) -> String {
    let vec_ty = m.tcx.auto_deref(recv);
    format!("{}_{}", vec_fn(m, vec_ty, method.name()), c_type(m, f))
}

/// Emits the functions that the program calls.
pub(crate) fn emit(m: &FirModule, out: &mut String) {
    // By name: a `&fn` and a `&mut fn` are one type in C.
    let mut done = BTreeSet::new();
    for f in &m.fns {
        for bb in &f.blocks {
            if let Terminator::Call {
                callee: Callee::VecFn(method),
                args,
                ..
            } = &bb.term
            {
                let [recv, func] = [0, 1].map(|i| f.operand_ty(&m.tcx, &args[i]));
                if done.insert(name(m, *method, recv, func)) {
                    emit_fn(m, *method, recv, func, out);
                }
            }
        }
    }
}

fn emit_fn(m: &FirModule, method: VecFn, recv: Ty, func: Ty, out: &mut String) {
    let vec_ty = m.tcx.auto_deref(recv);
    let elem = m.tcx.vec_elem(vec_ty).expect("checked by validate");
    let sig = m.tcx.fn_ty(func).expect("checked by validate");
    let (v, t, f) = (c_type(m, vec_ty), c_type(m, elem), c_type(m, func));
    let name = name(m, method, recv, func);
    // The function takes the element itself, or a pointer to it.
    let by_value = sig.params[0] == elem;
    let arg = |lvalue: &str| match by_value {
        true => lvalue.to_string(),
        false => format!("&{lvalue}"),
    };
    let text = match method {
        VecFn::Map => {
            let (out_v, u) = (
                c_type(
                    m,
                    m.tcx
                        .lookup(&TyKind::Vec(sig.ret))
                        .expect("the type of the result"),
                ),
                c_type(m, sig.ret),
            );
            let x = arg("v->ptr[i]");
            format!(
                "static {out_v} {name}(const {v} *v, {f} f) {{
    size_t n = v->len;
    if (n == 0) return ({out_v}){{ NULL, 0, 0 }};
    {u} *items = ferro_alloc(n * sizeof({u}));
    for (size_t i = 0; i < n; i++) items[i] = f.call(f.env, {x});
    return ({out_v}){{ items, n, n }};
}}"
            )
        }
        VecFn::Filter | VecFn::Retain => {
            let x = arg("v->ptr[i]");
            let drop = match m.tcx.needs_drop(elem) {
                true => format!("\n        else {}(&v->ptr[i]);", drop_fn(m, elem)),
                false => String::new(),
            };
            let body = format!(
                "    size_t kept = 0;
    for (size_t i = 0; i < v->len; i++) {{
        if (f.call(f.env, {x})) v->ptr[kept++] = v->ptr[i];{drop}
    }}
    v->len = kept;"
            );
            match method {
                VecFn::Filter => {
                    let body = body.replace("v->", "v.");
                    format!("static {v} {name}({v} v, {f} f) {{\n{body}\n    return v;\n}}")
                }
                _ => format!("static void {name}({v} *v, {f} f) {{\n{body}\n}}"),
            }
        }
        VecFn::SortBy => {
            let before = |a: &str, b: &str| format!("f.call(f.env, {}, {})", arg(a), arg(b));
            sort_fn(&v, &t, &f, &name, before)
        }
    };
    let _ = writeln!(out, "{text}");
}

/// A stable merge sort: an element goes in front of one that was before it
/// only if `before` says so. Runs of 16 are sorted by insertion, and then
/// merged into a second buffer and back.
///
/// `before` can give any answers. Every index stays in range by the sizes of
/// the runs alone, and each step moves every element exactly once, so the
/// vector keeps its elements, in some order.
fn sort_fn(v: &str, t: &str, f: &str, name: &str, before: impl Fn(&str, &str) -> String) -> String {
    let insert = before("x", "a[j - 1]");
    let unordered = before("a[mid]", "a[mid - 1]");
    let right_first = before("a[r]", "a[l]");
    format!(
        "static void {name}({v} *v, {f} f) {{
    size_t n = v->len;
    {t} *a = v->ptr;
    for (size_t lo = 0; lo < n; lo += 16) {{
        size_t hi = n - lo < 16 ? n : lo + 16;
        for (size_t i = lo + 1; i < hi; i++) {{
            {t} x = a[i];
            size_t j = i;
            for (; j > lo && {insert}; j--) a[j] = a[j - 1];
            a[j] = x;
        }}
    }}
    if (n <= 16) return;
    {t} *b = ferro_alloc(n * sizeof({t}));
    for (size_t run = 16; run < n; run *= 2) {{
        for (size_t lo = 0; lo < n; lo += 2 * run) {{
            size_t mid = n - lo < run ? n : lo + run;
            size_t hi = n - mid < run ? n : mid + run;
            size_t l = lo, r = mid, i = lo;
            if (mid < hi && {unordered}) {{
                while (l < mid && r < hi) {{
                    bool right = {right_first};
                    b[i++] = a[right ? r : l];
                    r += right;
                    l += !right;
                }}
            }}
            memcpy(&b[i], &a[l], (mid - l) * sizeof({t}));
            i += mid - l;
            memcpy(&b[i], &a[r], (hi - r) * sizeof({t}));
        }}
        {t} *sorted = b;
        b = a;
        a = sorted;
    }}
    if (a != v->ptr) {{
        v->ptr = a;
        v->cap = n;
    }}
    ferro_free(b);
}}"
    )
}
