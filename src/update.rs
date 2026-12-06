//! The update manifest, version order and the checks that must pass before an exe is installed.
//! Pure: the network, the signature and the file swap live in `update_win`.

use std::fmt::Write as _;

pub const PRODUCT: &str = "DayShift Resolver";
pub const MANIFEST: &str = "update.txt";
pub const SIGNATURE: &str = "update.sig";
pub const EXE: &str = "DayShiftResolver.exe";
pub const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest/download/");

/// Two public keys, in the uncompressed point form: X then Y, 32 bytes each. The second is an
/// offline backup, used when the first doesn't verify, so a lost key can be replaced without
/// shipping a build that trusts nothing.
pub const PUBLIC_KEYS: [&str; 2] = [
    "b834a9618b3df16f53fb3fa135f0c6394e26465930f6e8e71e0099341205e20c9b3ce88fe2e734c58870b7730db51435212cbc2467a22d38df702d9dde73b0fa",
    "f56821bcf2360a7dbf5c630a2f80a79b13a068a36dacd2f6d3cc78e9f81069b5ceb6a285ae0edd0611097dccbcb389868a172f86c67c1fca2c91ce046294c586",
];

/// What the release's `update.txt` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub product: String,
    pub version: String,
    pub size: u64,
    pub sha256: String,
}

fn number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A version is three numbers. A pre-release suffix isn't accepted.
fn parts(version: &str) -> Result<[u64; 3], String> {
    let fields: Vec<&str> = version.split('.').collect();
    if fields.len() != 3 {
        return Err(format!("'{version}' isn't a version like 1.0.1"));
    }
    let mut numbers = [0; 3];
    for (at, field) in fields.iter().enumerate() {
        numbers[at] =
            number(field).ok_or_else(|| format!("'{version}' isn't a version like 1.0.1"))?;
    }
    Ok(numbers)
}

/// Whether `candidate` is a later version than `current`.
pub fn newer(current: &str, candidate: &str) -> Result<bool, String> {
    Ok(parts(candidate)? > parts(current)?)
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Reads the manifest. Anything unexpected is an error, because a bad manifest must never prompt
/// an install.
pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let (mut product, mut version, mut size, mut sha256) = (None, None, None, None);
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("update.txt: can't read '{line}'"));
        };
        let value = value.trim();
        match key.trim() {
            "product" if product.is_none() => product = Some(value.to_string()),
            "version" if version.is_none() => version = Some(value.to_string()),
            "size" if size.is_none() => {
                size = Some(number(value).filter(|size| *size > 0).ok_or_else(|| {
                    format!("update.txt: size must be a byte count, not '{value}'")
                })?)
            }
            "sha256" if sha256.is_none() => {
                let lower = value.to_lowercase();
                if !is_sha256(&lower) {
                    return Err("update.txt: sha256 must be 64 hexadecimal characters".to_string());
                }
                sha256 = Some(lower);
            }
            _ => return Err(format!("update.txt: unexpected line '{key}'")),
        }
    }
    let manifest = Manifest {
        product: product.ok_or("update.txt: no product")?,
        version: version.ok_or("update.txt: no version")?,
        size: size.ok_or("update.txt: no size")?,
        sha256: sha256.ok_or("update.txt: no sha256")?,
    };
    if manifest.product != PRODUCT {
        return Err(format!(
            "update.txt is for {}, not {PRODUCT}",
            manifest.product
        ));
    }
    parts(&manifest.version)?;
    Ok(manifest)
}

/// Verifies the signature over the exact manifest bytes, then reads them.
pub fn verify_and_parse(
    bytes: &[u8],
    signature: &[u8],
    verify: impl Fn(&[u8], &[u8]) -> Result<(), String>,
) -> Result<Manifest, String> {
    verify(bytes, signature)?;
    let text = std::str::from_utf8(bytes).map_err(|_| "update.txt isn't UTF-8".to_string())?;
    parse_manifest(text)
}

/// Checks a downloaded exe against what the signed manifest said.
pub fn check_download(manifest: &Manifest, size: usize, sha256: &str) -> Result<(), String> {
    if size as u64 != manifest.size {
        return Err(format!(
            "the download is {size} bytes, but the release says {}",
            manifest.size
        ));
    }
    if !sha256.eq_ignore_ascii_case(&manifest.sha256) {
        return Err("the download's SHA-256 doesn't match the release".to_string());
    }
    Ok(())
}

/// What the last check or install did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Manifest),
    Failed(String),
    Installing,
}

impl State {
    pub fn available(&self) -> Option<&Manifest> {
        match self {
            Self::Available(manifest) => Some(manifest),
            _ => None,
        }
    }

    pub fn available_version(&self) -> Option<&str> {
        self.available().map(|manifest| manifest.version.as_str())
    }

