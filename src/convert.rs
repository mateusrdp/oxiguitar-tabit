// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! A TabIt file as OxiGuitar's score: the bars every track shares, then
//! each track's pieces (`notes`) as beats, with the texts and strokes that
//! go on them.

use std::collections::BTreeMap;
use std::ops::Range;

use oxiguitar_model::{
    Bar, Beat, BeatKind, BeatTechnique, Clef, Color, Duration, Dynamic, Instrument, MasterBar, Mix,
    Note, NoteEffects, NotePlace, Pitch, Ratio, Score, ScoreInfo, Staff, Stroke, StrokeDirection,
    TempoChange, Track, Voice,
};

use crate::instruments::program_name;
use crate::log::Log;
use crate::loudness;
use crate::notes::{self, Piece, Played, Span};
use crate::stream::decode;
use crate::tbt::{self, ChangeKind, FRET, MUTED, TEMPOS};
use crate::time::{signature, spell};

/// Red, a new track's colour in OxiGuitar.
const TRACK_COLOR: Color = Color { r: 255, g: 0, b: 0 };
/// The longest bar taken as one, in spaces: 16/4. Longer ones are songs
/// nobody drew bar lines in.
const LONGEST_BAR: u32 = 64;
/// The bars those are cut into: 4/4.
const USUAL_BAR: u32 = 16;
/// The longest text kept on one beat, in characters.
const LONG_TEXT: usize = 32;

pub(crate) fn score(file: &tbt::File, log: &mut Log) -> Result<Score, String> {
    if file.damaged {
        log.lost(
            "The file's checksum doesn't match: it was damaged, and may not read as it was written",
            "the file",
        );
    }
    let mut parts = Vec::with_capacity(file.tracks.len());
    for (number, track) in file.tracks.iter().enumerate() {
        parts.push(
            Part::new(track, number, false)
                .or_else(|| Part::new(track, number, true))
                .ok_or_else(|| format!("the time regions of track {} don't add up", number + 1))?,
        );
    }

    let mut bars = bars(&file.bars, log);
    trim(&mut bars, &parts, log);
    let mut spans = Vec::with_capacity(bars.len());
    let mut from = Ratio::ZERO;
    for bar in &bars {
        let to = Ratio::new(i64::from(bar.spaces), 16)
            .and_then(|len| from.checked_add(len))
            .ok_or("the bars don't add up")?;
        spans.push(Span { from, to });
        from = to;
    }

    let mut score = Score {
        info: info(&file.texts),
        initial_tempo: f64::from(tempo(file.tempo)),
        master_bars: master_bars(&bars, log),
        ..Score::new()
    };
    tempos(&parts, &spans, &mut score);
    for (part, track) in parts.iter().zip(&file.tracks) {
        score.tracks.push(match part.track(&spans, log) {
            Some(t) => t,
            None => {
                log.note(
                    "Notes at places no note value reaches are moved to the nearest sixty-fourth",
                    format!("track {}", part.number + 1),
                );
                Part::new(track, part.number, true)
                    .and_then(|p| p.track(&spans, log))
                    .ok_or_else(|| format!("track {} can't be written as notes", part.number + 1))?
            }
        });
    }
    Ok(score)
}

fn tempo(bpm: u16) -> u16 {
    if bpm == 0 {
        120
    } else {
        bpm.clamp(*TEMPOS.start(), *TEMPOS.end())
    }
}

fn info(texts: &tbt::Texts) -> ScoreInfo {
    let line = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    ScoreInfo {
        title: line(&texts.title),
        artist: line(&texts.artist),
        album: line(&texts.album),
        transcriber: line(&texts.transcriber),
        notices: texts
            .comment
            .trim_end()
            .lines()
            .map(|l| l.trim_end().to_owned())
            .collect(),
        ..ScoreInfo::default()
    }
}

