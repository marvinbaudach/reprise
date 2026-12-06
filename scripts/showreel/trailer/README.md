# The trailer's sound

The Showroom's trailer is a 91.9 s film with a theme and a sparse narration. These
three scripts are the way its first sound was made: they turn one generated music source
into the theme, put the theme under the picture, and lay the narration over it.
They are kept so the soundtrack can be rebuilt when the picture changes, without
reconstructing the decisions from the finished film.

## The current film's music

The film now on the Showroom uses a different song from the one these scripts
built. It is an instrumental generated with ElevenLabs Music
(`eleven_music_v2_5`), edited by the maintainer, and its mix was assembled
outside the repository. The scripts below, the 58 s source named in the table
and the `vo_mix.py 9` mix describe the earlier theme and are kept as the record
of that build; the narration and its timing on the 91.9 s timeline are the same.

## What is not here

The music, the narration, the takes and every film are **not** in this repository.
The music and the voice are generated audio, and generated audio stays out of the
tree for licensing reasons; the takes and encodes are deliverables, not source.
Only the scripts live here.

The maintainer keeps all of it in one folder outside the repository, by default
`~/Videos/reprise-reshoot`. `build_theme.py` finds its source through
`TRAILER_DIR`, which overrides that default; `vo_mix.py` works relative to the
folder it is run from and `mux_v6.sh` takes its files as arguments. The scripts
only need the folders below:

| Path under `TRAILER_DIR` | Holds |
|---|---|
| `music-candidates/theme/T-current-theme-58s.wav` | the generated 58 s music source |
| `music-t2/` | the built theme (`film_theme.wav`), its join report and plan |
| `cut/` | the picture-only films, `cut/vo/line-01.mp3` to `line-07.mp3` and the narration mix |

## The scripts

Run them in this order. They need `ffmpeg`/`ffprobe` and Python with `numpy`,
`soundfile`, `librosa` and `scipy`; none of them changes anything inside the
repository.

| Order | Script | What it does |
|---|---|---|
| 1 | `build_theme.py` | Cuts the source into bar-accurate splices (10 ms before each downbeat, 8 ms equal-power crossfades) and writes `film_theme.wav`, `join_report.txt` and `theme_plan.json` to the current directory. Run it from `music-t2/`. |
| 2 | `mux_v6.sh PICTURE.mp4 THEME.wav OUT.mp4` | Copies the picture's video stream and muxes the theme under it: 0.3 s fade-in, fade-out under the outro, two-pass loudnorm to -16 LUFS / -1.5 dBTP, AAC 256k. This is the music-only film. |
| 3 | `vo_mix.py [SPEECH_DB [DUCK_DB]]` | Places the seven narration clips on the theme, ducks the music under each line and writes `vo/narration_stem.wav`, `vo/_mix.wav` and `vo/placement.tsv`. Run it from `cut/`; the published mix used `python3 vo_mix.py 9`. |

The recorded narration chain ends with a limiter (`alimiter` at 0.76) on
`vo/_mix.wav` and a plain `ffmpeg` mux of the result onto the picture. Neither
step is scripted here. The maintainer's handoff notes record that the narrated
films of later pictures were made by stream-copying the audio of the v9
narrated film onto the new picture, and the records do not pin which picture
the published encode used, so check the film against the maintainer's cut notes
before relying on a rebuild. `vo_mix.py` has the film length (91.9 s) and the placement of the
seven lines written into it; a different cut needs those edited.
