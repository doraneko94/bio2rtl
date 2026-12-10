//! Four-phase transport at digital clock observations. A poll consumes the older
//! of two synchronized samples. A pin publication can occur at any later tick.
//! The proven instruction segments determine data and OE on those transitions.
use super::{Result, json};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Default, Ord, PartialOrd, Eq, PartialEq)]
struct Sample {
    request: bool,
    // True implies that the entire sampled payload is still the current host
    // word. Invalidate even when the host writes an equal value.
    current_word: bool,
}
#[derive(Clone, Copy, Default, Ord, PartialOrd, Eq, PartialEq)]
struct State {
    request: bool,
    sync: [Sample; 2],
    logical_ack: bool,
    pad_ack: bool,
    // Independent scoreboard: set by a host edge, cleared by a device action.
    owed: bool,
}
#[derive(Clone, Copy)]
struct Edge {
    next: State,
    poll: bool,
    publish: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum Endpoint {
    SynchronizedBio,
    MappedEvent,
}

// Every host decision uses only its own REQ, the attached device's settled
// ACK and an external choice. There is no input from the other execution.
fn host_allows(req: bool, ack: bool, new_req: bool, new_word: bool) -> bool {
    (new_req == req || req == ack) && (!new_word || (!req && !ack))
}

fn successors(s: State, device: Endpoint) -> Result<Vec<Edge>> {
    let mut edges = Vec::new();
    for request in [false, true] {
        let host_edge = request != s.request;
        for change_word in [false, true] {
            if !host_allows(s.request, s.pad_ack, request, change_word) {
                continue;
            }
            let mut old = s.sync;
            if change_word {
                for sample in &mut old {
                    sample.current_word = false;
                }
            }
            for poll in [false, true] {
                for publish in [false, true] {
                    // Mapped netlist SAT checks ACK after the REQ edge and settled
                    // combinational gates. It has no polling or publish clock.
                    if device == Endpoint::MappedEvent && !(poll && publish) {
                        continue;
                    }
                    let mut owed = s.owed;
                    if host_edge {
                        if owed {
                            return Err("host can outrun an unconsumed edge".into());
                        }
                        owed = true;
                    }
                    let sample = match device {
                        Endpoint::SynchronizedBio => old[1],
                        Endpoint::MappedEvent => Sample {
                            request,
                            current_word: true,
                        },
                    };
                    let ack = if poll { sample.request } else { s.logical_ack };
                    if ack != s.logical_ack {
                        if !owed || request != ack || (ack && !sample.current_word) {
                            return Err("duplicate, reordered or stale transaction".into());
                        }
                        owed = false;
                    }
                    let pad = match device {
                        Endpoint::MappedEvent => ack,
                        Endpoint::SynchronizedBio if publish => s.logical_ack,
                        Endpoint::SynchronizedBio => s.pad_ack,
                    };
                    if pad != s.pad_ack && (pad != request || owed) {
                        return Err("pad publication out of order".into());
                    }
                    edges.push(Edge {
                        next: State {
                            request,
                            sync: [
                                Sample {
                                    request,
                                    current_word: true,
                                },
                                old[0],
                            ],
                            logical_ack: ack,
                            pad_ack: pad,
                            owed,
                        },
                        poll,
                        publish,
                    });
                }
            }
        }
    }
    Ok(edges)
}

fn close(device: Endpoint) -> Result<Value> {
    // At initialization REQ and both delayed copies are Low. The initial
    // payload and both payload histories may be unrelated.
    let start = State::default();
    let mut graph = BTreeMap::new();
    let mut queue = VecDeque::from([start]);
    while let Some(s) = queue.pop_front() {
        if graph.contains_key(&s) {
            continue;
        }
        let edges = successors(s, device)?;
        queue.extend(edges.iter().map(|e| e.next));
        graph.insert(s, edges);
    }
    // A fair infinite wait is possible in a finite graph iff a reachable
    // pending state lies on a cycle containing both a poll and a publication.
    for &s in graph.keys().filter(|s| s.pad_ack != s.request) {
        let mut visited = BTreeSet::new();
        let mut paths = VecDeque::from([(s, false, false)]);
        while let Some((at, read, write)) = paths.pop_front() {
            if !visited.insert((at, read, write)) {
                continue;
            }
            for e in &graph[&at] {
                if e.next.request != s.request || e.next.pad_ack == s.request {
                    continue;
                }
                let flags = (read || e.poll, write || e.publish);
                if e.next == s && flags == (true, true) {
                    return Err("unanswered request or release with fair scheduling".into());
                }
                paths.push_back((e.next, flags.0, flags.1));
            }
        }
    }
    // Reachability, separate from safety: two full consecutive request and
    // release handshakes and an arbitrarily repeatable idle are admitted.
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::from([(start, 0u8)]);
    let mut can_repeat = false;
    while let Some((s, completions)) = queue.pop_front() {
        if !seen.insert((s, completions)) {
            continue;
        }
        for e in &graph[&s] {
            if completions == 2 && !s.pad_ack && !s.request && e.next == s {
                can_repeat = true;
            }
            let count = completions + u8::from(s.pad_ack && !e.next.pad_ack);
            queue.push_back((e.next, count.min(2)));
        }
    }
    let held_high = graph.iter().any(|(s, edges)| {
        s.request
            && s.pad_ack
            && !s.owed
            && edges.iter().any(|e| e.next == *s && e.poll && e.publish)
    });
    if !held_high {
        return Err("no indefinitely held acknowledged request".into());
    }
    if !can_repeat {
        return Err("two completed handshakes with repeatable idle are unreachable".into());
    }
    Ok(
        json!({"status":"PASS","reachable_control_states":graph.len(),
        "choices_checked":graph.values().map(Vec::len).sum::<usize>(),
        "two_complete_transactions_and_repeatable_idle":true,"repeatable_acknowledged_high":true,
        "scope":"From initialized Low REQ, sync stages and ACK. Arbitrary-length four-phase transport; each external edge consumed once and in order, word identity at acceptance, no unsolicited pad publication. Payload identity is invalidated on any allowed host change, independently of its width or value. Host may delay forever. Given advancing sample clock and recurrent polls and pad publication opportunities, each held request or release is eventually acknowledged. No wall-time bound."}),
    )
}

pub(super) fn prove() -> Result<Value> {
    let mut bio = close(Endpoint::SynchronizedBio)?;
    bio["local_ack_mapped_endpoint"] = close(Endpoint::MappedEvent)?;
    bio["comparison"] = json!(
        "Each endpoint separately refines the same request/response stream. Pair the nth host command and compare its nth sampled response. Host choices use only prior local pad observations and may stutter independently; absolute REQ and ACK timestamps can differ. No internal or future BIO value is a host input."
    );
    Ok(bio)
}

#[test]
fn host_waits_for_its_own_pins_and_supports_indefinite_waits() {
    for req in [false, true] {
        assert!(!host_allows(req, !req, !req, false));
        assert!(host_allows(req, !req, req, false));
        assert!(host_allows(req, req, !req, false));
    }
    assert!(!host_allows(true, true, true, true));
    assert!(prove().is_ok());
}
