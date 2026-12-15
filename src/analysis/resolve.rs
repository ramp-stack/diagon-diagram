use syn::{Ident, Item, UseTree};
use std::collections::{HashMap, HashSet};
use std::io;

use super::analyzer::Analyzer;
use super::discovery::{Location, Module};
use super::index::Index;

pub struct Resolver {
    analyzer: Analyzer,
    cache: HashMap<Location, Option<Location>>,
}

impl Resolver {
    pub fn new(analyzer: Analyzer) -> Self { Self { analyzer, cache: HashMap::new() } }

    pub fn definition(&mut self, module: &Module, ident: &Ident) -> io::Result<Option<Location>> {
        self.at(module.location(ident.span()))
    }

    pub fn targets(&mut self, module: &Module, ident: &Ident, owner: &str, index: &Index) -> io::Result<Vec<String>> {
        if ident == "Self" { return Ok(vec![owner.to_owned()]) }
        let Some(at) = self.definition(module, ident)? else { return Ok(Vec::new()) };
        if let Some(id) = index.locations.get(&at) { return Ok(vec![id.clone()]) }
        let mut result = Vec::new();
        if let Some(bounds) = index.bounds.get(&at) {
            for bound in bounds {
                if let Some(at) = self.at(bound.clone())?
                    && let Some(id) = index.locations.get(&at) && !result.contains(id) {
                    result.push(id.clone());
                }
            }
        }
        Ok(result)
    }

    pub fn exports(&mut self, modules: &[Module], index: &Index) -> io::Result<(HashSet<String>, HashSet<String>)> {
        let mut visible: HashSet<_> = modules.iter().filter(|m| m.parent.is_none() && m.public)
            .map(|m| m.id.clone()).collect();
        let mut public = HashSet::new();
        let mut seen = HashSet::new();
        loop {
            let next: Vec<_> = modules.iter()
                .filter(|m| visible.contains(&m.id) && !seen.contains(&m.id)).collect();
            if next.is_empty() { break }
            for module in next {
                seen.insert(module.id.clone());
                for child in modules.iter().filter(|m| {
                    m.public && m.parent.as_ref() == Some(&module.id)
                }) {
                    visible.insert(child.id.clone());
                }
                for item in &module.items {
                    if let Item::Use(item) = item && Module::public(&item.vis) {
                        self.walk_use(module, &item.tree, None, index, &mut visible, &mut public)?;
                    }
                }
            }
        }
        Ok((visible, public))
    }

    fn at(&mut self, at: Location) -> io::Result<Option<Location>> {
        if let Some(value) = self.cache.get(&at) { return Ok(value.clone()) }
        let value = self.analyzer.definition(&at.0, at.1, at.2)?;
        self.cache.insert(at, value.clone());
        Ok(value)
    }

    fn walk_use(
        &mut self, module: &Module, tree: &UseTree, parent: Option<&Ident>, index: &Index,
        visible: &mut HashSet<String>, public: &mut HashSet<String>,
    ) -> io::Result<()> {
        let ident = match tree {
            UseTree::Path(path) => {
                return self.walk_use(module, &path.tree, Some(&path.ident), index, visible, public);
            }
            UseTree::Group(group) => {
                for item in &group.items {
                    self.walk_use(module, item, parent, index, visible, public)?;
                }
                return Ok(());
            }
            UseTree::Name(item) => &item.ident,
            UseTree::Rename(item) => &item.ident,
            UseTree::Glob(_) => {
                let Some(ident) = parent else { return Ok(()) };
                ident
            }
        };
        let ident = if ident == "self" { parent.unwrap_or(ident) } else { ident };
        if let Some(at) = self.definition(module, ident)? {
            if let Some(id) = index.locations.get(&at) { public.insert(id.clone()); }
            if let Some(id) = index.modules.get(&at) { visible.insert(id.clone()); }
        }
        Ok(())
    }
}
