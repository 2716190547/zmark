pub mod barycenter;
pub mod cross_count;
pub(crate) mod init_order;
pub(crate) mod resolve_conflicts;
pub(crate) mod sort_subgraph;

use rusty_mermaid_graph::{Graph, NodeId};

use crate::labels::{EdgeLabel, NodeLabel};
use crate::order::resolve_conflicts::ConstraintGraph;
use crate::util;

/// Assign node orders to minimize edge crossings.
///
/// Uses iterative barycenter heuristic: alternating up/down sweeps,
/// sorting each layer by the weighted average position of adjacent-layer
/// neighbors. Keeps the best ordering found.
///
/// For compound graphs, a constraint graph (CG) persists across ranks within
/// each sweep. After sorting each rank, `add_subgraph_constraints` records
/// which compound siblings appeared left-of-right, so subsequent ranks
/// respect the same relative order — preventing subgraph bounding boxes
/// from overlapping.
pub fn order(graph: &mut Graph<NodeLabel, EdgeLabel>) {
    let max = util::max_rank(graph);
    if max <= 0 {
        let _ = init_order::init_order(graph);
        return;
    }

    // Try both forward and reversed initial DFS orderings so symmetric
    // multi-subgraph graphs do not get trapped in a mirrored local minimum.
    let (mut best_cc, mut best_span, mut best_orders) = run_sweeps(graph, max, false);
    if graph.node_count() <= 160 {
        let (rev_cc, rev_span, rev_orders) = run_sweeps(graph, max, true);
        if is_better_score(rev_cc, rev_span, best_cc, best_span) {
            best_cc = rev_cc;
            best_span = rev_span;
            best_orders = rev_orders;
        }
    }

    apply_orders(graph, &best_orders);

    // Refine peer compound (subgraph) ordering by testing adjacent sibling swaps.
    refine_sibling_subgraphs(graph, &mut best_cc, &mut best_span);
}

fn is_better_score(cc: f64, span: f64, best_cc: f64, best_span: f64) -> bool {
    if cc + 1e-6 < best_cc {
        true
    } else if (cc - best_cc).abs() <= 1e-6 {
        span + 1e-6 < best_span
    } else {
        false
    }
}

fn apply_orders(graph: &mut Graph<NodeLabel, EdgeLabel>, orders: &[(NodeId, usize)]) {
    for &(nid, order) in orders {
        if let Some(node) = graph.node_mut(nid) {
            node.order = order;
        }
    }
}

fn snapshot_orders(graph: &Graph<NodeLabel, EdgeLabel>) -> Vec<(NodeId, usize)> {
    graph
        .node_ids()
        .filter_map(|nid| Some((nid, graph.node(nid)?.order)))
        .collect()
}

fn total_order_span(graph: &Graph<NodeLabel, EdgeLabel>) -> f64 {
    let mut span = 0.0;
    for eid in graph.edge_ids() {
        let Some((src, dst)) = graph.edge_endpoints(eid) else {
            continue;
        };
        let (Some(sn), Some(dn)) = (graph.node(src), graph.node(dst)) else {
            continue;
        };
        let weight = graph.edge(eid).map_or(1.0, |l| l.weight);
        span += ((sn.order as f64) - (dn.order as f64)).abs() * weight;
    }
    span
}

