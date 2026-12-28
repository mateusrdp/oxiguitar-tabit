// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Lengths as note values. TabIt has a grid of spaces and no note values,
//! so what a note is written as follows from where it starts and how long
//! it lasts: plain and dotted values where they read well in the bar, a
//! tuplet for a length in thirds, fifths and so on, tied pieces otherwise.

use oxiguitar_model::{Duration, NoteValue, Ratio, TimeSignature, Tuplet};

/// Every note value a beat is written with, longest first.
const VALUES: [NoteValue; 10] = [
    NoteValue::DoubleWhole,
    NoteValue::Whole,
    NoteValue::Half,
    NoteValue::Quarter,
    NoteValue::Eighth,
    NoteValue::Sixteenth,
    NoteValue::ThirtySecond,
    NoteValue::SixtyFourth,
    NoteValue::OneTwentyEighth,
    NoteValue::TwoFiftySixth,
];

/// The finest grid a length is cut on.
const FINEST: i64 = 256;

/// The time signature of a bar of `spaces` sixteenths: in quarters if they
/// fill it, else in eighths, else in sixteenths. TabIt has none, so 12
/// spaces are 3/4 whether the music counts in 3/4 or 6/8.
pub(crate) fn signature(spaces: u32) -> TimeSignature {
    let (numerator, denominator) = match spaces {
        n if n.is_multiple_of(4) => (n / 4, 4),
        n if n.is_multiple_of(2) => (n / 2, 8),
        n => (n, 16),
    };
    TimeSignature {
        numerator: u8::try_from(numerator).unwrap_or(u8::MAX),
        denominator,
    }
}

/// The note values, tied together, that fill the time between two places of
/// a bar (in whole notes from its start). `None` when it falls between the
/// finest values.
pub(crate) fn spell(from: Ratio, to: Ratio) -> Option<Vec<Duration>> {
    let mut out = Vec::new();
    put(from, to, &mut out)?;
    Some(out)
}

fn put(from: Ratio, to: Ratio, out: &mut Vec<Duration>) -> Option<()> {
    if let Some(d) = single(from, to) {
        out.push(d);
        return Some(());
    }
    // Cut at the strongest place inside: the one on the coarsest grid.
    let cut = strongest_between(from, to)?;
    put(from, cut, out)?;
    put(cut, to, out)
}

/// The first place after `from` and before `to` on the coarsest grid that
/// has one.
fn strongest_between(from: Ratio, to: Ratio) -> Option<Ratio> {
    std::iter::successors(Some(1), |d| Some(d * 2))
        .take_while(|d| *d <= FINEST)
        .find_map(|d| {
            let steps = from.checked_mul(Ratio::from_integer(d))?;
            let next = steps.numer().div_euclid(steps.denom()).checked_add(1)?;
            Ratio::new(next, d).filter(|p| *p < to)
        })
}

/// One value for the whole length, if there is one that reads well there.
fn single(from: Ratio, to: Ratio) -> Option<Duration> {
    let len = to.checked_sub(from)?;
    let part = odd_part(len.denom());
    if part == 1 {
        let d = plain(len)?;
        // A value may start half its own length off its grid (a syncopation),
        // no further, and not inside a tuplet.
        let half = d.value.length().checked_mul(Ratio::new(1, 2)?)?;
        return is_multiple(from, half).then_some(d);
    }
    let notes = u8::try_from(part).ok()?;
    // The usual tuplets: 3 in the time of 2, 5, 6 and 7 of 4, 9 of 8.
    let in_time_of = 1u8 << notes.ilog2();
    let tuplet = Tuplet { notes, in_time_of };
    let d = plain(len.checked_div(tuplet.factor()?)?)?;
    // Inside the bracket it belongs to.
    let bracket = d
        .value
        .length()
        .checked_mul(Ratio::from_integer(i64::from(in_time_of)))?;
    let bars = from.checked_div(bracket)?;
    let first = bars.numer().div_euclid(bars.denom());
    let end = bracket.checked_mul(Ratio::from_integer(first.checked_add(1)?))?;
    (to <= end).then(|| Duration {
        tuplets: vec![tuplet],
        ..d
    })
}

