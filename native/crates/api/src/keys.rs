use passtuck_core::crypto;
use std::sync::{Arc, Mutex, PoisonError};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Current,
    Pending,
    Unlock,
    Copy,
    Log,
}

pub trait KeyStore: Send + Sync {
    fn read(&self, slot: Slot, email: &str) -> Option<Zeroizing<String>>;
    fn write(&self, slot: Slot, email: &str, value: Option<&str>) -> bool;
    fn offline(&self) -> bool {
        false
    }
}

pub(crate) struct Keys {
    email: String,
    store: Arc<dyn KeyStore>,
    current: Mutex<Option<Zeroizing<String>>>,
}

pub(crate) fn matching(id: &str, keys: impl IntoIterator<Item = Zeroizing<String>>) -> Option<Zeroizing<String>> {
    keys.into_iter().find(|k| crypto::secret_key_id(k).as_deref() == Some(id)).and_then(|k| crypto::normalize_secret_key(&k))
}

impl Keys {
    pub fn new(email: String, store: Arc<dyn KeyStore>, current: Option<Zeroizing<String>>) -> Self {
        let keys = Self { email, store, current: Mutex::default() };
        keys.keep(current);
        keys
    }

    pub fn stored(email: String, store: Arc<dyn KeyStore>) -> Self {
        let current = store.read(Slot::Current, &email);
        Self { email, store, current: Mutex::new(current) }
    }

    pub fn store(&self) -> &dyn KeyStore {
        &*self.store
    }

    pub fn shared(&self) -> Arc<dyn KeyStore> {
        self.store.clone()
    }

    pub fn email(&self) -> &str {
        &self.email
    }

    pub fn current(&self) -> Option<Zeroizing<String>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn pending(&self) -> Option<Zeroizing<String>> {
        self.store.read(Slot::Pending, &self.email)
    }

    pub fn keep(&self, key: Option<Zeroizing<String>>) {
        if self.store.read(Slot::Current, &self.email) != key {
            self.store.write(Slot::Current, &self.email, key.as_ref().map(|k| k.as_str()));
        }
        if self.pending().is_some() {
            self.store.write(Slot::Pending, &self.email, None);
        }
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = key;
    }

    pub fn expect(&self, key: Option<&str>) {
        self.store.write(Slot::Pending, &self.email, key);
    }
}
