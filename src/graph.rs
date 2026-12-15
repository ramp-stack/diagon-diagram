use std::collections::HashSet;
use std::path::PathBuf;

pub struct Target {
    pub name: String,
    pub path: PathBuf,
    pub library: bool,
}

pub struct Node {
    pub id: String,
    pub name: String,
    pub file: usize,
    pub api: bool,
    pub fields: Vec<Field>,
    pub methods: Vec<Method>,
    pub dependencies: Vec<String>,
}

pub struct Field {
    pub text: String,
    pub links: Vec<TypeLink>,
}

pub struct TypeLink {
    pub start: usize,
    pub end: usize,
    pub target: String,
}

pub struct Code {
    pub text: String,
    pub links: Vec<TypeLink>,
    pub kinds: Vec<Kind>,
}

pub struct Method {
    pub id: String,
    pub name: String,
    pub signature: String,
    pub output: String,
    pub output_links: Vec<TypeLink>,
    pub description: String,
    pub api: bool,
    pub body: Option<Code>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind { Call, Output, Build }

pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: Kind,
    pub call_index: Option<usize>,
}

#[derive(Default)]
pub struct Graph {
    pub files: Vec<(String, Vec<usize>)>,
    pub roots: Vec<usize>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub suppressed_targets: HashSet<String>,
}

impl Graph {
    pub fn arrows(&self) -> impl Iterator<Item = &Edge> {
        let builds: HashSet<_> = self.edges.iter().filter(|edge| edge.kind == Kind::Build)
            .map(|edge| (&edge.from, &edge.to)).collect();
        let mut seen = HashSet::new();
        self.edges.iter().filter(move |edge| {
            !self.suppressed_targets.contains(&edge.to)
                && (edge.kind != Kind::Output || !builds.contains(&(&edge.from, &edge.to)))
                && seen.insert((&edge.from, &edge.to, edge.kind))
        })
    }
}
