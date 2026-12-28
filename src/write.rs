// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! OxiGuitar's score as a TabIt file: every staff a track with one grid of
//! spaces, its voices together on it, each note where it is struck and a
//! stop where it ends by itself. What TabIt can't hold is named.

use std::collections::BTreeMap;
use std::ops::Range;

use oxiguitar_model::{
    Beat, BeatKind, BeatTechnique, Dynamic, Harmonic, MasterBar, Note, NotePlace, Pitch, Ratio,
    Score, Slide, Staff, StrokeDirection, Track, Voice, drums,
};
use oxiguitar_play::order::playing_order;

use crate::grid;
use crate::instruments::program_name;
use crate::log::{Log, place};
use crate::loudness;
use crate::notes::{FULL_BEND, MAX_BEND, height};
use crate::stream::encode;
use crate::tbt::{
    self, Change, ChangeKind, FRET, MAX_SPACES, MAX_TRACKS, MUTED, STOP, STRINGS, Space, TEMPOS,
};
use crate::time::signature;

/// The highest fret, or drum key, a cell holds.
const MAX_FRET: u8 = 99;
/// The strings of a drum track, all tuned to 0 so that frets are keys.
const DRUM_STRINGS: usize = 6;

pub(crate) fn file(score: &Score, log: &mut Log) -> tbt::File {
    let bars = bars(score, log);
    let staves: Vec<(usize, &Track, &Staff)> = score
        .tracks
        .iter()
        .enumerate()
        .flat_map(|(i, t)| t.staves.iter().map(move |s| (i, t, s)))
        .collect();
    if staves.len() > MAX_TRACKS {
        log.lost(
            "TabIt holds 15 tracks: the others are left out",
            format!("track {}", staves[MAX_TRACKS].0 + 1),
        );
    }
    name_losses(score, log);
    let empty = (Track::default(), Staff::default());
    // The first track holds the tempo, so its spaces have a place for each.
    let tempos: Vec<Ratio> = bars.iter().flat_map(Bar::tempo_places).collect();
    let mut tracks: Vec<tbt::Track> = staves
        .iter()
        .take(MAX_TRACKS)
        .enumerate()
        .map(|(i, &(number, track, staff))| {
            let tempos = if i == 0 { &tempos[..] } else { &[] };
            Part::new(number, track, staff, &bars).write(tempos, log)
        })
        .collect();
    if tracks.is_empty() {
        // TabIt has no song without a track.
        tracks.push(Part::new(0, &empty.0, &empty.1, &bars).write(&tempos, log));
    }
    shared_marks(&bars, &mut tracks[0], log);
    tbt::File {
        tempo: tempo(score.initial_tempo, log),
        bars: bars.iter().map(|b| b.lines).collect(),
        tracks,
        texts: texts(score),
        damaged: false,
    }
}

fn tempo(bpm: f64, log: &mut Log) -> u16 {
    let (low, high) = (f64::from(*TEMPOS.start()), f64::from(*TEMPOS.end()));
    let whole = bpm.round().clamp(low, high);
    if (whole - bpm).abs() > 1e-3 {
        log.lost(
            "Tempos are written as whole numbers from 30 to 500",
            "the whole song",
        );
    }
    whole as u16
}

/// The header, and in the comment every line TabIt has no field for.
fn texts(score: &Score) -> tbt::Texts {
    let info = &score.info;
    let named = [
        ("Subtitle", &info.subtitle),
        ("Words", &info.words),
        ("Music", &info.music),
        ("Copyright", &info.copyright),
        ("Instructions", &info.instructions),
    ];
    let lines: Vec<String> = named
        .into_iter()
        .filter(|(_, text)| !text.trim().is_empty())
        .map(|(name, text)| format!("{name}: {}", text.trim()))
        .chain(info.notices.iter().cloned())
        .collect();
    tbt::Texts {
        title: info.title.clone(),
        artist: info.artist.clone(),
        album: info.album.clone(),
        transcriber: info.transcriber.clone(),
        // Windows' line ends, as TabIt's comment window has.
        comment: lines.join("\n").replace("\r\n", "\n").replace('\n', "\r\n"),
    }
}

/// A bar of the file.
#[derive(Clone, Copy, Debug)]
struct Bar<'a> {
    /// The score's bar it is, from 0.
    index: usize,
    master: &'a MasterBar,
    /// Where it starts, in whole notes.
    from: Ratio,
    lines: tbt::Bar,
}

