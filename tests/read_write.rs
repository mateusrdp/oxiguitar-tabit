// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Scores written as TabIt files and read back: what TabIt holds comes back
//! as it was, and what it can't hold is named.

use oxiguitar_model::{
    Bar, Beat, BeatKind, BeatTechnique, Bend, BendPoint, ChordDiagram, Direction, Duration,
    Dynamic, GraceKind, Harmonic, Instrument, KeySignature, MasterBar, Mix, Note, NoteEffects,
    NotePlace, NoteValue, Pitch, Ratio, Score, ScoreInfo, Slide, Staff, Stroke, StrokeDirection,
    TempoChange, TimeSignature, Track, Tuplet, Vibrato, Voice,
};
use oxiguitar_plugin::LogEntry;
use oxiguitar_tabit_plugin::{read_score, write_score};

use NoteValue::{Eighth, Half, Quarter, Sixteenth, Whole};

fn r(n: i64, d: i64) -> Ratio {
    Ratio::new(n, d).unwrap()
}

fn rest(value: NoteValue) -> Beat {
    Beat {
        kind: BeatKind::Rest,
        duration: Duration::new(value),
        ..Beat::default()
    }
}

fn beat(value: NoteValue, notes: &[(u8, u8)]) -> Beat {
    Beat {
        duration: Duration::new(value),
        notes: notes.iter().map(|&(s, f)| Note::fretted(s, f)).collect(),
        ..Beat::default()
    }
}

/// `beat` with one note, given effects.
fn with(value: NoteValue, note: (u8, u8), effects: NoteEffects) -> Beat {
    let mut b = beat(value, &[note]);
    b.notes[0].effects = effects;
    b
}

fn effects(change: impl Fn(&mut NoteEffects)) -> NoteEffects {
    let mut e = NoteEffects::default();
    change(&mut e);
    e
}

fn triplet(mut beat: Beat) -> Beat {
    beat.duration.tuplets = vec![Tuplet::TRIPLET];
    beat
}

/// A nylon guitar playing `bars`, as the reader makes one.
fn guitar(bars: Vec<Vec<Beat>>) -> Track {
    Track {
        name: "Nylon Guitar".to_owned(),
        color: oxiguitar_model::Color { r: 255, g: 0, b: 0 },
        instrument: Instrument {
            midi_program: 24,
            percussion: false,
        },
        mix: Mix {
            volume: 96.0 / 127.0,
            ..Mix::default()
        },
        staves: vec![Staff {
            tuning: Staff::standard_guitar_tuning(),
            bars: bars
                .into_iter()
                .map(|beats| Bar {
                    voices: vec![Voice { beats }],
                    ..Bar::default()
                })
                .collect(),
            ..Staff::default()
        }],
        ..Track::default()
    }
}

fn song(tracks: Vec<Track>) -> Score {
    Score {
        master_bars: vec![MasterBar::default(); tracks[0].staves[0].bars.len()],
        tracks,
        ..Score::new()
    }
}

fn round_trip(score: &Score) -> (Score, Vec<LogEntry>) {
    let (data, losses) = write_score(score);
    (read_score(&data).unwrap().0, losses)
}

#[track_caller]
fn comes_back(score: &Score) {
    let (back, losses) = round_trip(score);
    assert!(losses.is_empty(), "{losses:?}");
    for (t, (a, b)) in score.tracks.iter().zip(&back.tracks).enumerate() {
        for (i, (a, b)) in a.staves[0].bars.iter().zip(&b.staves[0].bars).enumerate() {
            let (a, b) = (&a.voices[0].beats, &b.voices[0].beats);
            assert_eq!(
                a.len(),
                b.len(),
                "beats in bar {} of track {}",
                i + 1,
                t + 1
            );
            for (n, (a, b)) in a.iter().zip(b).enumerate() {
                assert_eq!(a, b, "beat {} of bar {} of track {}", n + 1, i + 1, t + 1);
            }
        }
    }
    assert_eq!(&back, score);
}

