//! The registry adapters add themselves to at engine startup. Generic CLI
//! agents (spec 0015) are added and removed while the engine runs, so every
//! clone of the registry shares one list.

use std::sync::{Arc, PoisonError, RwLock};

use sy_adapter_api::AgentAdapter;

/// Every agent adapter this engine knows, looked up by id, in registration order.
#[derive(Default, Clone)]
pub struct AdapterRegistry {
    adapters: Arc<RwLock<Vec<Arc<dyn AgentAdapter>>>>,
}

impl AdapterRegistry {
    /// Add an adapter instance. One adapter type may register many instances
    /// (a generic adapter, one per config). Ids should be unique; the first
    /// registered wins on lookup.
    pub fn register(&self, adapter: Arc<dyn AgentAdapter>) -> &Self {
        self.adapters
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(adapter);
        self
    }

    /// Add an adapter, or replace the one with the same id.
    pub fn upsert(&self, adapter: Arc<dyn AgentAdapter>) {
        let mut list = self
            .adapters
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        match list.iter().position(|a| a.id() == adapter.id()) {
            Some(i) => list[i] = adapter,
            None => list.push(adapter),
        }
    }

    /// Remove the adapter with this id; returns whether one was there.
    pub fn unregister(&self, id: &str) -> bool {
        let mut list = self
            .adapters
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let before = list.len();
        list.retain(|a| a.id() != id);
        list.len() != before
    }

    /// The ids of every registered adapter, in registration order.
    pub fn ids(&self) -> Vec<String> {
        self.adapters
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|a| a.id().to_owned())
            .collect()
    }

    /// Every registered adapter, in registration order.
    pub fn all(&self) -> Vec<Arc<dyn AgentAdapter>> {
        self.adapters
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The adapter with this id, if registered.
    pub fn get(&self, id: &str) -> Option<Arc<dyn AgentAdapter>> {
        self.adapters
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|a| a.id() == id)
            .cloned()
    }
}
