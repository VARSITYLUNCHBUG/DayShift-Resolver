//! The Windows half of the updater: HTTPS to GitHub, ECDSA P-256 through CNG, and the file swap.
//! Everything decision-shaped is in `update`; this file only talks to the system.

use crate::http;
use crate::update::{self, Manifest};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Security::Cryptography::*;

const HOST: &str = "github.com";

/// What the session needs from an updater. Tests use a fake so no exe is ever swapped.
pub trait Updates: Send + Sync + 'static {
    /// Fetches the signed manifest and checks it.
    fn check(&self) -> Result<Manifest, String>;
    /// Downloads the exe, checks it, swaps it in and starts it.
    fn install(&self, manifest: &Manifest) -> Result<(), String>;
}

#[derive(Debug, Default)]
pub struct Client;

impl Updates for Client {
    fn check(&self) -> Result<Manifest, String> {
        let connection =
            http::Client::new(HOST).map_err(|error| format!("couldn't reach GitHub: {error}"))?;
        let text = connection
            .get(&release_path(update::MANIFEST), http::MAX_MANIFEST)
            .map_err(|error| format!("couldn't read the update manifest: {error}"))?;
        let signature = connection
            .get(&release_path(update::SIGNATURE), http::MAX_SIGNATURE)
            .map_err(|error| format!("couldn't read the update signature: {error}"))?;
        update::verify_and_parse(&text, &signature, verify)
    }

    fn install(&self, manifest: &Manifest) -> Result<(), String> {
        let connection =
            http::Client::new(HOST).map_err(|error| format!("couldn't reach GitHub: {error}"))?;
        let exe = connection
            .get(&release_path(update::EXE), http::MAX_UPDATE)
            .map_err(|error| format!("couldn't download the update: {error}"))?;
        let hash = sha256(&exe)?;
        let expected = update::encode_hex(&hash);
        update::check_download(manifest, exe.len(), &expected)?;
        swap(&exe, &expected)
    }
}

/// GitHub wants the full path after the host, not an absolute URL.
fn release_path(asset: &str) -> String {
    let rest = update::RELEASES
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split_once('/').map(|(_, path)| path.to_string()))
        .unwrap_or_default();
    format!("/{}/{asset}", rest.trim_end_matches('/'))
}

struct Algorithm(BCRYPT_ALG_HANDLE);

impl Algorithm {
    fn open(id: windows_sys::core::PCWSTR) -> Result<Self, String> {
        let mut handle = null_mut();
        let status = unsafe { BCryptOpenAlgorithmProvider(&mut handle, id, null(), 0) };
        if status < 0 || handle.is_null() {
            return Err(format!("the crypto provider wouldn't open: 0x{status:08x}"));
        }
        Ok(Self(handle))
    }
}

impl Drop for Algorithm {
    fn drop(&mut self) {
        unsafe { BCryptCloseAlgorithmProvider(self.0, 0) };
    }
}

struct Key(BCRYPT_KEY_HANDLE);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { BCryptDestroyKey(self.0) };
    }
}

struct Hash(BCRYPT_HASH_HANDLE);

impl Drop for Hash {
    fn drop(&mut self) {
        unsafe { BCryptDestroyHash(self.0) };
    }
}

fn sha256(data: &[u8]) -> Result<[u8; 32], String> {
    let algorithm = Algorithm::open(BCRYPT_SHA256_ALGORITHM)?;
    let mut handle = null_mut();
    let status = unsafe { BCryptCreateHash(algorithm.0, &mut handle, null_mut(), 0, null(), 0, 0) };
    if status < 0 {
        return Err(format!("the hash wouldn't start: 0x{status:08x}"));
    }
    let hash = Hash(handle);
    let status = unsafe { BCryptHashData(hash.0, data.as_ptr(), data.len() as u32, 0) };
    if status < 0 {
        return Err(format!("the hash failed: 0x{status:08x}"));
    }
    let mut out = [0u8; 32];
    let status = unsafe { BCryptFinishHash(hash.0, out.as_mut_ptr(), 32, 0) };
    if status < 0 {
        return Err(format!("the hash failed: 0x{status:08x}"));
    }
    Ok(out)
}

fn verify_with(blob: &[u8], data: &[u8], signature: &[u8]) -> Result<(), String> {
    let algorithm = Algorithm::open(BCRYPT_ECDSA_P256_ALGORITHM)?;
    let mut handle: BCRYPT_KEY_HANDLE = null_mut();
    let status = unsafe {
        BCryptImportKeyPair(
            algorithm.0,
            null_mut(),
            BCRYPT_ECCPUBLIC_BLOB,
            &mut handle,
            blob.as_ptr(),
            blob.len() as u32,
            0,
        )
    };
    if status < 0 {
        return Err(format!("the update key wouldn't load: 0x{status:08x}"));
    }
    let key = Key(handle);
    let hash = sha256(data)?;
    let status = unsafe {
        BCryptVerifySignature(
            key.0,
            null(),
            hash.as_ptr(),
            hash.len() as u32,
            signature.as_ptr(),
            signature.len() as u32,
            0,
        )
    };
    if status < 0 {
        return Err("the update signature doesn't match".to_string());
    }
    Ok(())
}

/// Tries the active key, then the offline backup. Only a signature that matches one is accepted.
fn verify(data: &[u8], signature: &[u8]) -> Result<(), String> {
    let mut last = String::new();
    for key in update::PUBLIC_KEYS {
        let blob = update::public_key_blob(key)?;
        match verify_with(&blob, data, signature) {
            Ok(()) => return Ok(()),
            Err(error) => last = error,
        }
    }
    Err(if last.is_empty() {
        "the update signature doesn't match".to_string()
    } else {
        last
    })
}

