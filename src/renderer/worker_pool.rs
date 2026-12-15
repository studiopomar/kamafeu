//! Reusable Rayon pool for repeated preview and export jobs.
//!
//! Pool creation is relatively expensive on short previews. Keep only the
//! active pool for the current configured thread width so changing the thread
//! preference releases old pools once in-flight jobs finish.

#[cfg(not(target_arch = "wasm32"))]
struct ActivePoolCache(std::sync::Mutex<Option<(usize, std::sync::Arc<rayon::ThreadPool>)>>);

#[cfg(not(target_arch = "wasm32"))]
impl ActivePoolCache {
    fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }

    fn get(
        &self,
        threads: usize,
    ) -> Result<std::sync::Arc<rayon::ThreadPool>, rayon::ThreadPoolBuildError> {
        use std::sync::Arc;

        let threads = threads.max(1);
        let mut active = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if let Some((cached_threads, pool)) = active.as_ref() {
            if *cached_threads == threads {
                return Ok(Arc::clone(pool));
            }
        }

        let pool = Arc::new(
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .thread_name(|index| format!("kamafeu-render-{index}"))
                .build()?,
        );
        *active = Some((threads, Arc::clone(&pool)));
        Ok(pool)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn get(
    threads: usize,
) -> Result<std::sync::Arc<rayon::ThreadPool>, rayon::ThreadPoolBuildError> {
    use std::sync::{Arc, OnceLock};

    static ACTIVE_POOL: OnceLock<ActivePoolCache> = OnceLock::new();
    let threads = threads.max(1);

    // Benchmark-only control for comparing the previous per-render pool
    // lifecycle against the reusable pool without changing render settings.
    if std::env::var_os("KAMAFEU_BENCH_DISABLE_POOL_REUSE").is_some() {
        return rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|index| format!("kamafeu-render-{index}"))
            .build()
            .map(Arc::new);
    }

    ACTIVE_POOL.get_or_init(ActivePoolCache::new).get(threads)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::ActivePoolCache;
    use std::sync::Arc;

    #[test]
    fn reuses_active_pool_and_releases_previous_pool_on_resize() {
        let cache = ActivePoolCache::new();
        let pool_a = cache.get(2).expect("build 2-thread pool");
        let pool_a_again = cache.get(2).expect("reuse 2-thread pool");
        assert!(Arc::ptr_eq(&pool_a, &pool_a_again));
        assert_eq!(pool_a.current_num_threads(), 2);

        let weak_a = Arc::downgrade(&pool_a);
        drop(pool_a);
        drop(pool_a_again);
        assert!(
            weak_a.upgrade().is_some(),
            "cache should retain active pool while thread count is unchanged"
        );

        let pool_b = cache.get(3).expect("build 3-thread pool");
        assert_eq!(pool_b.current_num_threads(), 3);
        assert!(
            weak_a.upgrade().is_none(),
            "previous pool should be released once replaced and no jobs hold it"
        );
    }
}
