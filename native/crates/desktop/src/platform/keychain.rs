use crate::platform::copies;
use keyring::Entry;
use passtuck_api::{KeyStore, Slot};
use zeroize::Zeroizing;

pub struct Keychain;

fn entry(slot: Slot, email: &str) -> Option<Entry> {
    let mut service = String::from(match slot {
        Slot::Current => "Passtuck secret key",
        Slot::Pending => "Passtuck secret key (new)",
        Slot::Unlock => "Passtuck device unlock",
        Slot::Copy | Slot::Log => return None,
    });
    let server = passtuck_api::server();
    if server != passtuck_api::DEFAULT_SERVER {
        service = format!("{service} {server}");
    }
    Entry::new(&service, email).ok()
}

impl KeyStore for Keychain {
    fn read(&self, slot: Slot, email: &str) -> Option<Zeroizing<String>> {
        if matches!(slot, Slot::Copy | Slot::Log) {
            return copies::read(slot, email);
        }
        entry(slot, email)?.get_password().ok().map(Zeroizing::new)
    }

    fn write(&self, slot: Slot, email: &str, value: Option<&str>) -> bool {
        if matches!(slot, Slot::Copy | Slot::Log) {
            return copies::write(slot, email, value);
        }
        let Some(entry) = entry(slot, email) else { return false };
        match value {
            Some(value) => entry.set_password(value).is_ok(),
            None => matches!(entry.delete_credential(), Ok(()) | Err(keyring::Error::NoEntry)),
        }
    }

    fn offline(&self) -> bool {
        copies::enabled()
    }
}