impl Bar<'_> {
    fn to(&self) -> Ratio {
        self.from + sixteenths(self.lines.spaces)
    }

    fn tempo_places(&self) -> impl Iterator<Item = Ratio> {
        let changes = self.master.tempo_changes.iter();
        changes.filter_map(|c| self.from.checked_add(c.position))
    }
}

fn sixteenths(n: u32) -> Ratio {
    Ratio::new(i64::from(n), 16).unwrap_or(Ratio::ZERO)
}

/// The bars in the order they are written: the score's, or the order they
/// play in when that takes endings or jumps, which TabIt doesn't have.
fn bars<'a>(score: &'a Score, log: &mut Log) -> Vec<Bar<'a>> {
    let masters = &score.master_bars;
    let jumps = masters
        .iter()
        .any(|m| m.alternate_endings != 0 || !m.directions.is_empty());
    let order: Vec<usize> = if jumps {
        log.note(
            "TabIt has no endings, codas or jumps: the song is written out in full, as it plays",
            "the whole song",
        );
        playing_order(masters).iter().map(|v| v.bar).collect()
    } else {
        (0..masters.len()).collect()
    };
    let mut out: Vec<Bar<'a>> = Vec::with_capacity(order.len());
    let mut from = Ratio::ZERO;
    let mut total = 0u32;
    let mut double = false;
    for index in order {
        let master = &masters[index];
        let len = length(score, index, master);
        let spaces = (len.numer() * 16).div_euclid(len.denom());
        let exact = Ratio::new(spaces, 16) == Some(len);
        let spaces = u32::try_from(spaces).unwrap_or(0) + u32::from(!exact);
        if !exact {
            log.note(
                "Bars that end inside a sixteenth are written up to its end",
                format!("bar {}", index + 1),
            );
        }
        total += spaces;
        if total as usize > MAX_SPACES {
            log.lost(
                "TabIt holds 32000 sixteenths: the bars after them are left out",
                format!("bar {}", index + 1),
            );
            break;
        }
        out.push(Bar {
            index,
            master,
            from,
            lines: tbt::Bar {
                spaces,
                double,
                opens: master.repeat_start && !jumps,
                closes: master
                    .repeat_end
                    .filter(|times| *times > 1 && !jumps)
                    .map(|times| times - 1),
            },
        });
        double = master.double_bar;
        from = from + sixteenths(spaces);
    }
    if out.is_empty() {
        // Neither has TabIt a song without a bar.
        static EMPTY: std::sync::LazyLock<MasterBar> = std::sync::LazyLock::new(MasterBar::default);
        out.push(Bar {
            index: 0,
            master: &EMPTY,
            from: Ratio::ZERO,
            lines: tbt::Bar {
                spaces: 16,
                ..tbt::Bar::default()
            },
        });
    }
    out
}

/// How long a bar plays: its time signature, or longer if a voice is. At
/// least a sixteenth.
fn length(score: &Score, index: usize, master: &MasterBar) -> Ratio {
    let signature = if master.free_time {
        None
    } else {
        master.expected_length()
    };
    score
        .tracks
        .iter()
        .flat_map(|t| &t.staves)
        .filter_map(|s| s.bars.get(index))
        .flat_map(|b| &b.voices)
        .filter_map(Voice::length)
        .chain(signature)
        .fold(sixteenths(1), Ratio::max)
}

/// A note as TabIt has it: a cell, and how long it sounds.
#[derive(Clone, Copy, Debug)]
struct Strike<'a> {
    /// 0 for the lowest string.
    string: usize,
    value: u8,
    at: Ratio,
    /// Where it was written to end, ties included.
    end: Ratio,
    rings: bool,
    note: &'a Note,
    /// The last note tied to it, or itself: how it leaves is there.
    last: &'a Note,
    beat: &'a Beat,
    bar: usize,
}

/// A staff being written.
struct Part<'a> {
    /// Its track, from 0.
    number: usize,
    track: &'a Track,
    staff: &'a Staff,
    bars: &'a [Bar<'a>],
    /// The open strings, lowest first.
    open: Vec<i16>,
    drums: bool,
}

