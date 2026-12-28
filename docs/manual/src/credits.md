# Credits

Thank you to the people whose work this plugin is built on, and above all to Brenton Bostick, who worked out how TabIt's files are stored and wrote it down for everyone.

## Code we use

| Project | Authors | What it does here | Licence |
| --- | --- | --- | --- |
| [OxiGuitar's plugin SDK](https://github.com/mateusrdp/oxiguitar) (`oxiguitar-plugin`, `oxiguitar-model`, `oxiguitar-play`, and `oxiguitar-plugin-test` for the tests) | Mateus Rocha de Paula and the OxiGuitar contributors | The plugin interface, the score model, and the order bars are played in | MIT OR Apache-2.0 for the interface and SDK; GPL-3.0-or-later for the model and the player |
| [flate2](https://github.com/rust-lang/flate2-rs) | Alex Crichton, Josh Triplett and contributors | Unpacking and packing the two blocks of a file | MIT OR Apache-2.0 |
| [crc32fast](https://github.com/srijs/rust-crc32fast) | Sam Rijs, Alex Crichton and contributors | The checksums TabIt puts in its files | MIT OR Apache-2.0 |
| [encoding_rs](https://github.com/hsivonen/encoding_rs) | Henri Sivonen and contributors | Texts in the Windows code page | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| [Rust](https://www.rust-lang.org/) and its standard library | The Rust Project | Everything else | MIT OR Apache-2.0 |

## What we learned from

| Project | Authors | What we took | Licence |
| --- | --- | --- | --- |
| [tabit-file-format](https://github.com/bostick/tabit-file-format) | Brenton Bostick | The description of the format, which the reader and the writer follow; no text of it is copied here | CC BY-SA 4.0 |
| [tbt-parser](https://github.com/bostick/tbt-parser) | Brenton Bostick | How the oldest versions differ, and a song with its MIDI file to test against (`fixtures/tbt-parser/`) | MIT |
| [Rabit](https://github.com/Roph/Rabit) | Roph | A second reading of the format, to compare ours with | MIT |

## Tools

| Tool | Use |
| --- | --- |
| [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) and [libfuzzer-sys](https://github.com/rust-fuzz/libfuzzer) | Fuzzing the reader (`fuzz/`) |
| [mdBook](https://github.com/rust-lang/mdBook) | Builds this manual |
| [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) | Checks the licences of everything we build with |

## Thanks

To GTAB Software, for TabIt, and to everyone who spent evenings typing music into it and shared the result.
