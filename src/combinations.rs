//! Visit increasing index tuples in lexical order, with an optional early result.
pub(crate) fn combinations<T>(
    count: usize,
    size: usize,
    mut visit: impl FnMut(&[usize]) -> Option<T>,
) -> Option<T> {
    if size > count {
        return None;
    }
    let mut indexes = (0..size).collect::<Vec<_>>();
    loop {
        if let Some(v) = visit(&indexes) {
            return Some(v);
        }
        let pos = (0..size).rev().find(|&p| indexes[p] < count - size + p)?;
        indexes[pos] += 1;
        for i in pos + 1..size {
            indexes[i] = indexes[i - 1] + 1;
        }
    }
}
