//! Finds the type parameters that can come back to themselves larger, in
//! a graph of how types flow from one parameter to the next.
//!
//! On the way a type can gain an outer constructor (`f(vec[x])` in an
//! `f[T]`), and lose one: the parameter of `impl[T] Show for Vec[T]` is the
//! `T` in the type that the method was called on. So the graph is a
//! pushdown system, whose stack is the path from the outside of the type
//! to the part that is looked at. Losing a constructor is possible only if
//! it is there, so a cycle that first gains and then loses it is fine.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;

use ferro_sema::ParamId;
use ferro_sema::endless::{ParamEdge, endless_edges};

/// What happens to the type on the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step<S> {
    Same,
    /// It becomes a part of a larger type: its child at `S`. If `grows` is
    /// false, the edge continues one that already counts as growing.
    Wrap {
        by: S,
        grows: bool,
    },
    /// What goes on is its child at `S`, if it has one.
    Unwrap(S),
}

/// A flow between two nodes, which are numbers. `C` is the place in the
/// program where it happens, if it isn't in generated code.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge<S, C> {
    pub from: usize,
    pub to: usize,
    pub step: Step<S>,
    pub call: Option<C>,
}

/// The calls that make some type grow without end, in the order of
/// `edges`: at least one if there is such a type. The same call can be
/// listed twice.
pub(super) fn endless_calls<S, C>(edges: &[Edge<S, C>]) -> Vec<C>
where
    S: Copy + Eq + Hash,
    C: Copy,
{
    let mut all: Vec<Edge<S, C>> = edges
        .iter()
        .filter(|e| !matches!(e.step, Step::Unwrap(_)))
        .copied()
        .collect();
    all.extend(shortcuts(edges));
    let nodes = |e: &Edge<S, C>| ParamEdge {
        from: ParamId(e.from as u32),
        to: ParamId(e.to as u32),
        grows: matches!(e.step, Step::Wrap { grows: true, .. }),
    };
    let graph: Vec<ParamEdge> = all.iter().map(nodes).collect();
    let mut calls = vec![];
    for i in endless_edges(&graph) {
        // Generated code can't do this alone: a type that is endless by
        // itself was refused before. So there is a call further on.
        let call = all[i].call.or_else(|| call_on_path(&all, all[i]));
        calls.extend(call);
    }
    calls
}

/// An edge for each way to wrap a type and unwrap it again, with whatever
/// happens in between.
fn shortcuts<S, C>(edges: &[Edge<S, C>]) -> Vec<Edge<S, C>>
where
    S: Copy + Eq + Hash,
    C: Copy,
{
    let mut same: HashMap<usize, Vec<(usize, Option<C>)>> = HashMap::new();
    let mut wraps_into: HashMap<usize, Vec<(S, usize, Option<C>)>> = HashMap::new();
    let mut unwraps: HashMap<usize, Vec<(S, usize)>> = HashMap::new();
    for e in edges {
        match e.step {
            Step::Same => same.entry(e.from).or_default().push((e.to, e.call)),
            Step::Wrap { by, .. } => {
                let into = wraps_into.entry(e.to).or_default();
                into.push((by, e.from, e.call));
            }
            Step::Unwrap(s) => unwraps.entry(e.from).or_default().push((s, e.to)),
        }
    }
    if unwraps.is_empty() {
        return vec![];
    }
    let mut found: Vec<Edge<S, C>> = vec![];
    let mut known: HashSet<(usize, usize)> = HashSet::new();
    // For each node with a wrap into it, the nodes that the wrapped type
    // reaches, each with the first call on the way, and the same by the
    // node that is reached.
    let mut reached: HashMap<(usize, usize), Option<C>> = HashMap::new();
    let mut reached_by: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut todo: Vec<(usize, usize, Option<C>)> = edges
        .iter()
        .filter(|e| matches!(e.step, Step::Wrap { .. }))
        .map(|e| (e.to, e.to, None))
        .collect();
    while let Some((start, at, call)) = todo.pop() {
        if reached.contains_key(&(start, at)) {
            continue;
        }
        reached.insert((start, at), call);
        reached_by.entry(at).or_default().push(start);
        for &(to, c) in same.get(&at).into_iter().flatten() {
            todo.push((start, to, call.or(c)));
        }
        for &(s, to) in unwraps.get(&at).into_iter().flatten() {
            for &(by, from, c) in &wraps_into[&start] {
                if by != s || !known.insert((from, to)) {
                    continue;
                }
                let call = c.or(call);
                found.push(Edge {
                    from,
                    to,
                    step: Step::Same,
                    call,
                });
                same.entry(from).or_default().push((to, call));
                for &start in reached_by.get(&from).into_iter().flatten() {
                    todo.push((start, to, reached[&(start, from)].or(call)));
                }
            }
        }
    }
    found
}

