use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use syn::spanned::Spanned;
use syn::{Ident, ReturnType, Type};

use crate::graph::{Edge, Field, Graph, Kind, Method, Node, Target, TypeLink};

mod analyzer;
use analyzer::Analyzer;
mod body;
use body::{Body, Site, SiteKind};
mod discovery;
use discovery::Module;
mod index;
use index::Index;
mod procedure;
use procedure::Procedure;
mod resolve;
use resolve::Resolver;
mod text;
use text::{Text, Tokens};

pub struct Analysis;

impl Analysis {
    pub fn read(root: &Path, targets: &[Target]) -> io::Result<Graph> {
        let root = root.canonicalize()?;
        let modules = Module::collect(&root, targets)?;
        let mut resolver = Resolver::new(Analyzer::start(&root, &modules)?);
        let mut index = Index::collect(&modules, &mut resolver)?;
        let methods = Procedure::collect(&modules, &mut index, &mut resolver)?;
        let (visible, exports) = resolver.exports(&modules, &index)?;
        let paths: Vec<_> = modules.iter().map(|module| {
            module.path.strip_prefix(&root).unwrap_or(&module.path).to_string_lossy().into_owned()
        }).collect();
        let mut files = paths.clone();
        files.sort();
        files.dedup();
        let mut graph = Graph { files, ..Graph::default() };
        let mut positions = HashMap::new();
        for def in &index.definitions {
            let module = &modules[def.module];
            let mut api = exports.contains(&def.id) || (def.public && visible.contains(&module.id));
            if index.functions.get(&def.module) == Some(&def.id) {
                api = methods.iter().any(|m| m.owner == def.id && m.public
                    && (exports.contains(&m.id) || visible.contains(&module.id)));
            }
            let mut node = Node {
                id: def.id.clone(), name: def.name.clone(), file: paths[def.module].clone(), api,
                fields: Vec::new(), methods: Vec::new(), dependencies: Vec::new(),
            };
            for (source, field) in &def.fields {
                let mut links = Vec::new();
                let prefix = if api && field.public { "[API] " } else { "" };
                for (start, end, token) in &field.tokens {
                    for target in resolver.targets(&modules[*source], token, &def.id, &index)? {
                        if !node.dependencies.contains(&target) { node.dependencies.push(target.clone()) }
                        if !links.iter().any(|l: &TypeLink| l.start == start + prefix.len()) {
                            links.push(TypeLink { start: start + prefix.len(), end: end + prefix.len(), target });
                        }
                    }
                }
                node.fields.push(Field { text: prefix.to_owned() + &field.value, links });
            }
            positions.insert(def.id.clone(), graph.nodes.len());
            graph.nodes.push(node);
        }
        let mut assembly = Assembly { graph, index, positions, resolver, module_api: visible, exports };
        let owners = methods.iter().map(|p| (p.id.clone(), p.owner.clone())).collect();
        for method in methods {
            let module = &modules[method.module];
            assembly.method(module, &method, &owners)?;
        }
        assembly.index.suppress_newtype_edges(&modules, &mut assembly.resolver, &mut assembly.graph)?;
        Ok(assembly.graph)
    }
}

struct Assembly {
    graph: Graph,
    index: Index,
    positions: HashMap<String, usize>,
    resolver: Resolver,
    module_api: HashSet<String>,
    exports: HashSet<String>,
}

impl Assembly {
    fn method(&mut self, module: &Module, procedure: &Procedure, owners: &HashMap<String, String>) -> io::Result<()> {
        let owner = &procedure.owner;
        let node = self.positions[owner];
        let sig = procedure.signature;
        let name = sig.ident.to_string();
        let constructor = matches!(name.as_str(), "new" | "default");
        let body = procedure.body.map(Body::read);
        let mut returned = HashMap::new();
        let mut calls = Vec::new();
        for site in body.iter().flat_map(|b| &b.sites) {
            let Some((target, target_owner, mut kind)) = self.site(module, site, owner, owners)? else { continue };
            let call_index = (kind == Kind::Call).then_some(calls.len());
            if kind == Kind::Call {
                calls.push(target.clone());
                if site.returned && (site.ident == "new" || site.ident == "default") {
                    returned.insert(target_owner.clone(), target.clone());
                    kind = Kind::Output;
                }
            } else if site.returned {
                returned.entry(target_owner.clone()).or_insert_with(|| target.clone());
            }
            if constructor && owner == &target_owner && kind != Kind::Call { continue }
            self.graph.edges.push(Edge {
                from: procedure.id.clone(), to: target, kind, call_index,
            });
        }
        let (text, outputs) = match &sig.output {
            ReturnType::Type(_, ty) => {
                let outputs = self.outputs(module, owner, ty, Some(&procedure.associated))?;
                let (tokens, targets): (Vec<_>, Vec<_>) = outputs.into_iter().unzip();
                let source = &self.index.display_sources[&module.path];
                (Text::new(source, "", ty.span(), tokens, false), targets)
            }
            ReturnType::Default => (Text { value: "()".into(), ..Text::default() }, Vec::new()),
        };
        let mut emitted = HashSet::new();
        let mut output_links = Vec::new();
        for ((start, end, _), targets) in text.tokens.iter().zip(outputs) {
            for target in targets {
                if !self.positions.contains_key(&target) { continue }
                let target = if constructor && &target == owner {
                    target
                } else if let Some(destination) = returned.get(&target) {
                    destination.clone()
                } else {
                    if emitted.insert(target.clone()) {
                        self.graph.edges.push(Edge {
                            from: procedure.id.clone(), to: target.clone(), kind: Kind::Output,
                            call_index: None,
                        });
                    }
                    target
                };
                if !output_links.iter().any(|link: &TypeLink| link.start == *start) {
                    output_links.push(TypeLink { start: *start, end: *end, target });
                }
            }
        }
        for input in &sig.inputs {
            if let syn::FnArg::Typed(arg) = input {
                for token in Tokens::of(&arg.ty) {
                    for target in self.resolver.targets(module, &token, owner, &self.index)? {
                        let deps = &mut self.graph.nodes[node].dependencies;
                        if !deps.contains(&target) { deps.push(target) }
                    }
                }
            }
        }
        let public_trait = procedure.trait_id.as_ref().is_none_or(|id| self.graph.nodes[self.positions[id]].api);
        let public_owner = if self.index.functions.get(&procedure.module) == Some(owner) {
            self.module_api.contains(&module.id)
        } else {
            self.graph.nodes[node].api
        };
        let api = self.exports.contains(&procedure.id) || (public_owner && procedure.public && public_trait);
        let signature = procedure.display(&self.index.display_sources[&module.path]);
        self.graph.nodes[node].methods.push(Method {
            id: procedure.id.clone(), name, signature, output: text.value,
            output_links, description: procedure.description.clone(), api, calls,
        });
        Ok(())
    }