/// The file's bars, the ones longer than any time signature cut up.
fn bars(bars: &[tbt::Bar], log: &mut Log) -> Vec<tbt::Bar> {
    let mut out = Vec::with_capacity(bars.len());
    for bar in bars.iter().filter(|b| b.spaces > 0) {
        if bar.spaces <= LONGEST_BAR {
            out.push(*bar);
            continue;
        }
        log.note(
            "Music with no bar lines is cut into bars of 4/4",
            format!("bar {}", out.len() + 1),
        );
        let first = out.len();
        for from in (0..bar.spaces).step_by(USUAL_BAR as usize) {
            out.push(tbt::Bar {
                spaces: USUAL_BAR.min(bar.spaces - from),
                ..tbt::Bar::default()
            });
        }
        out[first].double = bar.double;
        out[first].opens = bar.opens;
        if let Some(last) = out.last_mut() {
            last.closes = bar.closes;
        }
    }
    if out.is_empty() {
        out.push(tbt::Bar {
            spaces: USUAL_BAR,
            ..tbt::Bar::default()
        });
    }
    out
}

/// Takes off the empty bars after the music: TabIt starts a song with
/// thousands of spaces and never takes the unused ones away.
fn trim(bars: &mut Vec<tbt::Bar>, parts: &[Part<'_>], log: &mut Log) {
    let end = parts
        .iter()
        .filter_map(Part::last_written)
        .fold(None, |a: Option<Ratio>, b| Some(a.map_or(b, |a| a.max(b))));
    let mut from = 0u32;
    let mut used = 1;
    for (i, bar) in bars.iter().enumerate() {
        let starts_before_end = end
            .zip(Ratio::new(i64::from(from), 16))
            .is_some_and(|(end, start)| start <= end);
        if starts_before_end || bar.closes.is_some() {
            used = i + 1;
        }
        from = from.saturating_add(bar.spaces);
    }
    if used < bars.len() {
        log.note(
            "The empty bars after the music are left out",
            format!("bar {}", used + 1),
        );
        bars.truncate(used);
    }
}

fn master_bars(bars: &[tbt::Bar], log: &mut Log) -> Vec<MasterBar> {
    bars.iter()
        .enumerate()
        .map(|(i, bar)| MasterBar {
            time_signature: signature(bar.spaces),
            repeat_start: bar.opens,
            repeat_end: bar.closes.map(|times| {
                times.checked_add(1).unwrap_or_else(|| {
                    log.note("A repeat of 256 times plays 255", format!("bar {}", i + 1));
                    u8::MAX
                })
            }),
            double_bar: bars.get(i + 1).is_some_and(|next| next.double),
            ..MasterBar::default()
        })
        .collect()
}

/// The tempo changes, which any track may hold, on the bars they fall in.
fn tempos(parts: &[Part<'_>], spans: &[Span], score: &mut Score) {
    let mut changes: BTreeMap<Ratio, u16> = BTreeMap::new();
    for part in parts {
        for c in &part.track.changes {
            if c.kind == ChangeKind::Tempo
                && let Some(at) = part.places.get(c.space)
            {
                changes.insert(*at, tempo(c.value));
            }
        }
    }
    if let Some(first) = changes.remove(&Ratio::ZERO) {
        score.initial_tempo = f64::from(first);
    }
    let mut current = score.initial_tempo;
    for (at, bpm) in changes {
        let bpm = f64::from(bpm);
        let bar = spans.partition_point(|b| b.to <= at);
        let (Some(span), Some(master)) = (spans.get(bar), score.master_bars.get_mut(bar)) else {
            break;
        };
        if bpm != current
            && let Some(position) = at.checked_sub(span.from)
        {
            master.tempo_changes.push(TempoChange {
                position,
                bpm,
                label: String::new(),
                linear: false,
            });
            current = bpm;
        }
    }
}

/// A track of the file, and where its spaces are.
struct Part<'a> {
    track: &'a tbt::Track,
    /// From 0.
    number: usize,
    places: Vec<Ratio>,
}

/// What goes on a beat besides its notes.
#[derive(Default)]
struct Marks {
    strokes: BTreeMap<Ratio, StrokeDirection>,
    texts: Vec<(Ratio, String)>,
}

impl<'a> Part<'a> {
    /// `None` when the places of its spaces are too odd to add up.
    fn new(track: &'a tbt::Track, number: usize, snap: bool) -> Option<Part<'a>> {
        Some(Part {
            track,
            number,
            places: notes::places(track, snap)?,
        })
    }

    /// The last place with a note or a text.
    fn last_written(&self) -> Option<Ratio> {
        let i = self.track.spaces.iter().rposition(|s| {
            s.notes.iter().any(|n| *n == MUTED || *n >= FRET) || s.text.iter().any(|c| *c > b' ')
        })?;
        self.places.get(i).copied()
    }

    /// The last change of a kind up to the first note, which sets the track
    /// up: nothing was heard before it.
    fn at_first_note(&self, kind: ChangeKind) -> Option<u16> {
        let first = self
            .track
            .spaces
            .iter()
            .position(|s| s.notes.iter().any(|n| *n == MUTED || *n >= FRET))?;
        self.track
            .changes
            .iter()
            .take_while(|c| c.space <= first)
            .filter(|c| c.kind == kind)
            .last()
            .map(|c| c.value)
    }

    /// The track, or `None` when some length has no note values.
    fn track(&self, spans: &[Span], log: &mut Log) -> Option<Track> {
        let track = self.track;
        let byte = |v: u16| (v & 0x7f) as u8;
        let program = self
            .at_first_note(ChangeKind::Instrument)
            .map_or(track.program, byte);
        let pan = self.at_first_note(ChangeKind::Pan).map_or(track.pan, byte);
        let loudest = track
            .changes
            .iter()
            .filter(|c| c.kind == ChangeKind::Volume)
            .map(|c| byte(c.value))
            .max();
        let forte = loudness::forte(track.volume, loudest.unwrap_or(0));
        let percussion = self.is_drums();

        let mut played = notes::sounding(track, &self.places, forte, percussion);
        let pieces = notes::cut(&mut played, spans, percussion);
        // Every length first, so nothing is logged for a track read again.
        let lengths: Vec<Vec<Vec<Duration>>> = pieces
            .iter()
            .zip(spans)
            .map(|(pieces, bar)| {
                pieces
                    .iter()
                    .map(|p| {
                        let from = p.span.from.checked_sub(bar.from)?;
                        spell(from, p.span.to.checked_sub(bar.from)?)
                    })
                    .collect()
            })
            .collect::<Option<_>>()?;
        notes::effects(track, self.number, &mut played, log);
        self.name_losses(program, &played, spans, log);

        let clef = self.clef(percussion, program);
        let marks = self.marks(spans);
        let mut writer = Writer {
            part: self,
            percussion,
            played: &played,
            marks: &marks,
            next_text: 0,
            dynamic: Dynamic::F,
        };
        let bars = pieces
            .iter()
            .zip(&lengths)
            .map(|(pieces, lengths)| Bar {
                clef,
                voices: vec![Voice {
                    beats: pieces
                        .iter()
                        .zip(lengths)
                        .flat_map(|(piece, lengths)| writer.beats(piece, lengths))
                        .collect(),
                }],
                ..Bar::default()
            })
            .collect();

        // Semitones up are a capo: the frets stay as written.
        let capo = u8::try_from(track.transpose).unwrap_or(0);
        let down = i16::from(track.transpose.min(0));
        let highest_fret = if percussion {
            0 // They are keys.
        } else {
            played.iter().map(|n| n.fret).max().unwrap_or(0)
        };
        let staff = Staff {
            tuning: if percussion {
                Vec::new()
            } else if track.open.is_empty() {
                Staff::standard_guitar_tuning()
            } else {
                track
                    .open
                    .iter()
                    .rev()
                    .map(|p| Pitch(u8::try_from((p + down).clamp(0, 127)).unwrap_or(0)))
                    .collect()
            },
            capo: if percussion { 0 } else { capo },
            fret_count: highest_fret.max(24),
            bars,
            ..Staff::default()
        };
        Some(Track {
            name: if percussion {
                "Drums"
            } else {
                program_name(program)
            }
            .to_owned(),
            color: TRACK_COLOR,
            instrument: Instrument {
                midi_program: program,
                percussion,
            },
            mix: Mix {
                volume: f32::from(forte) / 127.0,
                // 64 is the middle, so there is one step less on its right.
                pan: ((f32::from(pan) - 64.0) / 63.0).max(-1.0),
                ..Mix::default()
            },
            staves: vec![staff],
            ..Track::default()
        })
    }

    /// Marked as drums, or on General MIDI's drum channel.
    fn is_drums(&self) -> bool {
        self.track.drums || self.track.channel == Some(9)
    }

    fn clef(&self, percussion: bool, program: u8) -> Clef {
        let instrument = Instrument {
            midi_program: program,
            percussion,
        };
        // A bass by its sound, or by its highest string (a guitar's is E 4).
        let low = self.track.open.iter().max().is_some_and(|p| *p < 52);
        if percussion {
            Clef::Neutral
        } else if low || instrument.is_bass() {
            Clef::Bass8vb
        } else {
            Clef::Treble8vb
        }
    }

    fn name_losses(&self, program: u8, played: &[Played], spans: &[Span], log: &mut Log) {
        let place = format!("track {}", self.number + 1);
        if self.track.sound != tbt::Sound::default() {
            log.lost(
                "A track's MIDI bank, reverb, chorus, modulation and pitch bend aren't kept",
                place,
            );
        }
        let Some(first) = played.first() else {
            return;
        };
        for c in &self.track.changes {
            let Some(at) = self.places.get(c.space).filter(|at| **at > first.at) else {
                continue;
            };
            let message = match c.kind {
                ChangeKind::Instrument if (c.value & 0x7f) as u8 != program => {
                    "Changes of instrument in the middle of a track aren't kept"
                }
                ChangeKind::Pan
                | ChangeKind::Chorus
                | ChangeKind::Reverb
                | ChangeKind::Modulation
                | ChangeKind::PitchBend => {
                    "Changes of pan, reverb, chorus, modulation and pitch bend aren't kept"
                }
                ChangeKind::Volume if c.value & 0x7f == 0 => {
                    "Notes at volume 0, which TabIt doesn't play, are written as very soft ones"
                }
                ChangeKind::Unknown => "Changes nobody has described are left out",
                _ => continue,
            };
            log.lost(message, notes::bar_place(*at, spans, self.number));
        }
        if played
            .last()
            .is_some_and(|n| spans.last().is_some_and(|s| n.at >= s.to))
        {
            log.lost(
                "Notes after the last bar are left out",
                place_of(self.number),
            );
        }
    }

    fn marks(&self, bars: &[Span]) -> Marks {
        let mut marks = Marks::default();
        for c in &self.track.changes {
            let direction = match c.kind {
                ChangeKind::StrokeDown => StrokeDirection::Down,
                ChangeKind::StrokeUp => StrokeDirection::Up,
                _ => continue,
            };
            if let Some(at) = self.places.get(c.space) {
                marks.strokes.insert(*at, direction);
            }
        }
        for line in 0..2 {
            let characters = self.track.spaces.iter().map(|s| s.text[line]);
            let starts_bar = |i: usize| {
                let bar = bars.partition_point(|b| b.to <= self.places[i]);
                bars.get(bar).is_some_and(|b| b.from == self.places[i])
            };
            for (space, text) in phrases(characters, starts_bar) {
                marks.texts.push((self.places[space], text));
            }
        }
        // Stable: at one place, the line above comes first.
        marks.texts.sort_by_key(|(at, _)| *at);
        marks
    }
}

fn place_of(track: usize) -> String {
    format!("track {}", track + 1)
}

/// The phrases of a line of text that has one character for each space:
/// each with the space it starts at. Words one blank apart are one phrase.
/// TabIt's lines run on under the music and a beat's text doesn't, so a long
/// one is broken up, each word staying in the bar it starts in.
fn phrases(
    line: impl Iterator<Item = u8>,
    starts_bar: impl Fn(usize) -> bool,
) -> Vec<(usize, String)> {
    let line: Vec<u8> = line.map(|c| c.max(b' ')).collect();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(start) = line[from..].iter().position(|c| *c != b' ') {
        let start = from + start;
        let blanks = line[start..].windows(2).position(|w| w == b"  ");
        let end = blanks.map_or(line.len(), |n| start + n);
        if end - start <= LONG_TEXT {
            out.push(start..end);
        } else {
            broken(&line, start..end, &starts_bar, &mut out);
        }
        from = end;
    }
    out.into_iter()
        .map(|r| (r.start, decode(line[r].trim_ascii_end())))
        .collect()
}

/// Breaks a long phrase before the first word that starts in each bar. A
/// word that goes on past a whole bar ("PAMIPAMI…", or a line of dashes) is
/// cut at the bar lines.
fn broken(
    line: &[u8],
    phrase: Range<usize>,
    starts_bar: impl Fn(usize) -> bool,
    out: &mut Vec<Range<usize>>,
) {
    let mut starts = Vec::new();
    let mut from = phrase.start;
    for word in line[phrase.clone()].split(|c| *c == b' ') {
        let to = from + word.len();
        starts.push(from);
        let bars: Vec<usize> = (from + 1..to).filter(|i| starts_bar(*i)).collect();
        if bars.len() > 1 {
            starts.extend(bars);
        }
        from = to + 1;
    }
    let mut text = phrase.start;
    for start in starts {
        if (text + 1..=start).any(&starts_bar) {
            out.push(text..start);
            text = start;
        }
    }
    out.push(text..phrase.end);
}

/// Turns a track's pieces into beats, in order.
struct Writer<'a> {
    part: &'a Part<'a>,
    percussion: bool,
    played: &'a [Played],
    marks: &'a Marks,
    next_text: usize,
    /// The last loudness marked.
    dynamic: Dynamic,
}

impl Writer<'_> {
    /// A piece as one beat, or several tied ones.
    fn beats(&mut self, piece: &Piece, lengths: &[Duration]) -> Vec<Beat> {
        let mut at = piece.span.from;
        lengths
            .iter()
            .map(|duration| {
                let to = duration
                    .length()
                    .and_then(|l| at.checked_add(l))
                    .unwrap_or(piece.span.to);
                let beat = self.beat(piece, duration, Span { from: at, to });
                at = to;
                beat
            })
            .collect()
    }

    fn beat(&mut self, piece: &Piece, duration: &Duration, span: Span) -> Beat {
        let mut beat = Beat {
            kind: if piece.notes.is_empty() {
                BeatKind::Rest
            } else {
                BeatKind::Notes
            },
            duration: duration.clone(),
            ..Beat::default()
        };
        let mut texts = Vec::new();
        while let Some((_, text)) = self
            .marks
            .texts
            .get(self.next_text)
            .filter(|(at, _)| *at < span.to)
        {
            texts.push(text.as_str());
            self.next_text += 1;
        }
        beat.text = texts.join(tbt::BETWEEN_TEXTS);

        let struck = piece.notes.iter().map(|&n| &self.played[n]);
        for note in struck.clone().filter(|n| n.at == span.from) {
            beat.effects.technique = beat.effects.technique.or(note.technique);
            if note.whammy {
                beat.effects.whammy = Some(notes::dip());
            }
            if note.dynamic != self.dynamic {
                self.dynamic = note.dynamic;
                beat.effects.dynamic = Some(note.dynamic);
            }
        }
        if beat.effects.technique == Some(BeatTechnique::Tap) && self.percussion {
            beat.effects.technique = None;
        }
        // Highest string first, as OxiGuitar has them; drums by their sound,
        // since which string holds one means nothing.
        let mut order: Vec<(NotePlace, &Played)> = struck.map(|n| (self.place(n), n)).collect();
        order.sort_by_key(|(place, n)| match place {
            NotePlace::Pitched(key) => std::cmp::Reverse(usize::from(key.0)),
            NotePlace::Fretted { .. } => std::cmp::Reverse(n.string),
        });
        for (place, note) in order {
            // Two drum strings can hold the same sound.
            if !beat.notes.iter().any(|n| n.place == place) {
                beat.notes.push(note_at(note, place, span));
            }
        }
        if let Some(direction) = self.marks.strokes.get(&span.from) {
            // A strum for a chord, a pick's direction for one note.
            match beat.notes.len() {
                0 => {}
                1 => beat.effects.pick_stroke = Some(*direction),
                _ => {
                    beat.effects.stroke = Some(Stroke {
                        direction: *direction,
                        speed: oxiguitar_model::NoteValue::Sixteenth,
                    });
                }
            }
        }
        beat
    }

    fn place(&self, note: &Played) -> NotePlace {
        let track = self.part.track;
        if self.percussion {
            let open = track.open.get(note.string).copied().unwrap_or(0);
            let key = open + i16::from(track.transpose) + i16::from(note.fret);
            return NotePlace::Pitched(Pitch(u8::try_from(key.clamp(0, 127)).unwrap_or(0)));
        }
        NotePlace::Fretted {
            string: u8::try_from(track.open.len().saturating_sub(note.string)).unwrap_or(1),
            fret: note.fret,
        }
    }
}

