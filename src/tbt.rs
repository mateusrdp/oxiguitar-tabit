// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! A TabIt file as it is stored, every version turned into one form on the
//! way in: a header, the tracks' settings and the song's texts, then the
//! bars, and for each track a grid of spaces with a cell for every string.
//! After Brenton Bostick's description of the format
//! (<https://github.com/bostick/tabit-file-format>) and his tbt-parser for
//! the versions it leaves out; `docs/design.md` says what our own files
//! settled.

use crate::stream::{Input, deflate, inflate, put_runs, put_text};

/// The bytes of the header, before the settings.
const HEADER: usize = 64;
/// The spaces of every song before version 0x6f, whose header has no count.
const OLD_SPACES: usize = 4000;
/// The most spaces a track may have in TabIt.
pub(crate) const MAX_SPACES: usize = 32_000;
/// The most tracks a song may have in TabIt.
pub(crate) const MAX_TRACKS: usize = 15;
/// The strings a space has cells for.
pub(crate) const STRINGS: usize = 8;

/// Tempos TabIt takes, in quarter notes per minute.
pub(crate) const TEMPOS: std::ops::RangeInclusive<u16> = 30..=500;

/// The open strings a tuning of zeros gives, lowest first; the last two
/// have none, so their tuning is the pitch itself.
const OPEN: [i16; STRINGS] = [40, 45, 50, 55, 59, 64, 0, 0];
/// The same before version 0x6b, highest first.
const OLD_OPEN: [i16; 6] = [64, 59, 55, 50, 45, 40];

/// A cell's values: a fret is `FRET` and its number.
pub(crate) const FRET: u8 = 0x80;
/// A muted string, "x".
pub(crate) const MUTED: u8 = 0x11;
/// The string is stopped, "*".
pub(crate) const STOP: u8 = 0x12;

/// What keeps two texts apart, on TabIt's lines and in a beat's text: one
/// blank is only a space between words.
pub(crate) const BETWEEN_TEXTS: &str = "  ";

/// The header's flags: the first three are in every file since 0x6e, the
/// last when some spaces have a length of their own.
const FLAGS: u8 = 0x0b;
const HAS_TIMES: u8 = 0x10;

