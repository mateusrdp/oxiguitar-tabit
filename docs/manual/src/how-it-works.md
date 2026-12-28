# Architecture and strategy

No Rust library reads TabIt files, so the reader and the writer are our own code. They follow [Brenton Bostick's description of the format](https://github.com/bostick/tabit-file-format), which he worked out by studying the files and the program. Where the description leaves a question open, we checked real files, and two other programs that read them.

Opening a file takes three steps:

1. **The file as it is stored** (`src/tbt.rs`, `src/stream.rs`). A `.tbt` file is a short header and two compressed blocks: the song's settings, and the grid. The versions differ in what they store and where, and all of them are turned into one form here. Every read is checked, so a damaged file gives an error and never a crash.
2. **How long notes sound** (`src/notes.rs`). TabIt only says where a note starts. It ends at the next note on its string, at a stop, or at the next note on any string if the track isn't set to ring. This step finds those ends, and what each effect letter belongs to.
3. **Bars and note values** (`src/convert.rs`, `src/time.rs`). The grid is cut into bars and each length is spelled as notes, dots, ties and tuplets.

Saving goes the other way (`src/write.rs`, `src/grid.rs`): every place a note starts or stops becomes a column of the grid. A column is a sixteenth unless the music needs something finer, and then the plugin uses TabIt's "alternate time regions" (three columns in the time of two, for example), with as few columns as it can.

The plugin recognises a TabIt file by its first four bytes, `TBT` and a version number, not by the extension. Texts are read in the Windows code page TabIt wrote them in.

## Current limitations

- **TabIt itself** hasn't been tried on what the plugin writes, because it runs only on Windows. What it writes opens in the plugin itself and in a second reader we wrote only to check it.
- **Files older than TabIt 1.6** are read from the description alone. We have no real ones.
- **Changes of instrument or pan in the middle of a track**, reverb, chorus and modulation are left out, and the import log says so.
- **Notes at volume 0**, which TabIt doesn't play, open as very soft ones.
- **Muted notes** may sound at a different pitch after saving: TabIt plays them at the last fret used on that string.

## Where you can help

- **Files you have**: any saved by a TabIt older than 1.6, and songs with several tracks, drums or a lot of bends. Never attach files you aren't allowed to share.
- **TabIt on Windows**: save a song as `.tbt` from OxiGuitar, open it in TabIt and tell us what differs.

Every change needs its tests and a row on the [Features](features.md) page; the [Testing](testing.md) page says how to run them.