fn run_sweeps(
    graph: &mut Graph<NodeLabel, EdgeLabel>,
    max: i32,
    reverse_init: bool,
) -> (f64, f64, Vec<(NodeId, usize)>) {
    let _layering = init_order::init_order_dir(graph, reverse_init);

    let mut best_cc = f64::INFINITY;
    let mut best_span = f64::INFINITY;
    let mut best_orders: Vec<(NodeId, usize)> = Vec::new();

    // Match JS dagre loop: `for (let i=0, lastBest=0; lastBest<4; ++i, ++lastBest)`
    // lastBest is always incremented by the loop, only reset to 0 on strict improvement.
    const MAX_SWEEPS_WITHOUT_IMPROVEMENT: u32 = 4;
    let mut last_best = 0u32;
    let mut i = 0u32;
    while last_best < MAX_SWEEPS_WITHOUT_IMPROVEMENT {
        // Match JS dagre: i%2==1 → down sweep, i%2==0 → up sweep
        let use_down = i % 2 == 1;
        let bias_right = i % 4 >= 2;

        // One constraint graph per sweep, persisted across all ranks.
        let mut cg = ConstraintGraph::new();

        if use_down {
            for rank in 1..=max {
                sweep_layer(graph, rank, bias_right, true, &mut cg);
            }
        } else {
            for rank in (0..max).rev() {
                sweep_layer(graph, rank, bias_right, false, &mut cg);
            }
        }

        let layering = util::build_layer_matrix(graph);
        let cc = cross_count::cross_count(graph, &layering);
        let span = total_order_span(graph);

        if cc + 1e-6 < best_cc {
            last_best = 0;
            best_cc = cc;
            best_span = span;
            best_orders = snapshot_orders(graph);
        } else if (cc - best_cc).abs() <= 1e-6 && span <= best_span + 1e-6 {
            best_span = span;
            best_orders = snapshot_orders(graph);
        }

        i += 1;
        last_best += 1;
    }

    (best_cc, best_span, best_orders)
}

/// Returns the ancestor of `nid` that is a direct child of `parent` (or top-level if `parent` is None).
fn child_under_parent(
    graph: &Graph<NodeLabel, EdgeLabel>,
    mut nid: NodeId,
    target_parent: Option<NodeId>,
) -> Option<NodeId> {
    loop {
        let p = graph.parent(nid);
        if p == target_parent {
            return Some(nid);
        }
        nid = p?;
    }
}

/// Attempts adjacent swaps of peer compound nodes (subgraphs) when doing so
/// reduces edge crossings or (at equal crossings) shortens edge spans.
fn refine_sibling_subgraphs(
    graph: &mut Graph<NodeLabel, EdgeLabel>,
    best_cc: &mut f64,
    best_span: &mut f64,
) {
    let compounds: Vec<NodeId> = graph
        .node_ids()
        .filter(|&nid| graph.children(nid).next().is_some())
        .collect();
    if compounds.len() < 2 {
        return;
    }

    // Group compounds by parent.
    let mut by_parent: std::collections::BTreeMap<Option<NodeId>, Vec<NodeId>> =
        std::collections::BTreeMap::new();
    for &c in &compounds {
        by_parent.entry(graph.parent(c)).or_default().push(c);
    }

    for _pass in 0..2 {
        let mut improved = false;
        for (&parent_id, peers) in &by_parent {
            if peers.len() < 2 {
                continue;
            }
            for i in 0..peers.len() {
                for j in (i + 1)..peers.len() {
                    let a = peers[i];
                    let b = peers[j];
                    let saved = snapshot_orders(graph);
                    let mut layering = util::build_layer_matrix(graph);
                    let mut swapped_any = false;
                    let mut valid = true;

                    for layer in &mut layering {
                        let mut a_range: Option<(usize, usize)> = None;
                        let mut b_range: Option<(usize, usize)> = None;
                        for (idx, &nid) in layer.iter().enumerate() {
                            match child_under_parent(graph, nid, parent_id) {
                                Some(anc) if anc == a => {
                                    a_range = Some(match a_range {
                                        None => (idx, idx + 1),
                                        Some((s, e)) if e == idx => (s, idx + 1),
                                        _ => {
                                            valid = false;
                                            break;
                                        }
                                    });
                                }
                                Some(anc) if anc == b => {
                                    b_range = Some(match b_range {
                                        None => (idx, idx + 1),
                                        Some((s, e)) if e == idx => (s, idx + 1),
                                        _ => {
                                            valid = false;
                                            break;
                                        }
                                    });
                                }
                                _ => {}
                            }
                        }
                        if !valid {
                            break;
                        }
                        if let (Some((as0, ae0)), Some((bs0, be0))) = (a_range, b_range) {
                            // Only swap when blocks are directly adjacent so no sibling is crossed.
                            let (first, second) = if ae0 == bs0 {
                                ((as0, ae0), (bs0, be0))
                            } else if be0 == as0 {
                                ((bs0, be0), (as0, ae0))
                            } else {
                                valid = false;
                                break;
                            };
                            let mut reordered = Vec::with_capacity(second.1 - first.0);
                            reordered.extend_from_slice(&layer[second.0..second.1]);
                            reordered.extend_from_slice(&layer[first.0..first.1]);
                            layer[first.0..second.1].copy_from_slice(&reordered);
                            swapped_any = true;
                        }
                    }

                    if !valid || !swapped_any {
                        continue;
                    }

                    for layer in &layering {
                        for (ord, &nid) in layer.iter().enumerate() {
                            if let Some(n) = graph.node_mut(nid) {
                                n.order = ord;
                            }
                        }
                    }

                    let cc = cross_count::cross_count(graph, &layering);
                    let span = total_order_span(graph);
                    if is_better_score(cc, span, *best_cc, *best_span) {
                        *best_cc = cc;
                        *best_span = span;
                        improved = true;
                    } else {
                        apply_orders(graph, &saved);
                    }
                }
            }
        }
        if !improved {
            break;
        }
    }
}

