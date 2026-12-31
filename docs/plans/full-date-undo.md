---
slug: full-date-undo
worktree: /home/marvin/Projects/reprise-full-date-undo
branch: feature/full-date-undo
phase: refactored
codex_session:
created: 2026-12-31
---
# Undo restores the full release date (#1613)

Base: `origin/dev` at `a68c91f54c`. A second reader tried to refute the plan
on 2026-12-31: tasks 1 and 2 were built in a throwaway copy and restored the date in all seven
formats. A second pass ran 24 crash sequences against the rule in task 3 and corrected task 5.

Paths: `L` = `crates/reprise-core/src/library`, `D` = `L/library_doctor`.

## Goal

A file holds `1999-05-06`. The Doctor applies `1997`. Undo writes back exactly `1999-05-06`.
The review shows `1999-05-06` as the current value, so the loss is visible before Apply.

## Decisions

- A real year change still drops month and day, in the Doctor and in the tag editor. Keeping them
  would invent a date.
- The journal stores the date text as lofty hands it over. In Vorbis comments, MP4 and RIFF INFO
  that is the file's own text, so a date lofty cannot parse, such as `2007/05/12`, comes back too;
  today Undo deletes it. In ID3v2 (mp3, aac, wav) lofty has already normalised the text
  (`19990506` reads as `1999-05-06`, a time of day is dropped) or cannot read the file at all.
  That stays out of reach and is not promised anywhere.
- No migration. `before_value` and `current_value` are TEXT without a format check, and a year that
  is not a plain number already decodes to `DoctorValue::Text`.
- Undo stays strict: a file whose date changed after the Apply, even only month or day, is a
  conflict (DOC-5b).
- Out of scope: the tag editor's own journal rows keep the bare year, because the tag editor has no
  Undo. A separate `YEAR` item beside `DATE` is not recreated, and a date held only in `YEAR` comes
  back as `DATE`. Of two `DATE` comments only the first is journaled.

## Tasks (test first)

1. **Raw date in the guarded layer** (`L/tag_mutation_guarded.rs`)
   - `tagged_value` for Year returns the raw text: `ItemKey::RecordingDate`, else `ItemKey::Year`,
     the same order as lofty's `Tag::date()`. After that choice, empty or blank text becomes `None`.
     A blank `DATE` does not fall through to `YEAR`, because lofty's `date()` does not either.
     Without this rule an empty `DATE=` makes Undo fail for every field of that file.
   - `apply_guarded_value` for Year: `remove_date()`, then `insert_text(ItemKey::RecordingDate, raw)`.
     Plain years keep going through `set_date`, so an Apply writes what it writes today.
   - `after_value_is_valid` accepts any non-empty text for Year. The check that an Apply proposes a
     plain year in `u16` moves to the Doctor's job preparation (task 2).
   - One helper for year comparison, used by tasks 2 and 3: strict (equal text, or both all
     digits of at most four places with the same number, so `0999` equals `999`) and by year (parsed year of the file against a plain year; no
     parsable date equals `None`).
2. **Doctor write path** (`D/write.rs`)
   - `encoded` accepts `DoctorValue::Text` for Year as `expected`, and as `proposed` only for a
     revert job.
   - `decoded`, and `DoctorValue::decode` in `D/types.rs`: `Year` only when the text is a `u16` that
     prints back to the same text; otherwise `Text`. `19990506` and `0999` must not become numbers.
   - `prepare_files`: Apply compares the file with a plain expected year by year (scans from released
     versions stored only the year) and with a full expected date strictly. Revert always compares
     strictly. `prepare_job_with_lock` knows the kind.
   - The `GuardedTagChange.expected` of a pending row is `row.before`, the text just read. The commit
     guard is then strict: what is overwritten is exactly what the journal holds.
3. **Crash recovery** (`L/tag_write_job/recovery.rs`): `current` against `after` strictly first,
   then against `before`, where a plain or NULL `before` compares by year (no parsable date equals
   NULL). The by-year rule applies to the Year field only; other fields stay strict. Journal rows from released
   versions and from the tag editor hold a plain year while the file may hold a full date.