impl<'a> Part<'a> {
    fn new(number: usize, track: &'a Track, staff: &'a Staff, bars: &'a [Bar<'a>]) -> Part<'a> {
        let drums = track.instrument.percussion;
        let open: Vec<i16> = if drums {
            vec![0; DRUM_STRINGS]
        } else if staff.tuning.is_empty() {
            let mut open: Vec<i16> = Staff::standard_guitar_tuning()
                .iter()
                .map(|p| i16::from(p.0))
                .collect();
            open.reverse();
            open
        } else {
            let strings = staff.tuning.iter().take(STRINGS);
            strings.rev().map(|p| i16::from(p.0)).collect()
        };
        Part {
            number,
            track,
            staff,
            bars,
            open,
            drums,
        }
    }

    /// `tempos` are places it needs a space at besides its notes'.
    fn write(&self, tempos: &[Ratio], log: &mut Log) -> tbt::Track {
        if self.staff.tuning.len() > STRINGS {
            log.lost(
                "TabIt has at most eight strings: the lowest others, and their notes, are left out",
                format!("track {}", self.number + 1),
            );
        }
        let strikes = self.strikes(log);
        let next_on_string = next_on_string(&strikes);
        let end = self.bars.last().map_or(Ratio::ZERO, Bar::to);
        // The next strike on any string, or the song's end.
        let mut next_column = vec![end; strikes.len()];
        for i in (1..strikes.len()).rev() {
            next_column[i - 1] = if strikes[i].at > strikes[i - 1].at {
                strikes[i].at
            } else {
                next_column[i]
            };
        }
        // Notes that all end by the next one are what TabIt plays when it
        // doesn't let them ring; otherwise each needs its own stop. So does
        // one held over a whole bar, or it reads back as a rest there.
        let rings = self.drums
            || strikes
                .iter()
                .zip(&next_column)
                .any(|(s, next)| s.rings || s.end > *next || self.fills_a_bar(s));
        let stops: Vec<Option<Ratio>> = strikes
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let ended_by = if rings {
                    next_on_string[i].map_or(end, |n| strikes[n].at)
                } else {
                    next_column[i]
                };
                (!self.drums && !s.rings && s.end < ended_by).then_some(s.end)
            })
            .collect();

        let mut grid = Grid::new(
            self.bars,
            strikes
                .iter()
                .map(|s| s.at)
                .chain(stops.iter().flatten().copied())
                .chain(tempos.iter().copied()),
        );
        let mut spaces = Vec::with_capacity(strikes.len());
        for s in &strikes {
            let i = grid.nearest(s.at);
            if grid.places[i] != s.at {
                log.note(
                    "Notes at places too fine for TabIt are moved to the nearest space",
                    place(s.bar, self.number),
                );
            }
            let cell = &mut grid.spaces[i].notes[s.string];
            if *cell == 0 {
                *cell = s.value;
            }
            spaces.push(i);
        }
        for (s, stop) in strikes.iter().zip(&stops) {
            if let Some(at) = stop {
                let i = grid.nearest(*at);
                let cell = &mut grid.spaces[i].notes[s.string];
                if *cell == 0 {
                    *cell = STOP;
                }
            }
        }

        let volume = (self.track.mix.volume.clamp(0.0, 1.0) * 127.0).round() as u8;
        let mut changes = self.changes(&strikes, &spaces, volume, log);
        changes.sort_by_key(|c| c.space);
        let mut effects = Effects {
            part: self,
            strikes: &strikes,
            spaces: &spaces,
            next: &next_on_string,
            stops: &stops,
            grid: &mut grid,
            log,
        };
        effects.write();
        self.texts(&mut grid, log);

        let capo = i8::try_from(self.staff.capo).unwrap_or(0);
        tbt::Track {
            open: self.open.clone(),
            program: self.track.instrument.midi_program & 0x7f,
            rings,
            volume,
            pan: (self.track.mix.pan.clamp(-1.0, 1.0) * 63.0 + 64.0).round() as u8,
            transpose: if self.drums { 0 } else { capo },
            channel: self.drums.then_some(9),
            drums: self.drums,
            sound: tbt::Sound::default(),
            spaces: grid.spaces,
            changes,
        }
    }

    /// Whether `strike` sounds from before a bar to its end or later.
    fn fills_a_bar(&self, strike: &Strike<'_>) -> bool {
        let next = self.bars.partition_point(|b| b.from <= strike.at);
        self.bars.get(next).is_some_and(|b| b.to() <= strike.end)
    }

    /// Every note the staff strikes, in order, ties joined.
    fn strikes(&self, log: &mut Log) -> Vec<Strike<'a>> {
        let mut out: Vec<Strike<'a>> = Vec::new();
        // The strings struck at each place, as bits.
        let mut taken: BTreeMap<Ratio, u8> = BTreeMap::new();
        // The last strike of each voice on each string.
        let mut latest: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for bar in self.bars {
            let Some(music) = self.staff.bars.get(bar.index) else {
                continue;
            };
            for (v, voice) in music.voices.iter().enumerate() {
                let mut at = bar.from;
                for beat in &voice.beats {
                    if beat.grace.is_some() {
                        log.lost("Grace notes aren't kept", place(bar.index, self.number));
                        continue;
                    }
                    let Some(end) = beat.duration.length().and_then(|l| at.checked_add(l)) else {
                        break;
                    };
                    if beat.kind == BeatKind::Notes {
                        for note in &beat.notes {
                            let used = taken.entry(at).or_default();
                            let tied = note.tie.then(|| self.tied(note, v, &latest, &out, at));
                            if let Some(n) = tied.flatten() {
                                out[n].end = end;
                                out[n].rings |= rings(note, beat);
                                out[n].last = note;
                                *used |= 1 << out[n].string;
                                continue;
                            }
                            let Some((string, value)) = self.cell(note, *used) else {
                                log.lost(
                                    "Notes no string can play, or two at once on one string, are left out",
                                    place(bar.index, self.number),
                                );
                                continue;
                            };
                            *used |= 1 << string;
                            latest.insert((v, string), out.len());
                            out.push(Strike {
                                string,
                                value,
                                at,
                                end,
                                rings: rings(note, beat),
                                note,
                                last: note,
                                beat,
                                bar: bar.index,
                            });
                        }
                    }
                    at = end;
                }
            }
        }
        out.sort_by_key(|s| (s.at, s.string));
        out
    }

    /// The strike `note` is tied to: the voice's last on its string (or at
    /// its pitch), still sounding when the note starts.
    fn tied(
        &self,
        note: &Note,
        voice: usize,
        latest: &BTreeMap<(usize, usize), usize>,
        strikes: &[Strike<'_>],
        at: Ratio,
    ) -> Option<usize> {
        latest
            .range((voice, 0)..(voice, STRINGS))
            .map(|(_, n)| *n)
            .find(|&n| strikes[n].end == at && strikes[n].note.place == note.place)
    }

    /// The string and value of a note, given the strings already `used` at
    /// its place. A drum goes on the string of its line of drum tablature, a
    /// note with only a pitch on the highest string that reaches it.
    fn cell(&self, note: &Note, used: u8) -> Option<(usize, u8)> {
        let free = |s: &usize| used & (1 << s) == 0;
        let (string, fret) = match note.place {
            NotePlace::Fretted { string, fret } => {
                let string = self.open.len().checked_sub(usize::from(string))?;
                (
                    Some(string).filter(|s| *s < self.open.len() && free(s))?,
                    fret,
                )
            }
            NotePlace::Pitched(Pitch(key)) if self.drums => {
                let line = usize::from(drums::element(Pitch(key)).line);
                let usual = DRUM_STRINGS.saturating_sub(line);
                let string = Some(usual)
                    .into_iter()
                    .chain((0..DRUM_STRINGS).rev())
                    .find(free)?;
                (string, key)
            }
            NotePlace::Pitched(Pitch(key)) => {
                let frets = |s: usize| {
                    let fret = i16::from(key) - i16::from(self.staff.capo) - self.open[s];
                    u8::try_from(fret).ok().filter(|f| *f <= 24)
                };
                (0..self.open.len())
                    .rev()
                    .filter(free)
                    .find_map(|s| Some((s, frets(s)?)))?
            }
        };
        if note.effects.dead && !self.drums {
            return Some((string, MUTED));
        }
        (fret <= MAX_FRET).then_some((string, FRET + fret))
    }

    /// Changes of loudness, as volumes, and strums and pick strokes.
    fn changes(
        &self,
        strikes: &[Strike<'_>],
        spaces: &[usize],
        volume: u8,
        log: &mut Log,
    ) -> Vec<Change> {
        let mut out = Vec::new();
        let mut current = Dynamic::F;
        for column in strikes
            .iter()
            .zip(spaces)
            .collect::<Vec<_>>()
            .chunk_by(|a, b| a.1 == b.1)
        {
            let (first, space) = column[0];
            let dynamic = first.note.dynamic;
            if column.iter().any(|(s, _)| s.note.dynamic != dynamic) {
                log.lost(
                    "Notes struck together are all as loud as the lowest of them",
                    place(first.bar, self.number),
                );
            }
            if dynamic != current {
                let value = loudness::volume(dynamic, volume);
                if loudness::dynamic(value, volume) != dynamic {
                    log.lost(
                        "The loudest notes of a track already near full volume are written softer",
                        place(first.bar, self.number),
                    );
                }
                out.push(Change {
                    space: *space,
                    kind: ChangeKind::Volume,
                    value: u16::from(value),
                });
                current = dynamic;
            }
            let fx = &first.beat.effects;
            let direction = fx
                .stroke
                .map(|s| s.direction)
                .or(fx.pick_stroke)
                .or(fx.arpeggio);
            if let Some(direction) = direction {
                out.push(Change {
                    space: *space,
                    kind: match direction {
                        StrokeDirection::Down => ChangeKind::StrokeDown,
                        StrokeDirection::Up => ChangeKind::StrokeUp,
                    },
                    value: 0,
                });
            }
        }
        out
    }

    /// The beats' texts and chord names, on the lines of text.
    fn texts(&self, grid: &mut Grid, log: &mut Log) {
        let mut texts: Vec<(Range<usize>, usize, &str)> = Vec::new();
        for bar in self.bars {
            for voice in self
                .staff
                .bars
                .get(bar.index)
                .iter()
                .flat_map(|b| &b.voices)
            {
                let mut at = bar.from;
                for beat in voice.beats.iter().filter(|b| b.grace.is_none()) {
                    let Some(end) = beat.duration.length().and_then(|l| at.checked_add(l)) else {
                        break;
                    };
                    let under = under(&grid.places, at, end);
                    at = end;
                    let chord = beat.chord.and_then(|c| self.track.chords.get(c));
                    let chord = chord.map_or("", |c| c.name.as_str());
                    texts.extend(
                        [chord, beat.text.as_str()]
                            .into_iter()
                            .flat_map(|t| t.split(tbt::BETWEEN_TEXTS))
                            .filter(|t| !t.trim().is_empty())
                            .map(|t| (under.clone(), bar.index, t)),
                    );
                }
            }
        }
        texts.sort_by_key(|(under, ..)| under.start);
        // Texts of one beat are read in the order of their places.
        let mut last = (usize::MAX, (0, 0));
        for (under, bar, text) in texts {
            let after = (last.0 == under.start).then_some(last.1);
            if let Some(written) = write_text(&mut grid.spaces, under.clone(), after, text) {
                last = (under.start, written);
            } else {
                log.lost(
                    "Texts too close to the ones before them, or to the song's end, aren't kept",
                    place(bar, self.number),
                );
            }
        }
    }
}

fn rings(note: &Note, beat: &Beat) -> bool {
    note.effects.let_ring || beat.effects.let_ring
}

/// For each strike, the next one on its string.
fn next_on_string(strikes: &[Strike<'_>]) -> Vec<Option<usize>> {
    let mut latest = [None; STRINGS];
    let mut out = vec![None; strikes.len()];
    for (i, s) in strikes.iter().enumerate().rev() {
        out[i] = latest[s.string].replace(i);
    }
    out
}

/// A track's spaces, and where each one starts, in whole notes.
struct Grid {
    spaces: Vec<Space>,
    places: Vec<Ratio>,
}

impl Grid {
    /// The spaces of every bar, one at each of `points` where they can be.
    fn new(bars: &[Bar<'_>], points: impl Iterator<Item = Ratio>) -> Grid {
        let mut points: Vec<Ratio> = points.collect();
        points.sort_unstable();
        points.dedup();
        let mut grid = Grid {
            spaces: Vec::new(),
            places: Vec::new(),
        };
        let sixteen = Ratio::from_integer(16);
        for bar in bars {
            let first = points.partition_point(|p| *p < bar.from);
            let last = points.partition_point(|p| *p < bar.to());
            let inside: Vec<Ratio> = points[first..last]
                .iter()
                .filter_map(|p| p.checked_sub(bar.from)?.checked_mul(sixteen))
                .collect();
            for (at, time) in grid::cells(bar.lines.spaces, &inside) {
                grid.places.push(bar.from + at * sixteenths(1));
                grid.spaces.push(Space {
                    time,
                    ..Space::default()
                });
            }
        }
        grid
    }

    /// The space starting nearest `at`.
    fn nearest(&self, at: Ratio) -> usize {
        let i = holding(&self.places, at);
        match self.places.get(i + 1) {
            Some(next) if *next - at < at - self.places[i] => i + 1,
            _ => i,
        }
    }
}

/// The spaces starting between two places; the one the first is in if none
/// does.
fn under(places: &[Ratio], from: Ratio, to: Ratio) -> Range<usize> {
    let first = places.partition_point(|p| *p < from);
    let last = places.partition_point(|p| *p < to);
    if first < last {
        first..last
    } else {
        let at = holding(places, from);
        at..at + 1
    }
}

/// The space `at` is in: the last starting at or before it.
fn holding(places: &[Ratio], at: Ratio) -> usize {
    places.partition_point(|p| *p <= at).saturating_sub(1)
}

/// Writes `text` on one of the two lines, a character a space, from the
/// first of the spaces `at` with room for it: a beat's text may start
/// anywhere under the beat. It keeps two blanks from the text before it, or
/// one, or none if that is all there is: a long text broken up at the bar
/// lines goes back together that way. Returns the space and the line it
/// starts at, past `after` if given; `None` if it fits nowhere.
fn write_text(
    spaces: &mut [Space],
    at: Range<usize>,
    after: Option<(usize, usize)>,
    text: &str,
) -> Option<(usize, usize)> {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (bytes, _) = encode(&words);
    let free = |line: usize, from: usize, blanks: usize| {
        let cells = spaces.get(from.saturating_sub(blanks)..from + bytes.len());
        cells.is_some_and(|c| c.iter().all(|s| s.text[line] == 0))
    };
    let found = [2, 1, 0].into_iter().find_map(|blanks| {
        (0..2).find_map(|line| {
            let from = at
                .clone()
                .find(|&from| Some((from, line)) > after && free(line, from, blanks))?;
            Some((from, line))
        })
    });
    let (from, line) = found?;
    for (space, byte) in spaces[from..].iter_mut().zip(bytes) {
        space.text[line] = byte;
    }
    found
}

/// A track's effects being written.
struct Effects<'a, 'b> {
    part: &'a Part<'a>,
    strikes: &'a [Strike<'a>],
    /// Each strike's space.
    spaces: &'a [usize],
    next: &'a [Option<usize>],
    stops: &'a [Option<Ratio>],
    grid: &'b mut Grid,
    log: &'b mut Log,
}

impl Effects<'_, '_> {
    /// One effect fits beside a note. The ones that lead to another note go
    /// first, since they say how the music is played; the rest only colour
    /// a note.
    fn write(&mut self) {
        for i in 0..self.strikes.len() {
            self.joining(i);
        }
        for i in 0..self.strikes.len() {
            self.colouring(i);
        }
    }

    /// Puts `effect` beside strike `i`.
    fn beside(&mut self, i: usize, effect: u8) {
        let s = &self.strikes[i];
        let cell = &mut self.grid.spaces[self.spaces[i]].effects[s.string];
        if *cell == 0 {
            *cell = effect;
        } else if *cell != effect {
            self.log.lost(
                "TabIt holds one effect a note: a second one is left out",
                place(s.bar, self.part.number),
            );
        }
    }

    /// Puts `effects` in the first empty spaces after strike `i`, before
    /// anything else happens on its string. False if there aren't enough.
    fn after(&mut self, i: usize, effects: &[u8]) -> bool {
        let string = self.strikes[i].string;
        let rest = &mut self.grid.spaces[self.spaces[i] + 1..];
        let until = rest.iter().position(|s| s.notes[string] != 0);
        let until = until.unwrap_or(rest.len());
        let quiet = &mut rest[..until];
        let Some(first) = quiet
            .windows(effects.len())
            .position(|w| w.iter().all(|s| s.effects[string] == 0))
        else {
            return false;
        };
        for (space, effect) in quiet[first..].iter_mut().zip(effects) {
            space.effects[string] = *effect;
        }
        true
    }

    /// The next note on the string and how many frets up it is, when strike
    /// `i` lasts right up to it.
    fn meeting(&self, i: usize) -> Option<(usize, i32)> {
        let next = self.next[i]?;
        let (a, b) = (&self.strikes[i], &self.strikes[next]);
        (a.end == b.at).then(|| (next, i32::from(b.value) - i32::from(a.value)))
    }

    /// How many frets below strike `i` the note leading right up to it is,
    /// 0 for none: an effect beside `i` that joins notes is read as theirs.
    fn rise_to(&self, i: usize) -> i32 {
        let string = self.strikes[i].string;
        let before = self.strikes[..i].iter().rposition(|s| s.string == string);
        before
            .and_then(|b| self.meeting(b))
            .map_or(0, |(_, frets)| frets)
    }

    /// How a note comes in, and how it goes to the next.
    fn joining(&mut self, i: usize) {
        let s = self.strikes[i];
        let at = place(s.bar, self.part.number);
        let mut lost = false;
        if s.last.effects.hammer_pull {
            match self.next[i].filter(|_| self.stops[i].is_none()) {
                Some(next) => {
                    let up = self.strikes[next].value >= s.value;
                    self.beside(next, if up { b'h' } else { b'p' });
                }
                None => lost = true,
            }
        }
        let slides = s.note.effects.slides.iter();
        let leaving = s
            .last
            .effects
            .slides
            .iter()
            .filter(|_| !std::ptr::eq(s.note, s.last));
        for slide in slides.chain(leaving) {
            let meeting = self.meeting(i);
            match slide {
                Slide::Shift | Slide::Legato => match meeting.filter(|(_, up)| *up != 0) {
                    Some((next, up)) => self.beside(next, if up > 0 { b'/' } else { b'\\' }),
                    None => lost = true,
                },
                // Read back as a slide between the notes if they meet that way.
                Slide::OutUp if meeting.is_none_or(|(_, up)| up <= 0) => {
                    lost |= !self.after(i, b"/");
                }
                Slide::OutDown if meeting.is_none_or(|(_, up)| up >= 0) => {
                    lost |= !self.after(i, b"\\");
                }
                Slide::InFromBelow if self.rise_to(i) <= 0 => self.beside(i, b'/'),
                Slide::InFromAbove if self.rise_to(i) >= 0 => self.beside(i, b'\\'),
                _ => lost = true,
            }
        }
        if let Some(bend) = &s.note.effects.bend {
            let released = bend.points.last().is_some_and(|p| p.cents < height(bend));
            // What the reader makes of it: up to a higher note, or a tone.
            let read_as = match self.meeting(i) {
                Some((_, frets)) if (1..=MAX_BEND).contains(&frets) => 100 * frets,
                _ => FULL_BEND,
            };
            if height(bend) != read_as {
                self.log.lost(
                    "TabIt doesn't say how far a string is bent: every bend is written alike",
                    at.clone(),
                );
            }
            let written = (released && self.after(i, b"br")) || self.after(i, b"b");
            if !written {
                // No room after it: beside the note it leads to, or its own.
                match self.meeting(i) {
                    Some((next, frets)) if 100 * frets == height(bend) => self.beside(next, b'b'),
                    _ if self.rise_to(i) <= 0 => self.beside(i, b'b'),
                    _ => lost = true,
                }
            }
        }
        if lost {
            self.log.lost(
                "Hammer-ons, slides and bends with no room or no next note to write them at are left out",
                at,
            );
        }
    }

    /// Puts `effect` beside strike `i`, or after it: these read the same.
    fn near(&mut self, i: usize, effect: u8) {
        let s = &self.strikes[i];
        let taken = self.grid.spaces[self.spaces[i]].effects[s.string] != 0;
        if !taken || !self.after(i, &[effect]) {
            self.beside(i, effect);
        }
    }

    fn colouring(&mut self, i: usize) {
        let s = self.strikes[i];
        let (fx, beat) = (&s.note.effects, &s.beat.effects);
        if fx.left_hand_tap {
            self.beside(i, b'h');
        }
        if fx.ghost {
            self.beside(i, b'(');
        }
        if let Some(technique) = beat.technique {
            if technique == BeatTechnique::Pop {
                self.log.note(
                    "Popped notes are written as slapped, the nearest TabIt has",
                    place(s.bar, self.part.number),
                );
            }
            let effect = if technique == BeatTechnique::Tap {
                b't'
            } else {
                b's'
            };
            self.near(i, effect);
        }
        if let Some(harmonic) = fx.harmonic {
            if !matches!(
                harmonic,
                Harmonic::Natural | Harmonic::Artificial { semitones: 12 }
            ) {
                self.log.lost(
                    "TabIt has one kind of harmonic: which kind it was isn't kept",
                    place(s.bar, self.part.number),
                );
            }
            self.near(i, b'<');
        }
        if beat.whammy.is_some() {
            self.near(i, b'w');
        }
        if fx.vibrato.or(beat.bridge_vibrato).is_some() {
            self.near(i, b'~');
        }
        if fx.tremolo_picking.or(beat.tremolo_picking).is_some() {
            self.near(i, b'{');
        }
    }
}

/// What the whole song shares and TabIt keeps on a track, the first: tempo
/// changes, and markers as text.
fn shared_marks(bars: &[Bar<'_>], track: &mut tbt::Track, log: &mut Log) {
    let mut places = Vec::with_capacity(track.spaces.len());
    let mut at = Ratio::ZERO;
    for space in &track.spaces {
        places.push(at);
        let (time, shared_by) = space.time;
        let len = Ratio::new(i64::from(time), 16 * i64::from(shared_by));
        at = at + len.unwrap_or(Ratio::ZERO);
    }
    for bar in bars {
        for change in &bar.master.tempo_changes {
            if change.linear {
                log.lost(
                    "Gradual tempo changes are written as sudden ones",
                    format!("bar {}", bar.index + 1),
                );
            }
            let Some(at) = bar.from.checked_add(change.position) else {
                continue;
            };
            track.changes.push(Change {
                space: holding(&places, at),
                kind: ChangeKind::Tempo,
                value: tempo(change.bpm, log),
            });
        }
        if let Some(marker) = &bar.master.marker {
            let text = format!("{} {}", marker.letter, marker.text);
            if !text.trim().is_empty()
                && write_text(
                    &mut track.spaces,
                    under(&places, bar.from, bar.to()),
                    None,
                    &text,
                )
                .is_none()
            {
                log.lost(
                    "Markers with no room beside the first track's texts aren't kept",
                    format!("bar {}", bar.index + 1),
                );
            }
        }
    }
    track.changes.sort_by_key(|c| c.space);
}

/// Names what a score has that a TabIt file has no place for at all.
fn name_losses(score: &Score, log: &mut Log) {
    for (b, master) in score.master_bars.iter().enumerate() {
        let at = || format!("bar {}", b + 1);
        let plain = master
            .expected_length()
            .and_then(|l| l.checked_mul(Ratio::from_integer(16)))
            .filter(|spaces| spaces.denom() == 1)
            .and_then(|spaces| u32::try_from(spaces.numer()).ok())
            .map(signature);
        if plain != Some(master.time_signature) || master.free_time {
            log.lost(
                "TabIt has no time signatures: bars keep their length, and 6/8 reads back as 3/4",
                at(),
            );
        }
        if master.key_signature.fifths != 0 {
            log.lost("Key signatures aren't kept", at());
        }
        if master.triplet_feel != Default::default() {
            log.lost("Triplet and dotted feels aren't kept", at());
        }
        if !master.fermatas.is_empty() {
            log.lost("Fermatas aren't kept", at());
        }
    }
    for (t, track) in score.tracks.iter().enumerate() {
        let at = || format!("track {}", t + 1);
        if track.mix.mute || track.mix.solo {
            log.lost("Mute and solo aren't kept", at());
        }
        let read_back = if track.instrument.percussion {
            "Drums"
        } else {
            program_name(track.instrument.midi_program)
        };
        if !track.name.is_empty() && track.name != read_back {
            log.lost("TabIt's tracks have no names", at());
        }
        if track.lyrics.iter().any(|l| !l.text.trim().is_empty()) {
            log.lost("Lyrics aren't kept", at());
        }
        if track
            .chords
            .iter()
            .any(|c| c.frets.iter().any(Option::is_some))
        {
            log.lost("Chord names are kept as text, without their diagrams", at());
        }
        for staff in &track.staves {
            for (b, bar) in staff.bars.iter().enumerate() {
                let used = |v: &&Voice| v.beats.iter().any(|b| !b.notes.is_empty());
                if bar.voices.iter().filter(used).count() > 1 {
                    log.note(
                        "TabIt has one voice: the others' notes are written in it",
                        place(b, t),
                    );
                }
                for beat in bar.voices.iter().flat_map(|v| &v.beats) {
                    name_beat_losses(beat, &place(b, t), log);
                }
            }
        }
    }
}

fn name_beat_losses(beat: &Beat, at: &str, log: &mut Log) {
    let fx = &beat.effects;
    if fx.fade.is_some() || beat.hairpin.is_some() || fx.wah.is_some() || fx.pedal.is_some() {
        log.lost("Fades, hairpins, wah-wah and pedal marks aren't kept", at);
    }
    if fx.rasgueado.is_some() || fx.golpe.is_some() || fx.pick_scrape.is_some() || fx.dead_slap {
        log.lost(
            "Rasgueados, golpes, pick scrapes and dead slaps aren't kept",
            at,
        );
    }
    if beat.slur || beat.barre.is_some() || beat.ottava.is_some() || beat.slash {
        log.lost("Slurs, barres, ottavas and slashes aren't kept", at);
    }
    for note in &beat.notes {
        let fx = &note.effects;
        if fx.palm_mute {
            log.lost("Palm mutes aren't kept", at);
        }
        if fx.accent.is_some() || fx.staccato {
            log.lost("Accents and staccato aren't kept", at);
        }
        if fx.trill.is_some() || fx.ornament.is_some() {
            log.lost("Trills and ornaments aren't kept", at);
        }
        if fx.left_finger.is_some() || fx.right_finger.is_some() {
            log.lost("Fingerings aren't kept", at);
        }
    }
}
