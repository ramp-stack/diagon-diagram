use std::collections::HashMap;
use std::fmt::Write;

use crate::graph::{Edge, Graph, Kind};
use super::{Card, Text};

mod routing;
use routing::Routing;
mod sugiyama;
use sugiyama::Sugiyama;

type Port = (usize, i32);

pub struct Layout<'a> {
    pub cards: Vec<Card<'a>>,
    pub labels: HashMap<&'a str, String>,
    pub files: Vec<(i32, Vec<usize>, [i32; 4])>,
    pub children: Vec<Vec<usize>>,
    pub file_spans: Vec<(usize, usize)>,
    pub insets: Vec<i32>,
    pub columns: Vec<i32>,
    pub headings: Vec<i32>,
    pub origin: i32,
    pub card_width: i32,
    pub width: i32,
    pub height: i32,
    ports: HashMap<&'a str, Port>,
    routes: HashMap<(&'a str, &'a str, Kind), String>,
}

impl<'a> Layout<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        let card_width = 500;
        let mut labels = HashMap::new();
        let mut files = vec![(0, Vec::new(), [0; 4]); graph.files.len()];
        for (i, node) in graph.nodes.iter().enumerate() {
            files[node.file].1.push(i);
            labels.insert(node.id.as_str(), node.name.clone());
            for method in &node.methods {
                labels.insert(method.id.as_str(), format!("{}::{}", node.name, method.name));
            }
        }
        let cards: Vec<_> = graph.nodes.iter().map(|node| Card::new(node, card_width)).collect();
        let ports: HashMap<_, _> = cards.iter().enumerate().flat_map(|(i, card)| {
            card.ports.iter().map(move |&(name, y)| (name, (i, y)))
        }).collect();
        let headings: Vec<i32> = graph.files.iter().map(|(path, _)| {
            24 + 18 * Text::lines(path, 54, &[], 0, "").len() as i32
        }).collect();
        let mut children: Vec<_> = graph.files.iter().map(|(_, group)| group.clone()).collect();
        children.push(graph.roots.clone());
        let mut insets = vec![16; files.len()];
        for file in (0..files.len()).rev() {
            for &child in &children[file] {
                insets[file] = insets[file].max(insets[child] + 14);
            }
        }
        let max_inset = insets.iter().copied().max().unwrap_or(16);
        let origin = 128.max(max_inset + 72);
        let mut layout = Self {
            cards, labels, files, children, file_spans: vec![(0, 1); graph.files.len()],
            insets, columns: Vec::new(), headings, origin, card_width, width: 0, height: 0,
            ports, routes: HashMap::new(),
        };
        let arrows: Vec<_> = graph.arrows().collect();
        let wires: Vec<_> = arrows.iter().map(|edge| {
            let (from, to) = layout.endpoints(edge);
            (edge.kind, from, to)
        }).collect();
        layout.arrange(&wires);
        for (edge, points) in arrows.into_iter().zip(Routing::route_all(&layout, &wires)) {
            layout.routes.insert(
                (edge.from.as_str(), edge.to.as_str(), edge.kind), Self::format_path(&points),
            );
        }
        layout
    }

    pub fn endpoints(&self, edge: &Edge) -> (Port, Port) {
        (self.ports[edge.from.as_str()], self.ports[edge.to.as_str()])
    }

    pub fn route(&self, edge: &Edge) -> String {
        self.routes[&(edge.from.as_str(), edge.to.as_str(), edge.kind)].clone()
    }

    fn format_path(points: &[(i32, i32)]) -> String {
        let Some(&(x, y)) = points.first() else { return String::new() };
        let mut path = format!("M{x} {y}");
        for ((_, previous_y), (x, y)) in points.iter().zip(&points[1..]) {
            if previous_y == y { write!(path, " H{x}").unwrap() }
            else { write!(path, " V{y}").unwrap() }
        }
        path
    }

    fn arrange(&mut self, wires: &[(Kind, Port, Port)]) {
        if self.cards.is_empty() {
            self.pack(1);
            return;
        }
        let api: Vec<bool> = self.cards.iter().map(|c| c.api).collect();
        let complexity: Vec<usize> = self.cards.iter().map(|c| c.complexity).collect();
        let base_members: Vec<Vec<usize>> = self.files.iter().map(|f| f.1.clone()).collect();
        let base_children = self.children.clone();
        let card_edges = Self::card_edges(self.cards.len(), wires);
        let content: i32 = self.cards.iter().map(|c| c.height + 38).sum::<i32>()
            + self.headings.iter().sum::<i32>();
        let square = (f64::from(content) / 600.).sqrt().ceil() as usize;
        let reserved = usize::from(api.iter().any(|&a| a));
        let has_private = api.iter().any(|&a| !a);
        let minimum = (reserved + usize::from(has_private)).max(1);
        let max_cap = (square + 5).max(minimum + 2).min(self.cards.len() + reserved + 1);
        let min_cap = minimum.max(square).min(max_cap);
        let mut best_score = f64::INFINITY;
        let mut best_state = None;
        for cap in min_cap..=max_cap {
            let (cols, spans, members, children, num_cols) = Sugiyama::solve(
                &api, &complexity, &base_members, &base_children, &card_edges, cap,
            );
            for (i, &c) in cols.iter().enumerate() { self.cards[i].col = c; }
            self.file_spans = spans;
            for (i, list) in members.into_iter().enumerate() { self.files[i].1 = list; }
            self.children = children;
            self.refine(wires, num_cols);
            let score = self.cost(wires, true);
            if score < best_score {
                best_score = score;
                let files = self.files.iter().map(|f| f.1.clone()).collect::<Vec<_>>();
                best_state = Some((
                    cols, self.file_spans.clone(), files, self.children.clone(), num_cols,
                ));
            }
        }
        if let Some((cols, spans, files, children, num_cols)) = best_state {
            for (i, &c) in cols.iter().enumerate() { self.cards[i].col = c; }
            self.file_spans = spans;
            for (i, list) in files.into_iter().enumerate() { self.files[i].1 = list; }
            self.children = children;
            self.pack(num_cols);
        }
    }

    fn card_edges(count: usize, wires: &[(Kind, Port, Port)]) -> Vec<(usize, usize, i32)> {
        let mut out_types = vec![0_usize; count];
        let mut in_types = vec![0_usize; count];
        let mut pairs: HashMap<(usize, usize), bool> = HashMap::new();
        for &(kind, (src, _), (dst, _)) in wires {
            if src == dst { continue }
            let entry = pairs.entry((src, dst)).or_insert(false);
            if kind != Kind::Call { *entry = true; }
        }
        for &(src, dst) in pairs.keys() {
            out_types[src] += 1;
            in_types[dst] += 1;
        }
        wires.iter().filter(|&&(_, (src, _), (dst, _))| src != dst)
            .map(|&(kind, (src, _), (dst, _))| {
                let weight = if kind != Kind::Call {
                    6
                } else if out_types[dst] == 0 && in_types[dst] >= 3 {
                    1
                } else {
                    2
                };
                (src, dst, weight)
            }).collect()
    }

    fn refine(&mut self, wires: &[(Kind, Port, Port)], num_cols: usize) {
        self.pack(num_cols);
        let mut score = self.cost(wires, false);
        let group_count = self.children.len() + self.files.len();
        let largest = self.files.iter().map(|f| f.1.len())
            .chain(self.children.iter().map(Vec::len)).max().unwrap_or(0);
        let budget = (1_200_000 / (self.cards.len() + self.files.len() + wires.len() + 1))
            .clamp(24, 1500);
        let mut remaining = budget;
        for _ in 0..3 {
            let previous = score;
            'swaps: for gap in 1..largest {
                for group in 0..group_count {
                    let count = self.group(group).len();
                    for left in 0..count.saturating_sub(gap) {
                        if !self.can_swap(group, left, left + gap) { continue }
                        self.group(group).swap(left, left + gap);
                        self.pack(num_cols);
                        let next = self.cost(wires, false);
                        if next < score {
                            score = next;
                        } else {
                            self.group(group).swap(left, left + gap);
                        }
                        remaining -= 1;
                        if remaining == 0 { break 'swaps }
                    }
                }
            }
            if score == previous || remaining == 0 { break }
        }
        self.pack(num_cols);
    }

    fn can_swap(&self, group: usize, a: usize, b: usize) -> bool {
        if group < self.children.len() { return true }
        let members = &self.files[group - self.children.len()].1;
        self.cards[members[a]].col == self.cards[members[b]].col
    }

    fn group(&mut self, index: usize) -> &mut [usize] {
        if index < self.children.len() { &mut self.children[index] }
        else { &mut self.files[index - self.children.len()].1 }
    }

    fn pack(&mut self, num_cols: usize) {
        let inset = self.insets.iter().copied().max().unwrap_or(16);
        let pitch = 660.max(self.card_width + 2 * inset + 112);
        self.columns = (0..num_cols).map(|col| self.origin + pitch * col as i32).collect();
        let mut skyline = vec![96; num_cols];
        self.width = 750;
        for i in 0..self.children[self.files.len()].len() {
            let root = self.children[self.files.len()][i];
            self.place(root, &mut skyline);
        }
        self.height = skyline.into_iter().max().unwrap_or(96) + 72;
    }

    fn place(&mut self, file: usize, skyline: &mut [i32]) {
        let (start, end) = self.file_spans[file];
        let top = skyline[start..end].iter().copied().max().unwrap() + 48;
        let content = top + self.headings[file];
        skyline[start..end].fill(content - 38);
        for &i in &self.files[file].1 {
            let card = &mut self.cards[i];
            card.x = self.columns[card.col];
            card.y = skyline[card.col] + 38;
            skyline[card.col] = card.y + card.height;
        }
        for i in 0..self.children[file].len() {
            let child = self.children[file][i];
            self.place(child, skyline);
        }
        let bottom = content.max(*skyline[start..end].iter().max().unwrap()) + 18;
        skyline[start..end].fill(bottom);
        let label_x = self.columns[start];
        let left = label_x - self.insets[file];
        let right = self.columns[end - 1] + self.card_width + self.insets[file];
        self.files[file].0 = label_x;
        self.files[file].2 = [left, top, right - left, bottom - top];
        self.width = self.width.max(right + 112);
    }

    fn cost(&self, wires: &[(Kind, Port, Port)], routed: bool) -> f64 {
        let mut length = 0_i64;
        let mut hsegs = Vec::new();
        let mut vsegs = Vec::new();
        if routed {
            let paths = Routing::route_all(self, wires);
            for (idx, (&(kind, from, _), points)) in wires.iter().zip(&paths).enumerate() {
                let weight = if kind == Kind::Call { 2 } else { 3 };
                for (&(x1, y1), &(x2, y2)) in points.iter().zip(&points[1..]) {
                    length += weight * i64::from((x1 - x2).abs() + (y1 - y2).abs());
                    if y1 == y2 && x1 != x2 { hsegs.push((y1, x1.min(x2), x1.max(x2), idx, from)); }
                    else if x1 == x2 && y1 != y2 {
                        vsegs.push((x1, y1.min(y2), y1.max(y2), idx, from));
                    }
                }
            }
        } else {
            for &(kind, from, to) in wires {
                let weight = if kind == Kind::Call { 2 } else { 3 };
                let (src, dst) = (&self.cards[from.0], &self.cards[to.0]);
                let horizontal = (src.x + self.card_width - dst.x).abs();
                let vertical = (src.y + from.1 - dst.y - to.1).abs();
                let detour = if src.col >= dst.col { 320 } else { 0 };
                length += weight * i64::from(horizontal + vertical + detour);
            }
        }
        let mut crossings = 0_usize;
        for &(hy, hx1, hx2, hi, _) in &hsegs {
            for &(vx, vy1, vy2, vi, _) in &vsegs {
                if hi != vi && hx1 < vx && vx < hx2 && vy1 < hy && hy < vy2 { crossings += 1; }
            }
        }
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        length as f64 + crossings as f64 * 120.0 + (width - height).abs() * 1.5
            + (width * height).sqrt() * 0.2
    }
}
