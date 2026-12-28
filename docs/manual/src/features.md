# Features and their tests

Everything the TabIt plugin does, and the tests that check it. The test names are the ones `cargo test` prints; a `stage:` is a step of `scripts/test-all.py`. The script fails when a feature here names no test, or names a test that doesn't exist, so a new feature gets its row and its tests in the same pull request (the [Testing](testing.md) page says how to run them, on your own files too).

Two of the tests use `twinkle.tbt`, a song TabIt saved, and the same song as MIDI (`fixtures/tbt-parser/`, MIT, with their notice).

| Feature | What it does | Tests |
| --- | --- | --- |
| Recognises TabIt files | A file starting with `TBT` and a version the plugin reads; anything else is refused. | `contract::its_signatures_recognise_tabit_files_only`, `corpus::tabit_files_are_recognised_by_their_contents`, `tbt::tests::what_is_not_a_tabit_file` |
| Reads the file as stored | The header, the packed settings and grid, run-length lists, Windows-1252 texts; a wrong checksum is told in the import log and the file still opens. | `stream::tests::damaged_runs_are_errors`, `stream::tests::texts_are_windows_1252`, `stream::tests::zlib_streams`, `tbt::tests::a_wrong_checksum_is_told` |
| Every known version | The versions before TabIt 1.55, which pack nothing, have six strings or lack fields, and the later ones up to TabIt 2's. | `tbt::tests::old_versions_have_their_own_layout`, `tbt::tests::songs_longer_than_tabit_makes_are_refused` |
| Notes where TabIt plays them | Every note of a song starts at the time and pitch TabIt's MIDI has it. | `tabit_files::every_note_is_where_tabit_plays_it` |
| How long notes sound | To the next note on the string, to a stop, or to the next note on any string on a track that doesn't ring; notes that sound past the next one are marked let ring, held ones are tied. | `read_write::notes_ring_or_stop_as_written`, `tabit_files::the_song_and_its_guitar` |
| Bars, repeats and tempos | Time signatures from the bars' lengths, double bars, repeats with their count, tempo changes on any beat. | `read_write::bars_repeats_and_tempos`, `time::tests::signatures_follow_the_length` |
| Rhythms on and off the grid | Lengths spelled as notes, dots, ties and tuplets, and written back as the fewest time regions that hold them. | `read_write::rhythms_on_and_off_the_grid`, `time::tests::plain_lengths_cut_at_the_beats`, `time::tests::thirds_and_fifths_are_tuplets`, `time::tests::a_length_between_the_finest_values_has_none`, `grid::tests::sixteenths_need_no_region`, `grid::tests::triplets_and_quintuplets_are_regions`, `grid::tests::a_thirty_second_squeezes_one_space`, `grid::tests::points_too_fine_fall_between_spaces` |
| Effects | Hammer-ons, pull-offs, slides, bends and releases, vibrato, harmonics, muted and ghost notes, tremolo picking, tapping, slapping, whammy bar dips, strums and pick strokes. | `read_write::every_effect_tabit_has` |
| Loudness | A track's volume and its changes as dynamics, and back. | `read_write::loudness_is_the_volume`, `loudness::tests::dynamics_are_relative_to_the_track`, `loudness::tests::a_track_that_fades_in_from_nothing`, `loudness::tests::a_volume_reads_back_as_its_dynamic` |
| Tracks | Tunings, transposition as a capo or a lower tuning, sounds, pan, basses, drums. | `read_write::tracks_tunings_and_drums` |
| Texts and the header | The two rows of text as phrases on their beats; title, artist, album, transcriber and comment. | `read_write::texts_and_the_header`, `convert::tests::phrases_are_words_one_blank_apart`, `convert::tests::long_texts_go_on_in_the_next_bar` |
| Writes TabIt files | TabIt 2's form, with its checksums and run-length lists; what is written reads back the same, an empty score too. | `tbt::tests::what_is_written_reads_back_the_same`, `stream::tests::runs_are_written_as_tabit_writes_them`, `read_write::an_empty_score_is_still_a_song` |
| Songs with endings and jumps | Written out in full, in the order they play. | `read_write::a_song_with_endings_is_written_out` |
| Voices and pitches | All voices share the grid; notes given only by their pitch get a string and a fret. | `read_write::voices_share_the_grid_and_pitches_find_strings` |
| Names what it leaves out | Each kind of loss once, counted, in the import log and before saving. | `log::tests::one_entry_per_kind_counted`, `read_write::what_tabit_lacks_is_named` |
| Damaged files | Files cut short or with bytes changed are refused or read, and what reads writes, never a panic. | `damaged_files::files_cut_short_are_errors`, `damaged_files::files_with_bytes_changed_never_panic` |
| Your TabIt files | Every TabIt file of the corpus reads into a score that holds together and crosses the plugin interface unchanged, and written back it settles after one trip. | `corpus::every_corpus_tabit_file_reads` |
| Through the newest OxiGuitar | Every corpus file the newest OxiGuitar release opens (with the Guitar Pro plugin) saves as `.tbt` through its `oxiguitar-cli`, reads back, and settles: the third trip changes nothing the second wrote. | `stage:corpus through the core` |
| A working plugin file | The `.oxp` file keeps the plugin contract, with this repository's SDK version and with the newest release of OxiGuitar. | `contract::the_plugin_file_keeps_the_contract`, `oxiguitar_plugin_checks::the_manifest_matches_the_plugin`, `stage:contract (latest core)` |
