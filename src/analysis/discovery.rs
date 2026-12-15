use proc_macro2::Span;
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, Item, Lit, Meta, Token, Visibility};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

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
        let mut seen = HashSet::new();
        let ordered = targets.iter().filter(|t| t.library)
            .chain(targets.iter().filter(|t| !t.library));
        for target in ordered {
            let path = target.path.canonicalize()?;
            if !seen.insert(path.clone()) { continue }
            let (source, items) = Self::load(&path)?;
            let fallback = Path::new(path.file_name().unwrap());
            let relative = path.strip_prefix(root).unwrap_or(fallback);
            let id = format!("{}:{}", target.name, relative.display());
            let module = Self {
                name: target.name.clone(), id, parent: None, public: target.library,
                declaration: None, path: path.clone(), source, items,
            };
            module.discover(path.parent().unwrap(), &mut modules, &mut seen)?;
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

    pub fn test_only(attrs: &[Attribute]) -> bool {
        attrs.iter().any(|attr| {
            attr.path().is_ident("cfg")
                && attr.parse_args::<Meta>().is_ok_and(|meta| Self::cfg_test(&meta))
        })
    }

    fn load(path: &Path) -> io::Result<(Rc<str>, Vec<Item>)> {
        let source: Rc<str> = fs::read_to_string(path)?.into();
        let file = syn::parse_file(&source).map_err(|error| {
            io::Error::new(io::ErrorKind::InvalidData, format!("{}: {error}", path.display()))
        })?;
        Ok((source, file.items))
    }

    fn discover(self, directory: &Path, modules: &mut Vec<Self>, seen: &mut HashSet<PathBuf>) -> io::Result<()> {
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
                if !path.exists() && child.attrs.iter().any(|a| a.path().is_ident("cfg")) {
                    continue
                }
                let path = path.canonicalize()?;
                if !seen.insert(path.clone()) { continue }
                let (source, items) = Self::load(&path)?;
                let folder = if path.file_name().unwrap() == "mod.rs" {
                    path.parent().unwrap().to_path_buf()
                } else {
                    path.with_extension("")
                };
                (path, source, items, folder)
            };
            let module = Self {
                name: format!("{}::{name}", self.name), id, parent: Some(self.id.clone()),
                public: Self::public(&child.vis),
                declaration: Some(self.location(child.ident.span())), path, source, items,
            };
            module.discover(&folder, modules, seen)?;
        }
        modules.push(self);
        Ok(())
    }

    fn cfg_test(meta: &Meta) -> bool {
        match meta {
            Meta::Path(path) => path.is_ident("test"),
            Meta::List(list) if list.path.is_ident("all") => {
                list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                    .is_ok_and(|items| items.iter().any(Self::cfg_test))
            }
            _ => false,
        }
    }
}
