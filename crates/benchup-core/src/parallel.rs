//! Spread independent work over the processor cores.

/// Applies `work` to every item, on several cores where there are threads. Results keep the order of the items.
pub fn map_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Leave some cores to the rest of the computer.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)).min(12);
        if threads > 1 && items.len() > 1 {
            let next = std::sync::atomic::AtomicUsize::new(0);
            let worker = || {
                let mut done = Vec::new();
                while let Some((i, item)) = {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    items.get(i).map(|item| (i, item))
                } {
                    done.push((i, work(item)));
                }
                done
            };
            let mut all: Vec<(usize, R)> = std::thread::scope(|scope| {
                let handles: Vec<_> = (0..threads.min(items.len())).map(|_| scope.spawn(worker)).collect();
                handles.into_iter().flat_map(|h| h.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
            });
            all.sort_by_key(|(i, _)| *i);
            return all.into_iter().map(|(_, result)| result).collect();
        }
    }
    items.iter().map(work).collect()
}
