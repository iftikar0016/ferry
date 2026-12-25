//! A container registry, by the OCI distribution protocol.

use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::{Context as _, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ferry_bill::{BILL_TYPE, MACHINE_TYPE, PACK_TYPE, PackRef};
use serde::{Deserialize, Serialize};
use ureq::http::{Response, StatusCode};
use ureq::{Agent, Body};

use crate::digest;
use crate::web::{agent, body, part, patiently};

const MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";

pub struct Registry {
    /// Such as `https://ghcr.io/v2/me/shop`.
    root: String,
    host: String,
    repository: String,
    agent: Agent,
    /// What proves us, for reading and for writing apart.
    proofs: Mutex<HashMap<&'static str, String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    schema_version: u32,
    media_type: String,
    artifact_type: String,
    config: Blob,
    layers: Vec<Blob>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Blob {
    media_type: String,
    digest: String,
    size: u64,
}

#[derive(Deserialize)]
struct Token {
    #[serde(alias = "access_token")]
    token: String,
}

impl Registry {
    pub fn at(scheme: &str, place: &str) -> Result<Self> {
        let (host, repository) = place
            .split_once('/')
            .filter(|(host, repository)| !host.is_empty() && !repository.is_empty())
            .with_context(|| format!("{place} names no repository, as ghcr.io/me/shop does"))?;
        let api = match host {
            "docker.io" => "registry-1.docker.io",
            host => host,
        };
        Ok(Self {
            root: format!("{scheme}://{api}/v2/{repository}"),
            host: host.to_owned(),
            repository: repository.to_owned(),
            agent: agent(),
            proofs: Mutex::default(),
        })
    }

    pub fn bill(&self, tag: &str) -> Result<Option<Vec<u8>>> {
        let url = format!("{}/manifests/{tag}", self.root);
        let mut answer = self.asked("pull", &url, |proof| {
            with(self.agent.get(&url).header("accept", MANIFEST), proof).call()
        })?;
        match answer.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Ok(None),
            other => bail!("{url}: the registry answers {other}"),
        }
        let manifest: Manifest = serde_json::from_slice(&body(&mut answer)?)
            .ok()
            .filter(|manifest: &Manifest| manifest.artifact_type == MACHINE_TYPE)
            .with_context(|| format!("{}:{tag} is no carried machine", self.repository))?;
        let digest = manifest.config.digest.trim_start_matches("sha256:");
        Ok(Some(self.part(digest, 0, manifest.config.size)?))
    }

    pub fn part(&self, digest: &str, from: u64, len: u64) -> Result<Vec<u8>> {
        let url = format!("{}/blobs/sha256:{digest}", self.root);
        part(&url, from, len, |range| {
            self.asked("pull", &url, |proof| {
                with(self.agent.get(&url).header("range", range), proof).call()
            })
        })
    }

    pub fn keep_blob(&self, digest: &str, bytes: &[u8]) -> Result<()> {
        let url = format!("{}/blobs/sha256:{digest}", self.root);
        let there = self.asked("push", &url, |proof| with(self.agent.head(&url), proof).call())?;
        if there.status() == StatusCode::OK {
            return Ok(());
        }
        // An upload that breaks off is begun anew: its place is gone with it.
        let mut last = String::new();
        for _ in 0..4 {
            let uploads = format!("{}/blobs/uploads/", self.root);
            let begun = self.asked("push", &uploads, |proof| {
                with(self.agent.post(&uploads), proof).send_empty()
            })?;
            if begun.status() != StatusCode::ACCEPTED {
                bail!("{uploads}: the registry does not take an upload: {}", begun.status());
            }
            let place = begun
                .headers()
                .get("location")
                .and_then(|place| place.to_str().ok())
                .context("the registry does not say where to upload to")?;
            let place = match place.starts_with('/') {
                true => format!("{}{place}", self.origin()),
                false => place.to_owned(),
            };
            let joined = if place.contains('?') { '&' } else { '?' };
            let place = format!("{place}{joined}digest=sha256:{digest}");
            let proof = self.proof("push");
            let sent = with(self.agent.put(&place), proof.as_deref())
                .content_type("application/octet-stream")
                .send(bytes);
            match sent {
                Ok(kept) if kept.status() == StatusCode::CREATED => return Ok(()),
                Ok(other) if other.status().is_client_error() => {
                    bail!("{uploads}: the registry refuses the upload: {}", other.status())
                }
                Ok(other) => last = other.status().to_string(),
                Err(error) => last = error.to_string(),
            }
        }
        bail!("{url}: the upload breaks off each time: {last}")
    }

    pub fn keep_bill(&self, tag: &str, sealed: &[u8], packs: &[PackRef]) -> Result<()> {
        let config = digest(sealed);
        self.keep_blob(&config, sealed)?;
        let blob = |media_type: &str, digest: &str, size| Blob {
            media_type: media_type.to_owned(),
            digest: format!("sha256:{digest}"),
            size,
        };
        let manifest = serde_json::to_vec(&Manifest {
            schema_version: 2,
            media_type: MANIFEST.to_owned(),
            artifact_type: MACHINE_TYPE.to_owned(),
            config: blob(BILL_TYPE, &config, sealed.len() as u64),
            layers: packs
                .iter()
                .map(|pack| blob(PACK_TYPE, &pack.digest, pack.size))
                .collect(),
        })?;
        let url = format!("{}/manifests/{tag}", self.root);
        let mut kept = self.asked("push", &url, |proof| {
            with(self.agent.put(&url), proof)
                .content_type(MANIFEST)
                .send(&manifest[..])
        })?;
        match kept.status().is_success() {
            true => Ok(()),
            false => bail!(
                "{url}: the registry does not take the machine: {} {}",
                kept.status(),
                String::from_utf8_lossy(&body(&mut kept).unwrap_or_default())
            ),
        }
    }

    fn origin(&self) -> &str {
        self.root.split("/v2/").next().unwrap_or(&self.root)
    }

    fn proof(&self, what: &'static str) -> Option<String> {
        self.proofs.lock().expect("no thread panics here").get(what).cloned()
    }

    /// Asks, and when the registry wants proof, gets one and asks again.
    fn asked(
        &self,
        what: &'static str,
        url: &str,
        ask: impl Fn(Option<&str>) -> Result<Response<Body>, ureq::Error>,
    ) -> Result<Response<Body>> {
        let proof = self.proof(what);
        let answer = patiently(url, || ask(proof.as_deref()))?;
        if answer.status() != StatusCode::UNAUTHORIZED {
            return Ok(answer);
        }
        let asks = answer
            .headers()
            .get("www-authenticate")
            .and_then(|asks| asks.to_str().ok())
            .unwrap_or_default();
        let proof = self.proved(what, asks)?;
        self.proofs
            .lock()
            .expect("no thread panics here")
            .insert(what, proof.clone());
        let answer = patiently(url, || ask(Some(&proof)))?;
        if matches!(answer.status(), StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            bail!(
                "{} does not let us {what} {}. Sign in to it first, as with `docker login {}`, or set FERRY_REGISTRY_USER and FERRY_REGISTRY_PASSWORD",
                self.host, self.repository, self.host
            );
        }
        Ok(answer)
    }

    /// What the registry asks for in `asks`, a `WWW-Authenticate` header.
    fn proved(&self, what: &'static str, asks: &str) -> Result<String> {
        let account = account(&self.host);
        let Some(bearer) = asks.strip_prefix("Bearer ") else {
            return account
                .map(|account| format!("Basic {account}"))
                .with_context(|| format!("{} wants a user and a password", self.host));
        };
        let said = |name: &str| {
            bearer
                .split(name)
                .nth(1)?
                .strip_prefix("=\"")?
                .split('"')
                .next()
        };
        let realm = said("realm").context("the registry does not say where to sign in")?;
        let scope = match what {
            "push" => format!("repository:{}:pull,push", self.repository),
            _ => format!("repository:{}:pull", self.repository),
        };
        let mut answer = patiently(realm, || {
            let mut request = self.agent.get(realm).query("scope", &scope);
            if let Some(service) = said("service") {
                request = request.query("service", service);
            }
            match &account {
                Some(account) => request.header("authorization", format!("Basic {account}")).call(),
                None => request.call(),
            }
        })?;
        let status = answer.status();
        let token: Token = serde_json::from_slice(&body(&mut answer)?)
            .with_context(|| format!("{realm} gives no token: {status}"))?;
        Ok(format!("Bearer {}", token.token))
    }
}

fn with<B>(
    request: ureq::RequestBuilder<B>,
    proof: Option<&str>,
) -> ureq::RequestBuilder<B> {
    match proof {
        Some(proof) => request.header("authorization", proof),
        None => request,
    }
}

/// The user and password for `host`, as Basic takes them: from the environment, or as `docker login` keeps them.
fn account(host: &str) -> Option<String> {
    let given = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
    if let (Some(user), Some(password)) =
        (given("FERRY_REGISTRY_USER"), given("FERRY_REGISTRY_PASSWORD"))
    {
        return Some(STANDARD.encode(format!("{user}:{password}")));
    }
    let folder = given("DOCKER_CONFIG").or_else(|| Some(format!("{}/.docker", given("HOME")?)))?;
    let config = std::fs::read(format!("{folder}/config.json")).ok()?;
    let config: serde_json::Value = serde_json::from_slice(&config).ok()?;
    let named = match host {
        "docker.io" => "https://index.docker.io/v1/",
        host => host,
    };
    let kept = config.get("auths")?.get(named)?.get("auth")?.as_str()?;
    Some(kept.to_owned()).filter(|kept| !kept.is_empty())
}
