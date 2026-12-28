# oxiguitar-tabit

The TabIt plugin for [OxiGuitar](https://github.com/mateusrdp/oxiguitar), a free, open-source guitar tablature and score viewer, editor and player for Windows, macOS and Linux. With it OxiGuitar opens and saves the `.tbt` files of TabIt.

In plain words: TabIt, by GTAB Software, was a popular tablature editor for Windows in the 2000s, and a lot of music was typed into it, classical guitar above all. Its last version came out in 2006 and it runs only on Windows. This plugin reads its files, so you can view, play and edit that music in OxiGuitar, and it writes them too. The [manual](https://mateusrdp.github.io/oxiguitar-tabit/) says what comes across.

| Plugin file | Id | Reads | Writes |
| --- | --- | --- | --- |
| `tabit.oxp` | `oxiguitar.tabit` | TabIt files of every version that has been described (.tbt) | TabIt 2 files (.tbt) |

**Opening.** The title, artist, album, transcriber and comments; every track with its tuning, transposition, sound, volume and pan; drums; bars, double bars and repeats; tempo changes; triplets and other time regions; volume changes, as dynamics; texts; and the effects: hammer-ons, pull-offs, slides, bends and releases, vibrato, harmonics, muted and ghost notes, tremolo picking, tapping, slapping, whammy bar dips, strums and pick strokes. What OxiGuitar has no place for (reverb and changes of instrument inside a track, among others) is named in the import log.

**How long notes sound.** A TabIt file only says where a note starts. The plugin works out where each one ends as TabIt plays it, and writes that down as notes, ties and "let ring" marks. TabIt has no time signatures either: they come from the length of the bars.

**Saving.** OxiGuitar saves in TabIt 2's form. TabIt holds less than OxiGuitar: one voice, 15 tracks, eight strings, no endings or jumps (such a song is written out as it plays), no time or key signatures, no grace notes, palm mutes or fingerings. What doesn't fit is named before saving, and a file saved twice comes back the same.

![The test song twinkle.tbt as OxiGuitar engraves it, with notation and tablature](docs/images/twinkle.png)

The picture is [`fixtures/tbt-parser/twinkle.tbt`](fixtures/tbt-parser/twinkle.tbt), a song saved by TabIt, engraved by OxiGuitar with its notation and tablature.

The file type is decided from the file's contents, never from its extension: OxiGuitar recognises a TabIt file by its first four bytes, `TBT` and a version. It needs OxiGuitar 1.0 or later.

[docs/design.md](docs/design.md) says what is read and how, what is left out, and why.

## Manual

The manual is at <https://mateusrdp.github.io/oxiguitar-tabit/>. Its source is in [docs/manual](docs/manual). It covers what the plugin is for, how it works, what it needs and how to install it.

## Install

Every [release](https://github.com/mateusrdp/oxiguitar-tabit/releases) holds a zip per system (Linux x86_64 and ARM64, Windows x86_64 and ARM64, macOS), a `.deb` and an `.rpm` for Linux, a per-user installer for Windows (no administrator needed), a `.pkg` for macOS, and a `SHA256SUMS` file. The [manual's install page](https://mateusrdp.github.io/oxiguitar-tabit/install.html) says which one to use and how to keep it updated.

On macOS, Homebrew installs it too, from [our tap](https://github.com/mateusrdp/homebrew-oxiguitar): `brew install --cask oxiguitar-tabit`.

You can also copy `tabit.oxp` from a zip into OxiGuitar's plugin folder by hand ([Installing](https://mateusrdp.github.io/oxiguitar-tabit/install.html)).

Found a file it reads wrongly? Please [open an issue](https://github.com/mateusrdp/oxiguitar-tabit/issues/new) with the file if you can share it.

## Testing

Every test, with one command (`--corpus DIR` adds your own files):

```sh
python3 scripts/test-all.py
```

## Build and test

Rust 1.99 or later from [rustup](https://rustup.rs). The plugin SDK, the score model and the player's bar order come from OxiGuitar's repository by its git tag (`v1.0.0`); nothing of OxiGuitar's is on crates.io. No Rust library reads TabIt files, so the reader and the writer are our own code, after [Brenton Bostick's description of the format](https://github.com/bostick/tabit-file-format), with [flate2](https://crates.io/crates/flate2), [crc32fast](https://crates.io/crates/crc32fast) and [encoding_rs](https://crates.io/crates/encoding_rs).

```sh
cargo test                  # the reader and the writer, and the plugin as an .oxp file
./build-oxp.sh              # dist/tabit-VERSION-SYSTEM-ARCH.oxp
python3 scripts/test-all.py --corpus DIR   # every test on your own files, as the manual's Testing page says
```

`cargo test` checks a song saved by TabIt note by note against the same song as MIDI, writes scores using everything TabIt holds and reads them back exactly, reads (and writes) damaged files, then builds the plugin as the `.oxp` file we ship and checks it through OxiGuitar's own plugin host (the contract suite of `oxiguitar-plugin-test`). With TabIt files of a private collection in `corpus/files/` (never committed), `cargo test --test corpus` reads each of them. [CONTRIBUTING.md](CONTRIBUTING.md) has the rest of the rules.

What is where:

- `src/stream.rs`: the file's numbers, texts, packed blocks and run-length lists. `src/tbt.rs`: the file as it is stored, every version in one form.
- `src/convert.rs`: that file as OxiGuitar's score. `src/notes.rs`: how long notes sound and which effects are theirs. `src/time.rs`: lengths as note values. `src/instruments.rs`: General MIDI's names, for the tracks.
- `src/write.rs`: OxiGuitar's score on TabIt's grid. `src/grid.rs`: the fewest columns that hold a rhythm.
- `src/loudness.rs`: volumes and dynamics, both ways. `src/log.rs`: the import log and the losses.
- `fixtures/tbt-parser/`: a song from tbt-parser, under the MIT licence (its [NOTICE](fixtures/tbt-parser/NOTICE)).
- `fuzz/`: a fuzz target for the reader ([fuzz/README.md](fuzz/README.md)).

## Releases

The maintainer releases with the Release button in oxiguitar-packages: it bumps the version, merges `develop` into `main` and tags it. [`release.yml`](.github/workflows/release.yml) then builds the plugin for every system with the packages' reusable plugin-release workflow, makes the packages and a draft release; publishing the draft starts [`publish.yml`](.github/workflows/publish.yml), which tells the package repositories. Every pull request gets the same builds as test builds, kept for 14 days under its Release run.

## Credits

The plugin follows [Brenton Bostick's description of TabIt's files](https://github.com/bostick/tabit-file-format) and learned how the oldest versions differ from his [tbt-parser](https://github.com/bostick/tbt-parser); [Rabit](https://github.com/Roph/Rabit) by Roph was a second reading to compare with. Files are unpacked with [flate2](https://github.com/rust-lang/flate2-rs), checked with [crc32fast](https://github.com/srijs/rust-crc32fast), and their texts decoded with [encoding_rs](https://github.com/hsivonen/encoding_rs). Built on OxiGuitar's plugin SDK. Thank you to all of them, and to GTAB Software for TabIt. The manual's [Credits](https://mateusrdp.github.io/oxiguitar-tabit/credits.html) page lists every project with its authors and licence.

## Licence

GPL-3.0-or-later. See LICENSE. The test song in `fixtures/tbt-parser/` is under the MIT licence.
Contributions are welcome under the same terms; see
[CONTRIBUTING.md](CONTRIBUTING.md).
