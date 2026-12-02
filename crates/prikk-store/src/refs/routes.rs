//! The way out a refusal over an unresolvable current-branch pointer names (0.63.0 Series 3 D2.3).

use super::RefStore;
use crate::foundation::layout::RepositoryLayout;

/// With nothing published, `branch create` cannot make the unborn default, so only the switch is named. This reader sits below the switch, so it asks the one
/// question it can (is any ref published?); `doctor` and `verify` ask the whole one (also: nothing queued, no switch marker pending) and print their sentence
/// beside this refusal.
pub(super) fn unresolved_pointer_routes(layout: &RepositoryLayout) -> &'static str {
    let nothing_published = RefStore::new(layout.clone())
        .list_ref_pointers()
        .is_ok_and(|pointers| pointers.is_empty());
    if nothing_published {
        "run `prikk branch switch heads/main`"
    } else {
        "run `prikk branch switch heads/<name>` to a branch that exists and is open, or `prikk branch create` it"
    }
}