#[test]
fn bars_repeats_and_tempos() {
    let whole = || vec![beat(Whole, &[(1, 3)])];
    let mut score = song(vec![guitar(vec![
        whole(),
        vec![beat(Half, &[(2, 1)]), beat(Quarter, &[(2, 3)])],
        vec![beat(Quarter, &[(3, 0)]), beat(Eighth, &[(3, 2)])],
        vec![beat(Quarter, &[(6, 0)]), rest(Sixteenth)],
    ])]);
    score.initial_tempo = 300.0;
    let time = |numerator, denominator| TimeSignature {
        numerator,
        denominator,
    };
    let bars = &mut score.master_bars;
    bars[0].double_bar = true;
    bars[1].time_signature = time(3, 4);
    bars[1].repeat_start = true;
    bars[2].time_signature = time(3, 8);
    bars[2].repeat_end = Some(4);
    bars[2].tempo_changes = vec![TempoChange {
        position: r(1, 4),
        bpm: 90.0,
        label: String::new(),
        linear: false,
    }];
    bars[3].time_signature = time(5, 16);
    comes_back(&score);
}

#[test]
fn rhythms_on_and_off_the_grid() {
    let t = |value, note| triplet(beat(value, &[note]));
    let tied = |mut b: Beat| {
        b.notes.iter_mut().for_each(|n| n.tie = true);
        b
    };
    comes_back(&song(vec![guitar(vec![
        vec![
            t(Eighth, (1, 0)),
            t(Eighth, (1, 1)),
            t(Eighth, (1, 3)),
            beat(NoteValue::ThirtySecond, &[(2, 0)]),
            beat(NoteValue::ThirtySecond, &[(2, 1)]),
            beat(Sixteenth, &[(2, 3)]),
            beat(Eighth, &[(3, 0)]),
            beat(Half, &[(4, 0), (5, 2), (6, 3)]),
        ],
        // Into the bar tied, and a rest.
        vec![
            tied(beat(Quarter, &[(4, 0), (5, 2), (6, 3)])),
            t(Quarter, (1, 5)),
            triplet(rest(Eighth)),
            beat(Half, &[(1, 7)]),
        ],
    ])]));
}

#[test]
fn notes_ring_or_stop_as_written() {
    let ring = || effects(|e| e.let_ring = true);
    // A bass ringing under a melody, and one held and stopped: tied.
    let mut held = beat(Eighth, &[(1, 3), (6, 1)]);
    held.notes[1].tie = true;
    comes_back(&song(vec![guitar(vec![
        vec![
            with(Quarter, (5, 3), ring()),
            with(Quarter, (2, 1), ring()),
            beat(Half, &[(1, 0)]),
        ],
        vec![
            beat(Eighth, &[(1, 1), (6, 1)]),
            held,
            beat(Quarter, &[(1, 5)]),
            beat(Half, &[(1, 0), (5, 3)]),
        ],
    ])]));
    // Held over a whole bar, on a track where nothing else rings.
    let mut held = beat(Whole, &[(2, 1)]);
    held.notes[0].tie = true;
    comes_back(&song(vec![guitar(vec![
        vec![beat(Half, &[(1, 0)]), beat(Half, &[(2, 1)])],
        vec![held],
        vec![beat(Whole, &[(1, 3)])],
    ])]));
}

