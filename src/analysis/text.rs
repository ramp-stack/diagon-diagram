use proc_macro2::Span;
use std::fs;
use std::io;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{GenericArgument, Ident, Path, PathArguments, Type, TypePath};

use super::discovery::{Location, Module};
use super::resolve::Resolver;

#[derive(Default)]
pub struct Text {
    pub value: String,
    pub tokens: Vec<(usize, usize, Ident)>,
    pub public: bool,
}

impl Text {
    pub fn new(source: &str, prefix: &str, span: Span, tokens: Vec<Ident>, public: bool) -> Self {
        let region = span.byte_range();
        let source = &source[region.clone()];
        let value = prefix.to_owned() + &Self::compact(source);
        let tokens = tokens.into_iter().filter_map(|ident| {
            let range = ident.span().byte_range();
            if range.start < region.start || range.end > region.end { return None }
            let before = source[..range.start - region.start].replace('\0', "");
            let normalized = before.split_whitespace().collect::<Vec<_>>().join(" ");
            let space = !normalized.is_empty() && before.ends_with(char::is_whitespace);
            let start = prefix.len() + normalized.len() + usize::from(space);
            Some((start, start + range.len(), ident))
        }).collect();
        Self { value, tokens, public }
    }

    pub fn typed(source: &str, prefix: &str, ty: &Type, public: bool) -> Self {
        Self::new(source, prefix, ty.span(), Tokens::of(ty), public)
    }

    pub fn compact(source: &str) -> String {
        source.replace('\0', "").split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

#[derive(Default)]
pub struct Tokens {
    names: Vec<(Ident, usize)>,
    success: bool,
    qualifiers: Option<Vec<(usize, Vec<Ident>)>>,
}

impl Tokens {
    pub fn shorten(text: &mut String, module: &Module, modules: &[Module], resolver: &mut Resolver) -> io::Result<()> {
        let mut tokens = Self { qualifiers: Some(Vec::new()), ..Self::default() };
        for item in &module.items { tokens.visit_item(item) }
        for (start, names) in tokens.qualifiers.unwrap() {
            let mut end = names[0].span().byte_range().start;
            for pair in names.windows(2) {
                let name = &pair[0];
                let module_name = match name.to_string().as_str() {
                    "self" | "super" | "crate" => true,
                    "Self" => false,
                    _ => match resolver.definition(module, name)? {
                        Some(at) => Self::module_at(modules, &at),
                        None => false,
                    },
                };
                if !module_name { break }
                end = pair[1].span().byte_range().start;
            }
            // Keep original byte positions for rust-analyzer references and links.
            text.replace_range(start..end, &"\0".repeat(end - start));
        }
        Ok(())
    }

    pub fn of(ty: &Type) -> Vec<Ident> {
        Self::paths(ty, false).into_iter().map(|(name, _)| name).collect()
    }

    pub fn paths(ty: &Type, success: bool) -> Vec<(Ident, usize)> {
        let mut tokens = Self { success, ..Self::default() };
        tokens.visit_type(ty);
        tokens.names
    }

    fn module_at(modules: &[Module], at: &Location) -> bool {
        if at.1 == 0 && at.2 == 0 { return true }
        if modules.iter().any(|m| m.declaration.as_ref() == Some(at)) { return true }
        if modules.iter().any(|m| m.path == at.0) { return false }
        let Ok(source) = fs::read_to_string(&at.0) else { return false };
        let offset = source.split_inclusive('\n').take(at.1).map(str::len).sum::<usize>() + at.2;
        source.get(..offset).and_then(|before| before.split_whitespace().next_back())
            .is_some_and(|word| matches!(word, "mod" | "crate"))
    }

    fn path(&mut self, path: &Path, length: usize) {
        let Some(qualifiers) = &mut self.qualifiers else { return };
        if length == 0 || (length == 1 && path.leading_colon.is_none()) { return }
        let mut names = Vec::new();
        for segment in path.segments.iter().take(length) {
            names.push(segment.ident.clone());
            if !segment.arguments.is_empty() { break }
        }
        qualifiers.push((path.span().byte_range().start, names));
    }
}

impl<'ast> Visit<'ast> for Tokens {
    fn visit_type_path(&mut self, path: &'ast TypePath) {
        let length = path.qself.as_ref().map_or(path.path.segments.len(), |q| q.position);
        self.path(&path.path, length);
        if let Some(last) = path.path.segments.last() {
            let at = self.names.len();
            self.names.push((last.ident.clone(), 0));
            if self.success && last.ident == "Result"
                && let PathArguments::AngleBracketed(args) = &last.arguments
                && let Some(GenericArgument::Type(value)) = args.args.first()
            {
                self.visit_type(value);
            } else {
                visit::visit_type_path(self, path);
            }
            self.names[at].1 = self.names.len();
        }
    }

    fn visit_trait_bound(&mut self, bound: &'ast syn::TraitBound) {
        self.path(&bound.path, bound.path.segments.len());
        if let Some(last) = bound.path.segments.last() {
            let at = self.names.len();
            self.names.push((last.ident.clone(), 0));
            visit::visit_trait_bound(self, bound);
            self.names[at].1 = self.names.len();
        }
    }

    fn visit_item_mod(&mut self, _: &'ast syn::ItemMod) {}
    fn visit_block(&mut self, _: &'ast syn::Block) {}
}
