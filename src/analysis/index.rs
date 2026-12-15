use syn::spanned::Spanned;
use syn::{
    Fields, GenericArgument, GenericParam, Generics, Ident, Item, PathArguments, TraitItem, Type,
    TypeParamBound,
};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;

use crate::graph::Graph;
use super::discovery::{Location, Module};
use super::resolve::Resolver;
use super::text::{Text, Tokens};

pub struct Definition {
    pub id: String,
    pub name: String,
    pub module: usize,
    pub public: bool,
    pub fields: Vec<(usize, Text)>,
    pub derives: HashSet<String>,
}

#[derive(Default)]
pub struct Index {
    pub display_sources: HashMap<PathBuf, String>,
    pub definitions: Vec<Definition>,
    pub locations: HashMap<Location, String>,
    pub modules: HashMap<Location, String>,
    pub bounds: HashMap<Location, Vec<Location>>,
    pub derived: HashMap<Location, String>,
    pub functions: HashMap<usize, String>,
}

impl Index {
    pub fn collect(modules: &[Module], resolver: &mut Resolver) -> io::Result<Self> {
        let mut display_sources = HashMap::new();
        for module in modules {
            let source = display_sources.entry(module.path.clone())
                .or_insert_with(|| module.source.to_string());
            Tokens::shorten(source, module, modules, resolver)?;
        }
        let mut index = Self::default();
        for (i, module) in modules.iter().enumerate() {
            let display = display_sources[&module.path].as_str();
            if let Some(at) = &module.declaration {
                index.modules.insert(at.clone(), module.id.clone());
            }
            if modules.iter().all(|m| m.path != module.path || m.name.len() >= module.name.len()) {
                index.modules.insert((module.path.clone(), 0, 0), module.id.clone());
            }
            for item in &module.items {
                let (ident, generics, vis, attrs, fields) = match item {
                    Item::Struct(t) => {
                        (&t.ident, &t.generics, &t.vis, &t.attrs, Self::fields(display, &t.fields))
                    }
                    Item::Union(t) => {
                        let fields = Self::fields(display, &Fields::Named(t.fields.clone()));
                        (&t.ident, &t.generics, &t.vis, &t.attrs, fields)
                    }
                    Item::Enum(t) => {
                        let fields = t.variants.iter().map(|v| {
                            let tokens = v.fields.iter().flat_map(|f| Tokens::of(&f.ty)).collect();
                            Text::new(display, "", v.span(), tokens, false)
                        }).collect();
                        (&t.ident, &t.generics, &t.vis, &t.attrs, fields)
                    }
                    Item::Type(t) => {
                        let fields = vec![Text::typed(display, "= ", &t.ty, false)];
                        (&t.ident, &t.generics, &t.vis, &t.attrs, fields)
                    }
                    Item::Trait(t) => {
                        let fields = t.items.iter().filter_map(|item| {
                            let TraitItem::Type(a) = item else { return None };
                            let names = a.default.as_ref()
                                .map(|(_, ty)| Tokens::of(ty)).unwrap_or_default();
                            Some(Text::new(display, "", a.span(), names, false))
                        }).collect();
                        (&t.ident, &t.generics, &t.vis, &t.attrs, fields)
                    }
                    Item::Fn(f) => {
                        let is_test = Module::test_only(&f.attrs)
                            || f.attrs.iter().any(|a| a.path().is_ident("test"));
                        if is_test || index.functions.contains_key(&i) { continue }
                        let id = format!("{}#functions", module.id);
                        index.functions.insert(i, id.clone());
                        let name = module.name.rsplit("::").next().unwrap().to_owned();
                        index.definitions.push(Definition {
                            id, name, module: i, public: true,
                            fields: Vec::new(), derives: HashSet::new(),
                        });
                        continue;
                    }
                    _ => continue,
                };
                if Module::test_only(attrs) { continue }
                let id = format!("{}::{ident}", module.id);
                index.locations.insert(module.location(ident.span()), id.clone());
                index.generics(module, generics);
                let mut derives = HashSet::new();
                for attr in attrs.iter().filter(|attr| attr.path().is_ident("derive")) {
                    let _ = attr.parse_nested_meta(|meta| {
                        if let Some(last) = meta.path.segments.last() {
                            derives.insert(last.ident.to_string());
                            index.derived.insert(module.location(last.ident.span()), id.clone());
                        }
                        Ok(())
                    });
                }
                let name = if generics.params.is_empty() { ident.to_string() } else {
                    format!("{}{}", ident, Text::compact(&display[generics.span().byte_range()]))
                };
                index.definitions.push(Definition {
                    id, name, module: i, public: Module::public(vis),
                    fields: fields.into_iter().map(|field| (i, field)).collect(), derives,
                });
            }
        }
        index.display_sources = display_sources;
        Ok(index)
    }

