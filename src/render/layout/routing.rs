use std::collections::{BTreeMap, HashMap};

use crate::graph::Kind;
use super::{Layout, Port};

type BaseWire = (Vec<(i32, i32)>, Vec<(usize, usize)>, Vec<(usize, i32, i32)>);

pub struct Routing;

impl Routing {
    pub fn route_all(layout: &Layout<'_>, wires: &[(Kind, Port, Port)]) -> Vec<Vec<(i32, i32)>> {
        if wires.is_empty() || layout.columns.is_empty() { return Vec::new() }
        let (sy_list, ty_list) = Self::fan_ports(layout, wires);
        let mut bases: Vec<_> = wires.iter().enumerate().map(|(i, &(_, from, to))| {
            Self::base_path(layout, from, to, sy_list[i], ty_list[i])
        }).collect();
        Self::assign_vertical_tracks(layout, &mut bases);
        Self::assign_horizontal_tracks(&mut bases);
        bases.into_iter().map(|(pts, _, _)| Self::compact(pts)).collect()
    }

    fn fan_ports(layout: &Layout<'_>, wires: &[(Kind, Port, Port)]) -> (Vec<i32>, Vec<i32>) {
        let mut sy: Vec<i32> = wires.iter().map(|&(_, from, _)| {
            layout.cards[from.0].y + from.1
        }).collect();
        let mut ty: Vec<i32> = wires.iter().map(|&(_, _, to)| {
            layout.cards[to.0].y + to.1
        }).collect();
        let mut out_groups: HashMap<(usize, i32), Vec<usize>> = HashMap::new();
        let mut in_groups: HashMap<(usize, i32), Vec<usize>> = HashMap::new();
        for (i, &(_, from, to)) in wires.iter().enumerate() {
            out_groups.entry(from).or_default().push(i);
            in_groups.entry(to).or_default().push(i);
        }
        for ((card_idx, port_y), mut group) in out_groups {
            if group.len() <= 1 { continue }
            group.sort_by_key(|&i| (ty[i], layout.cards[wires[i].2.0].col, i));
            let card = &layout.cards[card_idx];
            Self::spread_ports(&group, card.y + port_y, card.y, card.height, &mut sy);
        }
        for ((card_idx, port_y), mut group) in in_groups {
            if group.len() <= 1 { continue }
            group.sort_by_key(|&i| (sy[i], layout.cards[wires[i].1.0].col, i));
            let card = &layout.cards[card_idx];
            Self::spread_ports(&group, card.y + port_y, card.y, card.height, &mut ty);
        }
        (sy, ty)
    }

    fn spread_ports(group: &[usize], base: i32, card_y: i32, card_h: i32, out: &mut [i32]) {
        let count = group.len() as i32;
        let span = ((count - 1) * 4).min(24);
        let lo = card_y + 4;
        let hi = (card_y + card_h - 4).max(lo);
        for (pos, &wire) in group.iter().enumerate() {
            let offset = -span / 2 + pos as i32 * span / (count - 1);
            out[wire] = (base + offset).clamp(lo, hi);
        }
    }

