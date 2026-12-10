//! Bounded deterministic traversal. Backends enumerate feasible resource
//! reservations for one requirement; dropping a branch releases its resources.
pub(super) struct Search {
    limit: usize,
    pub visited: usize,
    pub truncated: bool,
}
impl Search {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            visited: 0,
            truncated: false,
        }
    }

    pub fn visit<N, S>(
        &mut self,
        nodes: &[N],
        state: S,
        choices: &impl Fn(&N, &S) -> Vec<S>,
        accept: &mut impl FnMut(S) -> bool,
    ) -> bool {
        if self.visited == self.limit {
            self.truncated = true;
            return false;
        }
        self.visited += 1;
        let Some((node, rest)) = nodes.split_first() else {
            return accept(state);
        };
        for next in choices(node, &state) {
            if self.visit(rest, next, choices, accept) {
                return true;
            }
            if self.truncated {
                break;
            }
        }
        false
    }
}
