# The TabIt plugin: design

TabIt (GTAB Software; last version 2.03, 2006) is a Windows tablature editor. Its `.tbt` files fill the tab collections of the 2000s, classical guitar ones above all. This plugin opens those files in OxiGuitar and saves scores as them.

Status: built (28 Dec 2026): the reader and the writer, their tests and the workflows. Not released yet.

## Decided

- **Reading and writing** (Mateus, 28 Dec 2026: "write a plugin to read and write tabit (tbt) files").
- **Reading every version that has been described**: 0x65 to 0x6b and 0x6e to 0x72. Nobody has described 0x6c and 0x6d; a file of one of those is refused with a message naming its version.
- **Writing 0x72 only**, the last form, which TabIt 2 saves when a song uses everything. It is the only one that holds several changes at one place.
- **No library**: no Rust crate reads `.tbt`. The code is our own, from the facts in **Brenton Bostick's description** (github.com/bostick/tabit-file-format, CC BY-SA 4.0; none of its text is copied) and his **tbt-parser** (MIT) for the versions before 0x6e. **Rabit** (Roph, MIT) was read as a second opinion. General crates do the rest: **flate2** (its default pure-Rust backend) for zlib, **crc32fast** for the checksums, **encoding_rs** for Windows-1252, and OxiGuitar's **oxiguitar-play** for the order bars are played in.
- **One plugin, one format** (`oxiguitar.tabit`, file `tabit.oxp`, format `tbt`, extension `tbt`, read and write).
- **The core is untouched.** Its packages only suggest the plugin, as they suggest the other format plugins.

## Recognising the files

A file starts with `TBT` and a byte with its version. The manifest has one signature for each version the reader knows, so a file of an unknown version isn't claimed. `tests/contract.rs` checks that the signatures and the reader agree.

## The file (`src/stream.rs`, `src/tbt.rs`)

A header of 64 bytes (tempo, counts, sizes, two CRC-32 sums), then the settings and the music, each a zlib stream (stored plainly before 0x6e). Most of it is lists of values packed as runs. A track is a row of **spaces**, sixteenths. Each space has 20 cells: eight strings, an effect for each string, a change's letter, two characters of text and the change's value. From 0x70 a space can have another length ("alternate time regions"), kept as a pair: (2, 3) means three spaces in the time of two. From 0x71 the changes are a list of their own.

`tbt::File` is every version turned into one form, so nothing after it asks which version a file was. What differs is in one place, `Layout`: six strings stored highest first before 0x6b, 4,000 spaces for every track before 0x6f, bars marked in one byte a space before 0x70.

- Nothing is allocated from a count in the file: runs are refused when they go past the list they fill, and an unpacked block over 32 MB is refused.
- Checksums that don't match don't stop the file from opening. The import log says so.
- Bytes after the size the header gives are ignored: downloads are sometimes padded.

**Learned from real files**, where the description is silent or the readers disagree:

