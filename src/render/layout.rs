use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

use crate::graph::{Edge, Graph, Kind};
use super::{Card, Text};

mod routing;
use routing::Routing;

type Port = (usize, i32);

pub struct Layout<'a> {
    pub cards: Vec<Card<'a>>,
    pub labels: HashMap<&'a str, String>,
    pub files: Vec<(&'a str, Vec<usize>, [i32; 4])>,
    pub width: i32,
    pub height: i32,
    columns: Vec<i32>,
    ports: HashMap<&'a str, Port>,
    headings: HashMap<&'a str, i32>,
    card_width: i32,
}

impl<'a> Layout<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        let card_width = 500;
        let mut labels = HashMap::new();
        let mut files: BTreeMap<_, Vec<usize>> =
            graph.files.iter().map(|file| (file.as_str(), Vec::new())).collect();
        for (i, node) in graph.nodes.iter().enumerate() {
            files.entry(&node.file).or_default().push(i);
            labels.insert(node.id.as_str(), node.name.clone());
            for method in &node.methods {
                labels.insert(method.id.as_str(), format!("{}::{}", node.name, method.name));
            }
        }
        let cards: Vec<_> = graph.nodes.iter()
            .map(|node| Card::new(node, card_width, &labels)).collect();
        let ports: HashMap<_, _> = cards.iter().enumerate()
            .flat_map(|(i, card)| card.ports.iter().map(move |&(name, y)| (name, (i, y)))).collect();
        let headings = files.keys().map(|&file| {
            (file, 24 + 18 * Text::lines(file, 54, &[], 0, "").len() as i32)
        }).collect();
        let files = files.into_iter().map(|(file, mut members)| {
            members.sort_by_key(|&i| (cards[i].complexity, &graph.nodes[i].id));
            (file, members, [0; 4])
        }).collect();
        let mut layout = Self {
            cards, labels, files, columns: Vec::new(), width: 0, height: 0,
            ports, headings, card_width,
        };
        let wires: Vec<_> = graph.arrows().map(|edge| layout.endpoints(edge)).collect();
        layout.arrange(&wires);
        layout
    }

    pub fn route(&self, index: usize, edge: &Edge) -> String {
        let (source, target) = self.endpoints(edge);
        let points = Routing::bends(self, index, source, target);
        let (x, y) = points[0];
        let mut path = format!("M{x} {y}");
        for ((_, previous_y), (x, y)) in points.iter().zip(&points[1..]) {
            if previous_y == y { write!(path, " H{x}").unwrap() }
            else { write!(path, " V{y}").unwrap() }
        }
        path
    }

    fn endpoints(&self, edge: &Edge) -> (Port, Port) {
        let from = edge.from.as_str();
        let (owner, mut y) = self.ports[from];
        if edge.kind == Kind::Call {
            let occurrence = edge.call_index.expect("a call has a source occurrence");
            y = self.cards[owner].call_ports[&(from, occurrence)];
        }
        ((owner, y), self.ports[edge.to.as_str()])
    }

    fn arrange(&mut self, wires: &[(Port, Port)]) {
        let api_height: i32 = self.cards.iter().filter(|card| card.api).map(|c| c.height + 22).sum();
        let content: i32 = self.cards.iter().map(|card| card.height + 22).sum::<i32>()
            + self.headings.values().sum::<i32>();
        let square = (f64::from(content) / 600.).sqrt().ceil() as usize;
        let api_stack = api_height > (square * 750) as i32;
        let reserved = usize::from(api_height > 0);
        let has_private = self.cards.iter().any(|card| !card.api);
        let minimum = (reserved + usize::from(has_private)).max(1);
        let limit = (square + 2).min(self.cards.len() + reserved + 1).max(minimum);
        let mut widths = vec![minimum, square.max(minimum).min(limit), limit];
        let step = (limit - minimum).div_ceil(9).max(1);
        widths.extend((minimum..limit).step_by(step));
        widths.sort_unstable();
        widths.dedup();

        let first = self.improve(wires, &widths, reserved, api_stack);
        let first_cost = self.cost(wires, api_stack, true);
        let first_files = self.files.clone();
        self.files.reverse();
        for (_, members, _) in &mut self.files { members.reverse(); }
        self.improve(wires, &widths, reserved, api_stack);
        if first_cost <= self.cost(wires, api_stack, true) {
            self.files = first_files;
            self.pack(first.0, first.1, reserved);
        }
    }

    fn improve(&mut self, wires: &[(Port, Port)], widths: &[usize], reserved: usize, api_stack: bool) -> (usize, f64) {
        let mut score = f64::INFINITY;
        let mut settings = (widths[0], 1.);
        for _ in 0..2 {
            for &width in widths {
                for spread in [0.75, 1., 1.5] {
                    self.pack(width, spread, reserved);
                    let cost = self.cost(wires, api_stack, false);
                    if cost < score { score = cost; settings = (width, spread); }
                }
            }
            let (width, spread) = settings;
            let budget = (2_000_000 / (self.cards.len() + self.files.len() + wires.len() + 1))
                .clamp(24, 3000);
            let mut remaining = budget;
            for _ in 0..4 {
                let previous = score;
                let largest = self.files.iter().map(|file| file.1.len())
                    .max().unwrap_or(0).max(self.files.len());
                'swaps: for gap in 1..largest {
                    for file in std::iter::once(None).chain((0..self.files.len()).map(Some)) {
                        let count = file.map_or(self.files.len(), |i| self.files[i].1.len());
                        for left in 0..count.saturating_sub(gap) {
                            self.swap(file, left, left + gap);
                            self.pack(width, spread, reserved);
                            let cost = self.cost(wires, api_stack, false);
                            if cost < score {
                                score = cost;
                            } else {
                                self.swap(file, left, left + gap);
                            }
                            remaining -= 1;
                            if remaining == 0 { break 'swaps }
                        }
                    }
                }
                if score == previous || remaining == 0 { break }
            }
        }
        self.pack(settings.0, settings.1, reserved);
        settings
    }

    fn swap(&mut self, file: Option<usize>, left: usize, right: usize) {
        match file {
            Some(i) => self.files[i].1.swap(left, right),
            None => self.files.swap(left, right),
        }
    }

    fn pack(&mut self, width: usize, spread: f64, reserved: usize) {
        self.columns = (0..width).map(|col| 108 + 600 * col as i32).collect();
        let mut skyline = vec![132; width];
        self.width = 750;
        for (file, members, bounds) in &mut self.files {
            let mut public_height = 0;
            let mut private_height = 0;
            let mut private_count = 0;
            for &i in members.iter() {
                let card = &self.cards[i];
                if card.api {
                    public_height += card.height + 22;
                } else {
                    private_height += card.height + 22;
                    private_count += 1;
                }
            }
            let has_api = usize::from(public_height > 0);
            let first = if has_api > 0 { 0 } else { reserved.min(width - 1) };
            let ideal_height = (f64::from(private_height) * 600.).sqrt() / spread;
            let height = ideal_height.max(public_height.into()).max(1.);
            let columns = (f64::from(private_height) / height).ceil() as usize;
            let private_cols = columns.min(private_count).min(width - first - has_api);
            let lanes = (has_api + private_cols).max(1);
            let start = if has_api > 0 { 0 } else {
                (first..=width - lanes).min_by_key(|&col| {
                    skyline[col..col + lanes].iter().copied().max().unwrap()
                }).unwrap()
            };
            let top = *skyline[start..start + lanes].iter().max().unwrap();
            let heading = self.headings[file];
            let mut heights = vec![0; lanes];
            let mut lane = has_api;
            let mut used = 0;
            let mut remaining = private_count;
            for &i in members.iter() {
                let card = &mut self.cards[i];
                let local = if card.api { 0 } else {
                    if lane + 1 < lanes && heights[lane] > 0 {
                        let quota = i64::from(private_height) * (lane - has_api + 1) as i64;
                        let midpoint = i64::from(used + card.height / 2) * private_cols as i64;
                        if midpoint >= quota || remaining == lanes - lane - 1 { lane += 1; }
                    }
                    used += card.height + 22;
                    remaining -= 1;
                    lane
                };
                card.col = start + local;
                card.x = self.columns[card.col];
                card.y = top + heading + heights[local];
                heights[local] += card.height + 22;
            }
            let height = heading + (heights.into_iter().max().unwrap() - 22).max(0) + 16;
            let left = self.columns[start] - 16;
            let right = self.columns[start + lanes - 1] + self.card_width + 16;
            *bounds = [left, top, right - left, height];
            skyline[start..start + lanes].fill(top + height + 32);
            self.width = self.width.max(right + 92);
        }
        self.height = skyline.into_iter().max().unwrap() + 24;
    }

    fn cost(&self, wires: &[(Port, Port)], api_stack: bool, routed: bool) -> f64 {
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        let shape = if api_stack { height * 0.4 + width * 0.15 } else { (width - height).abs() * 1.5 };
        let mut length = 0_i64;
        for (index, &((from, sy), (to, ty))) in wires.iter().enumerate() {
            if routed {
                let points = Routing::bends(self, index, (from, sy), (to, ty));
                for ((x1, y1), (x2, y2)) in points.iter().zip(&points[1..]) {
                    length += i64::from((x1 - x2).abs() + (y1 - y2).abs());
                }
                continue
            }
            let (src, dst) = (&self.cards[from], &self.cards[to]);
            let horizontal = (src.x + self.card_width - dst.x).abs();
            let mut vertical = (src.y + sy - dst.y - ty).abs();
            if from == to { vertical += 2 * sy.min(ty).min(src.height - sy.max(ty)) + 16; }
            let detour = if src.col >= dst.col { 40 } else { 0 };
            length += i64::from(horizontal + vertical + detour);
        }
        let mut complexity = 0.;
        let mut weight = 0.;
        for card in self.cards.iter().filter(|card| !card.api) {
            let value = (1. + card.complexity as f64).ln();
            complexity += value * f64::from(self.width - card.x - self.card_width);
            weight += value;
        }
        shape + (width * height).sqrt() * 0.16 + length as f64 / wires.len().max(1) as f64
            + 0.12 * complexity / weight.max(1.)
    }
}