    pub fn suppress_newtype_edges(&self, modules: &[Module], resolver: &mut Resolver, graph: &mut Graph) -> io::Result<()> {
        let mut rules = HashMap::new();
        for (source, module) in modules.iter().enumerate() {
            for (index, item) in module.items.iter().enumerate() {
                if let Some((ident, _, _)) = Self::underlying(item) {
                    rules.insert(module.location(ident.span()), (source, index));
                }
            }
        }
        for (at, &(source, index)) in &rules {
            let item = &modules[source].items[index];
            if !matches!(item, Item::Struct(_)) { continue }
            let Some(id) = self.locations.get(at) else { continue };
            let (_, ty, _) = Self::underlying(item).unwrap();
            let value = Self::primitive(
                modules, &rules, resolver, (source, ty), &HashMap::new(), &mut HashSet::new(),
            )?;
            if value { graph.suppressed_targets.insert(id.clone()); }
        }
        for node in &graph.nodes {
            if graph.suppressed_targets.contains(&node.id) {
                let methods = node.methods.iter().map(|method| method.id.clone());
                graph.suppressed_targets.extend(methods);
            }
        }
        Ok(())
    }

    pub fn generics(&mut self, module: &Module, generics: &Generics) {
        for param in &generics.params {
            let GenericParam::Type(t) = param else { continue };
            let names = self.bounds.entry(module.location(t.ident.span())).or_default();
            names.extend(Self::trait_bounds(&t.bounds).map(|id| module.location(id.span())));
            if let Some(clause) = &generics.where_clause {
                for predicate in &clause.predicates {
                    let syn::WherePredicate::Type(predicate) = predicate else { continue };
                    if let Type::Path(path) = &predicate.bounded_ty
                        && path.path.is_ident(&t.ident) {
                        let bounds = Self::trait_bounds(&predicate.bounds)
                            .map(|id| module.location(id.span()));
                        names.extend(bounds);
                    }
                }
            }
        }
    }

    fn trait_bounds(bounds: &syn::punctuated::Punctuated<TypeParamBound, syn::Token![+]>) -> impl Iterator<Item = &Ident> {
        bounds.iter().filter_map(|b| {
            let TypeParamBound::Trait(t) = b else { return None };
            Some(&t.path.segments.last()?.ident)
        })
    }

    fn underlying(item: &Item) -> Option<(&Ident, &Type, &Generics)> {
        match item {
            Item::Type(alias) => Some((&alias.ident, &alias.ty, &alias.generics)),
            Item::Struct(def) => {
                let Fields::Unnamed(fields) = &def.fields else { return None };
                if fields.unnamed.len() != 1 { return None }
                Some((&def.ident, &fields.unnamed[0].ty, &def.generics))
            }
            _ => None,
        }
    }

    fn primitive(
        modules: &[Module], rules: &HashMap<Location, (usize, usize)>, resolver: &mut Resolver,
        (module, ty): (usize, &Type), bindings: &HashMap<Location, bool>, stack: &mut HashSet<Location>,
    ) -> io::Result<bool> {
        let mut ty = ty;
        let path = loop {
            ty = match ty {
                Type::Array(array) => &array.elem,
                Type::Paren(paren) => &paren.elem,
                Type::Group(group) => &group.elem,
                Type::Tuple(tuple) => return Ok(tuple.elems.is_empty()),
                Type::Path(path) if path.qself.is_none() => break &path.path,
                _ => return Ok(false),
            };
        };
        let segment = path.segments.last().unwrap();
        let Some(at) = resolver.definition(&modules[module], &segment.ident)? else {
            let mut names: Vec<_> = path.segments.iter().map(|s| s.ident.to_string()).collect();
            let last = names.pop().unwrap();
            let qualified = names == ["core", "primitive"] || names == ["std", "primitive"];
            return Ok((names.is_empty() || qualified) && matches!(last.as_str(),
                "bool" | "char" | "str" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize" |
                "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "f16" | "f32" | "f64" | "f128"));
        };
        if let Some(&value) = bindings.get(&at) { return Ok(value) }
        let Some(&(source, index)) = rules.get(&at) else {
            return Ok(at.0.ends_with("library/core/src/primitive_docs.rs"));
        };
        let (_, payload, generics) = Self::underlying(&modules[source].items[index]).unwrap();
        let supplied = match &segment.arguments {
            PathArguments::AngleBracketed(args) => Some(&args.args),
            _ => None,
        };
        let mut supplied = supplied.into_iter().flatten()
            .filter(|arg| !matches!(arg, GenericArgument::Lifetime(_)));
        let mut applied = HashMap::new();
        for parameter in &generics.params {
            if matches!(parameter, GenericParam::Lifetime(_)) { continue }
            let argument = supplied.next();
            let GenericParam::Type(param) = parameter else { continue };
            let value = match (argument, &param.default) {
                (Some(GenericArgument::Type(ty)), _) => {
                    Self::primitive(modules, rules, resolver, (module, ty), bindings, stack)?
                }
                (None, Some(ty)) => {
                    if !stack.insert(at.clone()) { return Ok(false) }
                    let value = Self::primitive(
                        modules, rules, resolver, (source, ty), &applied, stack,
                    )?;
                    stack.remove(&at);
                    value
                }
                _ => false,
            };
            applied.insert(modules[source].location(param.ident.span()), value);
        }
        if !stack.insert(at.clone()) { return Ok(false) }
        let result = Self::primitive(modules, rules, resolver, (source, payload), &applied, stack);
        stack.remove(&at);
        result
    }

    fn fields(source: &str, fields: &Fields) -> Vec<Text> {
        fields.iter().enumerate().map(|(i, field)| {
            let name = field.ident.as_ref().map_or_else(|| i.to_string(), ToString::to_string);
            Text::typed(source, &format!("{name}: "), &field.ty, Module::public(&field.vis))
        }).collect()
    }
}