#[test]
fn every_effect_tabit_has() {
    let bend = |points: &[(i64, i32)]| {
        Some(Bend {
            points: points
                .iter()
                .map(|&(at, cents)| BendPoint {
                    offset: r(at, 100),
                    cents,
                })
                .collect(),
        })
    };
    let hammer = || effects(|e| e.hammer_pull = true);
    let slide = |s| effects(|e| e.slides = vec![s]);
    let mut tap = beat(Quarter, &[(1, 12)]);
    tap.effects.technique = Some(BeatTechnique::Tap);
    let mut slap = beat(Quarter, &[(6, 3)]);
    slap.effects.technique = Some(BeatTechnique::Slap);
    let mut strum = beat(Quarter, &[(1, 0), (2, 1), (3, 0)]);
    strum.effects.stroke = Some(Stroke {
        direction: StrokeDirection::Down,
        speed: Sixteenth,
    });
    let mut pick = beat(Quarter, &[(1, 0)]);
    pick.effects.pick_stroke = Some(StrokeDirection::Up);
    let mut dip = beat(Half, &[(3, 5)]);
    dip.effects.whammy = bend(&[(0, 0), (15, -200), (30, 0), (100, 0)]);
    // Dead notes sound at the fret before them on their string.
    let dead = || effects(|e| e.dead = true);
    comes_back(&song(vec![guitar(vec![
        vec![
            with(Quarter, (2, 5), hammer()),
            with(Quarter, (2, 7), hammer()),
            with(Quarter, (2, 5), slide(Slide::Legato)),
            with(Quarter, (2, 9), slide(Slide::OutDown)),
        ],
        vec![
            with(Quarter, (3, 7), slide(Slide::InFromBelow)),
            with(Quarter, (4, 7), slide(Slide::InFromAbove)),
            with(
                Quarter,
                (3, 7),
                effects(|e| e.bend = bend(&[(0, 0), (10, 100), (100, 100)])),
            ),
            beat(Quarter, &[(3, 8)]),
        ],
        vec![
            with(
                Quarter,
                (3, 9),
                effects(|e| e.bend = bend(&[(0, 0), (50, 200), (100, 0)])),
            ),
            with(
                Quarter,
                (3, 5),
                effects(|e| e.vibrato = Some(Vibrato::Slight)),
            ),
            with(
                Quarter,
                (1, 12),
                effects(|e| e.harmonic = Some(Harmonic::Natural)),
            ),
            with(Quarter, (1, 12), dead()),
        ],
        vec![
            tap,
            slap,
            with(Quarter, (2, 1), effects(|e| e.ghost = true)),
            with(
                Quarter,
                (2, 1),
                effects(|e| {
                    e.tremolo_picking = Some(NoteValue::ThirtySecond);
                }),
            ),
        ],
        vec![
            strum,
            pick,
            with(Half, (6, 0), effects(|e| e.left_hand_tap = true)),
        ],
        vec![dip, beat(Half, &[(3, 5)])],
    ])]));
}

#[test]
fn loudness_is_the_volume() {
    let loud = |dynamic, mark: bool| {
        let mut b = beat(Quarter, &[(1, 0)]);
        b.notes[0].dynamic = dynamic;
        b.effects.dynamic = mark.then_some(dynamic);
        b
    };
    comes_back(&song(vec![guitar(vec![vec![
        loud(Dynamic::PP, true),
        loud(Dynamic::PP, false),
        loud(Dynamic::FFF, true),
        loud(Dynamic::F, true),
    ]])]));
}

#[test]
fn tracks_tunings_and_drums() {
    let mut capo = guitar(vec![vec![beat(Whole, &[(6, 0)])]]);
    capo.staves[0].capo = 3;
    capo.staves[0].tuning = [64, 59, 55, 50, 45, 38].map(Pitch).to_vec();
    capo.mix.pan = -1.0;
    let mut bass = guitar(vec![vec![beat(Whole, &[(4, 30)])]]);
    bass.name = "Fingered Bass".to_owned();
    bass.instrument.midi_program = 33;
    bass.staves[0].tuning = [43, 38, 33, 28].map(Pitch).to_vec();
    bass.staves[0].fret_count = 30;
    bass.staves[0].bars[0].clef = oxiguitar_model::Clef::Bass8vb;
    let hit = |keys: &[u8]| Beat {
        notes: keys
            .iter()
            .map(|k| Note {
                place: NotePlace::Pitched(Pitch(*k)),
                ..Note::fretted(1, 0)
            })
            .collect(),
        ..beat(Half, &[])
    };
    let mut kit = guitar(vec![vec![hit(&[49, 42, 36]), hit(&[42, 38])]]);
    kit.name = "Drums".to_owned();
    kit.instrument = Instrument {
        midi_program: 0,
        percussion: true,
    };
    kit.staves[0].tuning.clear();
    kit.staves[0].bars[0].clef = oxiguitar_model::Clef::Neutral;
    comes_back(&song(vec![capo, bass, kit]));
}

#[test]
fn texts_and_the_header() {
    let mut verse = beat(Half, &[(1, 0)]);
    verse.text = "Verse 1  softly".to_owned();
    let mut chord = beat(Half, &[(1, 3)]);
    chord.text = "Am".to_owned();
    let mut score = song(vec![guitar(vec![vec![verse, chord]])]);
    score.info = ScoreInfo {
        title: "Lágrima".to_owned(),
        artist: "Francisco Tárrega".to_owned(),
        album: "Preludes".to_owned(),
        transcriber: "Mateus".to_owned(),
        notices: vec!["Slowly.".to_owned(), String::new(), "“Lento”".to_owned()],
        ..ScoreInfo::default()
    };
    // Two lines hold two texts at one place, but the second beat's would run
    // into them: TabIt has a character a space.
    let (back, losses) = round_trip(&score);
    assert_eq!(back.info, score.info);
    assert_eq!(losses.len(), 0, "{losses:?}");
    let texts: Vec<_> = back.tracks[0].staves[0].bars[0].voices[0]
        .beats
        .iter()
        .map(|b| b.text.as_str())
        .collect();
    assert_eq!(texts, ["Verse 1  softly", "Am"]);
}

