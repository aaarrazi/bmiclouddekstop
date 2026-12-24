use keyring::Entry;

const KEYRING_SERVICE: &str = "id.co.bmigroup.bmicloud.drive";
const KEYRING_USER_KEY: &str = "app_password";

pub fn save_app_password(username: &str, app_password: &str) -> Result<(), String> {
    let key = format!("{KEYRING_USER_KEY}:{username}");
    let entry = Entry::new(KEYRING_SERVICE, &key)
        .map_err(|e| format!("Gagal mengakses Windows Credential Manager: {e}"))?;
    entry
        .set_password(app_password)
        .map_err(|e| format!("Gagal menyimpan kredensial: {e}"))
}

pub fn load_app_password(username: &str) -> Result<Option<String>, String> {
    let key = format!("{KEYRING_USER_KEY}:{username}");
    let entry = Entry::new(KEYRING_SERVICE, &key)
        .map_err(|e| format!("Gagal mengakses Windows Credential Manager: {e}"))?;
    match entry.get_password() {
        Ok(pass) => Ok(Some(pass)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Gagal membaca kredensial: {e}")),
    }
}

pub fn delete_app_password(username: &str) -> Result<(), String> {
    let key = format!("{KEYRING_USER_KEY}:{username}");
    let entry = Entry::new(KEYRING_SERVICE, &key)
        .map_err(|e| format!("Gagal mengakses Windows Credential Manager: {e}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Gagal menghapus kredensial: {e}")),
    }
}