    fn base_path(layout: &Layout<'_>, from: Port, to: Port, sy: i32, ty: i32) -> BaseWire {
        let (src, dst) = (&layout.cards[from.0], &layout.cards[to.0]);
        let (sx, tx) = (src.x + layout.card_width, dst.x);
        if dst.col == src.col + 1 {
            if sy == ty { return (vec![(sx, sy), (tx, ty)], Vec::new(), Vec::new()) }
            let mid = (sx + tx) / 2;
            let pts = vec![(sx, sy), (mid, sy), (mid, ty), (tx, ty)];
            return (pts, vec![(1, src.col + 1)], Vec::new());
        }
        let forward = src.col < dst.col;
        let (first, last) = if forward { (src.col + 1, dst.col - 1) } else { (src.col, dst.col) };
        let levels = Self::crossings(layout, first, last, sy, ty, 12);
        let mut lane = Self::aisle_center(layout, src.col + 1);
        let mut y = sy;
        let mut pts = vec![(sx, sy)];
        let mut verts = Vec::new();
        let mut horiz = Vec::new();
        let mut pending_lo = i32::MIN;
        let mut pending_hi = i32::MAX;
        for (step, (next_y, clear_lo, clear_hi)) in levels.into_iter().enumerate() {
            if next_y != y {
                if pending_lo <= pending_hi && pts.len() >= 2 {
                    horiz.push((pts.len() - 1, pending_lo, pending_hi));
                }
                pending_lo = clear_lo;
                pending_hi = clear_hi;
                let aisle = if step == 0 { src.col + 1 }
                    else if forward { first + step }
                    else { first - (step - 1) };
                verts.push((pts.len(), aisle));
                pts.extend([(lane, y), (lane, next_y)]);
                y = next_y;
            } else {
                pending_lo = pending_lo.max(clear_lo);
                pending_hi = pending_hi.min(clear_hi);
            }
            let column = if forward { first + step } else { first - step };
            let aisle = if forward { column + 1 } else { column };
            lane = Self::aisle_center(layout, aisle);
        }
        if pending_lo <= pending_hi && pts.len() >= 2 && y != sy {
            horiz.push((pts.len() - 1, pending_lo, pending_hi));
        }
        if y != ty {
            let entry_x = Self::aisle_center(layout, dst.col);
            verts.push((pts.len(), dst.col));
            pts.extend([(entry_x, y), (entry_x, ty)]);
        }
        pts.push((tx, ty));
        (pts, verts, horiz)
    }

    fn aisle_center(layout: &Layout<'_>, aisle: usize) -> i32 {
        let (lo, hi) = Self::aisle_bounds(layout, aisle);
        (lo + hi) / 2
    }

    fn aisle_bounds(layout: &Layout<'_>, aisle: usize) -> (i32, i32) {
        let n = layout.columns.len();
        let inset = layout.insets.iter().copied().max().unwrap_or(16);
        if aisle == 0 {
            (12, (layout.columns[0] - inset - 10).max(16))
        } else if aisle < n {
            let lo = layout.columns[aisle - 1] + layout.card_width + inset + 10;
            let hi = (layout.columns[aisle] - inset - 10).max(lo + 4);
            (lo, hi)
        } else {
            let lo = layout.columns[n - 1] + layout.card_width + inset + 10;
            (lo, lo + 84)
        }
    }

    fn assign_vertical_tracks(layout: &Layout<'_>, bases: &mut [BaseWire]) {
        let mut by_aisle: HashMap<usize, Vec<(i32, i32, usize, usize)>> = HashMap::new();
        for (wire_idx, (pts, verts, _)) in bases.iter().enumerate() {
            for &(pt_idx, aisle) in verts {
                let y_lo = pts[pt_idx].1.min(pts[pt_idx + 1].1);
                let y_hi = pts[pt_idx].1.max(pts[pt_idx + 1].1);
                by_aisle.entry(aisle).or_default().push((y_lo, y_hi, wire_idx, pt_idx));
            }
        }
        for (aisle, mut segs) in by_aisle {
            let (lo_x, hi_x) = Self::aisle_bounds(layout, aisle);
            let mid_x = (lo_x + hi_x) / 2;
            segs.sort_unstable();
            let mut track_ends = Vec::new();
            let mut track_intervals: Vec<Vec<(i32, i32)>> = Vec::new();
            let mut track_stubs: Vec<Vec<(i32, bool)>> = Vec::new();
            let mut assigned = Vec::with_capacity(segs.len());
            for &(y_lo, y_hi, wire_idx, pt_idx) in &segs {
                let track = if let Some(t) = track_ends.iter().position(|&end| end + 6 <= y_lo) {
                    track_ends[t] = y_hi;
                    t
                } else {
                    track_ends.push(y_hi);
                    track_intervals.push(Vec::new());
                    track_stubs.push(Vec::new());
                    track_ends.len() - 1
                };
                track_intervals[track].push((y_lo, y_hi));
                let pts = &bases[wire_idx].0;
                if pts[pt_idx - 1].0 != pts[pt_idx].0 {
                    track_stubs[track].push((pts[pt_idx].1, pts[pt_idx - 1].0 > mid_x));
                }
                if pts[pt_idx + 2].0 != pts[pt_idx + 1].0 {
                    track_stubs[track].push((pts[pt_idx + 1].1, pts[pt_idx + 2].0 > mid_x));
                }
                assigned.push((wire_idx, pt_idx, track));
            }
            let tracks = track_ends.len();
            let order = Self::order_tracks(tracks, &track_intervals, &track_stubs);
            let step = (f64::from(hi_x - lo_x) / (tracks + 1) as f64).min(8.0);
            let center = f64::from(lo_x + hi_x) / 2.0;
            for (wire_idx, pt_idx, track) in assigned {
                let slot = order[track];
                let offset = (slot as f64 - (tracks - 1) as f64 / 2.0) * step;
                let x = (center + offset).round() as i32;
                bases[wire_idx].0[pt_idx].0 = x;
                bases[wire_idx].0[pt_idx + 1].0 = x;
            }
        }
    }

