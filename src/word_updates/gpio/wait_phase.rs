//! Release-to-release reachability of the registered local-RAM handshake,
//! conditional on a stationary valid internal fetch and one core edge per release.
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn component(mut dead: bool, odd: bool) -> Value {
    let mut seen = BTreeSet::new();
    let mut releases = 1;
    loop {
        if !dead {
            return json!({"status":"HANDSHAKE","release":releases});
        }
        if !seen.insert(dead) {
            return json!({"status":"CLOSED_CYCLE","dead_on_every_release":true});
        }
        dead ^= odd;
        releases += 1;
    }
}
pub(super) fn analysis() -> Value {
    let parity = [false, true].map(|odd| {
        json!({"quantum_parity":if odd{"odd"}else{"even"},
        "dead_at_first_release":component(true,odd),"ready_at_first_release":component(false,odd)})
    });
    json!({"scope":"REGISTER_RAM, valid local fetch, valid_d=1, one enabled core edge per integer Quantum, no reset, DMA or other stalls. The observation starts immediately before a release edge.",
        "transition":"ready = valid_d && !dead && valid; dead_next = valid_d && ready on every ACLK. At a persistent local request dead alternates, even between core edges.",
        "release_graph":parity,"retired_gpio_read_reachability":"UNKNOWN","maximum_releases_to_next_read":null,
        "qualification":"A ready pulse completes this memory handshake. Retirement, reaching the held fetch, and progression to the next read require a separate core proof."})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_release_with_dead_set_cannot_complete_a_local_fetch() {
        assert_eq!(component(true, false)["status"], "CLOSED_CYCLE");
        assert_eq!(component(true, true)["release"], 2);
        assert_eq!(component(false, false)["release"], 1);
    }
}
