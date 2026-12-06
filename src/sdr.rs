//! Steam Datagram Relay config: fetching, parsing and the pick-to-blocklist calculation.

use crate::http;
use miniserde::{Deserialize, json};
use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;

/// The API is per-app but apps share a few relay sets. Sampling popular titles found three:
/// CS2 (global plus China), Dota 2, and a default that Deadlock and most others use.
pub const APPS: [u32; 3] = [730, 570, 1422450];

/// The per-app relay API.
const HOST: &str = "api.steampowered.com";

#[derive(Deserialize)]
struct RawConfig {
    pops: BTreeMap<String, RawPop>,
}

#[derive(Deserialize)]
struct RawPop {
    desc: Option<String>,
    relays: Option<Vec<RawRelay>>,
}

#[derive(Deserialize)]
struct RawRelay {
    ipv4: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pop {
    pub desc: String,
    pub ips: BTreeSet<Ipv4Addr>,
}

/// Relay sites keyed by Valve's PoP code, e.g. `fra`.
pub type Pops = BTreeMap<String, Pop>;

/// Relay addresses to block, grouped by PoP.
pub type Blocks<'a> = BTreeMap<&'a str, Vec<Ipv4Addr>>;

/// Ignores addresses that could never be a relay, so a bad config can't cut off the LAN.
fn routable(ip: &Ipv4Addr) -> bool {
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_unspecified())
}

/// Keeps only PoPs with usable relays; many entries are partner stubs with none.
pub fn parse(body: &str) -> Result<Pops, String> {
    let raw: RawConfig = json::from_str(body).map_err(|_| "malformed SDR config".to_string())?;
    let pops: Pops = raw
        .pops
        .into_iter()
        .filter_map(|(code, pop)| {
            let ips: BTreeSet<Ipv4Addr> = pop
                .relays?
                .iter()
                .filter_map(|relay| relay.ipv4.as_deref()?.parse().ok())
                .filter(routable)
                .collect();
            let desc = pop.desc.unwrap_or_else(|| code.clone());
            (!ips.is_empty()).then_some((code, Pop { desc, ips }))
        })
        .collect();
    if pops.is_empty() {
        return Err("SDR config has no relays".into());
    }
    Ok(pops)
}

/// Unions per-app configs so a block covers every game at once.
pub fn merge<'a>(configs: impl Iterator<Item = &'a Pops>) -> Pops {
    let mut merged = Pops::new();
    for (code, pop) in configs.flatten() {
        merged
            .entry(code.clone())
            .or_insert_with(|| Pop {
                desc: pop.desc.clone(),
                ips: BTreeSet::new(),
            })
            .ips
            .extend(&pop.ips);
    }
    merged
}

/// Every relay except the open sites'. An address they share with another PoP stays open. Nothing
/// is blocked if any open site is unknown, so bad data can't cut off the one you asked for.
pub fn blocklist<'a>(pops: &'a Pops, open: &[&str]) -> Blocks<'a> {
    let mut keep = BTreeSet::new();
    for code in open {
        let Some(pop) = pops.get(*code) else {
            return Blocks::new();
        };
        keep.extend(&pop.ips);
    }
    if keep.is_empty() {
        return Blocks::new();
    }
    pops.iter()
        .filter(|(code, _)| !open.contains(&code.as_str()))
        .filter_map(|(code, pop)| {
            let ips: Vec<_> = pop.ips.difference(&keep).copied().collect();
            (!ips.is_empty()).then_some((code.as_str(), ips))
        })
        .collect()
}

/// Identifies an applied state, so unchanged data never touches the filters. The open sites are
/// readable in it, which is how a reopened app recovers them.
pub fn stamp(open: &[&str], blocks: &Blocks) -> String {
    format!(
        "{} {:016x} {}",
        open.join("+"),
        fingerprint(blocks),
        blocks.len()
    )
}

/// How many filters a stamp was written with. `None` for stamps from before they said.
pub fn filters_in_stamp(stamp: &str) -> Option<usize> {
    stamp.split(' ').nth(2)?.parse().ok()
}

/// FNV-1a, because the standard library's hasher may change between Rust releases, and an updated
/// app must not rewrite filters that are already right.
fn fingerprint(blocks: &Blocks) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    blocks
        .iter()
        .flat_map(|(code, ips)| {
            code.bytes()
                .chain([0])
                .chain((ips.len() as u32).to_le_bytes())
                .chain(ips.iter().flat_map(Ipv4Addr::octets))
        })
        .fold(OFFSET, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(PRIME)
        })
}

/// The sites to keep open: none, the pick, or the pick and its backup.
pub fn open_sites<'a>(pick: &'a str, backup: Option<&'a str>) -> Vec<&'a str> {
    if pick.is_empty() {
        return Vec::new();
    }
    std::iter::once(pick).chain(backup).collect()
}

/// The open sites a stamp names: the pick, and the backup if there is one.
pub fn sites_in_stamp(stamp: &str) -> (String, Option<String>) {
    let sites = stamp.split(' ').next().unwrap_or_default();
    match sites.split_once('+') {
        Some((pick, backup)) => (pick.to_string(), Some(backup.to_string())),
        None => (sites.to_string(), None),
    }
}

/// Fetches Steam's relay config. Reusing the client keeps the TLS connection alive between refreshes.
pub struct Client {
    inner: http::Client,
}

