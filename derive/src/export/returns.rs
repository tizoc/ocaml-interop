// Copyright (c) Bruno Deferrari
// SPDX-License-Identifier: MIT

//! Support for `return` in the body of the exported functions.

use proc_macro2::{Span, TokenStream};
use quote::{quote, ToTokens};
use syn::{
    visit_mut::{self, VisitMut},
    Block, Expr, ExprBreak, Item, Lifetime, Token,
};

/// Generates the body of an exported function as an expression with the value it returns.
///
/// The body is not the one of a Rust function anymore, because the returned value has to be
/// converted. For this reason `return` is replaced by a `break` out of the body. Moving the
/// body into a closure is not an alternative: the borrows of the runtime by the arguments
/// would not end after their last use.
pub(crate) fn body_as_expression(body: &Block) -> TokenStream {
    let mut body = body.clone();
    let mut replacer = ReturnReplacer {
        label: Lifetime::new("'__ocaml_interop_body", Span::call_site()),
        replaced: false,
    };
    replacer.visit_block_mut(&mut body);

    if replacer.replaced {
        let label = replacer.label;
        quote! { #label: #body }
    } else {
        body.into_token_stream()
    }
}

struct ReturnReplacer {
    label: Lifetime,
    replaced: bool,
}

impl VisitMut for ReturnReplacer {
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        match expr {
            // These have their own `return`
            Expr::Closure(_) | Expr::Async(_) => return,
            _ => visit_mut::visit_expr_mut(self, expr),
        }

        if let Expr::Return(ret) = expr {
            self.replaced = true;
            *expr = Expr::Break(ExprBreak {
                attrs: std::mem::take(&mut ret.attrs),
                break_token: Token![break](ret.return_token.span),
                label: Some(self.label.clone()),
                expr: ret.expr.take(),
            });
        }
    }

    fn visit_item_mut(&mut self, _: &mut Item) {
        // The functions defined inside of the body have their own `return`
    }
}