/// The first call on a shortest way from the end of `edge` back to its
/// start.
fn call_on_path<S, C: Copy>(edges: &[Edge<S, C>], edge: Edge<S, C>) -> Option<C> {
    let mut next: HashMap<usize, Vec<&Edge<S, C>>> = HashMap::new();
    for e in edges {
        next.entry(e.from).or_default().push(e);
    }
    let mut seen = HashSet::from([edge.to]);
    let mut todo = VecDeque::from([(edge.to, None)]);
    while let Some((at, call)) = todo.pop_front() {
        if at == edge.from {
            return call;
        }
        for e in next.get(&at).into_iter().flatten() {
            if seen.insert(e.to) {
                todo.push_back((e.to, call.or(e.call)));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const VEC: char = 'v';
    const BOX: char = 'b';

    fn edge(from: usize, to: usize, step: Step<char>, call: u32) -> Edge<char, u32> {
        Edge {
            from,
            to,
            step,
            call: (call > 0).then_some(call),
        }
    }

    fn wrap(from: usize, to: usize, by: char, call: u32) -> Edge<char, u32> {
        edge(from, to, Step::Wrap { by, grows: true }, call)
    }

    fn unwrap(from: usize, to: usize, s: char) -> Edge<char, u32> {
        edge(from, to, Step::Unwrap(s), 0)
    }

    fn same(from: usize, to: usize, call: u32) -> Edge<char, u32> {
        edge(from, to, Step::Same, call)
    }

    #[test]
    fn what_is_wrapped_and_unwrapped_stays_the_same() {
        // 0 is wrapped, passed on, and unwrapped into 0.
        let mut edges = vec![wrap(0, 1, VEC, 1), same(1, 2, 2), unwrap(2, 0, VEC)];
        assert_eq!(endless_calls(&edges), []);
        // Unwrapping something else isn't possible.
        edges[2] = unwrap(2, 0, BOX);
        assert_eq!(endless_calls(&edges), []);
        // Wrapped twice, unwrapped once. The outer one is taken off, so
        // the inner one is what grows.
        let mut edges = vec![
            wrap(0, 1, VEC, 1),
            wrap(1, 2, BOX, 2),
            unwrap(2, 0, BOX),
            unwrap(2, 0, VEC),
        ];
        assert_eq!(endless_calls(&edges), [1]);
        // Unless there is a way to take off both.
        edges[2] = unwrap(2, 3, BOX);
        edges.push(unwrap(3, 0, VEC));
        assert_eq!(endless_calls(&edges), []);
    }

    #[test]
    fn unwrapping_alone_ends() {
        let edges = [unwrap(0, 0, VEC), same(0, 0, 1), unwrap(0, 0, BOX)];
        assert_eq!(endless_calls(&edges), []);
    }

    #[test]
    fn shortcuts_through_shortcuts() {
        // (0 v (1 b (2 b) 3) v) 4, and 4 wraps itself into 0.
        let edges = [
            wrap(4, 0, VEC, 9),
            unwrap(3, 4, VEC),
            unwrap(2, 3, BOX),
            wrap(1, 2, BOX, 8),
            wrap(0, 1, VEC, 7),
        ];
        assert_eq!(endless_calls(&edges), [9]);
        assert_eq!(endless_calls(&edges[1..]), []);
    }

    #[test]
    fn growth_in_generated_code_is_blamed_on_a_call() {
        let edges = [wrap(0, 1, VEC, 0), same(1, 2, 5), same(2, 0, 6)];
        assert_eq!(endless_calls(&edges), [5]);
    }
}
