//! Lowering of the methods of `Vec`.

use ferro_diag::Span;
use ferro_syntax::ast::{ExprId, ReceiverKind};

use super::FnLowerer;
use crate::fir::*;

impl<'a> FnLowerer<'a> {
    /// `recv.m(args)`: a call with a reference to the receiver, borrowed
    /// where it is, then the arguments. Sema made the reference type when
    /// it checked the call.
    pub(super) fn lower_vec_method(
        &mut self,
        dest: &Place,
        m: VecMethod,
        recv: ExprId,
        args: &[ExprId],
        span: Span,
    ) {
        let vec_ty = self.tcx.auto_deref(self.t.value_ty(recv));
        let mutable = m.receiver() == ReceiverKind::RefMut;
        let param = self
            .t
            .tcx
            .lookup(&TyKind::Ref(mutable, vec_ty))
            .expect("made by sema");
        let mut ops = vec![self.borrowed_receiver(recv, param)];
        ops.extend(self.operands(args));
        self.emit_call(dest, Callee::Vec(m), ops, span);
    }

    /// `recv.m(f)` for a method with a function: like any method, but
    /// `filter` takes the receiver by value.
    pub(super) fn lower_vec_fn(
        &mut self,
        dest: &Place,
        m: VecFn,
        recv: ExprId,
        args: &[ExprId],
        span: Span,
    ) {
        let vec_ty = self.tcx.auto_deref(self.t.value_ty(recv));
        let mutable = match m.receiver() {
            ReceiverKind::Value => None,
            ReceiverKind::Ref => Some(false),
            ReceiverKind::RefMut => Some(true),
        };
        let recv = match mutable {
            None => self.stable_operand(recv),
            Some(mutable) => {
                let param = self.t.tcx.lookup(&TyKind::Ref(mutable, vec_ty));
                self.borrowed_receiver(recv, param.expect("made by sema"))
            }
        };
        let mut ops = vec![recv];
        ops.extend(self.operands(args));
        if self.t.value_ty(args[0]) == Ty::NEVER {
            // `v.map(return 3)`: nothing to call.
            return;
        }
        self.emit_call(dest, Callee::VecFn(m), ops, span);
    }
}
