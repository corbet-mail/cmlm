// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Julian Corbet

//! Declares the metrics settings of a Stalwart server (registry singleton `x:Metrics`): the Prometheus endpoint
//! on, with Basic authentication as `metrics`, and an include list of metric types.

#![forbid(unsafe_code)]

use serde_json::{Map, Value, json};
use std::io::Write;

/// The metric types that are exposed (all of them would be hundreds of series). Sorted.
pub const INCLUDE: [&str; 52] = [
    "auth.failed",
    "auth.success",
    "auth.too-many-attempts",
    "cache.hit",
    "cache.miss",
    "delivery.active-connections",
    "delivery.attempt-start",
    "delivery.attempt-time",
    "delivery.completed",
    "delivery.delivered",
    "delivery.dsn-perm-fail",
    "delivery.dsn-temp-fail",
    "delivery.message-rejected",
    "delivery.mx-lookup-failed",
    "delivery.rcpt-to-rejected",
    "delivery.total-time",
    "http.active-connections",
    "http.request-time",
    "imap.active-connections",
    "imap.request-time",
    "jmap.method-call",
    "limit.too-many-requests",
    "message-ingest.duplicate",
    "message-ingest.error",
    "message-ingest.ham",
    "message-ingest.spam",
    "message-ingest.time",
    "queue.authenticated-message-queued",
    "queue.back-pressure",
    "queue.count",
    "queue.message-queued",
    "queue.rescheduled",
    "security.abuse-ban",
    "security.authentication-ban",
    "security.ip-blocked",
    "security.scan-ban",
    "server.memory",
    "smtp.active-connections",
    "smtp.connection-start",
    "smtp.dkim-fail",
    "smtp.dmarc-fail",
    "smtp.error",
    "smtp.mailbox-does-not-exist",
    "smtp.relay-not-allowed",
    "smtp.spf-from-fail",
    "store.blob-read-time",
    "store.data-read-time",
    "store.data-write-time",
    "store.pool-error",
    "store.postgresql-error",
    "telemetry.events-dropped",
    "tls.handshake-error",
];

pub trait Server {
    /// One method call; a refused call is an error.
    fn call(&mut self, method: &str, args: Value) -> Result<Value, String>;
    /// The HTTP status of `/metrics/prometheus` for the metrics user (200 when the endpoint is live).
    fn endpoint_status(&mut self, password: &str) -> Result<u16, String>;
}

/// A value as the earlier program printed it: text as it is, anything else in Python's notation.
fn shown(value: Option<&Value>, absent: &str) -> String {
    match value {
        None => absent.to_owned(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => repr(other),
    }
}

fn quoted(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

fn repr(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => quoted(s),
        Value::Array(a) => format!("[{}]", a.iter().map(repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", quoted(k), repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn reload_settings(server: &mut dyn Server) -> Result<(), String> {
    let res = server.call(
        "x:Action/set",
        json!({ "create": { "r": { "@type": "ReloadSettings" } } }),
    )?;
    if res["created"].get("r").is_none() {
        let err = &res["notCreated"]["r"];
        return Err(format!(
            "metrics: ReloadSettings refused: {} {}",
            shown(err.get("type"), "None"),
            shown(err.get("description"), ""),
        ));
    }
    Ok(())
}

fn declared(current: &Value) -> bool {
    let prometheus = &current["prometheus"];
    let mut on: Vec<&str> = current["metrics"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(_, v)| !matches!(v, Value::Null | Value::Bool(false)))
                .map(|(k, _)| k.as_str())
                .collect()
        })
        .unwrap_or_default();
    on.sort_unstable();
    prometheus["@type"] == "Enabled"
        && prometheus["authUsername"] == "metrics"
        && current["metricsPolicy"] == "include"
        && on == INCLUDE
}

pub fn run(server: &mut dyn Server, password: &str, out: &mut dyn Write) -> Result<(), String> {
    let say = |out: &mut dyn Write, line: String| {
        writeln!(out, "{line}").map_err(|e| format!("metrics: cannot write: {}", e.kind()))
    };
    let types = INCLUDE.len();
    let got = server.call("x:Metrics/get", json!({ "ids": ["singleton"] }))?;
    let Some(current) = got["list"]
        .as_array()
        .ok_or("metrics: x:Metrics/get answered without list")?
        .first()
    else {
        return Err("metrics: the singleton x:Metrics does not exist".into());
    };
    if declared(current) {
        let code = server.endpoint_status(password)?;
        if code == 200 {
            return say(out, format!("metrics: unchanged ({types} types)"));
        }
        reload_settings(server)?;
        match server.endpoint_status(password)? {
            200 => {
                return say(
                    out,
                    format!(
                        "metrics: reloaded (the endpoint answered another status before; {types} types)"
                    ),
                );
            }
            // The stored password is another one (the server does not give it out to compare): written below.
            401 => {}
            code => {
                return Err(format!(
                    "metrics: the endpoint answers {code} after ReloadSettings"
                ));
            }
        }
    }
    let include: Map<String, Value> = INCLUDE
        .iter()
        .map(|m| ((*m).to_owned(), json!(true)))
        .collect();
    let res = server.call(
        "x:Metrics/set",
        json!({ "update": { "singleton": {
            "prometheus": { "@type": "Enabled", "authUsername": "metrics", "authSecret": { "@type": "Value", "secret": password } },
            "metricsPolicy": "include",
            "metrics": include,
        } } }),
    )?;
    if res["updated"].get("singleton").is_none() {
        let err = &res["notUpdated"]["singleton"];
        return Err(format!(
            "metrics: not updated: {} {} {}",
            shown(err.get("type"), "None"),
            shown(err.get("description"), ""),
            shown(err.get("properties"), ""),
        ));
    }
    reload_settings(server)?;
    let code = server.endpoint_status(password)?;
    if code != 200 {
        return Err(format!(
            "metrics: the endpoint answers {code} after the update and ReloadSettings"
        ));
    }
    say(out, format!("metrics: updated ({types} types)"))
}
