// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The TabIt format plugin (`tabit.oxp`, id `oxiguitar.tabit`): reads the
//! files of every TabIt version anyone has described (`.tbt`) and writes
//! them as TabIt 2 does.
//!
//! No library reads them, so the format is our own code, after Brenton
//! Bostick's description of it. `stream` has the bytes and `tbt` the file as
//! it is stored; `convert` makes OxiGuitar's score of it, with `notes` for
//! how long TabIt's notes sound and `time` for the note values that writes
//! down; `write` lays a score out on TabIt's grid of spaces (`grid`). The
//! host recognises the files from the signatures in `manifest.json` ("TBT"
//! and a version), without loading the plugin. Design and decisions:
//! `docs/design.md`.

mod convert;
mod grid;
mod instruments;
mod log;
mod loudness;
mod notes;
mod stream;
mod tbt;
mod time;
mod write;

use oxiguitar_model::{Score, wire};
use oxiguitar_plugin::{
    Error, ErrorKind, FormatReader, FormatWriter, Host, LogEntry, Plugin, Read, Written, score,
};

/// The id of TabIt files in `manifest.json`.
pub const TBT: &str = "tbt";

/// Reads a TabIt file into OxiGuitar's score and its import log.
pub fn read(data: &[u8]) -> Result<Read, Error> {
    let (score, log) = read_score(data).map_err(invalid)?;
    Ok(Read {
        score: wire::to_wire(&score),
        log,
    })
}

/// Reads a TabIt file into OxiGuitar's own score, with its import log: what
/// [`read`] sends, before it crosses the plugin interface.
pub fn read_score(data: &[u8]) -> Result<(Score, Vec<LogEntry>), String> {
    let mut log = log::Log::default();
    let score = convert::score(&tbt::read(data)?, &mut log)?;
    score.check_structure()?;
    Ok((score, log.into_entries()))
}

/// Writes `score` as a TabIt file, with what the file can't hold.
pub fn write(score: &score::Score) -> Result<Written, Error> {
    let score = wire::from_wire(score.clone()).map_err(invalid)?;
    let (data, losses) = write_score(&score);
    Ok(Written { data, losses })
}

/// Writes OxiGuitar's own score as a TabIt file, with what it can't hold:
/// what [`write()`] does once the score has crossed the plugin interface.
pub fn write_score(score: &Score) -> (Vec<u8>, Vec<LogEntry>) {
    let mut log = log::Log::default();
    let (data, whole) = tbt::write(&write::file(score, &mut log));
    if !whole {
        log.lost(
            "Characters TabIt's Western code page lacks are written as \"?\", and texts past 65535 characters are cut",
            "the song's texts",
        );
    }
    (data, log.into_entries())
}

/// A file that can't be read, as the interface carries it.
fn invalid(message: String) -> Error {
    Error {
        kind: ErrorKind::Invalid,
        message,
        offset: None,
        context: String::new(),
    }
}

/// The plugin.
#[derive(Debug)]
pub struct TabIt;

impl Plugin for TabIt {
    fn start(_host: Host) -> Result<TabIt, Error> {
        Ok(TabIt)
    }

    fn reader(&self, format: &str) -> Option<&dyn FormatReader> {
        (format == TBT).then_some(self as &dyn FormatReader)
    }

    fn writer(&self, format: &str) -> Option<&dyn FormatWriter> {
        (format == TBT).then_some(self as &dyn FormatWriter)
    }
}

impl FormatWriter for TabIt {
    fn write(&self, score: &score::Score) -> Result<Written, Error> {
        write(score)
    }
}

impl FormatReader for TabIt {
    fn read(&self, data: &[u8]) -> Result<Read, Error> {
        read(data)
    }
}

oxiguitar_plugin::export_plugin!(TabIt);
