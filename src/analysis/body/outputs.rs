use syn::visit::{self, Visit};
use syn::{Block, Expr, Ident, Item, Pat, Stmt};
use std::collections::BTreeSet;

use super::Body;

#[derive(Default)]
pub struct Outputs<'a> {
    returned: BTreeSet<usize>,
    bindings: Vec<(&'a Ident, &'a Expr)>,
}

impl<'a> Outputs<'a> {
    pub fn read(block: &'a Block) -> BTreeSet<usize> {
        let mut outputs = Self::default();
        outputs.block(block, true);
        outputs.returned
    }

    fn mark(&mut self, ident: &Ident) { self.returned.insert(ident.span().byte_range().start); }

    fn block(&mut self, block: &'a Block, returned: bool) {
        let scope = self.bindings.len();
        for (index, statement) in block.stmts.iter().enumerate() {
            match statement {
                Stmt::Local(local) => {
                    let Some(initial) = &local.init else { continue };
                    self.visit_expr(&initial.expr);
                    if let Some((_, diverge)) = &initial.diverge { self.visit_expr(diverge); }
                    let pat = match &local.pat { Pat::Type(pat) => &*pat.pat, pat => pat };
                    if let Pat::Ident(binding) = pat {
                        self.bindings.push((&binding.ident, &initial.expr));
                    }
                }
                Stmt::Expr(expr, None) if returned && index + 1 == block.stmts.len() => {
                    self.value(expr);
                }
                Stmt::Expr(expr, _) => self.visit_expr(expr),
                _ => {}
            }
        }
        self.bindings.truncate(scope);
    }

    fn value(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Call(call) => {
                if let Expr::Path(path) = &*call.func {
                    let name = &path.path.segments.last().unwrap().ident;
                    self.mark(name);
                    if matches!(name.to_string().as_str(), "Ok" | "Some") {
                        for arg in &call.args { self.value(arg); }
                    }
                }
                visit::visit_expr_call(self, call);
            }
            Expr::MethodCall(call) => {
                self.mark(&call.method);
                visit::visit_expr_method_call(self, call);
            }
            Expr::Struct(literal) => self.mark(&literal.path.segments.last().unwrap().ident),
            Expr::Path(path) => {
                let Some(ident) = path.path.get_ident() else { return };
                let binding = self.bindings.iter().rposition(|(name, _)| *name == ident);
                if let Some(index) = binding {
                    let later = self.bindings.split_off(index);
                    self.value(later[0].1);
                    self.bindings.extend(later);
                }
            }
            Expr::Match(value) => {
                self.visit_expr(&value.expr);
                for arm in &value.arms { self.value(&arm.body); }
            }
            Expr::If(value) => {
                self.visit_expr(&value.cond);
                self.block(&value.then_branch, true);
                if let Some((_, other)) = &value.else_branch { self.value(other); }
            }
            Expr::Block(value) => self.block(&value.block, true),
            Expr::Unsafe(value) => self.block(&value.block, true),
            Expr::Try(value) => self.value(&value.expr),
            Expr::Await(value) => self.value(&value.base),
            Expr::Paren(value) => self.value(&value.expr),
            Expr::Group(value) => self.value(&value.expr),
            Expr::Tuple(tuple) => { for value in &tuple.elems { self.value(value); } }
            Expr::Array(array) => { for value in &array.elems { self.value(value); } }
            Expr::Macro(expr) if expr.mac.path.segments.last().unwrap().ident == "vec" => {
                let mut arguments = Body::macro_arguments(&expr.mac);
                if expr.mac.tokens.clone().into_iter().any(|token| {
                    matches!(token, proc_macro2::TokenTree::Punct(p) if p.as_char() == ';')
                }) {
                    arguments.truncate(1);
                }
                for argument in arguments {
                    let mut nested = Outputs {
                        bindings: self.bindings.clone(), returned: BTreeSet::new(),
                    };
                    nested.value(&argument);
                    self.returned.extend(nested.returned);
                }
            }
            _ => self.visit_expr(expr),
        }
    }
}

impl<'a> Visit<'a> for Outputs<'a> {
    fn visit_item(&mut self, _: &'a Item) {}
    fn visit_expr_closure(&mut self, _: &'a syn::ExprClosure) {}
    fn visit_expr_async(&mut self, _: &'a syn::ExprAsync) {}
    fn visit_block(&mut self, block: &'a Block) { self.block(block, false); }

    fn visit_expr_return(&mut self, expr: &'a syn::ExprReturn) {
        if let Some(value) = &expr.expr { self.value(value); }
    }

    fn visit_expr_assign(&mut self, expr: &'a syn::ExprAssign) {
        if let Expr::Path(path) = expr.left.as_ref()
            && let Some(ident) = path.path.get_ident() {
            self.bindings.push((ident, &expr.right));
        }
        visit::visit_expr_assign(self, expr);
    }
}
