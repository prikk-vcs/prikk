#![allow(clippy::indexing_slicing, clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeSet;

use super::*;

fn id(n: u32) -> ObjectId {
    let mut bytes = [0xEE; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    ObjectId::from_bytes(bytes)
}

/// The definition, run as written: the scan in passes that 0.65.0 computed the order with.
fn by_scanning(objects: &[(ObjectId, &[ObjectId])]) -> Option<Vec<usize>> {
    let present: BTreeSet<ObjectId> = objects.iter().map(|(id, _)| *id).collect();
    let mut pending: Vec<usize> = (0..objects.len()).collect();
    let mut written = BTreeSet::new();
    let mut ordered = Vec::new();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|&position| {
            let (id, dependencies) = objects[position];
            let ready = dependencies
                .iter()
                .all(|dependency| !present.contains(dependency) || written.contains(dependency));
            if ready {
                written.insert(id);
                ordered.push(position);
            }
            !ready
        });
        if pending.len() == before {
            return None;
        }
    }
    Some(ordered)
}

/// 500 generated graphs -- merges, several roots, names of objects not carried, carried in a shuffled order -- are ordered exactly as the
/// scan orders them. The generator is a fixed sequence, so a failure repeats.
#[test]
fn the_order_is_the_scans_order() {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move |bound: u32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        u32::try_from(state % u64::from(bound)).unwrap()
    };
    for round in 0..500 {
        let size = 1 + next(40);
        let mut graph: Vec<(ObjectId, Vec<ObjectId>)> = (0..size)
            .map(|n| {
                let named = (0..next(3))
                    .map(|_| {
                        if n == 0 || next(10) == 0 {
                            id(10_000 + next(5))
                        } else {
                            id(next(n))
                        }
                    })
                    .collect();
                (id(n), named)
            })
            .collect();
        for last in (1..graph.len()).rev() {
            let other = next(u32::try_from(last + 1).unwrap()) as usize;
            graph.swap(last, other);
        }
        let objects: Vec<(ObjectId, &[ObjectId])> = graph
            .iter()
            .map(|(id, named)| (*id, named.as_slice()))
            .collect();
        assert_eq!(
            Some(positions_in_write_order(&objects).unwrap()),
            by_scanning(&objects),
            "round {round}"
        );
    }
}

/// A chain carried child first: each object is examined at most three times, however long the chain.
///
/// **Red control:** compute the order by the scan, counting each object it looks at.
#[test]
fn a_chain_carried_backwards_is_not_scanned_once_a_link() {
    const LINKS: u32 = 10_000;
    let parents: Vec<Vec<ObjectId>> = (0..LINKS)
        .map(|n| if n == 0 { Vec::new() } else { vec![id(n - 1)] })
        .collect();
    let objects: Vec<(ObjectId, &[ObjectId])> = (0..LINKS)
        .rev()
        .map(|n| (id(n), parents[n as usize].as_slice()))
        .collect();
    let before = OBJECTS_EXAMINED.with(std::cell::Cell::get);
    let order = positions_in_write_order(&objects).unwrap();
    assert_eq!(order, (0..LINKS as usize).rev().collect::<Vec<_>>());
    assert!(OBJECTS_EXAMINED.with(std::cell::Cell::get) - before <= 3 * LINKS as usize);
}

#[test]
fn a_cycle_is_refused() {
    for graph in [
        vec![(id(1), vec![id(1)])],
        vec![
            (id(1), vec![id(2)]),
            (id(2), vec![id(3)]),
            (id(3), vec![id(1)]),
        ],
    ] {
        let objects: Vec<(ObjectId, &[ObjectId])> = graph
            .iter()
            .map(|(id, named)| (*id, named.as_slice()))
            .collect();
        assert_eq!(by_scanning(&objects), None);
        let refusal = positions_in_write_order(&objects).unwrap_err().to_string();
        assert!(refusal.contains("forms a cycle"), "{refusal}");
    }
}
