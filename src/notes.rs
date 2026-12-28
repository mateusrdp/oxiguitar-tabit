// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! A track's notes with the lengths they sound for. TabIt writes only where
//! a note is struck: it sounds until something else happens on its string
//! (or on any string, on a track that doesn't let notes ring). From that
//! come the pieces each bar is cut into, and what TabIt's effects, one
//! character beside a note, say about the notes around them.

use std::ops::Range;

use oxiguitar_model::{
    BeatTechnique, Bend, BendPoint, Dynamic, Harmonic, NoteEffects, NoteValue, Ratio, Slide,
    Vibrato,
};

use crate::log::{Log, place};
use crate::loudness;
use crate::tbt::{ChangeKind, FRET, MUTED, STOP, STRINGS, Track};

/// A stretch of time, in whole notes from the song's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) from: Ratio,
    pub(crate) to: Ratio,
}

/// A note as it sounds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Played {
    /// 0 for the lowest string.
    pub(crate) string: usize,
    pub(crate) fret: u8,
    pub(crate) at: Ratio,
    /// Where it stops, `None` if nothing stops it.
    until: Option<Ratio>,
    ended: Ended,
    /// Where its last written piece ends: before `until` when it rings on
    /// over other notes.
    pub(crate) written_to: Ratio,
    pub(crate) dynamic: Dynamic,
    pub(crate) effects: NoteEffects,
    /// How it goes to the next note, for its last piece.
    pub(crate) hammer: bool,
    pub(crate) slides: Vec<Slide>,
    /// Effects OxiGuitar keeps on the beat.
    pub(crate) technique: Option<BeatTechnique>,
    pub(crate) whammy: bool,
    /// The notes before and after it on its string.
    before: Option<usize>,
    after: Option<usize>,
}

/// What ends a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    /// The next note on its string, or the song's end: it rings.
    Struck,
    /// A stop on its string.
    Stopped,
    /// Anything on any string, on a track that doesn't ring.
    ByAny,
}

/// The place of each space, and of the end of the last. Exact, unless
/// `snap`: then on a sixty-fourth's grid, for lengths no note values can
/// write. `None` when they are too odd to add up.
pub(crate) fn places(track: &Track, snap: bool) -> Option<Vec<Ratio>> {
    let mut out = Vec::with_capacity(track.spaces.len() + 1);
    let mut start = Ratio::ZERO;
    out.push(start);
    for equal in track.spaces.chunk_by(|a, b| a.time == b.time) {
        let (time, shared_by) = equal[0].time;
        let space = Ratio::new(i64::from(time), 16 * i64::from(shared_by))?;
        for n in 1..=equal.len() {
            let n = Ratio::from_integer(i64::try_from(n).ok()?);
            let exact = start.checked_add(space.checked_mul(n)?)?;
            out.push(if snap { sixty_fourth(exact)? } else { exact });
        }
        start = *out.last()?;
    }
    Some(out)
}

fn sixty_fourth(place: Ratio) -> Option<Ratio> {
    let steps = place.checked_mul(Ratio::from_integer(64))?;
    let nearest = (2 * steps.numer() + steps.denom()).div_euclid(2 * steps.denom());
    Ratio::new(nearest, 64)
}

/// A track's notes in order, each until what ends it, at the loudness in
/// force where it is struck.
pub(crate) fn sounding(track: &Track, places: &[Ratio], forte: u8, drums: bool) -> Vec<Played> {
    let mut notes: Vec<Played> = Vec::new();
    let mut on_string: [Option<usize>; STRINGS] = [None; STRINGS];
    let mut ringing: [Option<usize>; STRINGS] = [None; STRINGS];
    let mut rings = track.rings;
    let mut volume = track.volume;
    let mut changes = track.changes.iter().peekable();
    for (i, space) in track.spaces.iter().enumerate() {
        while let Some(c) = changes.next_if(|c| c.space <= i) {
            match c.kind {
                ChangeKind::Instrument => rings = c.value & 0x80 == 0,
                ChangeKind::Volume => volume = (c.value & 0x7f) as u8,
                _ => {}
            }
        }
        if space.notes == [0; STRINGS] {
            continue;
        }
        let at = places[i];
        for (s, value) in space.notes.iter().enumerate() {
            // Drums ring as long as they do: nothing stops them.
            if *value == 0 && (rings || drums) {
                continue;
            }
            if let Some(n) = ringing[s].take_if(|_| *value != STOP || !drums) {
                notes[n].until = Some(at);
                notes[n].ended = match *value {
                    _ if !rings => Ended::ByAny,
                    STOP => Ended::Stopped,
                    _ => Ended::Struck,
                };
            }
        }
        for (s, value) in space.notes.iter().enumerate() {
            let fret = match *value {
                // TabIt sounds it at the fret the hand was at.
                MUTED => on_string[s].map_or(0, |n| notes[n].fret),
                FRET.. => value - FRET,
                _ => continue,
            };
            let n = notes.len();
            if let Some(before) = on_string[s] {
                notes[before].after = Some(n);
            }
            notes.push(Played {
                string: s,
                fret,
                at,
                until: None,
                ended: Ended::Struck,
                written_to: at,
                dynamic: loudness::dynamic(volume, forte),
                effects: NoteEffects {
                    dead: *value == MUTED,
                    ..NoteEffects::default()
                },
                hammer: false,
                slides: Vec::new(),
                technique: None,
                whammy: false,
                before: on_string[s],
                after: None,
            });
            on_string[s] = Some(n);
            // A muted string makes a click and nothing more.
            if *value != MUTED {
                ringing[s] = Some(n);
            }
        }
    }
    notes
}

