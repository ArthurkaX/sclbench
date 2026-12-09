//! Work on threads of std: `jobs` workers take the items in order, the results come back in the
//! order of the items.

use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

pub fn map<T: Send, R: Send>(jobs: usize, items: Vec<T>, work: &(dyn Fn(T) -> R + Sync)) -> Vec<R> {
    let total = items.len();
    let slots: Vec<Mutex<Option<T>>> = items.into_iter().map(|i| Mutex::new(Some(i))).collect();
    let results: Vec<Mutex<Option<R>>> = (0..total).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..jobs.clamp(1, total.max(1)) {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::SeqCst);
                    let Some(slot) = slots.get(at) else { break };
                    let item = slot.lock().ok().and_then(|mut s| s.take());
                    if let (Some(item), Some(out)) = (item, results.get(at)) {
                        let value = work(item);
                        if let Ok(mut out) = out.lock() {
                            *out = Some(value);
                        }
                    }
                }
            });
        }
    });
    results
        .into_iter()
        .filter_map(|r| r.into_inner().ok().flatten())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_keep_the_order_of_the_items_and_every_item_runs_once() {
        let items: Vec<usize> = (0..50).collect();
        let got = map(4, items, &|n| {
            std::thread::sleep(std::time::Duration::from_millis((50 - n as u64) % 3));
            n * 2
        });
        assert_eq!(got, (0..50).map(|n| n * 2).collect::<Vec<_>>());
        assert!(map(3, Vec::<u8>::new(), &|n| n).is_empty());
    }
}