/// A bar's flags, since version 0x70.
const DOUBLE: u8 = 1;
const OPENS: u8 = 2;
const CLOSES: u8 = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct File {
    /// Quarter notes (four spaces) per minute.
    pub(crate) tempo: u16,
    pub(crate) bars: Vec<Bar>,
    pub(crate) tracks: Vec<Track>,
    pub(crate) texts: Texts,
    /// A checksum doesn't match what it covers.
    pub(crate) damaged: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Texts {
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) album: String,
    pub(crate) transcriber: String,
    pub(crate) comment: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bar {
    /// Its length, in spaces of a sixteenth.
    pub(crate) spaces: u32,
    /// A double line before it.
    pub(crate) double: bool,
    /// A repeat opens before it.
    pub(crate) opens: bool,
    /// A repeat closes after it, going back this many times.
    pub(crate) closes: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Track {
    /// The open strings' pitches, lowest first.
    pub(crate) open: Vec<i16>,
    /// General MIDI program.
    pub(crate) program: u8,
    /// A string rings until something happens on it; if not, until
    /// something happens on any string.
    pub(crate) rings: bool,
    /// The loudness of its notes, 0 to 127.
    pub(crate) volume: u8,
    /// 0 left, 64 the middle, 127 right.
    pub(crate) pan: u8,
    /// Semitones every note sounds above what is written.
    pub(crate) transpose: i8,
    /// MIDI channel, from 0; `None` for one of TabIt's choosing.
    pub(crate) channel: Option<u8>,
    pub(crate) drums: bool,
    /// Sound settings OxiGuitar has no place for.
    pub(crate) sound: Sound,
    pub(crate) spaces: Vec<Space>,
    /// In the order of their spaces.
    pub(crate) changes: Vec<Change>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sound {
    pub(crate) bank: u8,
    pub(crate) reverb: u8,
    pub(crate) chorus: u8,
    pub(crate) modulation: u8,
    /// In cents.
    pub(crate) pitch_bend: i16,
}

/// One column of the tablature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Space {
    /// What happens on each string, lowest first; 0 for nothing.
    pub(crate) notes: [u8; STRINGS],
    /// The effect beside each string's note, as TabIt's character.
    pub(crate) effects: [u8; STRINGS],
    /// A character of the line of text above, and of the one below.
    pub(crate) text: [u8; 2],
    /// Its length: `(2, 3)` is a space of three in the time of two.
    pub(crate) time: (u8, u8),
}

impl Default for Space {
    fn default() -> Self {
        Space {
            notes: [0; STRINGS],
            effects: [0; STRINGS],
            text: [0; 2],
            time: (1, 1),
        }
    }
}

/// A change to the track (tempo: to the song) at a space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) space: usize,
    pub(crate) kind: ChangeKind,
    pub(crate) value: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChangeKind {
    StrokeDown,
    StrokeUp,
    Tempo,
    Instrument,
    Volume,
    Pan,
    Chorus,
    Reverb,
    Modulation,
    PitchBend,
    /// One no description of the format names.
    Unknown,
}

impl ChangeKind {
    /// Their numbers since version 0x71, from 1.
    const NUMBERED: [ChangeKind; 10] = [
        ChangeKind::StrokeDown,
        ChangeKind::StrokeUp,
        ChangeKind::Tempo,
        ChangeKind::Instrument,
        ChangeKind::Volume,
        ChangeKind::Pan,
        ChangeKind::Chorus,
        ChangeKind::Reverb,
        ChangeKind::Modulation,
        ChangeKind::PitchBend,
    ];

    fn from_number(n: u16) -> ChangeKind {
        usize::from(n)
            .checked_sub(1)
            .and_then(|i| ChangeKind::NUMBERED.get(i))
            .copied()
            .unwrap_or(ChangeKind::Unknown)
    }

    /// `None` for [`ChangeKind::Unknown`], which can't be written.
    fn number(self) -> Option<u16> {
        let i = ChangeKind::NUMBERED.iter().position(|k| *k == self)?;
        u16::try_from(i + 1).ok()
    }

    /// Up to version 0x70 a change is a letter and a byte in its space; a
    /// small "t" is a tempo past what a byte holds.
    fn from_letter(letter: u8, value: u8) -> Option<(ChangeKind, u16)> {
        let value = u16::from(value);
        Some(match letter {
            0 => return None,
            b'D' => (ChangeKind::StrokeDown, 0),
            b'U' => (ChangeKind::StrokeUp, 0),
            b'T' => (ChangeKind::Tempo, value),
            b't' => (ChangeKind::Tempo, value + 250),
            b'I' => (ChangeKind::Instrument, value),
            b'V' => (ChangeKind::Volume, value),
            b'P' => (ChangeKind::Pan, value),
            b'C' => (ChangeKind::Chorus, value),
            b'R' => (ChangeKind::Reverb, value),
            _ => (ChangeKind::Unknown, value),
        })
    }
}

pub(crate) fn read(data: &[u8]) -> Result<File, String> {
    let mut header = Input::new(data, "the header");
    if header.bytes(3)? != b"TBT" {
        return Err("not a TabIt file".to_owned());
    }
    let version = header.u8()?;
    if !matches!(version, 0x65..=0x6b | 0x6e..=0x72) {
        return Err(format!(
            "a TabIt file of a version nobody has described ({version:#04x})"
        ));
    }
    let short_tempo = header.u8()?;
    let count = usize::from(header.u8()?);
    header.bytes(5)?; // The version again, as text.
    let flags = header.u8()?;
    header.bytes(28)?;
    let bar_count = usize::from(header.u16()?);
    let space_count = usize::from(header.u16()?);
    header.u16()?; // The last space with something in it.
    let long_tempo = header.u16()?;
    let packed_settings = header.u32()?;
    let content_sum = header.u32()?;
    let size = usize::try_from(header.u32()?).unwrap_or(usize::MAX);
    let header_sum = header.u32()?;

    // What follows the size the header gives (a download's padding) is not
    // the file's.
    let data = match data.get(..size) {
        Some(whole) if version >= 0x68 && size >= HEADER => whole,
        _ => data,
    };
    let damaged = version >= 0x68
        && (crc32fast::hash(&data[..HEADER - 4]) != header_sum
            || crc32fast::hash(&data[HEADER..]) != content_sum);

    let mut input = Input::new(&data[HEADER..], "the settings");
    let (settings, content);
    let (mut settings, mut content) = if version >= 0x6e {
        let packed = input.bytes(usize::try_from(packed_settings).unwrap_or(usize::MAX))?;
        settings = inflate(packed, "the settings")?;
        content = inflate(input.rest(), "the music")?;
        (
            Input::new(&settings, "the settings"),
            Input::new(&content, "the music"),
        )
    } else {
        (input, Input::new(&[], ""))
    };

    let layout = Layout {
        version,
        spaces: if version == 0x6f {
            space_count
        } else {
            OLD_SPACES
        },
    };
    let mut tracks = layout.settings(&mut settings, count)?;
    settings.about("the song's texts");
    let mut text = || settings.text(version >= 0x6e);
    let texts = if version >= 0x6e {
        Texts {
            title: text()?,
            artist: text()?,
            album: text()?,
            transcriber: text()?,
            comment: text()?,
        }
    } else {
        Texts {
            title: text()?,
            artist: text()?,
            comment: text()?,
            ..Texts::default()
        }
    };
    if version < 0x6e {
        // Before 0x6e nothing is packed: the music follows the settings.
        content = settings;
    }

    content.about("the bars");
    let bars = if version >= 0x70 {
        bars(&mut content, bar_count)?
    } else {
        bars_from_marks(&content.runs(layout.spaces)?)
    };
    for (t, track) in tracks.iter_mut().enumerate() {
        content.about(format!("the notes of track {}", t + 1));
        layout.notes(&mut content, track)?;
    }
    if version >= 0x70 && flags & HAS_TIMES != 0 {
        for (t, track) in tracks.iter_mut().enumerate() {
            content.about(format!("the time regions of track {}", t + 1));
            times(&mut content, track)?;
        }
    }
    if version >= 0x71 {
        for (t, track) in tracks.iter_mut().enumerate() {
            content.about(format!("the changes of track {}", t + 1));
            track.changes = changes(&mut content)?;
        }
    }
    Ok(File {
        tempo: if version >= 0x6e {
            long_tempo
        } else {
            u16::from(short_tempo)
        },
        bars,
        tracks,
        texts,
        damaged,
    })
}

/// What a version holds, and where.
#[derive(Clone, Copy, Debug)]
struct Layout {
    version: u8,
    /// Every track's spaces, before 0x70 gave each its own count.
    spaces: usize,
}

impl Layout {
    /// The strings a space has cells for.
    fn strings(self) -> usize {
        if self.version >= 0x6b { STRINGS } else { 6 }
    }

    /// Each track's settings. They are stored one setting at a time, every
    /// track's value of it together.
    fn settings(self, input: &mut Input<'_>, count: usize) -> Result<Vec<Track>, String> {
        /// `count` values, or as many zeros for a version without them.
        fn column<const N: usize>(
            input: &mut Input<'_>,
            count: usize,
            present: bool,
        ) -> Result<Vec<[u8; N]>, String> {
            if !present {
                return Ok(vec![[0; N]; count]);
            }
            Ok(input.bytes(N * count)?.as_chunks().0.to_vec())
        }
        let v = self.version;
        let counts: Vec<[u8; 4]> = column(input, count, v >= 0x70)?;
        let mut bytes = |present| column::<1>(input, count, present);
        let strings = bytes(true)?;
        let program = bytes(true)?;
        bytes(true)?; // A sound for muted notes, which TabIt doesn't use.
        let volume = bytes(true)?;
        let modulation = bytes(v >= 0x71)?;
        let pitch_bend: Vec<[u8; 2]> = column(input, count, v >= 0x71)?;
        let mut bytes = |present| column::<1>(input, count, present);
        let transpose = bytes(v >= 0x6e)?;
        let bank = bytes(v >= 0x6e)?;
        let reverb = bytes(v >= 0x6e)?;
        let chorus = bytes(v >= 0x6e)?;
        let pan = bytes(v >= 0x6b)?;
        bytes(v >= 0x6b)?; // The highest fret that may be typed.
        bytes(v >= 0x6a)?; // Whether tunings show as MIDI numbers.
        let channel = bytes(v >= 0x6a)?;
        bytes(true)?; // Whether the line of text above shows,
        bytes(true)?; // and the one below.
        let tuning = input.bytes(self.strings() * count)?;
        let drums = column::<1>(input, count, true)?;

        let mut total = 0usize;
        (0..count)
            .map(|t| {
                let spaces = if v >= 0x70 {
                    usize::try_from(u32::from_le_bytes(counts[t])).unwrap_or(usize::MAX)
                } else {
                    self.spaces
                };
                total = total.saturating_add(spaces);
                if total > 2 * MAX_TRACKS * MAX_SPACES {
                    return Err("the song is longer than any TabIt song".to_owned());
                }
                let strings = usize::from(strings[t][0]);
                if strings > self.strings() {
                    return Err(format!("track {} has {strings} strings", t + 1));
                }
                let tuning = tuning
                    .chunks(self.strings())
                    .nth(t)
                    .unwrap_or_default()
                    .iter()
                    .map(|&b| i16::from(b.cast_signed()));
                let open = if v >= 0x6b {
                    tuning.zip(OPEN).take(strings).map(|(a, b)| a + b).collect()
                } else {
                    let mut high_first: Vec<i16> = tuning
                        .zip(OLD_OPEN)
                        .take(strings)
                        .map(|(a, b)| a + b)
                        .collect();
                    high_first.reverse();
                    high_first
                };
                Ok(Track {
                    open,
                    program: program[t][0] & 0x7f,
                    rings: program[t][0] & 0x80 == 0,
                    volume: volume[t][0].min(127),
                    pan: if v >= 0x6b { pan[t][0].min(127) } else { 64 },
                    transpose: transpose[t][0].cast_signed(),
                    channel: (v >= 0x6a && channel[t][0] < 16).then_some(channel[t][0]),
                    drums: drums[t][0] != 0,
                    sound: Sound {
                        bank: bank[t][0],
                        reverb: reverb[t][0],
                        chorus: chorus[t][0],
                        modulation: modulation[t][0],
                        pitch_bend: i16::from_le_bytes(pitch_bend[t]),
                    },
                    spaces: vec![Space::default(); spaces],
                    changes: Vec::new(),
                })
            })
            .collect()
    }

    /// A track's cells, and up to 0x70 its changes, which are cells too: for
    /// each space, the strings, their effects, the change, both texts and
    /// the change's value.
    fn notes(self, input: &mut Input<'_>, track: &mut Track) -> Result<(), String> {
        let n = self.strings();
        let strings = track.open.len();
        let cells = input.runs(track.spaces.len() * (2 * n + 4))?;
        for (i, (space, cell)) in track
            .spaces
            .iter_mut()
            .zip(cells.chunks_exact(2 * n + 4))
            .enumerate()
        {
            for s in 0..strings {
                // The highest string is first before 0x6b.
                let to = if self.version >= 0x6b {
                    s
                } else {
                    strings - 1 - s
                };
                space.notes[to] = cell[s];
                space.effects[to] = cell[n + s];
            }
            space.text = [cell[2 * n + 1], cell[2 * n + 2]];
            if self.version <= 0x70
                && let Some((kind, value)) = ChangeKind::from_letter(cell[2 * n], cell[2 * n + 3])
            {
                track.changes.push(Change {
                    space: i,
                    kind,
                    value,
                });
            }
        }
        Ok(())
    }
}

/// The bars since 0x70: each one's length and what is at its lines. A
/// repeat that closes is with the bar it closes after, as every file we
/// have shows (a first ending of one bar opens and closes on two records).
fn bars(input: &mut Input<'_>, count: usize) -> Result<Vec<Bar>, String> {
    let mut total = 0u32;
    (0..count)
        .map(|_| {
            let spaces = input.u32()?;
            total = total.saturating_add(spaces);
            if total as usize > 2 * MAX_SPACES {
                return Err("the song is longer than any TabIt song".to_owned());
            }
            let flags = input.u8()?;
            let times = input.u8()?;
            Ok(Bar {
                spaces,
                double: flags & DOUBLE != 0,
                opens: flags & OPENS != 0,
                closes: (flags & CLOSES != 0).then_some(times.max(1)),
            })
        })
        .collect()
}

/// The bars before 0x70: a mark for each space, the kind of line in its low
/// four bits and a closing repeat's times in the others. Lines are after
/// their space, but a repeat opens before it.
fn bars_from_marks(marks: &[u8]) -> Vec<Bar> {
    let mut out = Vec::new();
    let mut bar = Bar::default();
    for mark in marks {
        let kind = mark & 0x0f;
        if kind == 3 {
            if bar.spaces > 0 {
                out.push(std::mem::take(&mut bar));
            }
            bar.opens = true;
        }
        bar.spaces += 1;
        if kind == 2 {
            bar.closes = Some((mark >> 4).max(1));
        }
        if matches!(kind, 1 | 2 | 4) {
            out.push(std::mem::take(&mut bar));
            bar.double = kind == 4;
        }
    }
    if bar.spaces > 0 {
        out.push(bar);
    }
    out
}

/// Each space's own length: how many spaces' time, and how many share it.
fn times(input: &mut Input<'_>, track: &mut Track) -> Result<(), String> {
    let pairs = input.runs(track.spaces.len() * 2)?;
    let (pairs, _) = pairs.as_chunks::<2>();
    for (space, &[time, shared_by]) in track.spaces.iter_mut().zip(pairs) {
        if time == 0 || shared_by == 0 {
            return Err("a time region has no length".to_owned());
        }
        space.time = (time, shared_by);
    }
    Ok(())
}

/// A track's changes since 0x71.
fn changes(input: &mut Input<'_>) -> Result<Vec<Change>, String> {
    let len = usize::try_from(input.u32()?).unwrap_or(usize::MAX);
    let mut list = Input::new(input.bytes(len)?, "a track's changes");
    let mut out = Vec::new();
    let mut space = 0usize;
    while !list.rest().is_empty() {
        space += usize::from(list.u16()?);
        let kind = ChangeKind::from_number(list.u16()?);
        list.u16()?; // Always 2.
        out.push(Change {
            space,
            kind,
            value: list.u16()?,
        });
    }
    Ok(out)
}

/// `file` in the form TabIt 2 saves its richest songs in (0x72), which is
/// the only one that takes several changes at one space. False if some
/// text had characters TabIt lacks, or was too long.
pub(crate) fn write(file: &File) -> (Vec<u8>, bool) {
    let tracks = &file.tracks;
    let mut settings = Vec::new();
    for t in tracks {
        let spaces = u32::try_from(t.spaces.len()).unwrap_or(u32::MAX);
        settings.extend_from_slice(&spaces.to_le_bytes());
    }
    let mut column = |value: &dyn Fn(&Track) -> u8| settings.extend(tracks.iter().map(value));
    let sound = |t: &Track| t.program | if t.rings { 0 } else { 0x80 };
    column(&|t| u8::try_from(t.open.len()).unwrap_or(u8::MAX));
    column(&sound);
    column(&|t| t.program);
    column(&|t| t.volume);
    column(&|t| t.sound.modulation);
    for t in tracks {
        settings.extend_from_slice(&t.sound.pitch_bend.to_le_bytes());
    }
    let mut column = |value: &dyn Fn(&Track) -> u8| settings.extend(tracks.iter().map(value));
    column(&|t| t.transpose.cast_unsigned());
    column(&|t| t.sound.bank);
    column(&|t| t.sound.reverb);
    column(&|t| t.sound.chorus);
    column(&|t| t.pan);
    // The highest fret that may be typed: 24, or 99 where one is higher.
    column(&|t| {
        let high = |s: &Space| s.notes.iter().any(|n| *n > FRET + 24);
        if t.drums || t.spaces.iter().any(high) {
            99
        } else {
            24
        }
    });
    column(&|t| u8::from(t.drums));
    column(&|t| t.channel.unwrap_or(u8::MAX));
    for line in 0..2 {
        column(&|t| u8::from(t.spaces.iter().any(|s| s.text[line] != 0)));
    }
    for t in tracks {
        for (s, base) in OPEN.iter().enumerate() {
            let tuning = t.open.get(s).map_or(0, |p| p - base);
            let tuning = i8::try_from(tuning).unwrap_or(0);
            settings.push(tuning.cast_unsigned());
        }
    }
    settings.extend(tracks.iter().map(|t| u8::from(t.drums)));
    let mut whole = true;
    let texts = &file.texts;
    for text in [
        &texts.title,
        &texts.artist,
        &texts.album,
        &texts.transcriber,
        &texts.comment,
    ] {
        whole &= put_text(&mut settings, text);
    }

    let mut content = Vec::new();
    for bar in &file.bars {
        content.extend_from_slice(&bar.spaces.to_le_bytes());
        let flag = |on, flag| if on { flag } else { 0 };
        content.push(
            flag(bar.double, DOUBLE) | flag(bar.opens, OPENS) | flag(bar.closes.is_some(), CLOSES),
        );
        content.push(bar.closes.unwrap_or(0));
    }
    for t in tracks {
        let mut cells = Vec::with_capacity(t.spaces.len() * (2 * STRINGS + 4));
        for s in &t.spaces {
            cells.extend_from_slice(&s.notes);
            cells.extend_from_slice(&s.effects);
            cells.extend_from_slice(&[0, s.text[0], s.text[1], 0]);
        }
        put_runs(&mut content, &cells);
    }
    let has_times = tracks
        .iter()
        .any(|t| t.spaces.iter().any(|s| s.time != (1, 1)));
    if has_times {
        for t in tracks {
            let pairs: Vec<u8> = t.spaces.iter().flat_map(|s| [s.time.0, s.time.1]).collect();
            put_runs(&mut content, &pairs);
        }
    }
    for t in tracks {
        let mut list: Vec<u8> = Vec::new();
        let mut at = 0;
        for c in &t.changes {
            let Some(number) = c.kind.number() else {
                continue;
            };
            let step = u16::try_from(c.space - at).unwrap_or(u16::MAX);
            for n in [step, number, 2, c.value] {
                list.extend_from_slice(&n.to_le_bytes());
            }
            at = c.space;
        }
        let len = u32::try_from(list.len()).unwrap_or(u32::MAX);
        content.extend_from_slice(&len.to_le_bytes());
        content.append(&mut list);
    }

    let settings = deflate(&settings);
    let content = deflate(&content);
    let size = u32::try_from(HEADER + settings.len() + content.len()).unwrap_or(u32::MAX);
    let mut sum = crc32fast::Hasher::new();
    sum.update(&settings);
    sum.update(&content);

    let mut out = Vec::with_capacity(HEADER + settings.len() + content.len());
    out.extend_from_slice(b"TBT\x72");
    // The tempo again in a byte, 250 for all from there up.
    out.push(u8::try_from(file.tempo.min(250)).unwrap_or(250));
    out.push(u8::try_from(tracks.len()).unwrap_or(u8::MAX));
    out.extend_from_slice(b"\x032.0\0");
    out.push(FLAGS | if has_times { HAS_TIMES } else { 0 });
    out.extend_from_slice(&[0; 28]);
    let bars = u16::try_from(file.bars.len()).unwrap_or(u16::MAX);
    // This form leaves the count of spaces and the last used one at 0.
    for n in [bars, 0, 0, file.tempo] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    let packed = u32::try_from(settings.len()).unwrap_or(u32::MAX);
    for n in [packed, sum.finalize(), size] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(&crc32fast::hash(&out).to_le_bytes());
    out.extend_from_slice(&settings);
    out.extend_from_slice(&content);
    (out, whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song using everything the form holds.
    fn song() -> File {
        let mut spaces = vec![Space::default(); 28];
        spaces[0].notes = [FRET, 0, FRET + 2, 0, 0, 0, 0, 0];
        spaces[0].text = *b"Ap";
        spaces[4].notes[2] = MUTED;
        spaces[6].notes[0] = STOP;
        spaces[16].notes[1] = FRET + 12;
        spaces[16].effects[1] = b'<';
        for s in &mut spaces[16..22] {
            s.time = (2, 3);
        }
        let change = |space, kind, value| Change { space, kind, value };
        let guitar = Track {
            open: vec![38, 45, 50, 55, 59, 64],
            program: 24,
            rings: true,
            volume: 96,
            pan: 64,
            transpose: -2,
            channel: Some(3),
            drums: false,
            sound: Sound {
                bank: 1,
                reverb: 2,
                chorus: 3,
                modulation: 4,
                pitch_bend: -100,
            },
            spaces,
            changes: vec![
                change(0, ChangeKind::StrokeDown, 0),
                change(0, ChangeKind::Tempo, 300),
                change(9, ChangeKind::PitchBend, 200),
            ],
        };
        let seven = Track {
            open: vec![35, 40, 45, 50, 55, 59, 64],
            rings: false,
            channel: None,
            sound: Sound::default(),
            spaces: vec![Space::default(); 26],
            changes: Vec::new(),
            ..guitar.clone()
        };
        File {
            tempo: 300,
            bars: vec![
                Bar {
                    spaces: 16,
                    opens: true,
                    ..Bar::default()
                },
                Bar {
                    spaces: 10,
                    double: true,
                    closes: Some(3),
                    ..Bar::default()
                },
            ],
            tracks: vec![guitar, seven],
            texts: Texts {
                title: "Lágrima".to_owned(),
                artist: "Francisco Tárrega".to_owned(),
                album: String::new(),
                transcriber: "me".to_owned(),
                comment: "one\r\ntwo".to_owned(),
            },
            damaged: false,
        }
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let song = song();
        let (data, whole) = write(&song);
        assert!(whole);
        assert_eq!(read(&data).unwrap(), song);
        assert_eq!(data[4], 250, "a tempo past a byte");
    }

    #[test]
    fn a_wrong_checksum_is_told() {
        let (mut data, _) = write(&song());
        data[0x0c] ^= 1;
        assert!(read(&data).unwrap().damaged);
        // What a download adds after the end isn't the file's.
        let (mut data, _) = write(&song());
        data.extend_from_slice(&[0; 30]);
        assert_eq!(read(&data).unwrap(), song());
    }

    #[test]
    fn what_is_not_a_tabit_file() {
        assert_eq!(read(b"MThd\0\0").unwrap_err(), "not a TabIt file");
        assert!(read(b"TBT").is_err());
        let err = read(&[b"TBT\x6c".as_slice(), &[0; 80]].concat()).unwrap_err();
        assert!(err.contains("0x6c"), "{err}");
    }

    /// A file of a version before 0x6e, which packs nothing, made field by
    /// field: a six-string guitar with `fret` on its lowest string.
    fn old(version: u8, fret: u8) -> Vec<u8> {
        let mut out = b"TBT".to_vec();
        out.extend_from_slice(&[version, 140, 1]);
        out.extend_from_slice(b"\x031.4\0\x01");
        out.resize(HEADER, 0);
        out.extend_from_slice(&[6, 24 | 0x80, 24, 100]); // strings, sounds, volume
        if version >= 0x6b {
            out.extend_from_slice(&[10, 24]); // pan, highest fret
        }
        if version >= 0x6a {
            out.extend_from_slice(&[0, 0xff]); // MIDI numbers, channel
        }
        out.extend_from_slice(&[0, 0]); // lines of text
        let strings = if version >= 0x6b { 8 } else { 6 };
        let lowest = if version >= 0x6b { 0 } else { 5 };
        let mut tuning = vec![0; strings];
        tuning[lowest] = 0xfe; // The low string down a tone.
        out.extend_from_slice(&tuning);
        out.push(0); // drums
        out.extend_from_slice(b"\x03Old\x02Me\x03Hey");
        // A line after 16 spaces, a repeat of two more times over the next
        // 16, one long bar after them.
        let mut marks = vec![0; OLD_SPACES];
        marks[15] = 1;
        marks[16] = 3;
        marks[31] = 0x22;
        put_runs(&mut out, &marks);
        let width = 2 * strings + 4;
        let mut cells = vec![0; OLD_SPACES * width];
        cells[4 * width + lowest] = FRET + fret;
        cells[4 * width + strings + lowest] = b'~';
        cells[4 * width + 2 * strings] = b't';
        cells[4 * width + 2 * strings + 1] = b'x';
        cells[4 * width + 2 * strings + 3] = 10;
        put_runs(&mut out, &cells);
        out
    }

    #[test]
    fn old_versions_have_their_own_layout() {
        for version in [0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x6b] {
            let file = read(&old(version, 7)).unwrap();
            assert_eq!(file.tempo, 140);
            assert_eq!(file.texts.title, "Old");
            assert_eq!(file.texts.comment, "Hey");
            let track = &file.tracks[0];
            assert_eq!(track.open, [38, 45, 50, 55, 59, 64], "{version:#x}");
            assert!(!track.rings);
            assert_eq!(track.pan, if version >= 0x6b { 10 } else { 64 });
            assert_eq!(track.spaces[4].notes[0], FRET + 7, "{version:#x}");
            assert_eq!(track.spaces[4].effects[0], b'~');
            assert_eq!(track.spaces[4].text, [b'x', 0]);
            let tempo = Change {
                space: 4,
                kind: ChangeKind::Tempo,
                value: 260,
            };
            assert_eq!(track.changes, [tempo]);
            assert_eq!(
                file.bars,
                [
                    Bar {
                        spaces: 16,
                        ..Bar::default()
                    },
                    Bar {
                        spaces: 16,
                        opens: true,
                        closes: Some(2),
                        ..Bar::default()
                    },
                    Bar {
                        spaces: 3968,
                        ..Bar::default()
                    },
                ]
            );
        }
    }

    #[test]
    fn songs_longer_than_tabit_makes_are_refused() {
        let mut song = song();
        song.bars[0].spaces = u32::MAX;
        assert!(read(&write(&song).0).unwrap_err().contains("longer"));
    }
}
