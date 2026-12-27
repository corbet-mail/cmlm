// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! `cmlm-metrics-apply`: declares the metrics settings of a Stalwart server.
//!
//! Environment: `STALWART_URL`, `STALWART_RECOVERY_ADMIN` (`user:password`), `METRICS_PASSWORD`, `STALWART_CA`
//! (default `/ca/ca.crt`). Exit code 1 on any error.

#![forbid(unsafe_code)]

use base64::Engine as _;
use cmll::{Call, Client, Login, Secret};
use cmlm::{Server, run};
use serde_json::Value;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use ureq::tls::{Certificate, PemItem, RootCerts, TlsConfig, parse_pem};

const TIMEOUT: Duration = Duration::from_secs(30);

struct Live {
    base: String,
    /// The certificate authorities of `STALWART_CA`; `None` for the system's.
    ca: Option<Vec<u8>>,
    client: Client,
}

/// The provider cmll uses. rustls calls it deprecated for having no post-quantum key exchange, which the server
/// in the same pod does not need.
#[allow(deprecated)]
fn ring_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

impl Server for Live {
    fn call(&mut self, method: &str, args: Value) -> Result<Value, String> {
        const USING: [&str; 2] = [cmll::capability::CORE, cmll::capability::STALWART];
        let failed = |e: cmll::Error| match e {
            cmll::Error::Method(m) => format!(
                "metrics: {method} failed: {} {}",
                m.kind,
                m.description().unwrap_or_default()
            ),
            other => format!("metrics: {method} failed: {other}"),
        };
        let mut answers = self
            .client
            .call(&USING, &[Call::new(method, args, "0")])
            .map_err(failed)?;
        answers.swap_remove(0).into_result().map_err(failed)
    }

    fn endpoint_status(&mut self, password: &str) -> Result<u16, String> {
        let roots = match &self.ca {
            Some(pem) => {
                let certificates: Vec<Certificate<'static>> = parse_pem(pem)
                    .filter_map(|item| match item {
                        Ok(PemItem::Certificate(c)) => Some(c),
                        _ => None,
                    })
                    .collect();
                RootCerts::new_with_certs(&certificates)
            }
            None => {
                let system: Vec<Certificate<'static>> = rustls_native_certs::load_native_certs()
                    .certs
                    .iter()
                    .map(|c| Certificate::from_der(c.as_ref()).to_owned())
                    .collect();
                RootCerts::new_with_certs(&system)
            }
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .user_agent(concat!("cmlm/", env!("CARGO_PKG_VERSION")))
            .http_status_as_error(false)
            .proxy(None)
            .tls_config(
                TlsConfig::builder()
                    .root_certs(roots)
                    .unversioned_rustls_crypto_provider(ring_provider())
                    .build(),
            )
            .build()
            .into();
        let authorization = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!("metrics:{password}"))
        );
        agent
            .get(format!("{}/metrics/prometheus", self.base))
            .header("Authorization", authorization)
            .call()
            .map(|response| response.status().as_u16())
            .map_err(|e| format!("metrics: the endpoint cannot be read: {e}"))
    }
}

fn var(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("metrics: {name} is not set"))
}

fn connect(base: &str, admin: &str) -> Result<Live, String> {
    let (user, password) = admin.split_once(':').unwrap_or((admin, ""));
    // The server names its public address in the session; the requests stay on the one given here.
    let mut login = Login::basic(
        &format!("{base}/.well-known/jmap"),
        user,
        Secret::new(password),
    )
    .keep_origin()
    .timeout(TIMEOUT)
    .retry(0, Duration::ZERO);
    let path = std::env::var("STALWART_CA").unwrap_or_else(|_| "/ca/ca.crt".into());
    let ca = if path.is_empty() {
        None
    } else {
        let pem = std::fs::read(&path)
            .map_err(|e| format!("metrics: cannot read the CA file {path}: {}", e.kind()))?;
        login = login.ca_pem(pem.clone());
        Some(pem)
    };
    let client = Client::connect(&login).map_err(|e| format!("metrics: cannot sign in: {e}"))?;
    Ok(Live {
        base: base.to_owned(),
        ca,
        client,
    })
}

fn apply() -> Result<(), String> {
    let base = var("STALWART_URL")?.trim_end_matches('/').to_owned();
    let admin = var("STALWART_RECOVERY_ADMIN")?;
    let password = var("METRICS_PASSWORD")?;
    if admin.is_empty() || password.is_empty() {
        return Err("metrics: a credential is empty".into());
    }
    let mut server = connect(&base, &admin)?;
    run(&mut server, &password, &mut std::io::stdout())
}

fn main() -> ExitCode {
    match apply() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
