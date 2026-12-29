#![forbid(unsafe_code)]
#[path = "../src/weighted_graph_prototype.rs"]
mod weighted_graph_prototype;
use vilok::decimal::Decimal;
use weighted_graph_prototype::{Error, Graph, Limits};
fn d(s: &str) -> Decimal {
    Decimal::parse(s).unwrap()
}
fn l() -> Limits {
    Limits {
        nodes: 8,
        arcs: 16,
        work: 4096,
        output: 8,
    }
}
#[test]
fn stable_tie_with_zero_cycle() {
    let g = Graph::new(
        &[10, 20, 30, 40, 50],
        &[
            (10, 30, d("1.25")),
            (10, 20, d("1.25")),
            (20, 30, d("0")),
            (30, 20, d("0")),
            (20, 40, d("2.5")),
            (30, 40, d("2.5")),
        ],
        true,
        l(),
    )
    .unwrap();
    assert_eq!(g.neighbors(10), Ok(vec![30, 20]));
    assert_eq!(g.shortest(10, 40), Ok(Some((d("3.75"), vec![10, 20, 40]))));
    assert_eq!(g.shortest(10, 10), Ok(Some((d("0"), vec![10]))));
    assert_eq!(g.shortest(10, 50), Ok(None));
    assert_eq!(g.reachable(40, 10), Ok(false));
    assert_eq!(g.reachable(10, 40), Ok(true));
    assert_eq!(g.reachable(10, 99), Err(Error::UnknownNode));
}
#[test]
fn rejects_invalid_inputs() {
    assert!(matches!(
        Graph::new(&[1, 1], &[], true, l()),
        Err(Error::DuplicateNode)
    ));
    for (edges, want) in [
        (vec![(1, 3, d("0"))], Error::UnknownNode),
        (vec![(1, 2, d("-1"))], Error::NegativeWeight),
        (vec![(1, 2, d("0")), (2, 1, d("0"))], Error::DuplicateEdge),
    ] {
        assert!(Graph::new(&[1, 2], &edges, false, l()).err() == Some(want))
    }
}
#[test]
fn limits_are_checked() {
    let one = [(1, 2, d("1"))];
    for limits in [
        Limits { nodes: 1, ..l() },
        Limits { arcs: 1, ..l() },
        Limits { work: 0, ..l() },
    ] {
        assert!(matches!(
            Graph::new(&[1, 2], &one, false, limits),
            Err(Error::Limit)
        ))
    }
    let g = Graph::new(&[1, 2], &one, false, Limits { output: 1, ..l() }).unwrap();
    assert_eq!(g.neighbors(2), Ok(vec![1]));
    assert_eq!(g.shortest(2, 1), Err(Error::Limit));
    assert_eq!(g.reachable(2, 1), Ok(true));
}
#[test]
fn checked_route_weight() {
    let big = d("9223372036854775807");
    let g = Graph::new(&[1, 2, 3], &[(1, 2, big), (2, 3, big)], true, l()).unwrap();
    assert!(matches!(g.shortest(1, 3), Err(Error::Overflow)));
}
