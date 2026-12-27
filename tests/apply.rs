// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! The decisions against a stub of the server's answers.

use cmlm::{INCLUDE, Server, run};
use serde_json::{Value, json};

struct Stub {
    current: Value,
    statuses: Vec<u16>,
    log: Vec<&'static str>,
}

impl Server for Stub {
    fn call(&mut self, method: &str, _: Value) -> Result<Value, String> {
        Ok(match method {
            "x:Metrics/get" => {
                self.log.push("get");
                json!({ "list": [self.current] })
            }
            "x:Metrics/set" => {
                self.log.push("set");
                json!({ "updated": { "singleton": {} } })
            }
            "x:Action/set" => {
                self.log.push("reload");
                json!({ "created": { "r": {} } })
            }
            other => panic!("unexpected {other}"),
        })
    }

    fn endpoint_status(&mut self, _: &str) -> Result<u16, String> {
        Ok(self.statuses.remove(0))
    }
}

fn declared() -> Value {
    let metrics: serde_json::Map<_, _> = INCLUDE
        .iter()
        .map(|m| (m.to_string(), json!(true)))
        .collect();
    json!({ "prometheus": { "@type": "Enabled", "authUsername": "metrics" }, "metricsPolicy": "include", "metrics": metrics })
}

fn check(current: Value, statuses: &[u16]) -> (Result<(), String>, String, Vec<&'static str>) {
    let mut stub = Stub {
        current,
        statuses: statuses.to_vec(),
        log: Vec::new(),
    };
    let mut out = Vec::new();
    let result = run(&mut stub, "pw-secret-value", &mut out);
    (result, String::from_utf8(out).unwrap(), stub.log)
}

#[test]
fn declared_and_answering_is_left_alone() {
    let (result, out, log) = check(declared(), &[200]);
    assert_eq!(result, Ok(()));
    assert!(out.starts_with("metrics: unchanged"));
    assert_eq!(log, ["get"]);
}

#[test]
fn declared_but_not_answering_is_reloaded() {
    let (_, out, log) = check(declared(), &[404, 200]);
    assert!(out.starts_with("metrics: reloaded"));
    assert_eq!(log, ["get", "reload"]);
}

#[test]
fn another_setting_is_written_and_the_password_is_not_printed() {
    let (_, out, log) = check(json!({}), &[200]);
    assert!(out.starts_with("metrics: updated"));
    assert_eq!(log, ["get", "set", "reload"]);
    assert!(!out.contains("pw-secret-value"));
}

#[test]
fn a_changed_password_is_written() {
    let (result, out, log) = check(declared(), &[401, 401, 200]);
    assert_eq!(result, Ok(()));
    assert!(out.starts_with("metrics: updated"));
    assert_eq!(log, ["get", "reload", "set", "reload"]);
}

#[test]
fn the_list_is_sorted() {
    assert!(INCLUDE.is_sorted());
}