    /// The console's view of the state.
    pub fn render(&self) -> Vec<String> {
        match self {
            Self::Idle => vec!["updates: not checked".to_string()],
            Self::Checking => vec!["updates: checking".to_string()],
            Self::UpToDate => vec![format!(
                "updates: {PRODUCT} {} is the newest version",
                env!("CARGO_PKG_VERSION")
            )],
            Self::Available(manifest) => vec![
                format!(
                    "updates: {} {} is available",
                    manifest.product, manifest.version
                ),
                format!(
                    "  {:.1} MB, sha256 {}. install update downloads and swaps it.",
                    manifest.size as f64 / 1_048_576.0,
                    manifest.sha256
                ),
            ],
            Self::Failed(error) => vec![format!("updates: {error}")],
            Self::Installing => vec!["updates: installing".to_string()],
        }
    }
}

/// The public key as the blob Windows' crypto API imports.
pub fn public_key_blob(hex: &str) -> Result<Vec<u8>, String> {
    let point = decode_hex(hex).ok_or("a public key isn't hexadecimal")?;
    if point.len() != 64 {
        return Err("a public key must be 64 bytes".to_string());
    }
    let mut blob = Vec::with_capacity(72);
    blob.extend_from_slice(&0x3153_4345u32.to_le_bytes()); // BCRYPT_ECDSA_PUBLIC_P256_MAGIC
    blob.extend_from_slice(&32u32.to_le_bytes());
    blob.extend_from_slice(&point);
    Ok(blob)
}

pub fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    };
    text.as_bytes()
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? * 16 + digit(pair[1])?))
        .collect()
}

pub fn encode_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "product=DayShift Resolver\nversion=1.0.1\nsize=7340032\nsha256=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n";

    #[test]
    fn reads_a_well_formed_manifest() {
        let manifest = parse_manifest(GOOD).unwrap();
        assert_eq!(manifest.version, "1.0.1");
        assert_eq!(manifest.size, 7_340_032);
    }

    #[test]
    fn rejects_bad_manifests() {
        for text in [
            "",
            "product=DayShift Resolver\nversion=1.0\nsize=1\nsha256=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "product=Another App\nversion=1.0.1\nsize=1\nsha256=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "product=DayShift Resolver\nversion=1.0.1\nsize=soon\nsha256=0123",
            "product=DayShift Resolver\nversion=1.0.1\nsize=1\nsha256=zz2356789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "product=DayShift Resolver\nversion=1.0.1\nsize=1\nsha256=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\nchannel=beta",
            "nonsense",
        ] {
            assert!(parse_manifest(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn versions_are_ordered_by_number_not_text() {
        assert!(newer("1.0.0", "1.0.1").unwrap());
        assert!(newer("1.9.9", "1.10.0").unwrap());
        assert!(!newer("1.0.1", "1.0.1").unwrap());
        assert!(!newer("2.0.0", "1.9.9").unwrap());
        assert!(newer("1.0.0", "1.0").is_err());
    }

    #[test]
    fn a_download_must_match_both_size_and_hash() {
        let manifest = parse_manifest(GOOD).unwrap();
        let hash = manifest.sha256.clone();
        assert!(check_download(&manifest, 7_340_032, &hash).is_ok());
        assert!(check_download(&manifest, 7_340_032, &hash.to_uppercase()).is_ok());
        assert!(check_download(&manifest, 1, &hash).is_err());
        assert!(check_download(&manifest, 7_340_032, &"0".repeat(64)).is_err());
    }

    #[test]
    fn the_signature_is_checked_before_the_manifest_is_trusted() {
        let bytes = GOOD.as_bytes();
        let bad = verify_and_parse(bytes, b"sig", |_, _| Err("bad signature".to_string()));
        assert!(bad.is_err());
        let good = verify_and_parse(bytes, b"sig", |data, signature| {
            assert_eq!(data, bytes);
            assert_eq!(signature, b"sig");
            Ok(())
        });
        assert_eq!(good.unwrap().version, "1.0.1");
    }

    #[test]
    fn hex_round_trips_and_a_key_blob_has_the_windows_header() {
        for bytes in [vec![0u8, 1, 255], (0..64).collect::<Vec<u8>>()] {
            assert_eq!(decode_hex(&encode_hex(&bytes)).unwrap(), bytes);
        }
        assert!(decode_hex("abc").is_none());
        assert!(decode_hex("zz").is_none());
        let blob = public_key_blob(PUBLIC_KEYS[0]).unwrap();
        assert_eq!(blob.len(), 72);
        assert_eq!(&blob[..4], &0x3153_4345u32.to_le_bytes());
        assert_eq!(&blob[4..8], &32u32.to_le_bytes());
        assert!(public_key_blob("00").is_err());
    }

    #[test]
    fn states_say_what_happened() {
        assert!(State::Idle.render()[0].contains("not checked"));
        let manifest = parse_manifest(GOOD).unwrap();
        let available = State::Available(manifest);
        assert_eq!(available.available_version(), Some("1.0.1"));
        assert!(available.render()[0].contains("1.0.1"));
        assert!(State::Failed("no network".to_string()).render()[0].contains("no network"));
        assert_eq!(State::UpToDate.available_version(), None);
    }
}
