//! The order in which carried objects of one kind are written: a dependency before what names it.
//!
//! **The order is defined by a scan in passes** and is kept exactly: go through the objects in the order given, placing each one whose
//! carried dependencies are already placed, then go through what is left again, until nothing is left. Up to 0.65.0 that scan was also how
//! it was computed, which on a chain carried in no useful order takes about one pass for every second link. Here each object's pass is
//! derived once from its dependencies' passes, and the objects are sorted by (pass, position) (0.66.0 Series 4a).

use std::collections::BTreeMap;

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

#[cfg(test)]
std::thread_local! {
    pub(super) static OBJECTS_EXAMINED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `objects` is each object's id and the same-kind ids it names; ids not among them are already satisfied. Returns positions into
/// `objects`, in write order.
pub(super) fn positions_in_write_order(objects: &[(ObjectId, &[ObjectId])]) -> Result<Vec<usize>> {
    let position_of: BTreeMap<ObjectId, usize> = objects
        .iter()
        .enumerate()
        .map(|(position, (id, _))| (*id, position))
        .collect();
    let dependencies_of = |position: usize| {
        objects
            .get(position)
            .into_iter()
            .flat_map(|(_, dependencies)| dependencies.iter())
            .filter_map(|id| position_of.get(id).copied())
    };

    // Depth first with an explicit stack: a history is deeper than the call stack.
    let mut pass: Vec<Option<usize>> = vec![None; objects.len()];
    let mut open = vec![false; objects.len()];
    for start in 0..objects.len() {
        let mut stack = vec![start];
        while let Some(&position) = stack.last() {
            #[cfg(test)]
            OBJECTS_EXAMINED.with(|examined| examined.set(examined.get() + 1));
            if pass.get(position).copied().flatten().is_some() {
                stack.pop();
            } else if open.get(position) == Some(&false) {
                if let Some(open) = open.get_mut(position) {
                    *open = true;
                }
                for dependency in dependencies_of(position) {
                    if pass.get(dependency).copied().flatten().is_some() {
                        continue;
                    }
                    // Open and not yet placed means it is on the path down to here.
                    if open.get(dependency) == Some(&true) {
                        return Err(PrikkError::Integrity(
                            "bundle contents: a same-kind object reference forms a cycle among carried objects"
                                .to_string(),
                        ));
                    }
                    stack.push(dependency);
                }
            } else {
                // Every dependency is placed. One that sits later in the scan is only reached by the next pass.
                let own = dependencies_of(position)
                    .filter_map(|dependency| {
                        let placed = pass.get(dependency).copied().flatten()?;
                        Some(placed + usize::from(dependency > position))
                    })
                    .max()
                    .unwrap_or(0);
                if let Some(slot) = pass.get_mut(position) {
                    *slot = Some(own);
                }
                stack.pop();
            }
        }
    }

    let mut order: Vec<usize> = (0..objects.len()).collect();
    order.sort_by_key(|&position| (pass.get(position).copied().flatten(), position));
    Ok(order)
}

#[cfg(test)]
mod tests;