/// The path of a file beside the exe, such as `DayShiftResolver.exe.old`.
fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(suffix);
    exe.with_file_name(name)
}

/// Writes the new exe beside the old and puts it in place, keeping the old one as `.old`. The bytes
/// written are hashed again, so a short write or a swap of the temporary file is refused.
fn place(running: &Path, exe: &[u8], expected: &str) -> Result<(), String> {
    let new = sibling(running, ".new");
    let old = sibling(running, ".old");
    fs::write(&new, exe).map_err(|error| {
        format!(
            "the update can't be written beside the app: {error}. Move the app somewhere you can \
             write, or download it by hand."
        )
    })?;
    let written = fs::read(&new).map_err(|error| {
        let _ = fs::remove_file(&new);
        format!("the update couldn't be read back: {error}")
    })?;
    let actual = sha256(&written)?;
    if !update::encode_hex(&actual).eq_ignore_ascii_case(expected) {
        let _ = fs::remove_file(&new);
        return Err("the update changed while it was written".to_string());
    }
    fs::rename(running, &old).map_err(|error| {
        let _ = fs::remove_file(&new);
        format!("the running app couldn't be replaced: {error}")
    })?;
    if let Err(error) = fs::rename(&new, running) {
        let _ = fs::rename(&old, running);
        return Err(format!("the new app couldn't be put in place: {error}"));
    }
    Ok(())
}

/// Puts the new exe in place, starts it, and leaves the old one for the new copy to delete.
fn swap(exe: &[u8], expected: &str) -> Result<(), String> {
    let running =
        std::env::current_exe().map_err(|error| format!("can't find the app: {error}"))?;
    place(&running, exe, expected)?;
    // The new copy must not see this one's mutex and think a second copy is already running.
    crate::ui::release_mutex();
    match std::process::Command::new(&running).spawn() {
        Ok(_) => Ok(()),
        Err(error) => {
            let old = sibling(&running, ".old");
            let _ = fs::remove_file(&running);
            let _ = fs::rename(&old, &running);
            Err(format!("the new app wouldn't start: {error}"))
        }
    }
}

/// Removes the leftover exe from a finished update. Called once, after the first frame, and again
/// on later frames until the old process has let go of the file.
pub fn cleanup_old() -> bool {
    let Ok(running) = std::env::current_exe() else {
        return true;
    };
    let mut clean = true;
    for suffix in [".old", ".new"] {
        let path = sibling(&running, suffix);
        if path.is_file() && fs::remove_file(&path).is_err() {
            clean = false;
        }
    }
    clean
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_are_written_beside_the_exe() {
        let exe = Path::new(r"C:\Apps\DayShiftResolver.exe");
        assert_eq!(
            sibling(exe, ".old"),
            PathBuf::from(r"C:\Apps\DayShiftResolver.exe.old")
        );
        assert_eq!(
            sibling(exe, ".new"),
            PathBuf::from(r"C:\Apps\DayShiftResolver.exe.new")
        );
    }

    #[test]
    fn the_release_path_is_relative_to_github() {
        let path = release_path(update::MANIFEST);
        assert!(path.starts_with('/'), "{path}");
        assert!(path.ends_with(update::MANIFEST), "{path}");
        assert!(!path.contains("https"), "{path}");
    }

    #[test]
    fn sha256_matches_a_known_value() {
        // The SHA-256 of "abc".
        assert_eq!(
            update::encode_hex(&sha256(b"abc").unwrap()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn the_embedded_key_verifies_a_real_signature() {
        // Signed by the active private key over this text, before it was embedded. It proves the
        // blob layout and the raw r||s signature format match what Windows CNG expects.
        let data = b"DayShift Resolver update signature test";
        let signature = update::decode_hex(
            "ce34c9d38ada78b150d14c93a048533b69c08eddcb41dceafa191f5507c78f46b92ae2702dbdef20384b4c624078b41a416a611273b35f3726d328b6e4ba6c44",
        )
        .unwrap();
        verify(data, &signature).expect("the active key verifies its own signature");
        assert!(verify(b"something else", &signature).is_err());
    }

    #[test]
    fn placing_an_update_keeps_the_old_exe_for_one_start() {
        let folder =
            std::env::temp_dir().join(format!("dayshift-update-swap-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let running = folder.join("DayShiftResolver.exe");
        std::fs::write(&running, b"old exe").unwrap();
        let expected = update::encode_hex(&sha256(b"new exe").unwrap());
        place(&running, b"new exe", &expected).unwrap();
        assert_eq!(std::fs::read(&running).unwrap(), b"new exe");
        assert_eq!(
            std::fs::read(folder.join("DayShiftResolver.exe.old")).unwrap(),
            b"old exe"
        );
        assert!(!folder.join("DayShiftResolver.exe.new").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_changed_temporary_file_is_refused() {
        let folder =
            std::env::temp_dir().join(format!("dayshift-update-changed-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let running = folder.join("DayShiftResolver.exe");
        std::fs::write(&running, b"old exe").unwrap();
        let error = place(&running, b"new exe", &"0".repeat(64)).unwrap_err();
        assert!(error.contains("changed"), "{error}");
        assert_eq!(std::fs::read(&running).unwrap(), b"old exe");
        assert!(!folder.join("DayShiftResolver.exe.new").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
