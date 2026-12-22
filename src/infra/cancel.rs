use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use onyxium::Cancel;

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

struct CancelEntry {
    token: u64,
    handle: Cancel,
}

#[derive(Default)]
pub struct ActiveCancels(Mutex<HashMap<String, CancelEntry>>);

impl ActiveCancels {
    pub fn register(&self, id: String) -> CancelGuard<'_> {
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let handle = Cancel::new();
        let previous = {
            let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            entries.insert(id.clone(), CancelEntry { token, handle: handle.clone() })
        };
        if let Some(previous) = previous {
            previous.handle.cancel();
        }
        CancelGuard { owner: self, id, token, handle }
    }

    pub fn cancel(&self, id: &str) {
        let removed = {
            let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            entries.remove(id)
        };
        if let Some(entry) = removed {
            entry.handle.cancel();
        }
    }

    fn remove(&self, id: &str, token: u64) {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if entries.get(id).is_some_and(|entry| entry.token == token) {
            entries.remove(id);
        }
    }
}

pub struct CancelGuard<'a> {
    owner: &'a ActiveCancels,
    id: String,
    token: u64,
    handle: Cancel,
}

impl CancelGuard<'_> {
    pub fn handle(&self) -> Cancel {
        self.handle.clone()
    }
}

impl Drop for CancelGuard<'_> {
    fn drop(&mut self) {
        self.owner.remove(&self.id, self.token);
    }
}
