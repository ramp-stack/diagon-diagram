use std::collections::HashMap;

type Solution = (Vec<usize>, Vec<(usize, usize)>, Vec<Vec<usize>>, Vec<Vec<usize>>, usize);

pub struct Sugiyama;

impl Sugiyama {
    pub fn solve(
        api: &[bool], complexity: &[usize], file_members: &[Vec<usize>], children: &[Vec<usize>],
        edges: &[(usize, usize, i32)], max_cols: usize,
    ) -> Solution {
        let count = api.len();
        let file_count = file_members.len();
        if count == 0 {
            return (
                Vec::new(), vec![(0, 1); file_count], file_members.to_vec(),
                children.to_vec(), 1,
            );
        }
        let (topo, dag_edges) = Self::acyclic(api, edges);
        let (card_cols, num_cols) = Self::assign_columns(
            api, complexity, file_members, edges, &topo, &dag_edges, max_cols,
        );
        let file_spans = Self::file_spans(
            file_members, children, &card_cols, api.iter().any(|&a| a), num_cols,
        );
        let (ordered_members, ordered_children) = Self::order_hierarchy(
            complexity, file_members, children, edges, &card_cols,
        );
        (card_cols, file_spans, ordered_members, ordered_children, num_cols)
    }

    fn acyclic(api: &[bool], edges: &[(usize, usize, i32)]) -> (Vec<usize>, Vec<(usize, usize, i32)>) {
        let n = api.len();
        let mut active = vec![true; n];
        let mut out_adj = vec![Vec::new(); n];
        let mut in_adj = vec![Vec::new(); n];
        let mut out_w = vec![0_i32; n];
        let mut in_w = vec![0_i32; n];
        for &(u, v, w) in edges {
            if u == v { continue }
            out_adj[u].push((v, w));
            in_adj[v].push((u, w));
            out_w[u] += w;
            in_w[v] += w;
        }
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        for (v, &is_api) in api.iter().enumerate() {
            if is_api {
                left.push(v);
                Self::deactivate(v, &mut active, &out_adj, &in_adj, &mut out_w, &mut in_w);
            }
        }
        let mut remaining = active.iter().filter(|&&a| a).count();
        while remaining > 0 {
            if let Some(v) = (0..n).find(|&v| active[v] && out_w[v] == 0) {
                right.push(v);
                Self::deactivate(v, &mut active, &out_adj, &in_adj, &mut out_w, &mut in_w);
                remaining -= 1;
                continue;
            }
            if let Some(v) = (0..n).find(|&v| active[v] && in_w[v] == 0) {
                left.push(v);
                Self::deactivate(v, &mut active, &out_adj, &in_adj, &mut out_w, &mut in_w);
                remaining -= 1;
                continue;
            }
            let v = (0..n).filter(|&v| active[v])
                .max_by_key(|&v| out_w[v] - in_w[v]).unwrap();
            left.push(v);
            Self::deactivate(v, &mut active, &out_adj, &in_adj, &mut out_w, &mut in_w);
            remaining -= 1;
        }
        left.extend(right.into_iter().rev());
        let mut rank = vec![0; n];
        for (pos, &v) in left.iter().enumerate() { rank[v] = pos; }
        let dag = edges.iter().filter(|&&(u, v, _)| u != v).map(|&(u, v, w)| {
            if rank[u] < rank[v] { (u, v, w) } else { (v, u, w) }
        }).collect();
        (left, dag)
    }

    fn deactivate(
        v: usize, active: &mut [bool], out_adj: &[Vec<(usize, i32)>],
        in_adj: &[Vec<(usize, i32)>], out_w: &mut [i32], in_w: &mut [i32],
    ) {
        active[v] = false;
        for &(to, w) in &out_adj[v] {
            if active[to] { in_w[to] -= w; }
        }
        for &(from, w) in &in_adj[v] {
            if active[from] { out_w[from] -= w; }
        }
    }

