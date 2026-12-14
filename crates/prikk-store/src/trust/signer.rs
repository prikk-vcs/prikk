//! What `seal` and the other signing commands say of a signer whose key id is not adopted, when `trust maintainer add` for it is not the way on (0.68.0 Series 1d).

use super::MaintainerTrustPolicy;

/// The refusal of a signer whose id is not adopted, when `trust maintainer add` is **not** the way on (0.68.0 Series 1d): the id was retired, or the signer's public key is
/// bound to an id already. `None` for an id that was never adopted with a key that is not adopted anywhere (the advice to adopt it stands).
pub(super) fn bound_elsewhere_sentence(
    policy: &MaintainerTrustPolicy,
    key_id: &str,
    public_key: Option<[u8; 32]>,
) -> Option<String> {
    let adopted_here = || {
        if policy.keys.is_empty() {
            "no maintainer key is adopted here".to_string()
        } else {
            format!(
                "adopted here: {}",
                policy
                    .keys
                    .iter()
                    .map(|key| key.key_id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    };
    let new_key = format!(
        "{}; adopt it (`prikk trust maintainer add --key-id <its id> --public-key <its public key>`), point PRIKK_MAINTAINER_SEED_FILE at its seed, and seal again",
        crate::new_key_route::new_key_makes(crate::new_key_route::NewKeyRole::Maintainer)
    );
    // The signer's key is adopted under another id: it signs as that id.
    if let Some(holder) = public_key.and_then(|public_key| {
        policy
            .keys
            .iter()
            .find(|adopted| adopted.public_key == public_key)
    }) {
        return Some(format!(
            "maintainer signer key id {key_id} is not trusted by policy: this signer's public key is adopted here as {holder}, and a public key is adopted under one key id only. \
             Sign as {holder}: the key-id file or PRIKK_MAINTAINER_KEY_ID that names {key_id} is what gives the other id, so remove it or set it to {holder} ({})",
            adopted_here(),
            holder = holder.key_id,
        ));
    }
    // The id, or the signer's key under another id, was retired: a retired key is not adopted again.
    let retired = policy.retired.iter().find(|gone| {
        gone.key_id == key_id || public_key.is_some_and(|key| gone.public_key == key)
    })?;
    Some(format!(
        "maintainer signer key id {key_id} is not trusted by policy: its key was retired as {} by transition {}, and a retired key is not adopted again, under any id. {new_key} ({})",
        retired.key_id,
        retired.seq,
        adopted_here()
    ))
}
