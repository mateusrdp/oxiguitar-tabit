// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The contract suite: builds this crate as an `.oxp` file and checks it
//! through OxiGuitar's own plugin host, as the app would load it. `cargo
//! test` runs it with the rest.

use std::path::Path;

#[test]
fn the_plugin_file_keeps_the_contract() {
    let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let oxp = oxiguitar_plugin_test::build(crate_folder, env!("CARGO_PKG_NAME"), "tabit", false)
        .expect("the .oxp file builds");
    let report = oxiguitar_plugin_test::check(&oxp);
    for passed in &report.passed {
        println!("ok    {passed}");
    }
    assert!(report.ok(), "failed: {:#?}", report.failed);
}

#[test]
fn its_signatures_recognise_tabit_files_only() {
    use oxiguitar_plugin::api::manifest::Manifest;
    use oxiguitar_plugin::api::signature::Sniff;
    let manifest: Manifest =
        serde_json::from_str(include_str!("../manifest.json")).expect("the manifest reads");
    let recognises = |data: &[u8]| {
        let sniff = Sniff::new(data);
        manifest.formats[0]
            .signatures
            .iter()
            .any(|s| s.matches(&sniff))
    };
    assert!(recognises(include_bytes!(
        "../fixtures/tbt-parser/twinkle.tbt"
    )));
    // Exactly the versions the reader takes: any other is a TabIt file it
    // refuses by its version alone.
    for version in 0..=u8::MAX {
        let data = [b'T', b'B', b'T', version];
        let refused = oxiguitar_tabit_plugin::read(&data)
            .is_err_and(|e| e.message.contains("a version nobody"));
        assert_eq!(recognises(&data), !refused, "{version:#x}");
    }
    assert!(!recognises(b"\x18FICHIER GUITAR PRO v5.00"));
    assert!(!recognises(b"MThd"));
    assert!(!recognises(b"TBT"));
}
