// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Loudness: TabIt plays every note of a track at the track's volume, a
//! number, and a volume change sets another from there on. OxiGuitar has the
//! track's volume in the mixer and a dynamic on each note, so the volume is
//! forte and the changes are the dynamics nearest to them.

use oxiguitar_model::Dynamic;

/// Each dynamic and the MIDI velocity OxiGuitar plays it at.
const LEVELS: [(Dynamic, i32); 8] = [
    (Dynamic::PPP, 15),
    (Dynamic::PP, 31),
    (Dynamic::P, 47),
    (Dynamic::MP, 63),
    (Dynamic::MF, 79),
    (Dynamic::F, 95),
    (Dynamic::FF, 111),
    (Dynamic::FFF, 127),
];
const FORTE: i32 = 95;
const LOUDEST: i32 = 127;

/// The dynamic of notes at `volume` on a track whose forte is `forte`.
pub(crate) fn dynamic(volume: u8, forte: u8) -> Dynamic {
    if forte == 0 {
        return Dynamic::F;
    }
    let velocity = i32::from(volume) * FORTE / i32::from(forte);
    LEVELS
        .iter()
        .min_by_key(|(_, v)| (v - velocity).abs())
        .map_or(Dynamic::F, |(d, _)| *d)
}

/// The volume to call forte on a track at `volume` whose changes reach
/// `loudest`: its own, unless they go further above it than fortississimo.
pub(crate) fn forte(volume: u8, loudest: u8) -> u8 {
    let needed = i32::from(loudest) * FORTE / LOUDEST;
    volume.max(u8::try_from(needed).unwrap_or(volume))
}

/// The volume of `dynamic` on a track whose forte is `forte`, as near as
/// TabIt's 127 allows.
pub(crate) fn volume(dynamic: Dynamic, forte: u8) -> u8 {
    let velocity = LEVELS
        .iter()
        .find(|(d, _)| *d == dynamic)
        .map_or(FORTE, |(_, v)| *v);
    let volume = (velocity * i32::from(forte) + FORTE / 2) / FORTE;
    u8::try_from(volume.min(LOUDEST)).unwrap_or(127)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamics_are_relative_to_the_track() {
        assert_eq!(dynamic(96, 96), Dynamic::F);
        assert_eq!(dynamic(60, 96), Dynamic::MP);
        assert_eq!(dynamic(127, 96), Dynamic::FFF);
        assert_eq!(dynamic(30, 0), Dynamic::F, "a silent track");
    }

    #[test]
    fn a_track_that_fades_in_from_nothing() {
        assert_eq!(forte(96, 96), 96);
        assert_eq!(forte(96, 127), 96);
        assert_eq!(forte(0, 127), 95);
        assert_eq!(dynamic(0, 95), Dynamic::PPP);
    }

    #[test]
    fn a_volume_reads_back_as_its_dynamic() {
        for f in 20..=95 {
            for (d, _) in LEVELS {
                assert_eq!(dynamic(volume(d, f), f), d, "{d:?} at {f}");
            }
        }
        assert_eq!(volume(Dynamic::FFF, 127), 127, "as loud as TabIt goes");
    }
}
