use syn::spanned::Spanned;
use syn::{Attribute, Block, ImplItem, Item, Signature, TraitItem, Type};
use std::collections::{HashMap, HashSet};
use std::io;

use super::discovery::Module;
use super::index::Index;
use super::resolve::Resolver;
use super::text::Text;

pub struct Procedure<'a> {
    pub module: usize,
    pub owner: String,
    pub id: String,
    pub public: bool,
    pub trait_id: Option<String>,
    pub signature: &'a Signature,
    pub description: String,
    pub body: Option<&'a Block>,
    pub associated: HashMap<String, &'a Type>,
}

impl<'a> Procedure<'a> {
    pub fn collect(modules: &'a [Module], index: &mut Index, resolver: &mut Resolver) -> io::Result<Vec<Self>> {
        let mut all = Vec::new();
        let mut ids = HashSet::new();
        for (i, module) in modules.iter().enumerate() {
            for item in &module.items {
                let mut methods = Vec::new();
                let mut trait_id = None;
                let mut trait_name = None;
                let mut associated = HashMap::new();
                let owner = match item {
                    Item::Fn(f) => {
                        if Self::test(&f.attrs) { continue }
                        methods.push((&f.sig, &f.attrs, Some(&*f.block), Module::public(&f.vis)));
                        index.functions[&i].clone()
                    }
                    Item::Trait(t) => {
                        if Module::test_only(&t.attrs) { continue }
                        for item in &t.items {
                            match item {
                                TraitItem::Fn(f) => {
                                    methods.push((&f.sig, &f.attrs, f.default.as_ref(), true));
                                }
                                TraitItem::Type(a) => {
                                    if let Some((_, ty)) = &a.default {
                                        associated.insert(a.ident.to_string(), ty);
                                    }
                                }
                                _ => (),
                            }
                        }
                        index.locations[&module.location(t.ident.span())].clone()
                    }
                    Item::Impl(t) => {
                        if Module::test_only(&t.attrs) { continue }
                        index.generics(module, &t.generics);
                        let Type::Path(path) = &*t.self_ty else { continue };
                        let Some(last) = path.path.segments.last() else { continue };
                        let Some(at) = resolver.definition(module, &last.ident)? else { continue };
                        let Some(owner) = index.locations.get(&at).cloned() else { continue };
                        if let Some((_, path, _)) = &t.trait_ {
                            let last = &path.segments.last().unwrap().ident;
                            trait_name = Some(module.text(path.span()));
                            trait_id = resolver.definition(module, last)?
                                .and_then(|at| index.locations.get(&at).cloned());
                        }
                        for item in &t.items {
                            match item {
                                ImplItem::Fn(f) => methods.push((
                                    &f.sig, &f.attrs, Some(&f.block),
                                    t.trait_.is_some() || Module::public(&f.vis),
                                )),
                                ImplItem::Type(a) => {
                                    associated.insert(a.ident.to_string(), &a.ty);
                                    let def = index.definitions.iter_mut()
                                        .find(|d| d.id == owner).unwrap();
                                    let prefix = format!("type {} = ", a.ident);
                                    let source = &index.display_sources[&module.path];
                                    let field = Text::typed(source, &prefix, &a.ty, false);
                                    def.fields.push((i, field));
                                }
                                _ => (),
                            }
                        }
                        owner
                    }
                    _ => continue,
                };
                for (sig, attrs, body, public) in methods {
                    if Self::test(attrs) { continue }
                    index.generics(module, &sig.generics);
                    let name = &sig.ident;
                    let prefix = trait_name.as_deref().unwrap_or("");
                    let mut id = format!("{owner}#{prefix}::{name}");
                    if !ids.insert(id.clone()) {
                        id += &format!("@{}", sig.ident.span().byte_range().start);
                    }
                    index.locations.insert(module.location(name.span()), id.clone());
                    all.push(Self {
                        module: i, owner: owner.clone(), id, public, trait_id: trait_id.clone(),
                        signature: sig, description: Self::description(module, attrs), body,
                        associated: associated.clone(),
                    });
                }
            }
        }
        Ok(all)
    }

    pub fn display(&self, source: &str) -> String {
        let sig = self.signature;
        let start = sig.span().byte_range().start;
        let end = sig.paren_token.span.close().byte_range().end;
        let signature = Text::compact(&source[start..end]);
        let signature = signature.replacen("fn ", "", 1);
        if let Some(clause) = &sig.generics.where_clause {
            format!("{signature} {}", Text::compact(&source[clause.span().byte_range()]))
        } else {
            signature
        }
    }

    fn test(attrs: &[Attribute]) -> bool {
        Module::test_only(attrs) || attrs.iter().any(|a| a.path().is_ident("test"))
    }

    fn description(module: &Module, attrs: &[Attribute]) -> String {
        let doc = attrs.iter().filter_map(|attr| {
            if !attr.path().is_ident("doc") { return None }
            let syn::Meta::NameValue(pair) = &attr.meta else { return None };
            let syn::Expr::Lit(expr) = &pair.value else { return None };
            let syn::Lit::Str(lit) = &expr.lit else { return None };
            let value = lit.value();
            if module.source[attr.span().byte_range()].starts_with("/**") {
                let lines = value.lines().map(str::trim).map(|line| {
                    if line == "*" { "" } else { line.strip_prefix("* ").unwrap_or(line) }
                }).collect::<Vec<_>>();
                Some(lines.join("\n"))
            } else {
                Some(value)
            }
        }).collect::<Vec<_>>().join("\n");
        let prose = doc.lines().map(str::trim).skip_while(|line| line.is_empty())
            .take_while(|line| {
                !line.is_empty() && !line.starts_with("```") && !line.starts_with("~~~")
                    && !line.trim_start_matches('#').starts_with(' ')
            })
            .collect::<Vec<_>>().join(" ");
        Self::opening_sentences(&prose).to_owned()
    }

    fn opening_sentences(prose: &str) -> &str {
        let mut chars = prose.char_indices().peekable();
        let mut code_delimiter = 0;
        let mut sentences = 0;
        while let Some((at, ch)) = chars.next() {
            if ch == '`' {
                let mut length = 1;
                while chars.next_if(|(_, next)| *next == '`').is_some() { length += 1 }
                if code_delimiter == length {
                    code_delimiter = 0;
                } else if code_delimiter == 0 {
                    code_delimiter = length;
                }
                continue;
            }
            if code_delimiter != 0 || !".!?".contains(ch) { continue }
            let tail = prose[at + 1..].trim_start_matches(['"', '\'', '’', '”', ')', ']']);
            if !tail.is_empty() && !tail.starts_with(char::is_whitespace) { continue }
            if ch == '.' {
                let word = prose[..=at].split_whitespace().next_back().unwrap();
                if matches!(word.to_ascii_lowercase().as_str(), "e.g." | "i.e." | "vs." | "etc."
                    | "mr." | "mrs." | "dr." | "prof." | "cf.") { continue }
            }
            sentences += 1;
            if sentences == 2 { return &prose[..prose.len() - tail.len()] }
        }
        prose
    }
}
