// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Any bytes, read as a TabIt file: an error or a score that holds
//! together, never a panic, a hang or an allocation of what the file
//! claims; and a score that reads writes as a file that reads.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok((score, _)) = oxiguitar_tabit_plugin::read_score(data) {
        assert!(score.check_structure().is_ok());
        let (written, _) = oxiguitar_tabit_plugin::write_score(&score);
        assert!(oxiguitar_tabit_plugin::read_score(&written).is_ok());
    }
});
