# How to record the tutorials again

`PLAN.md` says what each tutorial teaches, which data it uses and in which state it starts. `make.sh` records.

## Before a take

1. Make a release build of the version that will be released.
2. Set `RVOX_TUTORIAL_DATA` (the folder with `specimen_01` to `specimen_14`), `RVOX_TUTORIAL_WORK` (a folder with a
   neutral name: the videos show it), `RVOX` and `OUT`. `make.sh` sets the other variables.
3. Unset `RVOX_ANALYSIS_PROJECT` in your shell.
4. Do a trial without `record`, with short waits and a `shot` before each caption. Look at the pictures.
5. Record Tutorial 1 alone: its first window shows measured speeds of the graphics card. `make.sh` starts it as on a new
   computer (`RVOX_SYSTEM_CHECK=first`), with a cache in the work folder.

## Order and states

`bash docs/manual/tours/08/make.sh NN` records one tutorial. `OUT/projects` keeps the project after Tutorials 7, 9, 14,
15 and 17. A new take of Tutorial 9 or 14 with other strokes changes the numbers of all later analysis tutorials: record
them again. When only the captions change, the strokes and the numbers stay the same, and the later videos stay valid.

Tutorial 12 does not use the classifier of Tutorial 9. `make.sh` first runs `prepare/12-few-strokes.tour`, which makes a
classifier without Background strokes between the hairs. The lesson needs its mistakes.

## After a take

1. Look at one picture for each caption, and at each picture that stands beside a score.
2. Read each number again. When it differs, change the text, not the picture.
3. `shrink.sh <OUT>/masters NN` writes the small copy into `docs/manual/video`. Never put a full recording into the repository.
4. `python docs/manual/tours/08/make_pictures.py <OUT>/masters` makes the pictures. Its times are those of the last takes:
   read them again in `OUT/NN/tour.log`.
5. `python docs/manual/tours/check_tutorials.py`, `python docs/manual/build_html.py --check`, `python site/build.py --check`.

## Speech

A voice-over is made from the captions. `speech.json` holds the measured time of each text (Kokoro-82M, voice af_heart,
speed 0.9). `python docs/manual/tours/narration.py --stretch <tour>` lengthens a wait that is too short. A new text that
is not in the file gets an estimate, which is longer than the speech.

## Traps

- **A stroke must lie in the visible part of the slice.** After a zoom, a stroke above the picture lands on the bar over it
  and moves the slice slider.
- **Strokes decide the numbers.** They are fractions of the image, so the size of the pane does not matter. Strokes are
  saved in the project at once: start each take from the kept state.
- **Paint where the classes meet.** Without Background strokes beside the hairs and the wall, dark air is called Hair. The
  scores do not show it, because they only test painted voxels.
- **The clump rule** counts an object with over 1.6 times the usual volume as several. Our particles differ in size, so
  the tutorials turn it off.
- **Two numbers.** With the clump rule on, the step Count shows the objects that the program found and a number of
  particles that holds an estimate from large objects. A caption names both. It never gives the larger number alone.
- **A pointer that rests on a control opens its tooltip.** Move it to an empty part of the window.
- **A text target is the n-th match in reading order.** A new label on the screen shifts the count.
- **A control of the panel that is out of view** can be reached by its id, not by its text. The bar of a step below a long
  open fold cannot be reached: close the fold first.
- **The lock dialog (18):** the first program holds the project for 150 seconds only.
- **The warning about small groups moves the rows** of the table (17).

## When the next version is released

The videos show RVox 0.4.0. When a later version is released:

- Record Tutorials 1, 8, 15 and 18 again.
- Tutorial 8: add a scene for the preview of the removed objects.
- Tutorial 15: add a scene for **Show method**.
- Tutorial 18: add captions for quitting, for session recovery and for moving a study.
- Add a tutorial for analysis recipes, project presets and the check of selected scans, after Tutorial 17.
- Tutorial 17, written steps: a CSV export must go outside the project folder.

## Open questions for the owner

- May the twelve regions and the two scans be shown in public videos?
- A person must repeat the marks of the particles (`reference/`). A software tool made them.