impl Client {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            inner: http::Client::new(HOST)?,
        })
    }

    pub fn config(&self, app: u32) -> Result<Pops, String> {
        let path = format!("/ISteamApps/GetSDRConfig/v1/?appid={app}");
        parse(&self.inner.get_text(&path, http::MAX_CONFIG)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"revision":1,"success":true,"certs":["x"],"pops":{
        "fra":{"desc":"Frankfurt (Germany)","geo":[8.5,50.1],"partners":1,"tier":1,
            "relays":[{"ipv4":"155.133.226.75","port_range":[27015,27060]},
                      {"ipv4":"155.133.226.76","port_range":[27015,27060]}]},
        "waw":{"desc":"Warsaw (Poland)","relays":[{"ipv4":"155.133.230.34"},
                                                   {"ipv4":"155.133.226.76"}]},
        "ctu":{"desc":"Partner stub (China)","partners":2,"tier":1},
        "bad":{"desc":"Junk","relays":[{"ipv4":"not-an-ip"},{"ipv4":"192.168.1.1"},{}]}
    }}"#;

    fn pops() -> Pops {
        parse(SAMPLE).unwrap()
    }

    #[test]
    fn parse_keeps_only_pops_with_usable_relays() {
        let pops = pops();
        assert_eq!(pops.keys().collect::<Vec<_>>(), ["fra", "waw"]);
        assert_eq!(pops["fra"].desc, "Frankfurt (Germany)");
        assert_eq!(pops["fra"].ips.len(), 2);
    }

    #[test]
    fn parse_rejects_bad_input() {
        assert!(parse("<html>").is_err());
        assert!(parse(r#"{"pops":{}}"#).is_err());
    }

    #[test]
    fn blocklist_never_blocks_an_address_the_pick_uses() {
        let pops = pops();
        let blocks = blocklist(&pops, &["fra"]);
        let shared: Ipv4Addr = "155.133.226.76".parse().unwrap();
        assert_eq!(blocks.len(), 1);
        assert!(!blocks["waw"].contains(&shared));
        assert_eq!(
            blocks["waw"],
            ["155.133.230.34".parse::<Ipv4Addr>().unwrap()]
        );
    }

    #[test]
    fn unknown_pick_blocks_nothing() {
        assert!(blocklist(&pops(), &["nope"]).is_empty());
        assert!(blocklist(&pops(), &["fra", "nope"]).is_empty());
        assert!(blocklist(&pops(), &[]).is_empty());
    }

    #[test]
    fn merge_unions_relays_across_apps() {
        let a = parse(r#"{"pops":{"fra":{"desc":"F","relays":[{"ipv4":"1.1.1.1"}]}}}"#).unwrap();
        let b = parse(
            r#"{"pops":{"fra":{"desc":"F","relays":[{"ipv4":"2.2.2.2"}]},
                        "waw":{"desc":"W","relays":[{"ipv4":"3.3.3.3"}]}}}"#,
        )
        .unwrap();
        let merged = merge([&a, &b].into_iter());
        assert_eq!(merged.len(), 2);
        assert_eq!(merged["fra"].ips.len(), 2);
    }

    #[test]
    fn stamp_tracks_both_pick_and_relays() {
        let pops = pops();
        let blocks = blocklist(&pops, &["fra"]);
        let same = stamp(&["fra"], &blocks);
        assert_eq!(same, stamp(&["fra"], &blocklist(&pops, &["fra"])));
        assert_ne!(same, stamp(&["fra"], &Blocks::new()));
        assert_ne!(same, stamp(&["fra", "waw"], &blocks));
        assert!(same.starts_with("fra "));
    }

    #[test]
    fn a_backup_stays_open_too() {
        let pops = parse(
            r#"{"pops":{"fra":{"desc":"F","relays":[{"ipv4":"1.1.1.1"}]},
                        "waw":{"desc":"W","relays":[{"ipv4":"2.2.2.2"}]},
                        "jnb":{"desc":"J","relays":[{"ipv4":"3.3.3.3"}]}}}"#,
        )
        .unwrap();
        let blocks = blocklist(&pops, &["fra", "waw"]);
        assert_eq!(blocks.keys().copied().collect::<Vec<_>>(), ["jnb"]);
    }

    #[test]
    fn stamps_never_change_between_builds() {
        let blocks = Blocks::from([("fra", vec![Ipv4Addr::new(1, 1, 1, 1)])]);
        assert_eq!(stamp(&["waw"], &blocks), "waw fdeef45d3ffe8f35 1");
        assert_eq!(filters_in_stamp(&stamp(&["waw"], &blocks)), Some(1));
        assert_eq!(filters_in_stamp("waw 0123"), None);
        assert_ne!(stamp(&["waw"], &Blocks::new()), stamp(&["waw"], &blocks));
    }

    #[test]
    fn stamps_name_their_sites() {
        let none = (String::new(), None);
        assert_eq!(sites_in_stamp(""), none);
        assert_eq!(sites_in_stamp("fra 0123"), ("fra".to_string(), None));
        assert_eq!(
            sites_in_stamp("fra+waw 0123"),
            ("fra".to_string(), Some("waw".to_string()))
        );
        let blocks = Blocks::new();
        assert_eq!(
            sites_in_stamp(&stamp(&["fra", "waw"], &blocks)),
            ("fra".to_string(), Some("waw".to_string()))
        );
    }
}