/// `note` as written in the beat of `span`: struck there, or tied to its
/// last piece. What it does as it ends goes on its last one.
fn note_at(note: &Played, place: NotePlace, span: Span) -> Note {
    let struck = note.at == span.from;
    let mut effects = if struck {
        note.effects.clone()
    } else {
        NoteEffects {
            let_ring: note.effects.let_ring,
            vibrato: note.effects.vibrato,
            dead: note.effects.dead,
            ghost: note.effects.ghost,
            ..NoteEffects::default()
        }
    };
    if note.written_to == span.to {
        effects.hammer_pull = note.hammer;
        effects.slides.extend(note.slides.iter().copied());
    }
    Note {
        place,
        tie: !struck,
        dynamic: note.dynamic,
        effects,
        spelling: None,
        plugins: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_are_words_one_blank_apart() {
        let line = b"\0Verse 1\0\0Am\0\0\0\xe9";
        assert_eq!(
            phrases(line.iter().copied(), |_| false),
            [
                (1, "Verse 1".to_owned()),
                (10, "Am".to_owned()),
                (15, "é".to_owned())
            ]
        );
        assert!(phrases([0, b' ', 0].into_iter(), |_| false).is_empty());
    }

    #[test]
    fn long_texts_go_on_in_the_next_bar() {
        let read = |line: &str| phrases(line.bytes(), |i| i.is_multiple_of(16));
        let short = "Variation 3, slower";
        assert_eq!(read(short), [(0, short.to_owned())]);
        // "comments" reaches into the second bar whole; "below" is all in it.
        assert_eq!(
            read("read the comments below for the fingering"),
            [
                (0, "read the comments".to_owned()),
                (18, "below for the".to_owned()),
                (32, "fingering".to_owned())
            ]
        );
        assert_eq!(
            read(&"PAMI".repeat(10)),
            [
                (0, "PAMI".repeat(4)),
                (16, "PAMI".repeat(4)),
                (32, "PAMI".repeat(2))
            ]
        );
    }
}
