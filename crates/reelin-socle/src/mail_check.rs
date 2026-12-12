//! Merge & fix › E-mail addresses (mockup 59f): each domain of the contacts' addresses asked
//! once whether it receives mail (MX record, through the system's DNS), off the interface's
//! thread. Nothing is sent to anyone.

use cleis_core::email_check::Verdict;
use std::collections::BTreeMap;

/// What the domains answered, and when they were asked.
#[derive(Default)]
pub struct MailCheck {
    pub answers: BTreeMap<String, Verdict>,
    pub checked: Option<i64>,
    pub running: bool,
}

/// Asks the system's DNS for each domain; a domain whose question fails (no network, time
/// out) is left out, not judged.
pub fn ask(domains: Vec<String>) -> BTreeMap<String, Verdict> {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return BTreeMap::new();
    };
    rt.block_on(async move {
        let Ok(builder) = hickory_resolver::TokioResolver::builder_tokio() else {
            return BTreeMap::new();
        };
        let Ok(resolver) = builder.build() else {
            return BTreeMap::new();
        };
        let mut out = BTreeMap::new();
        for d in domains {
            let name = format!("{d}.");
            let verdict = match resolver.mx_lookup(name.as_str()).await {
                // A "null MX" (RFC 7505): the domain says it takes no mail.
                Ok(mx)
                    if mx.answers().iter().all(|r| match &r.data {
                        hickory_resolver::proto::rr::RData::MX(m) => m.exchange.is_root(),
                        _ => true,
                    }) =>
                {
                    Some(Verdict::NoMail)
                }
                Ok(_) => Some(Verdict::Ok),
                Err(e) if e.is_nx_domain() => Some(Verdict::NoDomain),
                // No MX: the mail goes to the domain's own address, if it has one (RFC 5321).
                Err(e) if e.is_no_records_found() => {
                    match resolver.lookup_ip(name.as_str()).await {
                        Ok(ips) if ips.iter().next().is_some() => Some(Verdict::Ok),
                        Ok(_) => Some(Verdict::NoMail),
                        Err(e) if e.is_no_records_found() => Some(Verdict::NoMail),
                        Err(e) if e.is_nx_domain() => Some(Verdict::NoDomain),
                        Err(_) => None,
                    }
                }
                Err(_) => None,
            };
            if let Some(v) = verdict {
                out.insert(d, v);
            }
        }
        out
    })
}

/// The demo's answers (never the network): two of its domains made unreachable.
pub fn demo_answer(domain: &str) -> Verdict {
    match domain {
        "example-hosting.com" => Verdict::NoMail,
        "example-legal.com" => Verdict::NoDomain,
        _ => Verdict::Ok,
    }
}