4. **Scan snapshot after a write** (`D/store.rs`, `CAST(v.after_value AS INTEGER)`): a restored
   `05/06/1999` or `19990506` casts to a wrong year. Parse `after_value` in Rust the way
   `Accessor::date` does and bind the year or NULL. Do not use `t.year`: it falls back to a second
   tag's date (`bf76e9c80d`, test `doc_1h_an_undone_year_stays_empty_beside_a_second_tag`).
5. **Full date in the review** (`D/scan.rs`)
   - Inside the remote block, after the album loop and before the preview summary is recomputed
     (`D/scan.rs:400`), read the date of every track that has a Year
     proposal or is a member of a Year group, with `read_tag_field_values(path, [Year])`, so that the
     tag chosen is the one the commit guard reads. This also covers readings reused from the previous
     scan. Call `publish_phase_progress` before each file, so that Cancel reaches the pass.
   - Always assign `current` from that read: `Year(n)` for a plain year, `Text(raw)` for other text,
     `Empty` for none. Never keep an older `Text`: a reused proposal may carry a stale full date, and
     the strict Apply would then conflict. Only a failed read keeps what was there.
   - Then drop an ordinary Year proposal whose freshly parsed year equals the proposed year. A reused
     proposal for 1999 on a file that now holds `1999-05-06` would otherwise be offered, and Apply
     would delete month and day. Group members stay and are skipped in the review, see next point.
   - `D/review.rs:603`: a member that already has the chosen year stays skipped. Compare the parsed
     year of a `Text` with the candidate; otherwise the review would offer `1999-05-06` to `1999`.
   - `D/grouping.rs:149-182` collapses rows by (field, current, proposed). Tracks of one album whose
     full dates differ therefore show as separate rows instead of one "All N tracks" row. That is
     intended: one row could not show what each file loses. Tracks with the same date still collapse.
   - No other reader is affected. The GTK review prints `Text` as it is, and the CLI, the Android FFI
     and the view crate have no Doctor surface.
   - A scan stored by a released version keeps showing the bare year until the next scan.
6. **Rules**: amend DOC-5a (the review shows the full date an Apply would discard;
   tracks whose dates differ get their own rows) and DOC-5b (the
   journal holds the exact date, Undo restores it) in `docs/ux-rules.md`, with rule-named tests.

## Tests (new modules; the existing Doctor test files are at the 800-line cap)

- Apply then Undo through the public Doctor API restores `1999-05-06`, one case per supported
  format: mp3, flac, ogg, opus, m4a, aac, wav. All seven can be built in code; put the builders in
  one new test-support module under `D/`. Builders in other test modules are private, copy them.
- Undo restores `2007/05/12` in a Vorbis file. No ID3 twin: lofty cannot read such a file.
- A Vorbis file with an empty `DATE=`: Apply and Undo both work, other fields of the file included.
- Undo of a journal row from a released version (plain `before_value`) writes that year.
- Undo is a conflict when only month or day changed after the Apply.
- Apply from a stored scan with a plain current year works on a file with a full date.
- Recovery: NULL `before` against a file with an unparsable date is NotApplied.
- Recovery: old plain `before` against a full date is NotApplied; full `after` of a revert is Applied.
- The review row shows the full date, also on a second scan that reuses readings; when the file has
  a plain year by then, the second scan shows the plain year.
- Album tracks with differing full dates get separate rows, with equal ones a single row.
- The scan snapshot after an Undo to `05/06/1999` (Vorbis) holds no wrong year.
- A reused proposal for 1999 on a file now holding `1999-05-06`, or `1999`, gives no row, and the
  file stays unchanged.
- A tag editor year edit on a file with a full date still works.
- Cancel during the date pass stops the scan.
- A Year group member that already has the chosen year gets no row.

Add cases; do not replace or loosen existing ones.

Line budget (cap 800): `D/write.rs` 774, `D/review.rs` 781, `D/store.rs` 742. The comparison helper
lives in the guarded module; extract a cohesive sibling rather than trimming comments.

## Parallelität

One strand. Tasks 2 to 5 all depend on the raw value and the comparison helper from task 1, and
tasks 2 to 4 meet in the same Apply and Undo tests, so there is no disjoint file group.

Owned files: `L/tag_mutation_guarded*.rs`, `L/tag_mutation.rs` (exports only), `L/tag_write_job/**`,
`D/**`, `docs/ux-rules.md` (DOC-5a, DOC-5b), `docs/plans/full-date-undo.md`.