/// Sort one layer using barycenters from the adjacent layer.
///
/// Mirrors JS dagre's `buildLayerGraph` + `sweepLayerGraphs`: always creates
/// a synthetic root node, parents all top-level entities at this rank to it,
/// then sorts via `sort_subgraph`. This ensures uniform constraint generation
/// across all ranks regardless of compound hierarchy shape.
fn sweep_layer(
    graph: &mut Graph<NodeLabel, EdgeLabel>,
    rank: i32,
    bias_right: bool,
    use_in_edges: bool,
    cg: &mut ConstraintGraph,
) {
    // Collect nodes that participate in this rank:
    // - leaf nodes where rank == this rank
    // - compound nodes spanning this rank (minRank <= rank <= maxRank)
    let layer_nodes: Vec<NodeId> = graph
        .node_ids()
        .filter(|&nid| {
            graph.node(nid).is_some_and(|n| {
                n.rank == rank
                    || (n.min_rank.is_some_and(|min| min <= rank)
                        && n.max_rank.is_some_and(|max| max >= rank))
            })
        })
        .collect();

    if layer_nodes.is_empty() {
        return;
    }

    // Create synthetic root (matching JS dagre's buildLayerGraph)
    let synth_root = graph.add_node(NodeLabel::new(0.0, 0.0));

    // Collect all unique top-level ancestors BEFORE reparenting any,
    // to avoid top_ancestor traversing into the synthetic root.
    let mut reparented: Vec<NodeId> = Vec::new();
    for &nid in &layer_nodes {
        let top = top_ancestor(graph, nid);
        if !reparented.contains(&top) {
            reparented.push(top);
        }
    }
    for &top in &reparented {
        graph.set_parent(top, synth_root);
    }

    let result =
        sort_subgraph::sort_subgraph(graph, synth_root, cg, bias_right, use_in_edges, rank);
    for (i, &nid) in result.vs.iter().enumerate() {
        let Some(node) = graph.node_mut(nid) else {
            continue;
        };
        node.order = i;
    }
    add_subgraph_constraints(graph, cg, &result.vs);

    // Clean up: unparent and remove synthetic root
    for &top in &reparented {
        graph.remove_parent(top);
    }
    graph.remove_node(synth_root);
}

/// Walk up the compound hierarchy to find the top-level ancestor.
fn top_ancestor(graph: &Graph<NodeLabel, EdgeLabel>, mut nid: NodeId) -> NodeId {
    while let Some(parent) = graph.parent(nid) {
        nid = parent;
    }
    nid
}