- Since 0x70 a closing repeat belongs to the bar of its own record. Rabit puts it elsewhere, but the songs only make sense this way.
- The number of a repeat is how many times the music goes back, so it plays once more than that.
- `h`, `p`, `/` and `\` are written beside the second note ("5 h7") or between the two. Either way they belong to the note before them on that string.
- A muted string sounds at the last fret used on it.
- The top bit of a track's program number means "don't let ring": every note ends at the next one on any string.
- A note at volume 0 is silent.

## A score (`src/convert.rs`, `src/notes.rs`, `src/time.rs`)

- **Where notes end.** At the next note on the string, at a stop (`*`), or, on a track that doesn't ring, at the next note on any string. A note is written up to the next column and marked let ring if it sounds past it. One stopped by hand later than that is tied exactly. The last notes of a bar are tied into the next one only if that bar has notes of its own; a bar with none is a rest.
- **Bars.** The time signature is the shortest one with the bar's length: 16 spaces are 4/4, 12 are 3/4. A bar over 64 spaces is music with no bar lines, cut into 4/4. The empty bars after the music are left out.
- **Note values.** Each length is cut at the beats and spelled with dots, ties and tuplets. Places no value reaches go to the nearest sixty-fourth, and the log says so.
- **Tracks.** Named by their General MIDI sound. Transposing up is a capo, down is a lower tuning. A track on the drum channel is percussion; its frets are MIDI keys, and two of the same key on one beat are one.
- **Loudness.** TabIt has one number, OxiGuitar the mixer and dynamics. The track's volume is the mixer's, and forte; changes are the nearest dynamics to it.
- **Bends.** TabIt doesn't store a height. A bend leading to a higher note, up to five frets, goes there; any other is a whole tone. `r` releases it.
- **Effects.** `~` vibrato, `<` a natural harmonic at the frets that have one and otherwise an artificial one an octave up, `(` a ghost note, `{` tremolo picking in thirty-seconds, `t` and `s` tapping and slapping, `w` a dip of the whammy bar. `D` and `U` are a strum on a chord and a pick stroke on one note.
- **Text.** Two rows, one character a space. Words one blank apart are one phrase, on the beat where it starts. A phrase over 32 characters is cut at the bar lines. Two phrases on one beat are joined by two spaces, which is also how they are written back.
- **The comment** goes to the score's notices.

## Writing (`src/write.rs`, `src/grid.rs`)

What the reader makes of a written file is what was written, wherever TabIt can hold it. That rule decides most of the writer: an effect goes where the reader will find it, and a track is marked as not ringing exactly when all its notes end by the next one.

- **Columns.** Each place a note starts or is stopped, a tempo changes or a stroke goes needs a space. `grid.rs` finds the fewest spaces for each stretch: sixteenths where they do, else the smallest region that holds the places. Places too fine for any region move to the nearest space, named.
- **Strings.** Tablature keeps its strings. A note with only a pitch gets the highest free string that reaches it. Two voices share the grid.
- **Order.** Plain repeats stay. With alternate endings or jumps the song is written out by `oxiguitar_play::order::playing_order`.
- **Room.** An effect's cell may be taken. The writer uses the empty spaces after a note first, and names what finds no room. Texts take either row.
- **Limits.** 15 tracks, eight strings, 32,000 spaces, frets and keys up to 99, tempos from 30 to 500 in whole numbers.

## Left out, and named

Reading: the MIDI bank, reverb, chorus, modulation and pitch bend; changes of instrument or pan inside a track; notes at volume 0 (read as very soft). Writing: time signatures as such, key signatures, triplet feel, fermatas, grace notes, palm mutes, accents, staccato, trills, ornaments, fingerings, slurs, barres, ottavas, hairpins, fades, wah, rasgueado, golpe, lyrics, chord diagrams, track names, mute and solo, gradual tempo changes, the height of bends.

## Tests

- **A song TabIt saved** (`fixtures/tbt-parser/twinkle.tbt`, MIT, with its `NOTICE`): `tests/tabit_files.rs` compares every note with the same song's MIDI file.
- **Round trips** (`tests/read_write.rs`): scores with everything TabIt holds come back equal; what it lacks is named.
- **Old versions**: files of each layout from 0x65 to 0x6b, made field by field in `src/tbt.rs`'s tests, since we have no real ones.
- **Damaged files** (`tests/damaged_files.rs`): the fixture cut at every length and with bytes changed reads as a score that holds together or as an error, never a panic. `fuzz/` goes on from there.
- **The private corpus**, locally (`tests/corpus.rs`): every file reads, its bars add up, and written back it settles after one trip; `scripts/test-all.py` also takes each through the newest OxiGuitar's `oxiguitar-cli`.
- Before the first push: 163 `.tbt` files read and settled (131 of the corpus, the example songs of Rabit and tbt-parser); ten of them were compared with tbt-parser's MIDI files; and 104 Guitar Pro files were saved as `.tbt`, opened by a second reader written only for that, and played back: 99.7% of 564,802 notes come back at their pitch, and nearly all the others are grace notes, which TabIt doesn't have. Muted notes are not in that count.
- Still wanted: real files older than TabIt 1.6, songs with drums, several tracks and many bends, and a file of ours opened in TabIt itself.
