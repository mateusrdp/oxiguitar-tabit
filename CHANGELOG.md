# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project
follows [Semantic Versioning](https://semver.org/). A release's number is
the plugin's own; the plugin interface it uses is in `manifest.json` and in
the release notes.

## [Unreleased]

## [1.0.0] - 2026-12-28

### Added

- **The TabIt plugin**: `tabit.oxp` opens the `.tbt` files of TabIt, GTAB Software's tablature editor for Windows. It reads every version of the format that has been described, from the earliest to TabIt 2's: tracks with their tunings, transposition, sounds, volume and pan, bars, repeats, tempo changes, triplets and other time regions, drums, volume changes, texts and every note effect. Notes sound as long as TabIt lets them, and what has no place in a score is named in the import log.
- **Saving as TabIt**: the plugin also writes `.tbt` files, in TabIt 2's form. TabIt has no endings or jumps, so a song with them is written out as it plays; everything else TabIt can't hold is named before saving. A file opened, saved and opened again is the same score.
