// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! TabIt's grid for a bar being written: a space for each sixteenth, and
//! where something falls between two, a time region that squeezes more
//! spaces into the same time ("3 in the time of 2"). Regions always fill
//! whole sixteenths, as TabIt's own do, so bar lines stay on the grid.

use oxiguitar_model::Ratio;

/// The largest region tried first: a quarter note.
const BEAT: u32 = 4;
/// The most spaces a region gets, enough for 64ths in quintuplets.
const MAX_IN_REGION: u32 = 80;

/// A run of equal spaces: `spaces` of them in the time of `time`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Region {
    time: u32,
    spaces: u32,
}

/// A space of the grid: where it starts, in sixteenths from the bar's
/// start, and its length as TabIt stores it.
pub(crate) type Cell = (Ratio, (u8, u8));

/// The fewest spaces that make a bar of `len` sixteenths with one starting
/// at each of `points` (in sixteenths from its start). Points too fine for
/// any region fall between spaces.
pub(crate) fn cells(len: u32, points: &[Ratio]) -> Vec<Cell> {
    let mut regions = Vec::new();
    let mut from = 0;
    while from < len {
        // A last beat cut short is made of regions of 2 and 1.
        let left = (len - from).min(BEAT);
        let time = 1 << left.ilog2();
        best(from, time, points, &mut regions);
        from += time;
    }
    let mut out = Vec::new();
    let mut from = Ratio::ZERO;
    for region in regions {
        let factor = Ratio::new(i64::from(region.time), i64::from(region.spaces));
        let space = factor.unwrap_or(Ratio::ONE);
        let time = (
            u8::try_from(space.numer()).unwrap_or(1),
            u8::try_from(space.denom()).unwrap_or(1),
        );
        for _ in 0..region.spaces {
            out.push((from, time));
            from = from + space;
        }
    }
    out
}

/// Appends the regions for `time` sixteenths from `from`: one, or the best
/// of each half when that takes fewer spaces. Returns how many spaces.
fn best(from: u32, time: u32, points: &[Ratio], out: &mut Vec<Region>) -> u32 {
    let one = Region {
        time,
        spaces: spaces(from, time, points),
    };
    let start = out.len();
    if time > 1 {
        let half = time / 2;
        let halves = best(from, half, points, out) + best(from + half, half, points, out);
        if halves < one.spaces {
            return halves;
        }
        out.truncate(start);
    }
    out.push(one);
    one.spaces
}

/// The fewest equal spaces, none longer than a sixteenth, with one starting
/// at each point inside the region.
fn spaces(from: u32, time: u32, points: &[Ratio]) -> u32 {
    let start = Ratio::from_integer(i64::from(from));
    let len = Ratio::from_integer(i64::from(time));
    let inside = points
        .iter()
        .filter_map(|p| p.checked_sub(start)?.checked_div(len))
        .filter(|p| (Ratio::ZERO..Ratio::ONE).contains(p));
    let needed = inside.fold(1, |n, p| {
        u32::try_from(p.denom())
            .ok()
            .and_then(|d| lcm(n, d))
            .filter(|n| *n <= MAX_IN_REGION)
            // Too fine: sixty-fourths, and the point goes to the nearest.
            .unwrap_or(4 * time)
    });
    needed * time.div_ceil(needed)
}

fn lcm(a: u32, b: u32) -> Option<u32> {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    (a / x).checked_mul(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(n: i64, d: i64) -> Ratio {
        Ratio::new(n, d).unwrap()
    }

    /// The length of each space, as "2/3".
    fn times(len: u32, points: &[Ratio]) -> Vec<String> {
        let cells = cells(len, points);
        for p in points {
            assert!(cells.iter().any(|(at, _)| at == p), "no space at {p}");
        }
        let total: Ratio = cells
            .iter()
            .map(|(_, (n, d))| r(i64::from(*n), i64::from(*d)))
            .sum();
        assert_eq!(total, Ratio::from_integer(i64::from(len)));
        cells.iter().map(|(_, (n, d))| format!("{n}/{d}")).collect()
    }

    #[test]
    fn sixteenths_need_no_region() {
        assert_eq!(times(7, &[r(0, 1), r(3, 1), r(6, 1)]), ["1/1"; 7]);
        assert!(cells(0, &[]).is_empty());
    }

    #[test]
    fn triplets_and_quintuplets_are_regions() {
        // Eighth triplets over a quarter, then a plain one.
        let t = times(8, &[r(0, 1), r(4, 3), r(8, 3), r(4, 1)]);
        assert_eq!(t[..6], ["2/3"; 6]);
        assert_eq!(t[6..], ["1/1"; 4]);
        // Sixteenth triplets over the second eighth only.
        let t = times(4, &[r(2, 1), r(8, 3), r(10, 3)]);
        assert_eq!(t, ["1/1", "1/1", "2/3", "2/3", "2/3"]);
        assert_eq!(times(4, &[r(4, 5), r(8, 5)]), ["4/5"; 5]);
    }

    #[test]
    fn a_thirty_second_squeezes_one_space() {
        assert_eq!(times(4, &[r(5, 2)]), ["1/1", "1/1", "1/2", "1/2", "1/1"]);
    }

    #[test]
    fn points_too_fine_fall_between_spaces() {
        let cells = cells(4, &[r(1, 1000)]);
        let total: Ratio = cells
            .iter()
            .map(|(_, (n, d))| r(i64::from(*n), i64::from(*d)))
            .sum();
        assert_eq!(total, r(4, 1));
        assert!(cells.len() < 20);
    }
}
