use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Ident, Item, Macro, Path, Token};
use std::collections::BTreeSet;

mod outputs;
use outputs::Outputs;

pub enum SiteKind { Call, Build }

pub struct Site {
    pub ident: Ident,
    pub owner: Option<Ident>,
    pub kind: SiteKind,
    pub returned: bool,
}

pub struct Body {
    pub sites: Vec<Site>,
}

impl Body {
    pub fn read(block: &Block) -> Self {
        let mut visitor = BodyVisitor {
            returned: Outputs::read(block), sites: Vec::new(), error_branch: false,
        };
        visitor.visit_block(block);
        visitor.sites.sort_by_key(|site| site.ident.span().byte_range().start);
        Self { sites: visitor.sites }
    }

    fn macro_arguments(mac: &Macro) -> Vec<Expr> {
        let name = &mac.path.segments.last().unwrap().ident;
        if !matches!(name.to_string().as_str(), "vec" | "format" | "format_args" | "println"
            | "print" | "eprint" | "eprintln" | "write" | "writeln" | "assert" | "assert_eq"
            | "assert_ne" | "debug_assert" | "debug_assert_eq" | "debug_assert_ne" | "dbg" | "panic") {
            return Vec::new();
        }
        let parser = |input: ParseStream| {
            let items = Punctuated::<Expr, Token![,]>::parse_separated_nonempty(input)?;
            let mut items: Vec<_> = items.into_iter().collect();
            if name == "vec" && input.peek(Token![;]) {
                input.parse::<Token![;]>()?;
                items.push(input.parse()?);
            }
            Ok(items)
        };
        let tokens = mac.tokens.clone();
        if let Ok(items) = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(tokens.clone()) {
            return items.into_iter().collect();
        }
        parser.parse2(tokens).unwrap_or_default()
    }
}

struct BodyVisitor {
    returned: BTreeSet<usize>,
    sites: Vec<Site>,
    error_branch: bool,
}

impl BodyVisitor {
    fn record(&mut self, ident: &Ident, owner: Option<Ident>, kind: SiteKind) {
        if self.error_branch && matches!(kind, SiteKind::Build) { return }
        self.sites.push(Site {
            ident: ident.clone(), owner, kind,
            returned: self.returned.contains(&ident.span().byte_range().start),
        });
    }

    fn path_site(&mut self, path: &Path, kind: SiteKind) {
        let mut parts = path.segments.iter().rev();
        let Some(last) = parts.next() else { return };
        self.record(&last.ident, parts.next().map(|seg| seg.ident.clone()), kind);
    }
}

impl<'a> Visit<'a> for BodyVisitor {
    fn visit_item(&mut self, _: &'a Item) {}

    fn visit_macro(&mut self, expr: &'a Macro) {
        for argument in Body::macro_arguments(expr) { self.visit_expr(&argument); }
    }

    fn visit_expr_call(&mut self, expr: &'a syn::ExprCall) {
        if let Expr::Path(callee) = expr.func.as_ref() {
            self.path_site(&callee.path, SiteKind::Call);
            let previous = self.error_branch;
            self.error_branch |= callee.path.segments.last().is_some_and(|seg| seg.ident == "Err");
            for arg in &expr.args { self.visit_expr(arg); }
            self.error_branch = previous;
        } else {
            visit::visit_expr_call(self, expr);
        }
    }

    fn visit_expr_method_call(&mut self, expr: &'a syn::ExprMethodCall) {
        self.visit_expr(&expr.receiver);
        self.record(&expr.method, None, SiteKind::Call);
        let callback = matches!(expr.method.to_string().as_str(),
            "map" | "flat_map" | "filter" | "filter_map" | "for_each" | "fold" | "try_fold"
            | "any" | "all" | "find" | "position" | "retain" | "find_map" | "map_err" | "and_then"
            | "or_else" | "unwrap_or_else" | "then");
        for arg in &expr.args {
            if callback && let Expr::Path(path) = arg {
                self.path_site(&path.path, SiteKind::Call);
            } else {
                self.visit_expr(arg);
            }
        }
    }

    fn visit_expr_struct(&mut self, expr: &'a syn::ExprStruct) {
        self.path_site(&expr.path, SiteKind::Build);
        visit::visit_expr_struct(self, expr);
    }
}
