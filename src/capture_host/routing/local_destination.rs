//! Opt-in manual Annotate routing. Discovery carries no capture data.
//! A selection is bound to one adapter instance and never queued for replay.
use super::send::DeliverOutcome;
use super::*;
use anyhow::{Context, Result, ensure};
use std::io::Read;

const REGISTRATION: &str = "HEX_ANNOTATE_DESTINATION";

pub(super) fn enabled() -> bool {
    std::env::var_os(REGISTRATION).is_some()
}

#[derive(serde::Deserialize)]
struct Endpoint {
    port: u16,
    token: String,
    instance: String,
}

fn endpoint() -> Result<Endpoint> {
    let path = std::env::var_os(REGISTRATION).context("missing destination")?;
    let file = crate::desktop::opencode_service::open_private(Path::new(&path))
        .context("destination registration must be private")?;
    let endpoint: Endpoint = serde_json::from_reader(file.take(4096))?;
    ensure!(endpoint.port != 0 && endpoint.token.len() >= 32);
    ensure!(
        endpoint.instance.len() == 32 && endpoint.instance.bytes().all(|b| b.is_ascii_hexdigit())
    );
    Ok(endpoint)
}

fn agent(seconds: u64) -> ureq::Agent {
    crate::net::loopback_agent(|config| {
        config
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(seconds)))
    })
}

impl Endpoint {
    fn url(&self, route: &str) -> String {
        format!("http://127.0.0.1:{}/{}", self.port, route)
    }

    fn prefix(&self) -> String {
        format!("local:{}:", self.instance)
    }

    fn targets(&self) -> Result<Vec<smart::Candidate>> {
        let mut response = agent(2)
            .get(self.url("targets"))
            .header("Authorization", format!("Bearer {}", self.token))
            .call()?;
        ensure!(response.status().is_success());
        let bytes = response
            .body_mut()
            .with_config()
            .limit(1 << 20)
            .read_to_vec()?;
        let mut rows: Vec<smart::Candidate> = serde_json::from_slice(&bytes)?;
        ensure!(rows.len() <= 1000);
        let mut ids = HashSet::new();
        for row in &mut rows {
            ensure!(!row.id.is_empty() && row.id.len() <= 256 && ids.insert(row.id.clone()));
            ensure!(!row.title.trim().is_empty() && row.title.len() <= 1024);
            row.id.insert_str(0, &self.prefix());
        }
        Ok(rows)
    }

    fn post(&self, session: &str, bundle: &Path) -> Result<()> {
        let target = session
            .strip_prefix(&self.prefix())
            .context("destination changed")?;
        let (dir, loaded) = scrawl_capture::handoff::load_bundle(bundle)?;
        let files = if loaded.keyframes.is_empty() {
            Vec::new()
        } else {
            let files = scrawl_capture::opencode::inline_contact_sheet(&dir, &loaded);
            ensure!(!files.is_empty(), "contact sheet unavailable");
            files
        };
        let body = serde_json::json!({
            "target": target,
            "text": scrawl_capture::sketch::summary_markdown(&loaded, &dir),
            "files": files,
        });
        let response = agent(25)
            .post(self.url("capture"))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", "application/json")
            .send(serde_json::to_vec(&body)?)?;
        ensure!(response.status().is_success());
        Ok(())
    }
}

pub(super) fn list() -> Result<look::Live> {
    Ok(look::Live {
        candidates: endpoint()?.targets()?,
        ..Default::default()
    })
}

pub(super) fn routed(bundle: PathBuf, look: Look) -> Routed {
    let live = look
        .seen
        .recv_timeout(Duration::from_secs(2))
        .ok()
        .flatten();
    let answer = match &live {
        Some(live) => RouteAnswer::Nothing {
            recent: recent(&live.candidates, &[], now_ms()),
        },
        None => RouteAnswer::Unreachable {
            why: "Local destination unavailable".into(),
        },
    };
    Routed {
        bundle,
        router: look.router,
        url: None,
        app: None,
        bundle_id: None,
        rule: None,
        rule_match: None,
        pick_key: None,
        candidates: live.unwrap_or_default().candidates,
        answer,
        send: SendState::Idle,
    }
}

pub(super) fn deliver(bundle: &Path, dest: &Destination) -> DeliverOutcome {
    let to = dest.title.clone();
    match endpoint().and_then(|service| service.post(&dest.session, bundle)) {
        Ok(()) => DeliverOutcome::Delivered {
            session: dest.session.clone(),
            to,
            undo: None,
            offer: None,
        },
        Err(_) => DeliverOutcome::Failed {
            to,
            why: "Check the destination before retrying".into(),
        },
    }
}
