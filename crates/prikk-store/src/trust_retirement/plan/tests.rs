#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::*;

/// 0.66.0 Series 4b: refs sharing a history read each object once between them, and each still gets its own answer.
///
/// **Red control:** give each ref its own `meets` map.
#[test]
fn refs_sharing_a_history_read_each_object_once() {
    let id = |n: u8| ObjectId::from_bytes([n; 32]);
    // 1 <- 2 <- 3 <- 4, with 2 the departed one; 5 is on top of 4, 6 forks from 1.
    let named = |n: ObjectId| match n.as_bytes()[0] {
        1 => Vec::new(),
        6 => vec![id(1)],
        other => vec![id(other - 1)],
    };
    let mut meets = HashMap::new();
    let mut reads = Vec::new();
    let mut ask = |start: u8| {
        walk_meeting(id(start), &mut meets, |at| {
            reads.push(at.as_bytes()[0]);
            Ok((at == id(2), named(at)))
        })
        .unwrap()
    };
    assert!(ask(4));
    assert!(
        ask(5),
        "the shared history is not read again, and still counts"
    );
    assert!(ask(3));
    assert!(!ask(6), "a fork below the departed object does not hold it");
    assert!(!ask(1));
    assert_eq!(reads, [4, 3, 2, 1, 5, 6]);
}
