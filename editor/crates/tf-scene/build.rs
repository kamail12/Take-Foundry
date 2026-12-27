// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Lists the files of `vendor` so they end up inside the program.

use std::fmt::Write;
use std::path::Path;

fn walk(dir: &Path, name: &str, out: &mut String) {
    let mut list: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    list.sort_by_key(|e| e.file_name());
    for e in list {
        let name = format!("{name}/{}", e.file_name().to_string_lossy());
        if e.file_type().unwrap().is_dir() {
            walk(&e.path(), &name, out);
        } else {
            writeln!(out, "({name:?}, include_bytes!({:?})),", e.path().display().to_string()).unwrap();
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=vendor");
    let mut out = String::from("[");
    walk(&Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("vendor"), "", &mut out);
    out.push(']');
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("vendor.rs"), out).unwrap();
}
