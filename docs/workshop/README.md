# Workshop: from a CT scan to a comparison of groups

A hands-on workshop of about two hours. The participants know their samples, but they have never used RVox, and they are not statisticians.

- [The walkthrough](walkthrough.md): eleven parts, from opening a large scan to reporting a result. Each part gives the reason first, then the steps.
- [The tutorials of the manual](../manual/08-tutorials.md): videos of the same steps.
- [The analysis chapter of the manual](../manual/09-analysis.md): all controls.

## What you need

- RVox 0.4.0 on Windows, on a computer with a graphics card.
- A large scan for Parts 1 and 2.
- Twelve small regions in two groups for Parts 3 to 11. The numbers in the walkthrough come from the regions `specimen_03` to `specimen_14` of the video tutorials.

The scans are not in this repository. You can use your own data: the steps stay the same, the numbers do not.

## Before a workshop

1. Do the walkthrough one time yourself, on the computer that the participants use.
2. Put the large scan on a fast local disk of each computer. A network folder is slow when many persons read at the same time.
3. Prepare the twelve regions. Use the section **Crop region** of the 3D view, or the example `reduce_scan` with `--crop`.
4. Keep a finished project as a reference, for persons who fall behind.

## What to tell the participants

- The regions come from one specimen. The p-value shows how the tool works. It is not a finding.
- Look at **Count the class** in the step **4 Count** before you count.
- Set **Decimation** back to **1 (full)** after Part 1.

## The pictures

The pictures in `img` come from tours of the program on the neutral regions, cropped and numbered with `rvox annotate`. The strokes and the clicks are those of the trial tours of the 0.3.0 tutorials.

**Out of date:** the steps in the text are those of RVox 0.4.0, but the pictures `01-load-options`, `06-new-project`, `07-datasets`, `08-strokes`, `11-heldout`, `14-count`, `15-counts`, `16-compare` and `17-pairs` still show the layout of 0.3.0. The pictures `09-cores`, `10-wipe`, `12-only`, `13-small` and `18-pick` show the data only and are still correct.