    fn order_tracks(
        tracks: usize, intervals: &[Vec<(i32, i32)>], stubs: &[Vec<(i32, bool)>],
    ) -> Vec<usize> {
        let mut slots: Vec<usize> = (0..tracks).collect();
        if tracks <= 1 { return slots }
        let mut cost = vec![vec![0_i32; tracks]; tracks];
        for a in 0..tracks {
            for b in 0..tracks {
                if a == b { continue }
                let mut penalty = 0;
                for &(ya, right_a) in &stubs[a] {
                    if right_a {
                        for &(blo, bhi) in &intervals[b] {
                            if blo < ya && ya < bhi { penalty += 10; }
                        }
                        for &(yb, right_b) in &stubs[b] {
                            if !right_b && ya == yb { penalty += 1000; }
                        }
                    }
                }
                for &(yb, right_b) in &stubs[b] {
                    if !right_b {
                        for &(alo, ahi) in &intervals[a] {
                            if alo < yb && yb < ahi { penalty += 10; }
                        }
                    }
                }
                cost[a][b] = penalty;
            }
        }
        for _ in 0..6 {
            let mut improved = false;
            for pos in 0..tracks - 1 {
                let (a, b) = (slots[pos], slots[pos + 1]);
                if cost[b][a] < cost[a][b] {
                    slots.swap(pos, pos + 1);
                    improved = true;
                }
            }
            if !improved { break }
        }
        let mut order = vec![0; tracks];
        for (slot, &track) in slots.iter().enumerate() { order[track] = slot; }
        order
    }

    fn assign_horizontal_tracks(bases: &mut [BaseWire]) {
        let mut segs: Vec<(i32, i32, i32, i32, i32, usize, usize)> = Vec::new();
        for (wire_idx, (pts, _, horiz)) in bases.iter().enumerate() {
            for &(pt_idx, clear_lo, clear_hi) in horiz {
                if pt_idx == 0 || pt_idx + 2 >= pts.len() { continue }
                let y = pts[pt_idx].1;
                let x_lo = pts[pt_idx].0.min(pts[pt_idx + 1].0);
                let x_hi = pts[pt_idx].0.max(pts[pt_idx + 1].0);
                if x_lo < x_hi { segs.push((y, x_lo, x_hi, clear_lo, clear_hi, wire_idx, pt_idx)); }
            }
        }
        segs.sort_unstable();
        let mut start = 0;
        while start < segs.len() {
            let mut end = start + 1;
            while end < segs.len() && segs[end].0 - segs[end - 1].0 <= 3 { end += 1; }
            if end - start > 1 {
                let cluster = &segs[start..end];
                let safe_lo = cluster.iter().map(|s| s.3).max().unwrap();
                let safe_hi = cluster.iter().map(|s| s.4).min().unwrap();
                let avg_y = cluster.iter().map(|s| i64::from(s.0)).sum::<i64>()
                    / cluster.len() as i64;
                let (lo, hi) = if safe_lo < safe_hi { (safe_lo, safe_hi) }
                    else { (avg_y as i32 - 5, avg_y as i32 + 5) };
                let mut intervals: Vec<_> = cluster.iter()
                    .map(|s| (s.1, s.2, s.5, s.6)).collect();
                for (wire_idx, pt_idx, y) in Self::track_positions(&mut intervals, lo, hi, 5.0) {
                    bases[wire_idx].0[pt_idx].1 = y;
                    bases[wire_idx].0[pt_idx + 1].1 = y;
                }
            }
            start = end;
        }
    }