/// The undotted or dotted value of exactly this length.
fn plain(len: Ratio) -> Option<Duration> {
    VALUES
        .iter()
        .flat_map(|v| {
            [0, 1].map(|dots| Duration {
                dots,
                ..Duration::new(*v)
            })
        })
        .find(|d| d.length() == Some(len))
}

fn is_multiple(a: Ratio, of: Ratio) -> bool {
    a.checked_div(of).is_some_and(|n| n.denom() == 1)
}

/// What is left of `n` without its factors of two.
pub(crate) fn odd_part(n: i64) -> i64 {
    n >> n.trailing_zeros().min(62)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(n: i64, d: i64) -> Ratio {
        Ratio::new(n, d).unwrap()
    }

    /// As "4. 16", with the notes of a tuplet after a colon.
    fn spelled(from: Ratio, to: Ratio) -> String {
        let durations = spell(from, to).unwrap();
        let total: Ratio = durations.iter().map(|d| d.length().unwrap()).sum();
        assert_eq!(total, to.checked_sub(from).unwrap());
        durations
            .iter()
            .map(|d| {
                let tuplet = d.tuplets.first().map(|t| format!(":{}", t.notes));
                format!(
                    "{}{}{}",
                    d.value.denominator(),
                    ".".repeat(usize::from(d.dots)),
                    tuplet.unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn plain_lengths_cut_at_the_beats() {
        assert_eq!(spelled(r(0, 1), r(1, 1)), "1");
        assert_eq!(spelled(r(0, 1), r(3, 4)), "2.");
        assert_eq!(spelled(r(0, 1), r(5, 16)), "4 16");
        assert_eq!(spelled(r(3, 16), r(8, 16)), "16 4");
        assert_eq!(spelled(r(1, 8), r(3, 8)), "4", "a syncopation");
        assert_eq!(spelled(r(1, 16), r(5, 16)), "8. 16");
        assert_eq!(spelled(r(0, 1), r(11, 16)), "2 8.");
        assert_eq!(spelled(r(3, 64), r(4, 64)), "64");
    }

    #[test]
    fn thirds_and_fifths_are_tuplets() {
        assert_eq!(spelled(r(1, 12), r(1, 6)), "8:3");
        assert_eq!(spelled(r(1, 24), r(1, 12)), "16:3");
        assert_eq!(spelled(r(0, 1), r(1, 6)), "4:3");
        // Over the edge of a bracket: two tied pieces.
        assert_eq!(spelled(r(1, 12), r(1, 3)), "4:3 8:3");
        assert_eq!(spelled(r(1, 24), r(1, 6)), "8:3 16:3");
        assert_eq!(spelled(r(1, 20), r(1, 10)), "16:5");
        assert_eq!(spelled(r(0, 1), r(1, 28)), "16:7");
        assert_eq!(spelled(r(1, 12), r(1, 1)), "4:3 4 2");
    }

    #[test]
    fn a_length_between_the_finest_values_has_none() {
        assert_eq!(spell(r(0, 1), r(1, 1024)), None);
        assert_eq!(spell(r(0, 1), r(1, 257)), None);
    }

    #[test]
    fn signatures_follow_the_length() {
        let s = |n| {
            let t = signature(n);
            (t.numerator, t.denominator)
        };
        assert_eq!(s(16), (4, 4));
        assert_eq!(s(12), (3, 4));
        assert_eq!(s(14), (7, 8));
        assert_eq!(s(11), (11, 16));
        for n in 1..=64 {
            assert_eq!(signature(n).bar_length(), Ratio::new(i64::from(n), 16));
        }
    }
}
