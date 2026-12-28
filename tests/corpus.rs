// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The test corpus (`tests/support/corpus.rs`: `OXIGUITAR_CORPUS`, or
//! `corpus/files/`; never committed): every TabIt file in it, recognised by
//! its first bytes, reads into a score that holds together, whose bars add
//! up and which crosses the plugin interface unchanged; written back it
//! settles: the second trip reads as the first, but for how texts packed
//! along TabIt's lines are shared out among the beats above them. Any other
//! file is left alone. `cargo test --test corpus -- --nocapture`; with no corpus it
//! checks nothing (unless `OXIGUITAR_CORPUS_REQUIRED` is set).

#[path = "support/corpus.rs"]
mod corpus;

use std::path::Path;

use corpus::Outcome;
use oxiguitar_model::{Score, wire};
use oxiguitar_tabit_plugin::{read, read_score, write_score};

fn is_tabit(data: &[u8]) -> bool {
    data.starts_with(b"TBT")
}

/// Every voice fills its bar: TabIt's grid leaves no gaps.
fn bars_add_up(score: &Score) -> Result<(), String> {
    for (t, track) in score.tracks.iter().enumerate() {
        for staff in &track.staves {
            for (b, (bar, master)) in staff.bars.iter().zip(&score.master_bars).enumerate() {
                if bar.voices[0].length() != master.expected_length() {
                    return Err(format!("bar {} of track {} doesn't add up", b + 1, t + 1));
                }
            }
        }
    }
    Ok(())
}

fn without_texts(mut score: Score) -> Score {
    for track in &mut score.tracks {
        let bars = track.staves.iter_mut().flat_map(|s| &mut s.bars);
        for beat in bars.flat_map(|b| &mut b.voices).flat_map(|v| &mut v.beats) {
            beat.text.clear();
        }
    }
    score
}

fn reads(data: &[u8]) -> Result<Outcome, String> {
    if !is_tabit(data) {
        return Ok(Outcome::NotTaken);
    }
    let (score, _) = read_score(data)?;
    bars_add_up(&score)?;
    let crossed = wire::from_wire(read(data).map_err(|e| e.message)?.score)?;
    if crossed != score {
        return Err("the score changes crossing the plugin interface".into());
    }
    let trip = |s: &Score| read_score(&write_score(s).0).map(|(s, _)| s);
    let first = trip(&score).map_err(|e| format!("written, it doesn't read back: {e}"))?;
    let second = trip(&first)?;
    if without_texts(second) != without_texts(first) {
        return Err("written twice, it doesn't settle".into());
    }
    Ok(Outcome::Passed)
}

#[test]
fn every_corpus_tabit_file_reads() {
    let fallback = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/files");
    corpus::check("tabit read", &fallback, |_, data| reads(data));
}

/// The picking itself: what it takes and what it leaves.
#[test]
fn tabit_files_are_recognised_by_their_contents() {
    let twinkle = include_bytes!("../fixtures/tbt-parser/twinkle.tbt");
    assert!(matches!(reads(twinkle), Ok(Outcome::Passed)));
    assert!(!is_tabit(b"FICHIER GUITAR PRO v3.00"));
    assert!(!is_tabit(b""));
}
