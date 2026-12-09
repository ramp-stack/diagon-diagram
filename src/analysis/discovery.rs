use proc_macro2::Span;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use syn::{Attribute, Expr, Item, Lit, Meta, Visibility};

use crate::graph::Target;

pub type Location = (PathBuf, usize, usize);

pub struct Module {
    pub name: String,
    pub id: String,
    pub parent: Option<String>,
    pub public: bool,
    pub declaration: Option<Location>,
    pub path: PathBuf,
    pub source: Rc<str>,
    pub items: Vec<Item>,
}

impl Module {
    pub fn collect(root: &Path, targets: &[Target]) -> io::Result<Vec<Self>> {
        let mut modules = Vec::new();
        let mut sources = HashMap::new();
        for target in targets {
            let path = target.path.canonicalize()?;
            let (source, items) = Self::load(&path, &mut sources)?;
            let relative = path.strip_prefix(root).unwrap_or_else(|_| Path::new(path.file_name().unwrap()));
            let id = format!("{}:{}", target.name, relative.display());
            let module = Self {
                name: target.name.clone(), id, parent: None, public: target.library,
                declaration: None, path: path.clone(), source, items,
            };
            module.discover(path.parent().unwrap(), &mut modules, &mut sources)?;
        }
        Ok(modules)
    }

    pub fn location(&self, span: Span) -> Location {
        let offset = span.byte_range().start;
        let line = span.start().line.saturating_sub(1);
        let column = self.source[..offset].rsplit('\n').next().unwrap().len();
        (self.path.clone(), line, column)
    }

    pub fn text(&self, span: Span) -> String {
        self.source[span.byte_range()].split_whitespace().collect::<Vec<_>>().join(" ")
    }

    pub fn public(vis: &Visibility) -> bool { matches!(vis, Visibility::Public(_)) }

    fn load(path: &Path, sources: &mut HashMap<PathBuf, Rc<str>>) -> io::Result<(Rc<str>, Vec<Item>)> {
        let source = if let Some(source) = sources.get(path) { source.clone() } else {
            let source: Rc<str> = fs::read_to_string(path)?.into();
            sources.insert(path.to_owned(), source.clone());
            source
        };
        let file = syn::parse_file(&source).map_err(|error| {
            io::Error::new(io::ErrorKind::InvalidData, format!("{}: {error}", path.display()))
        })?;
        Ok((source, file.items))
    }

    fn discover(self, directory: &Path, modules: &mut Vec<Self>, sources: &mut HashMap<PathBuf, Rc<str>>) -> io::Result<()> {
        for item in &self.items {
            let Item::Mod(child) = item else { continue };
            if Self::test_only(&child.attrs) { continue }
            let name = child.ident.to_string();
            let id = format!("{}::{name}", self.id);
            let (path, source, items, folder) = if let Some((_, items)) = &child.content {
                (self.path.clone(), self.source.clone(), items.clone(), directory.join(&name))
            } else {
                let custom = child.attrs.iter().find_map(|attr| {
                    if !attr.path().is_ident("path") { return None }
                    let Meta::NameValue(pair) = &attr.meta else { return None };
                    let Expr::Lit(value) = &pair.value else { return None };
                    let Lit::Str(path) = &value.lit else { return None };
                    Some(path.value())
                });
                let path = match custom {
                    Some(path) => self.path.parent().unwrap().join(path),
                    None => {
                        let flat = directory.join(format!("{name}.rs"));
                        if flat.exists() { flat } else { directory.join(&name).join("mod.rs") }
                    }
                };
                if !path.exists() && child.attrs.iter().any(|a| a.path().is_ident("cfg")) { continue }
                let path = path.canonicalize()?;
                let (source, items) = Self::load(&path, sources)?;
                let folder = if path.file_name().unwrap() == "mod.rs" {
                    path.parent().unwrap().to_path_buf()
                } else {
                    path.with_extension("")
                };
                (path, source, items, folder)
            };
            let module = Self {
                name: format!("{}::{name}", self.name), id, parent: Some(self.id.clone()),
                public: Self::public(&child.vis), declaration: Some(self.location(child.ident.span())),
                path, source, items,
            };
            module.discover(&folder, modules, sources)?;
        }
        modules.push(self);
        Ok(())
    }

    fn test_only(attrs: &[Attribute]) -> bool {
        attrs.iter().any(|attr| attr.path().is_ident("cfg")
            && attr.parse_args::<syn::Ident>().is_ok_and(|id| id == "test"))
    }
}