#[test]
fn a_song_with_endings_is_written_out() {
    let mut score = song(vec![guitar(
        (0..4).map(|f| vec![beat(Whole, &[(1, f)])]).collect(),
    )]);
    let bars = &mut score.master_bars;
    bars[1].alternate_endings = 1;
    bars[1].repeat_end = Some(2);
    bars[2].alternate_endings = 2;
    bars[3].directions = vec![Direction::Fine];
    let (back, _) = round_trip(&score);
    let frets: Vec<_> = back.tracks[0].staves[0]
        .bars
        .iter()
        .map(|b| b.voices[0].beats[0].notes[0].place)
        .collect();
    let fretted = |fret| NotePlace::Fretted { string: 1, fret };
    assert_eq!(frets, [0, 1, 0, 2, 3].map(fretted));
    assert!(back.master_bars.iter().all(|b| b.repeat_end.is_none()));
}

#[test]
fn voices_share_the_grid_and_pitches_find_strings() {
    let mut track = guitar(vec![vec![beat(Half, &[(1, 0)]), beat(Half, &[(1, 3)])]]);
    let mut low = beat(Whole, &[]);
    low.notes = vec![Note {
        place: NotePlace::Pitched(Pitch(45)),
        ..Note::fretted(1, 0)
    }];
    track.staves[0].bars[0]
        .voices
        .push(Voice { beats: vec![low] });
    let (back, _) = round_trip(&song(vec![track]));
    let beats = &back.tracks[0].staves[0].bars[0].voices[0].beats;
    let places = |i: usize| {
        beats[i]
            .notes
            .iter()
            .map(|n| (n.place, n.tie))
            .collect::<Vec<_>>()
    };
    let fretted = |string, fret| NotePlace::Fretted { string, fret };
    assert_eq!(places(0), [(fretted(1, 0), false), (fretted(5, 0), false)]);
    assert_eq!(beats[1].notes[0].place, fretted(1, 3));
    assert!(beats[0].notes[1].effects.let_ring, "the low note sounds on");
}

#[test]
fn what_tabit_lacks_is_named() {
    let mut first = with(
        Half,
        (1, 0),
        effects(|e| {
            e.palm_mute = true;
            e.staccato = true;
            e.left_finger = Some(1);
        }),
    );
    first.chord = Some(0);
    let grace = Beat {
        grace: Some(GraceKind::BeforeBeat),
        ..beat(Sixteenth, &[(1, 2)])
    };
    let mut track = guitar(vec![vec![first, grace, beat(Half, &[(1, 3)])]]);
    track.name = "Lead".to_owned();
    track.mix.mute = true;
    track.chords = vec![ChordDiagram {
        name: "Em".to_owned(),
        first_fret: 1,
        frets: vec![Some(0); 6],
    }];
    let mut score = song(vec![track; 16]);
    score.initial_tempo = 99.5;
    score.master_bars[0].key_signature = KeySignature {
        fifths: 1,
        ..KeySignature::default()
    };
    score.master_bars[0].time_signature = TimeSignature {
        numerator: 2,
        denominator: 2,
    };
    let (back, losses) = round_trip(&score);
    assert_eq!(back.tracks.len(), 15);
    assert_eq!(
        back.tracks[0].staves[0].bars[0].voices[0].beats[0].text,
        "Em"
    );
    for lost in [
        "15 tracks",
        "whole numbers",
        "Palm mutes",
        "staccato",
        "Fingerings",
        "Grace notes",
        "no names",
        "Mute and solo",
        "diagrams",
        "Key signatures",
        "time signatures",
    ] {
        assert!(
            losses.iter().any(|l| l.message.contains(lost)),
            "{lost} is not named in {losses:#?}"
        );
    }
}

#[test]
fn an_empty_score_is_still_a_song() {
    let (back, _) = round_trip(&Score::new());
    assert_eq!(back.master_bars.len(), 1);
    assert_eq!(back.tracks.len(), 1);
    assert_eq!(back.tracks[0].staves[0].tuning.len(), 6);
}
