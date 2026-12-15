//! Leaked passwords (mockup 77c): the items' passwords asked of Have I Been Pwned by the start
//! of their SHA-1 (k-anonymity), at each start and each Scan, kept in memory only.

use crate::app::{CleisApp, Session};
use cleis_core::EntryId;
use gpui_kit::{AppContext, Context};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

/// What is known: each item's count with the SHA-256 of the password it was for (a password
/// changed since is asked again), when it was asked.
#[derive(Default)]
pub struct Leaks {
    pub seen: HashMap<EntryId, ([u8; 32], u64)>,
    pub running: bool,
    pub at: Option<i64>,
}

/// How often an item's password was seen in leaks: `None` when not checked (or checked for
/// another password).
pub fn count(s: &Session, e: &cleis_core::Entry) -> Option<u64> {
    if s.prefs.leak_check != Some(true) {
        return None;
    }
    let (h, n) = s.leaks.seen.get(&e.id)?;
    (*h == seamline_crypto::sha256(e.password.as_bytes())).then_some(*n)
}

/// Whether an item may be asked: the check on, an item of an organization that allows it.
fn may_ask(s: &Session, e: &cleis_core::Entry) -> bool {
    e.uses_password()
        && !e.password.is_empty()
        && !s
            .org_of(e.space)
            .and_then(|o| o.policy())
            .is_some_and(|p| p.no_leak_check)
}

/// The answer for a prefix: Have I Been Pwned, or the tests' and demo's stand-in (full SHA-1 →
/// count), never the network then.
fn range(prefix: &str, stand_in: Option<&BTreeMap<String, u64>>) -> Result<String, String> {
    if let Some(map) = stand_in {
        return Ok(map
            .iter()
            .filter_map(|(h, n)| h.strip_prefix(prefix).map(|s| format!("{s}:{n}\r\n")))
            .collect());
    }
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(concat!("Cleis/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent();
    agent
        .get(format!("{}{prefix}", cleis_core::pwned::RANGE))
        .header("Add-Padding", "true")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

impl CleisApp {
    /// Asks Have I Been Pwned about the items' passwords (all, or those not known yet), away
    /// from the interface; nothing without the user's yes, nothing in the demo or the tests
    /// without a stand-in.
    pub fn check_leaks(&mut self, all: bool, cx: &mut Context<Self>) {
        let stand_in = self.pwned_stand_in.clone();
        let offline = stand_in.is_none() && (self.demo || self.no_shortcuts);
        let Some(s) = self.session() else { return };
        if s.prefs.leak_check != Some(true) || s.leaks.running || offline {
            return;
        }
        let mut asks: Vec<(EntryId, [u8; 32], String, String)> = vec![];
        for e in s.entries.iter().filter(|e| may_ask(s, e)) {
            let h = seamline_crypto::sha256(e.password.as_bytes());
            if !all && s.leaks.seen.get(&e.id).is_some_and(|(x, _)| *x == h) {
                continue;
            }
            let (p, suffix) = cleis_core::pwned::split(&e.password);
            asks.push((e.id, h, p, suffix));
        }
        if asks.is_empty() {
            return;
        }
        s.leaks.running = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            let mut bodies: HashMap<String, Option<String>> = HashMap::new();
            let mut out = vec![];
            for (id, h, prefix, suffix) in asks {
                let body = bodies
                    .entry(prefix.clone())
                    .or_insert_with(|| range(&prefix, stand_in.as_ref()).ok());
                if let Some(b) = body {
                    out.push((id, h, cleis_core::pwned::count_in(b, &suffix)));
                }
            }
            out
        });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.session() {
                    s.leaks.running = false;
                    if !found.is_empty() {
                        s.leaks.at = Some(cleis_core::now());
                    }
                    for (id, h, n) in found {
                        s.leaks.seen.insert(id, (h, n));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Health shown: the items not asked yet (a password changed, an organization's items come
    /// later) are asked.
    pub fn follow_leaks(&mut self, cx: &mut Context<Self>) {
        let due = self.session().is_some_and(|s| {
            s.prefs.leak_check == Some(true)
                && !s.leaks.running
                && s.entries.iter().any(|e| {
                    may_ask(s, e)
                        && s.leaks.seen.get(&e.id).is_none_or(|(h, _)| {
                            *h != seamline_crypto::sha256(e.password.as_bytes())
                        })
                })
        });
        if due {
            self.check_leaks(false, cx);
        }
    }
}
