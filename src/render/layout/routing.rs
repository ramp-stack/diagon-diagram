use std::collections::BTreeMap;

use super::{Layout, Port};

pub struct Routing;

impl Routing {
    pub fn bends(layout: &Layout<'_>, index: usize, source: Port, target: Port) -> Vec<(i32, i32)> {
        let (src, dst) = (&layout.cards[source.0], &layout.cards[target.0]);
        let (sy, ty) = (src.y + source.1, dst.y + target.1);
        let (sx, tx) = (src.x + layout.card_width, dst.x);
        if dst.col == src.col + 1 {
            if sy == ty { return vec![(sx, sy), (tx, ty)] }
            let bend = sx + 8 + (tx - sx - 16) * (index % 23) as i32 / 22;
            return vec![(sx, sy), (bend, sy), (bend, ty), (tx, ty)];
        }
        let forward = src.col < dst.col;
        let (first, last) = if forward { (src.col + 1, dst.col - 1) } else { (src.col, dst.col) };
        let clearance = 3 + 2 * (index % 5) as i32;
        let crossings = Self::crossings(layout, first, last, sy, ty, clearance);
        let side = 6 + 2 * (index % 11) as i32;
        let mut lane = sx + side;
        let mut y = sy;
        let mut points = vec![(sx, sy)];
        for (step, next_y) in crossings.into_iter().enumerate() {
            if next_y != y { points.extend([(lane, y), (lane, next_y)]); y = next_y; }
            let column = if forward { first + step } else { first - step };
            let left = layout.columns[column];
            lane = if forward { left + layout.card_width + side } else { left - side };
        }
        if y != ty { points.extend([(tx - side, y), (tx - side, ty)]); }
        points.push((tx, ty));
        points
    }

    fn crossings(layout: &Layout<'_>, first: usize, last: usize, sy: i32, ty: i32, clearance: i32) -> Vec<i32> {
        let columns = first.min(last)..=first.max(last);
        let mut obstacles = vec![Vec::new(); first.abs_diff(last) + 1];
        for card in &layout.cards {
            if columns.contains(&card.col) {
                obstacles[first.abs_diff(card.col)].push((card.y, card.y + card.height));
            }
        }
        for (file, _, [left, top, _, _]) in &layout.files {
            let label_x = left + 16;
            let column = layout.columns.partition_point(|&x| x <= label_x).saturating_sub(1);
            if columns.contains(&column) {
                obstacles[first.abs_diff(column)].push((top + 9, top + layout.headings[file] - 10));
            }
        }
        // In each clear aisle the minimum vertical travel as a function of y is 1-Lipschitz.
        // Crossing a blocked interval only alters that interval: go around its top or bottom.
        let start = i64::from(sy);
        let mut costs = BTreeMap::from([(i32::MIN, (-1_i64, start)), (sy, (1, -start))]);
        let mut choices = Vec::with_capacity(obstacles.len());
        for mut ranges in obstacles {
            ranges.sort_unstable();
            let mut blocks: Vec<(i32, i32)> = Vec::new();
            for (top, bottom) in ranges {
                if let Some(previous) = blocks.last_mut() && previous.1 >= top {
                    previous.1 = previous.1.max(bottom);
                } else {
                    blocks.push((top, bottom));
                }
            }
            let mut decisions = Vec::with_capacity(blocks.len());
            for (i, &(top, bottom)) in blocks.iter().enumerate() {
                let before = blocks[..i].last().map_or(clearance, |prev| (top - prev.1) / 2);
                let after = blocks.get(i + 1).map_or(clearance, |next| (next.0 - bottom) / 2);
                let (top, bottom) = (top - clearance.min(before), bottom + clearance.min(after));
                let switch = Self::detour(&mut costs, top, bottom);
                decisions.push((top, bottom, switch));
            }
            choices.push(decisions);
        }
        let mut y = ty;
        let mut levels = Vec::with_capacity(choices.len());
        for decisions in choices.iter().rev() {
            let i = decisions.partition_point(|&(_, bottom, _)| bottom <= y);
            if let Some(&(top, bottom, switch)) = decisions.get(i) && top < y {
                y = if y <= switch { top } else { bottom };
            }
            levels.push(y);
        }
        levels.reverse();
        levels
    }

    fn detour(costs: &mut BTreeMap<i32, (i64, i64)>, top: i32, bottom: i32) -> i32 {
        let top_line = costs.range(..=top).next_back().unwrap().1;
        let bottom_line = *costs.range(..=bottom).next_back().unwrap().1;
        let (a, b) = (i64::from(top), i64::from(bottom));
        let top_cost = top_line.0 * a + top_line.1;
        let bottom_cost = bottom_line.0 * b + bottom_line.1;
        let switch = ((a + b + bottom_cost - top_cost) / 2) as i32;
        let obsolete: Vec<_> = costs.range(top..bottom).map(|(&y, _)| y).collect();
        for y in obsolete { costs.remove(&y); }
        costs.insert(top, (1, top_cost - a));
        costs.insert(switch, (-1, bottom_cost + b));
        costs.insert(bottom, bottom_line);
        switch
    }
}
