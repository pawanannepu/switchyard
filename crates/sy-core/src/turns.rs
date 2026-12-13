//! Turn taking: two requests that change the same workspace, or merge into
//! the same project, go one after the other.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

/// Held while it is your turn; the next one starts when it is dropped.
pub type Turn = OwnedMutexGuard<()>;

/// One queue per key.
#[derive(Debug, Default)]
pub struct Turns(Mutex<HashMap<String, Arc<AsyncMutex<()>>>>);

impl Turns {
    /// Wait until nobody else holds `key`, first come first served.
    pub async fn take(&self, key: &str) -> Turn {
        let queue = {
            let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            // Queues nobody holds or waits in.
            all.retain(|_, queue| Arc::strong_count(queue) > 1);
            Arc::clone(all.entry(key.to_owned()).or_default())
        };
        queue.lock_owned().await
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn the_same_key_should_wait_and_another_should_not() {
        let turns = Arc::new(Turns::default());
        let first = turns.take("a").await;
        let soon = Duration::from_millis(20);
        assert!(tokio::time::timeout(soon, turns.take("b")).await.is_ok());
        assert!(tokio::time::timeout(soon, turns.take("a")).await.is_err());
        let waiting = {
            let turns = Arc::clone(&turns);
            tokio::spawn(async move { drop(turns.take("a").await) })
        };
        tokio::time::sleep(soon).await;
        assert!(!waiting.is_finished());
        drop(first);
        waiting.await.unwrap();
        drop(turns.take("c").await);
        assert_eq!(turns.0.lock().unwrap().len(), 1, "unused queues are gone");
    }
}