    fn assign_columns(
        api: &[bool], complexity: &[usize], file_members: &[Vec<usize>],
        edges: &[(usize, usize, i32)], topo: &[usize], dag_edges: &[(usize, usize, i32)],
        max_cols: usize,
    ) -> (Vec<usize>, usize) {
        let n = api.len();
        let reserved = usize::from(api.iter().any(|&a| a));
        let has_private = api.iter().any(|&a| !a);
        let minimum = (reserved + usize::from(has_private)).max(1);
        let cap = max_cols.max(minimum);
        let mut dag_out = vec![Vec::new(); n];
        for &(u, v, _) in dag_edges { dag_out[u].push(v); }
        let mut col = vec![0; n];
        for (v, &is_api) in api.iter().enumerate() {
            if !is_api { col[v] = reserved; }
        }
        for &u in topo {
            for &v in &dag_out[u] {
                if !api[v] { col[v] = col[v].max((col[u] + 1).min(cap - 1)); }
            }
        }
        let mut owner = vec![0; n];
        for (file, members) in file_members.iter().enumerate() {
            for &m in members { owner[m] = file; }
        }
        let mut out_adj = vec![Vec::new(); n];
        let mut in_adj = vec![Vec::new(); n];
        for &(u, v, w) in edges {
            if u == v { continue }
            out_adj[u].push((v, w));
            in_adj[v].push((u, w));
        }
        for pass in 0..16 {
            let mut changed = false;
            let iter: Vec<usize> = if pass % 2 == 0 { (0..n).collect() }
                else { (0..n).rev().collect() };
            for v in iter {
                if api[v] { continue }
                let mut siblings: Vec<usize> = file_members[owner[v]].iter()
                    .filter(|&&m| m != v && !api[m]).map(|&m| col[m]).collect();
                siblings.sort_unstable();
                let sibling_col = (!siblings.is_empty()).then(|| siblings[siblings.len() / 2]);
                let mut best_col = col[v];
                let mut best_cost = i64::MAX;
                for c in reserved..cap {
                    let mut cost = 0_i64;
                    for &(dst, w) in &out_adj[v] {
                        let d = col[dst];
                        cost += Self::edge_rank_cost(c, d, w);
                    }
                    for &(src, w) in &in_adj[v] {
                        let s = col[src];
                        cost += Self::edge_rank_cost(s, c, w);
                    }
                    if let Some(sc) = sibling_col {
                        cost += 10 * (c as i64 - sc as i64).abs();
                    }
                    let comp = complexity[v].min(60) as i64;
                    cost += comp * (cap - 1 - c) as i64 / 4;
                    if cost < best_cost {
                        best_cost = cost;
                        best_col = c;
                    }
                }
                if best_col != col[v] {
                    col[v] = best_col;
                    changed = true;
                }
            }
            if !changed { break }
        }
        let mut used = col.clone();
        if reserved == 1 { used.push(0); }
        used.sort_unstable();
        used.dedup();
        let remap: HashMap<usize, usize> = used.iter().enumerate()
            .map(|(idx, &c)| (c, idx)).collect();
        for c in &mut col { *c = remap[c]; }
        (col, used.len().max(1))
    }

    fn edge_rank_cost(src: usize, dst: usize, weight: i32) -> i64 {
        let w = i64::from(weight) * 100;
        if dst > src {
            w * (dst - src) as i64
        } else {
            w * (4 * (src - dst) as i64 + 5)
        }
    }

