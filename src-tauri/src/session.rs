// saves and loads the token from OS keyring
// windows = credential manager, linux = secret service, mac = keychain
// inspired by how Serein handles auth persistence

use anyhow::Result;
use keyring::Entry;

const SERVICE: &str = "kordite";
const ACCOUNT: &str = "discord_token";

pub fn save_token(token: &str) -> Result<()> {
    let entry = Entry::new(SERVICE, ACCOUNT)?;
    entry.set_password(token)?;
    Ok(())
}

pub fn load_token() -> Option<String> {
    let entry = Entry::new(SERVICE, ACCOUNT).ok()?;
    entry.get_password().ok()
}

pub fn delete_token() -> Result<()> {
    let entry = Entry::new(SERVICE, ACCOUNT)?;
    entry.delete_credential()?;
    Ok(())
}