/// A piece of a bar in which the same notes are written: struck at its
/// start, or tied over from the piece before. None is a rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) span: Span,
    /// Indices into the track's notes.
    pub(crate) notes: Vec<usize>,
}

/// Cuts each bar into pieces, at every note and wherever a written note
/// stops.
///
/// A note is written up to the next note on any string and marked "let
/// ring" if it sounds on. Two kinds are tied instead: one the file stops by
/// hand after other notes, whose exact end "let ring" can't say, and the
/// last notes of a bar, into the next bar if that has notes of its own. A
/// bar with nothing in it is a rest that notes ring over: a TabIt song
/// often goes on for pages after its last chord.
pub(crate) fn cut(notes: &mut [Played], bars: &[Span], drums: bool) -> Vec<Vec<Piece>> {
    let columns: Vec<Range<usize>> = {
        let mut start = 0;
        notes
            .chunk_by(|a, b| a.at == b.at)
            .map(|c| {
                let range = start..start + c.len();
                start = range.end;
                range
            })
            .collect()
    };
    let mut columns = columns.into_iter().peekable();
    let end = bars.last().map_or(Ratio::ZERO, |b| b.to);
    for n in notes.iter_mut().filter(|n| n.until >= Some(end)) {
        // Stopped as the song ends, like everything else.
        n.until = None;
        if n.ended == Ended::Stopped {
            n.ended = Ended::Struck;
        }
    }
    let mut current: Vec<usize> = Vec::new();
    let mut out = Vec::with_capacity(bars.len());
    for bar in bars {
        let mut pieces = Vec::new();
        let mut at = bar.from;
        let next_column = |columns: &mut std::iter::Peekable<std::vec::IntoIter<Range<usize>>>,
                           notes: &[Played]| {
            columns
                .peek()
                .map(|c| notes[c.start].at)
                .filter(|a| *a < bar.to)
        };
        let has_notes = next_column(&mut columns, notes).is_some();
        while at < bar.to {
            current.retain(|&n| notes[n].until.is_none_or(|u| u > at));
            if next_column(&mut columns, notes) == Some(at) {
                current.retain(|&n| notes[n].ended == Ended::Stopped);
                // Two notes of one string can meet on a snapped grid.
                let struck = columns.next().unwrap_or_default();
                current.extend(struck.filter(|&n| notes[n].until != Some(at)));
            } else {
                let holds = !drums && (has_notes || at > bar.from);
                current.retain(|&n| {
                    notes[n].ended == Ended::Stopped || (holds && !notes[n].effects.dead)
                });
            }
            let to = current
                .iter()
                .filter_map(|&n| notes[n].until)
                .chain(next_column(&mut columns, notes))
                .fold(bar.to, Ratio::min);
            for &n in &current {
                notes[n].written_to = to;
            }
            pieces.push(Piece {
                span: Span { from: at, to },
                notes: current.clone(),
            });
            at = to;
        }
        out.push(pieces);
    }
    for n in notes {
        let rings = !drums && !n.effects.dead && n.ended == Ended::Struck;
        n.effects.let_ring = rings && n.until.unwrap_or(end) > n.written_to;
    }
    out
}

/// A bend TabIt gives no height to: a whole tone.
pub(crate) const FULL_BEND: i32 = 200;
/// The furthest a note is taken to be bent to reach the next, in frets.
pub(crate) const MAX_BEND: i32 = 5;

/// Frets with a natural harmonic; one marked anywhere else is played with
/// both fingers of the right hand, an octave up.
const HARMONIC_FRETS: [u8; 9] = [3, 4, 5, 7, 9, 12, 16, 19, 24];

/// Gives the notes their effects. TabIt keeps each as a character in a
/// string's cell, before the note there ("5 h7") or between two notes
/// ("5 / 7"), so one that joins two notes belongs to the first of them.
pub(crate) fn effects(track: &Track, number: usize, notes: &mut [Played], log: &mut Log) {
    let mut next = 0;
    let mut latest: [Option<usize>; STRINGS] = [None; STRINGS];
    for space in &track.spaces {
        let cells = space.notes.iter().zip(&space.effects);
        for (latest, (&note, &effect)) in latest.iter_mut().zip(cells).take(track.open.len()) {
            let struck = note == MUTED || note >= FRET;
            if struck {
                *latest = Some(next);
                next += 1;
            }
            // "(" beside a stop is a leftover.
            if effect == 0 || (effect == b'(' && !struck) {
                continue;
            }
            let known = latest.is_some_and(|n| {
                let pair = if struck {
                    notes[n].before.map(|b| (b, n))
                } else {
                    notes[n].after.map(|a| (n, a))
                };
                between(effect, n, pair, struck, notes, log) || alone(effect, &mut notes[n])
            });
            if !known {
                log.lost(
                    "Effects with no note to act on, or that nobody has described, are left out",
                    format!("track {}", number + 1),
                );
            }
        }
    }
}

