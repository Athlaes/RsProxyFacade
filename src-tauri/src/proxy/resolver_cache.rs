use std::collections::VecDeque;

use super::target_resolver::ResolvedDestination;

const MAX_ENTRIES: usize = 1024;

#[derive(Default)]
pub struct ResolverCache {
    resolutions: VecDeque<(String, Vec<ResolvedDestination>)>,
}

impl ResolverCache {
    pub fn get(&self, url: &str) -> Option<&[ResolvedDestination]> {
        self.resolutions
            .iter()
            .find(|(key, _)| key == url)
            .map(|(_, routes)| routes.as_slice())
    }

    pub fn store(&mut self, url: String, routes: &[ResolvedDestination]) {
        // Another request may have populated the cache during PAC evaluation.
        if routes.is_empty() || self.get(&url).is_some() {
            return;
        }
        if self.resolutions.len() == MAX_ENTRIES {
            self.resolutions.pop_front();
        }
        self.resolutions.push_back((url, routes.to_vec()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_nonempty_result_evicts_the_oldest_entry() {
        let mut cache = ResolverCache::default();
        for key in 0..MAX_ENTRIES {
            cache.store(key.to_string(), &[ResolvedDestination::Direct]);
        }
        cache.store("empty".into(), &[]);
        cache.store("0".into(), &[ResolvedDestination::Direct]);
        assert!(cache.get("0").is_some());
        assert!(cache.get("empty").is_none());

        cache.store("new".into(), &[ResolvedDestination::Direct]);
        assert!(cache.get("0").is_none());
        assert!(cache.get("1").is_some());
        assert!(cache.get("new").is_some());
        assert_eq!(cache.resolutions.len(), MAX_ENTRIES);
    }
}