/// Add constraints between peer compound nodes to prevent subgraph interleaving.
///
/// Port of dagre's `addSubgraphConstraints`. For each node in the ordered
/// sequence, walks up the compound hierarchy. When it encounters a compound
/// sibling that differs from the previously seen sibling at the same level,
/// it adds a constraint edge (prev → current) to the CG. This forces
/// consistent left-to-right ordering of peer subgraphs across all ranks
/// within a sweep.
fn add_subgraph_constraints(
    graph: &Graph<NodeLabel, EdgeLabel>,
    cg: &mut ConstraintGraph,
    vs: &[NodeId],
) {
    use std::collections::BTreeMap;

    let mut prev: BTreeMap<NodeId, NodeId> = BTreeMap::new(); // parent → last child seen
    let mut root_prev: Option<NodeId> = None; // last top-level child seen

    for &v in vs {
        let mut child = match graph.parent(v) {
            Some(p) => p,
            None => continue, // unparented nodes don't generate constraints
        };

        loop {
            let parent = graph.parent(child);

            let prev_child = if let Some(parent_id) = parent {
                let pc = prev.get(&parent_id).copied();
                prev.insert(parent_id, child);
                pc
            } else {
                let pc = root_prev;
                root_prev = Some(child);
                pc
            };

            if let Some(pc) = prev_child
                && pc != child
            {
                cg.add_edge(pc, child);
                break; // stop after first constraint per node (matches JS `return`)
            }

            match parent {
                Some(p) => child = p,
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_chain_no_crossings() {
        let mut g = Graph::new();
        let a = g.add_node(NodeLabel::new(10.0, 10.0));
        let b = g.add_node(NodeLabel::new(10.0, 10.0));
        let c = g.add_node(NodeLabel::new(10.0, 10.0));
        g.add_edge(a, b, EdgeLabel::default());
        g.add_edge(b, c, EdgeLabel::default());
        g.node_mut(a).unwrap().rank = 0;
        g.node_mut(b).unwrap().rank = 1;
        g.node_mut(c).unwrap().rank = 2;

        order(&mut g);

        let layering = util::build_layer_matrix(&g);
        let cc = cross_count::cross_count(&g, &layering);
        assert_eq!(cc, 0.0);
    }

    #[test]
    fn reduces_crossings() {
        // Create a graph where initial ordering has crossings
        let mut g = Graph::new();
        let a = g.add_node(NodeLabel::new(10.0, 10.0));
        let b = g.add_node(NodeLabel::new(10.0, 10.0));
        let c = g.add_node(NodeLabel::new(10.0, 10.0));
        let d = g.add_node(NodeLabel::new(10.0, 10.0));
        // a->d, b->c creates a crossing if a,b are ordered before c,d
        g.add_edge(a, d, EdgeLabel::default());
        g.add_edge(b, c, EdgeLabel::default());
        g.node_mut(a).unwrap().rank = 0;
        g.node_mut(b).unwrap().rank = 0;
        g.node_mut(c).unwrap().rank = 1;
        g.node_mut(d).unwrap().rank = 1;
        // Force bad initial order
        g.node_mut(a).unwrap().order = 0;
        g.node_mut(b).unwrap().order = 1;
        g.node_mut(c).unwrap().order = 0;
        g.node_mut(d).unwrap().order = 1;

        // Verify initial crossing
        let initial_layering = util::build_layer_matrix(&g);
        let initial_cc = cross_count::cross_count(&g, &initial_layering);
        assert_eq!(initial_cc, 1.0);

        order(&mut g);

        let layering = util::build_layer_matrix(&g);
        let cc = cross_count::cross_count(&g, &layering);
        assert_eq!(cc, 0.0);
    }

    #[test]
    fn all_nodes_get_order() {
        let mut g = Graph::new();
        let a = g.add_node(NodeLabel::new(10.0, 10.0));
        let b = g.add_node(NodeLabel::new(10.0, 10.0));
        let c = g.add_node(NodeLabel::new(10.0, 10.0));
        g.add_edge(a, b, EdgeLabel::default());
        g.add_edge(a, c, EdgeLabel::default());
        g.node_mut(a).unwrap().rank = 0;
        g.node_mut(b).unwrap().rank = 1;
        g.node_mut(c).unwrap().rank = 1;

        order(&mut g);

        // b and c should have different orders
        assert_ne!(g.node(b).unwrap().order, g.node(c).unwrap().order);
    }

    #[test]
    fn single_node_no_panic() {
        let mut g = Graph::new();
        let a = g.add_node(NodeLabel::new(10.0, 10.0));
        g.node_mut(a).unwrap().rank = 0;

        order(&mut g);
        assert_eq!(g.node(a).unwrap().order, 0);
    }
}
