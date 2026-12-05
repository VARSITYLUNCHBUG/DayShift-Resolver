//! The relay list refresh loop: fetches every app's config, retries failures and keeps the last
//! good copy of each, so one failed fetch never shrinks the merged relay set.

use crate::sdr::{self, Client, Pops};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Failed fetches back off up to this, whatever the refresh setting.
const RETRY_MAX: Duration = Duration::from_secs(300);
/// Stands in for "never" when refreshing is manual.
const MANUAL: Duration = Duration::from_secs(365 * 24 * 3600);
/// Picking pulls the next fetch forward, but never closer than this to the last one.
const MIN_FETCH_GAP: Duration = Duration::from_secs(30);
const RETRY_MIN: Duration = Duration::from_secs(5);
const MAX_JITTER_MS: u32 = 15_000;

pub enum Wake {
    /// Refresh soon, respecting the minimum gap between fetches.
    Soon,
    Now,
    /// The refresh setting changed. In minutes, with 0 meaning manual.
    Interval(u32),
}

/// What a round of fetching has to show.
pub struct Relays {
    pub pops: Pops,
    /// Whether every app's config is in `pops` yet.
    pub complete: bool,
    /// Whether the latest round reached every app, rather than relying on an earlier one.
    pub fresh: bool,
}

/// One app's connection and last good config.
#[derive(Default)]
struct Source {
    client: Option<Client>,
    cache: Option<Pops>,
}

impl Source {
    /// Fetches this app's config, returning how many sites it has.
    fn fetch(&mut self, app: u32) -> Result<usize, String> {
        // A client that couldn't be made is tried again, not remembered as broken.
        if self.client.is_none() {
            self.client = Some(Client::new()?);
        }
        let client = self.client.as_ref().ok_or("no connection")?;
        let pops = client.config(app)?;
        let sites = pops.len();
        self.cache = Some(pops);
        Ok(sites)
    }
}

/// Every list loaded so far, merged. `None` if none has.
fn merged<'a>(
    caches: impl Iterator<Item = Option<&'a Pops>> + Clone,
    fresh: bool,
) -> Option<Relays> {
    caches.clone().flatten().next()?;
    Some(Relays {
        complete: caches.clone().all(|cache| cache.is_some()),
        pops: sdr::merge(caches.flatten()),
        fresh,
    })
}

/// Spreads refreshes out so many clients don't hit the API in lockstep.
fn jitter() -> Duration {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.subsec_nanos());
    Duration::from_millis(u64::from(nanos % MAX_JITTER_MS))
}

fn refresh_every(minutes: u32) -> Duration {
    if minutes == 0 {
        MANUAL
    } else {
        Duration::from_secs(u64::from(minutes) * 60)
    }
}

/// Starts fetching, and hands each round to `deliver` until it returns false. The sender wakes the
/// loop early.
pub fn spawn(
    minutes: u32,
    deliver: impl Fn(Option<Relays>) -> bool + Send + 'static,
) -> Sender<Wake> {
    let (wake, wakes) = channel();
    thread::spawn(move || run(&wakes, minutes, deliver));
    wake
}

fn run(wakes: &Receiver<Wake>, minutes: u32, deliver: impl Fn(Option<Relays>) -> bool) {
    let mut refresh = refresh_every(minutes);
    let mut sources: [Source; sdr::APPS.len()] = Default::default();
    let mut backoff = RETRY_MIN;
    loop {
        let fetched_at = Instant::now();
        // All at once, so one slow request doesn't hold up the rest.
        let results: Vec<_> = thread::scope(|scope| {
            let fetches: Vec<_> = sources
                .iter_mut()
                .zip(sdr::APPS)
                .map(|(source, app)| (app, scope.spawn(move || source.fetch(app))))
                .collect();
            fetches
                .into_iter()
                .map(|(app, fetch)| (app, fetch.join()))
                .collect()
        });
        let mut all_ok = true;
        for (app, result) in results {
            match result.unwrap_or_else(|_| Err("the fetch stopped".to_string())) {
                Ok(sites) => log!("fetch app {app}: {sites} sites with relays"),
                Err(error) => {
                    log!("fetch app {app}: {error}");
                    all_ok = false;
                }
            }
        }
        let caches = sources.iter().map(|source| source.cache.as_ref());
        if !deliver(merged(caches, all_ok)) {
            return;
        }
        let delay = if all_ok {
            backoff = RETRY_MIN;
            refresh
        } else {
            let current = backoff;
            backoff = (backoff * 2).min(RETRY_MAX);
            current
        };
        let mut next = fetched_at + delay + jitter();
        let earliest = fetched_at + MIN_FETCH_GAP;
        loop {
            match wakes.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Wake::Soon) => next = next.min(earliest),
                Ok(Wake::Interval(minutes)) => {
                    refresh = refresh_every(minutes);
                    if all_ok {
                        next = fetched_at + refresh + jitter();
                    }
                }
                Ok(Wake::Now) | Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(code: &str, ip: &str) -> Pops {
        sdr::parse(&format!(
            r#"{{"pops":{{"{code}":{{"relays":[{{"ipv4":"{ip}"}}]}}}}}}"#
        ))
        .unwrap()
    }

    #[test]
    fn a_list_is_complete_only_once_every_app_has_loaded() {
        let (fra, waw) = (list("fra", "1.1.1.1"), list("waw", "2.2.2.2"));
        assert!(merged([None, None].into_iter(), false).is_none());
        let partial = merged([Some(&fra), None].into_iter(), false).unwrap();
        assert!(!partial.complete && !partial.fresh);
        assert_eq!(partial.pops.len(), 1);
        let whole = merged([Some(&fra), Some(&waw)].into_iter(), true).unwrap();
        assert!(whole.complete && whole.fresh);
        assert_eq!(whole.pops.len(), 2);
    }
}
