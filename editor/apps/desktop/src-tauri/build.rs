// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

fn main() {
    // Listing the commands makes each of them need a permission in capabilities/main.json.
    let commands = tauri_build::AppManifest::new().commands(&["call", "blob", "reveal"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("the Tauri configuration is valid");
}