    fn outputs(
        &mut self, module: &Module, owner: &str, ty: &Type, associated: Option<&HashMap<String, &Type>>,
    ) -> io::Result<Vec<(Ident, Vec<String>)>> {
        let paths = Tokens::paths(ty, true);
        let mut at = 0;
        let mut outputs = Vec::new();
        while let Some((token, after_arguments)) = paths.get(at) {
            let mut targets = self.resolver.targets(module, token, owner, &self.index)?;
            if targets.is_empty() && let Some(value) = associated.and_then(|map| map.get(&token.to_string())) {
                for (_, values) in self.outputs(module, owner, value, None)? { targets.extend(values) }
            }
            if targets.is_empty() {
                at += 1;
            } else {
                outputs.push((token.clone(), targets));
                at = *after_arguments;
            }
        }
        Ok(outputs)
    }

    fn site(
        &mut self, module: &Module, site: &Site, owner: &str, owners: &HashMap<String, String>,
    ) -> io::Result<Option<(String, String, Kind)>> {
        if site.ident == "Self" { return Ok(Some((owner.into(), owner.into(), Kind::Build))) }
        let at = self.resolver.definition(module, &site.ident)?;
        if let Some(target) = at.as_ref().and_then(|at| self.index.locations.get(at)) {
            if let Some(parent) = owners.get(target) {
                return Ok(Some((target.clone(), parent.clone(), Kind::Call)));
            }
            if self.positions.contains_key(target) {
                let name = self.graph.nodes[self.positions[target]].name.split('<').next().unwrap();
                if matches!(site.kind, SiteKind::Build) || name.rsplit("::").next() == Some(&site.ident.to_string()) {
                    return Ok(Some((target.clone(), target.clone(), Kind::Build)));
                }
            }
        }
        let mut target = at.as_ref().and_then(|at| self.index.derived.get(at)).cloned();
        if target.is_none() && let Some(parent) = &site.owner {
            target = self.resolver.targets(module, parent, owner, &self.index)?.into_iter().next();
        }
        if let Some(target) = target && let Some(id) = self.derived(&target, &site.ident.to_string()) {
            return Ok(Some((id, target, Kind::Call)));
        }
        Ok(None)
    }

    fn derived(&mut self, owner: &str, method: &str) -> Option<String> {
        let (name, params, output) = match method {
            "default" => ("Default", "", "Self"),
            "clone" => ("Clone", "&self", "Self"),
            "hash" => ("Hash", "&self, state: &mut H", "()"),
            "eq" => ("PartialEq", "&self, other: &Self", "bool"),
            _ => return None,
        };
        let node = *self.positions.get(owner)?;
        if !self.index.definitions[node].derives.contains(name) { return None }
        let id = format!("{owner}#{name}::{method}");
        let n = &mut self.graph.nodes[node];
        if !n.methods.iter().any(|m| m.id == id) {
            let generic = if method == "hash" { "<H: Hasher>" } else { "" };
            let signature = format!("{method}{generic}({params})");
            if method == "clone" {
                self.graph.edges.push(Edge {
                    from: id.clone(), to: owner.into(), kind: Kind::Output, call_index: None,
                });
            }
            let links = if output == "Self" {
                vec![TypeLink { start: 0, end: output.len(), target: owner.into() }]
            } else {
                Vec::new()
            };
            n.methods.push(Method {
                id: id.clone(), name: method.into(), signature, output: output.into(),
                output_links: links, description: String::new(), api: n.api, calls: Vec::new(),
            });
        }
        Some(id)
    }
}
