// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! An agent that talks to the real program.
#![allow(dead_code)]
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub const BIN: &str = env!("CARGO_BIN_EXE_takefoundry");

pub fn cli(home: &Path, args: &[&str]) -> Value {
    let out = Command::new(BIN).args(args).env("TAKEFOUNDRY_HOME", home).output().unwrap();
    let text = if out.status.success() { out.stdout } else { out.stderr };
    serde_json::from_slice(&text).unwrap_or_else(|_| panic!("{args:?}: {}", String::from_utf8_lossy(&text)))
}

pub struct Agent {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    next: i64,
}

impl Agent {
    pub fn start(home: &Path, args: &[&str]) -> Self {
        let mut child = Command::new(BIN).arg("mcp").args(args).env("TAKEFOUNDRY_HOME", home).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (input, output) = (child.stdin.take(), BufReader::new(child.stdout.take().unwrap()));
        let mut a = Self { child, input, output, next: 0 };
        let hello = a.ask("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }));
        assert_eq!((&hello["protocolVersion"], &hello["serverInfo"]["name"]), (&json!("2025-06-18"), &json!("takefoundry")));
        a.write(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        a
    }
    pub fn write(&mut self, v: Value) {
        writeln!(self.input.as_mut().unwrap(), "{v}").unwrap();
    }
    pub fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        self.write(json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }));
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], json!(self.next));
        v["result"].clone()
    }
    pub fn tool(&mut self, name: &str, args: Value) -> Value {
        let r = self.ask("tools/call", json!({ "name": name, "arguments": args }));
        let v: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
        assert!(r["isError"].is_null(), "{name}: {v}");
        v
    }
    pub fn fails(&mut self, name: &str, args: Value) -> Value {
        let r = self.ask("tools/call", json!({ "name": name, "arguments": args }));
        assert_eq!(r["isError"], json!(true), "{name} should fail");
        serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
    }
    /// What clients do when a conversation is over: no goodbye.
    pub fn killed(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
    pub fn leave(mut self) {
        self.input = None;
        assert!(self.child.wait().unwrap().success());
    }
}