    fn file_spans(
        file_members: &[Vec<usize>], children: &[Vec<usize>], card_cols: &[usize],
        has_api: bool, num_cols: usize,
    ) -> Vec<(usize, usize)> {
        let file_count = file_members.len();
        let mut spans = vec![(0, 1); file_count];
        let fallback = usize::from(has_api).min(num_cols - 1);
        for f in (0..file_count).rev() {
            let mut min_c = usize::MAX;
            let mut max_c = 0;
            let mut any = false;
            for &m in &file_members[f] {
                min_c = min_c.min(card_cols[m]);
                max_c = max_c.max(card_cols[m]);
                any = true;
            }
            for &child in &children[f] {
                let (s, e) = spans[child];
                min_c = min_c.min(s);
                max_c = max_c.max(e - 1);
                any = true;
            }
            spans[f] = if any { (min_c, max_c + 1) } else { (fallback, fallback + 1) };
        }
        spans
    }

    fn order_hierarchy(
        complexity: &[usize], file_members: &[Vec<usize>], children: &[Vec<usize>],
        edges: &[(usize, usize, i32)], card_cols: &[usize],
    ) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
        let n = complexity.len();
        let file_count = file_members.len();
        let mut ordered_members = file_members.to_vec();
        for members in &mut ordered_members {
            members.sort_by_key(|&m| (card_cols[m], complexity[m], m));
        }
        let mut ordered_children = children.to_vec();
        let mut adj = vec![Vec::new(); n];
        for &(u, v, w) in edges {
            if u != v {
                adj[u].push((v, w));
                adj[v].push((u, w));
            }
        }
        let mut y_pos = vec![0.0_f64; n];
        Self::assign_y_positions(&ordered_members, &ordered_children, card_cols, &mut y_pos);
        for _ in 0..8 {
            let mut bary = vec![0.0_f64; n];
            for v in 0..n {
                let mut sum = 0.0_f64;
                let mut total = 0_i32;
                for &(nbr, w) in &adj[v] {
                    if card_cols[nbr] != card_cols[v] {
                        sum += f64::from(w) * y_pos[nbr];
                        total += w;
                    }
                }
                bary[v] = if total > 0 { 0.85 * (sum / f64::from(total)) + 0.15 * y_pos[v] }
                    else { y_pos[v] };
            }
            let mut file_bary = vec![0.0_f64; file_count];
            for f in (0..file_count).rev() {
                ordered_members[f].sort_by(|&a, &b| {
                    card_cols[a].cmp(&card_cols[b])
                        .then_with(|| bary[a].total_cmp(&bary[b]))
                });
                ordered_children[f].sort_by(|&a, &b| file_bary[a].total_cmp(&file_bary[b]));
                let mut sum = 0.0_f64;
                let mut cnt = 0_usize;
                for &m in &ordered_members[f] { sum += bary[m]; cnt += 1; }
                for &c in &ordered_children[f] { sum += file_bary[c]; cnt += 1; }
                file_bary[f] = if cnt > 0 { sum / cnt as f64 } else { f as f64 };
            }
            ordered_children[file_count].sort_by(|&a, &b| {
                file_bary[a].total_cmp(&file_bary[b])
            });
            Self::assign_y_positions(&ordered_members, &ordered_children, card_cols, &mut y_pos);
        }
        (ordered_members, ordered_children)
    }

    fn assign_y_positions(
        members: &[Vec<usize>], children: &[Vec<usize>], card_cols: &[usize], y_pos: &mut [f64],
    ) {
        let mut cursor = vec![0_usize; card_cols.iter().copied().max().unwrap_or(0) + 1];
        for &root in &children[members.len()] {
            Self::walk_file(root, members, children, card_cols, &mut cursor, y_pos);
        }
    }

    fn walk_file(
        file: usize, members: &[Vec<usize>], children: &[Vec<usize>],
        card_cols: &[usize], cursor: &mut [usize], y_pos: &mut [f64],
    ) {
        for &m in &members[file] {
            let col = card_cols[m];
            y_pos[m] = cursor[col] as f64;
            cursor[col] += 1;
        }
        for &child in &children[file] {
            Self::walk_file(child, members, children, card_cols, cursor, y_pos);
        }
        let max_c = cursor.iter().copied().max().unwrap_or(0);
        for c in cursor.iter_mut() { *c = (*c).max(max_c); }
    }
}