    fn track_positions(
        segs: &mut [(i32, i32, usize, usize)], lo: i32, hi: i32, max_step: f64,
    ) -> Vec<(usize, usize, i32)> {
        segs.sort_unstable();
        let mut track_ends = Vec::new();
        let mut assigned = Vec::with_capacity(segs.len());
        for &(a, b, wire_idx, pt_idx) in segs.iter() {
            let track = if let Some(t) = track_ends.iter().position(|&end| end + 6 <= a) {
                track_ends[t] = b;
                t
            } else {
                track_ends.push(b);
                track_ends.len() - 1
            };
            assigned.push((wire_idx, pt_idx, track));
        }
        let tracks = track_ends.len();
        if tracks <= 1 && max_step == 5.0 { return Vec::new() }
        let step = (f64::from(hi - lo) / (tracks + 1) as f64).min(max_step);
        let center = f64::from(lo + hi) / 2.0;
        assigned.into_iter().map(|(wire_idx, pt_idx, track)| {
            let offset = (track as f64 - (tracks - 1) as f64 / 2.0) * step;
            (wire_idx, pt_idx, (center + offset).round() as i32)
        }).collect()
    }

    fn compact(pts: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
        let mut out: Vec<(i32, i32)> = Vec::with_capacity(pts.len());
        for pt in pts {
            if out.last().copied() == Some(pt) { continue }
            if out.len() >= 2 {
                let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
                if (a.0 == b.0 && b.0 == pt.0) || (a.1 == b.1 && b.1 == pt.1) { out.pop(); }
            }
            out.push(pt);
        }
        out
    }

    fn crossings(
        layout: &Layout<'_>, first: usize, last: usize, sy: i32, ty: i32, clearance: i32,
    ) -> Vec<(i32, i32, i32)> {
        let columns = first.min(last)..=first.max(last);
        let mut obstacles = vec![Vec::new(); first.abs_diff(last) + 1];
        for card in &layout.cards {
            if columns.contains(&card.col) {
                obstacles[first.abs_diff(card.col)].push((card.y, card.y + card.height));
            }
        }
        for (file, (_, _, [_, top, _, height])) in layout.files.iter().enumerate() {
            let (start, end) = layout.file_spans[file];
            let bottom = top + height;
            for column in start..end {
                if columns.contains(&column) {
                    let head = top + layout.headings[file] + 16;
                    obstacles[first.abs_diff(column)].push((*top, head));
                    obstacles[first.abs_diff(column)].push((bottom - 18, bottom));
                }
            }
        }
        // In each clear aisle the minimum vertical travel as a function of y is 1-Lipschitz.
        // Crossing a blocked interval only alters that interval: go around its top or bottom.
        let start = i64::from(sy);
        let mut costs = BTreeMap::from([(i32::MIN, (-1_i64, start)), (sy, (1, -start))]);
        let mut col_blocks = Vec::with_capacity(obstacles.len());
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
            col_blocks.push(blocks);
            choices.push(decisions);
        }
        let mut y = ty;
        let mut levels = Vec::with_capacity(choices.len());
        for (decisions, blocks) in choices.iter().zip(&col_blocks).rev() {
            let i = decisions.partition_point(|&(_, bottom, _)| bottom <= y);
            if let Some(&(top, bottom, switch)) = decisions.get(i) && top < y {
                y = if y <= switch { top } else { bottom };
            }
            let above = blocks.iter().rfind(|b| b.1 <= y).map_or(y - 16, |b| b.1 + 8);
            let below = blocks.iter().find(|b| b.0 >= y).map_or(y + 16, |b| b.0 - 8);
            levels.push((y, above.max(y - 16), below.min(y + 16)));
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