/// An effect that acts on a note by itself. False if `effect` isn't one.
fn alone(effect: u8, note: &mut Played) -> bool {
    match effect {
        b'(' => note.effects.ghost = true,
        b'~' => note.effects.vibrato = Some(Vibrato::Slight),
        b'<' => {
            note.effects.harmonic = Some(if HARMONIC_FRETS.contains(&note.fret) {
                Harmonic::Natural
            } else {
                Harmonic::Artificial { semitones: 12 }
            });
        }
        b'{' => note.effects.tremolo_picking = Some(NoteValue::ThirtySecond),
        b's' => note.technique = Some(BeatTechnique::Slap),
        b't' => note.technique = Some(BeatTechnique::Tap),
        b'w' => note.whammy = true,
        _ => return false,
    }
    true
}

/// An effect that leads from a note to the next one on its string, `pair`,
/// or in or out of `note` when they don't meet. `before` says whether it is
/// written before `note` or after it. False if `effect` isn't one, or has
/// nothing to act on.
fn between(
    effect: u8,
    note: usize,
    pair: Option<(usize, usize)>,
    before: bool,
    notes: &mut [Played],
    log: &mut Log,
) -> bool {
    // The two notes, if the second is written right after the first.
    let meeting = pair.filter(|&(a, b)| notes[a].written_to == notes[b].at);
    let rise = |notes: &[Played]| {
        meeting.map(|(a, b)| (a, i32::from(notes[b].fret) - i32::from(notes[a].fret)))
    };
    match effect {
        b'h' | b'p' => {
            // Hammered on while the first still sounds, other strings or not.
            let joined = pair.filter(|&(a, b)| notes[a].until == Some(notes[b].at));
            match joined {
                Some((a, _)) => notes[a].hammer = true,
                None if before && effect == b'h' => notes[note].effects.left_hand_tap = true,
                None => return false,
            }
        }
        b'/' | b'\\' => {
            let up = effect == b'/';
            match rise(notes) {
                Some((a, frets)) if frets != 0 && (frets > 0) == up => {
                    notes[a].slides = vec![Slide::Legato];
                }
                _ => {
                    let slide = match (before, up) {
                        (true, true) => Slide::InFromBelow,
                        (true, false) => Slide::InFromAbove,
                        (false, true) => Slide::OutUp,
                        (false, false) => Slide::OutDown,
                    };
                    if before {
                        notes[note].effects.slides = vec![slide];
                    } else {
                        // Drawn over several spaces, it is one slide.
                        notes[note].slides = vec![slide];
                    }
                }
            }
        }
        b'b' | b'^' => {
            let (bent, cents) = match rise(notes) {
                Some((a, frets)) if (1..=MAX_BEND).contains(&frets) => (a, 100 * frets),
                _ => {
                    log.note(
                        "TabIt doesn't say how far a string is bent: a bend that doesn't lead to a higher note is read as a whole tone",
                        "the whole song",
                    );
                    (note, FULL_BEND)
                }
            };
            notes[bent].effects.bend = Some(curve(&[(0, 0), (10, cents), (100, cents)]));
        }
        b'r' => {
            let bent = meeting.map_or(note, |(a, _)| a);
            match notes[bent].effects.bend.as_ref().map(height) {
                Some(cents) => {
                    notes[bent].effects.bend = Some(curve(&[(0, 0), (50, cents), (100, 0)]));
                }
                None => log.lost(
                    "Releases on a note that isn't bent (the bent pitch written as a fret of its own) are left out",
                    "the whole song",
                ),
            }
        }
        _ => return false,
    }
    true
}

/// The whammy bar's dip, as deep as a full bend.
pub(crate) fn dip() -> Bend {
    curve(&[(0, 0), (15, -FULL_BEND), (30, 0), (100, 0)])
}

/// A curve from points at hundredths of the note.
fn curve(points: &[(i64, i32)]) -> Bend {
    Bend {
        points: points
            .iter()
            .map(|&(at, cents)| BendPoint {
                offset: Ratio::new(at, 100).unwrap_or(Ratio::ZERO),
                cents,
            })
            .collect(),
    }
}

/// How far a bend goes at its highest, in cents.
pub(crate) fn height(bend: &Bend) -> i32 {
    bend.points.iter().map(|p| p.cents).max().unwrap_or(0)
}

/// The song's place `at` as a bar's number, for the log.
pub(crate) fn bar_place(at: Ratio, bars: &[Span], track: usize) -> String {
    let bar = bars.partition_point(|b| b.to <= at);
    place(bar, track)
}
