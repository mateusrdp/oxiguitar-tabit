// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! A song TabIt itself saved (`fixtures/tbt-parser/`), against the same
//! song as MIDI: every note at its time and pitch.

use oxiguitar_model::{BeatKind, NotePlace, Score, TimeSignature};
use oxiguitar_play::Timeline;

const TWINKLE: &[u8] = include_bytes!("../fixtures/tbt-parser/twinkle.tbt");
const TWINKLE_MIDI: &[u8] = include_bytes!("../fixtures/tbt-parser/twinkle.mid");

/// The notes of `twinkle.mid`, as sixteenths from the start and MIDI keys.
/// It has one track of notes at 192 ticks a quarter note, and only the
/// events read here.
fn midi_notes(data: &[u8]) -> Vec<(u32, u8)> {
    let mut out = Vec::new();
    let tracks = data
        .windows(4)
        .enumerate()
        .filter(|(_, w)| w == b"MTrk")
        .map(|(i, _)| &data[i + 8..]);
    for mut track in tracks {
        let mut take = || {
            let (first, rest) = track.split_first().expect("a whole track");
            track = rest;
            *first
        };
        let number = |take: &mut dyn FnMut() -> u8| {
            let mut n = 0u32;
            loop {
                let b = take();
                n = n << 7 | u32::from(b & 0x7f);
                if b < 0x80 {
                    return n;
                }
            }
        };
        let mut at = 0;
        loop {
            at += number(&mut take);
            match take() {
                0xff => {
                    let kind = take();
                    for _ in 0..number(&mut take) {
                        take();
                    }
                    if kind == 0x2f {
                        break;
                    }
                }
                status => {
                    let first = take();
                    if !(0xc0..0xe0).contains(&status) {
                        let velocity = take();
                        if status >> 4 == 9 && velocity > 0 {
                            out.push((at / 48, first));
                        }
                    }
                }
            }
        }
    }
    out
}

fn twinkle() -> Score {
    let (score, log) = oxiguitar_tabit_plugin::read_score(TWINKLE).unwrap();
    assert!(log.is_empty(), "nothing is lost: {log:?}");
    score
}

#[test]
fn every_note_is_where_tabit_plays_it() {
    let score = twinkle();
    let sixteenth = 60.0 / score.initial_tempo / 4.0;
    let mut played: Vec<(u32, u8)> = Timeline::new(&score)
        .notes
        .iter()
        .map(|n| ((n.start / sixteenth).round() as u32, n.key))
        .collect();
    let mut expected = midi_notes(TWINKLE_MIDI);
    played.sort_unstable();
    expected.sort_unstable();
    assert_eq!(expected.len(), 42);
    assert_eq!(played, expected);
}

#[test]
fn the_song_and_its_guitar() {
    let score = twinkle();
    assert_eq!(score.initial_tempo, 120.0);
    assert_eq!(score.master_bars.len(), 12);
    assert!(
        score
            .master_bars
            .iter()
            .all(|b| b.time_signature == TimeSignature::COMMON)
    );
    let track = &score.tracks[0];
    assert_eq!(track.name, "Clean Guitar");
    assert_eq!(
        track.staves[0]
            .tuning
            .iter()
            .map(|p| p.0)
            .collect::<Vec<_>>(),
        [64, 59, 55, 50, 45, 40]
    );
    // C C G G in quarters: A string 3, twice, then the open G string.
    let beats = &track.staves[0].bars[0].voices[0].beats;
    let notes: Vec<_> = beats.iter().map(|b| (b.kind, b.notes[0].place)).collect();
    let fretted = |string, fret| (BeatKind::Notes, NotePlace::Fretted { string, fret });
    assert_eq!(
        notes,
        [fretted(5, 3), fretted(5, 3), fretted(3, 0), fretted(3, 0)]
    );
}
