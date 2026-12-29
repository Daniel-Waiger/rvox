# RVox user manual

RVox shows CT data in 3D and in slices. This manual tells you how to use each part of the program.

## How to use this manual

- Each tool has two parts. **In short** tells you what the tool does. **Details** tells you how to use it.
- A small picture shows the controls. Numbers on the picture point to the controls. A table below the picture gives the name and the function of each number.
- When a control changes the picture of your data, two pictures show the result: **Before** and **After**.
- In the program, hold the pointer on a control to read its tooltip. Click an **i** button to open this manual at that topic.
- To find a topic, type one or more words in the **Search the manual** field. The field is at the top left of the manual page (`index.html`). See [Search the manual](01-get-started.md#manual-search).

## Chapters

| No. | Chapter | Contents |
|---|---|---|
| 1 | [Get started](01-get-started.md) | The window, how to open a dataset, the tabs, the side panel and the load options |
| 2 | [3D view](02-3d-view.md) | Mouse controls, the rules for the tools, Render, Clipping, Crop region and Camera sections |
| 3 | [Colours](03-transfer-function.md) | The transfer function: colour and opacity, the curve editor, presets |
| 4 | [Movie and export](04-flight-recorder-and-export.md) | Keyframes, turntable, movies, pictures |
| 5 | [Slices](05-slice-view.md) | Planes, slices, the orthogonal views and the crosshair |
| 6 | [Measure](06-measure.md) | Line, freehand, polygon and magic wand; labels; totals; export |
| 7 | [Menus and tools](07-menus-and-tools.md) | Each menu item, the palettes, updates, diagnostics, the command line, problems |
| 8 | [Tutorials](08-tutorials.md) | 13 tutorials with videos: the viewer, the analysis from project to group comparison, updates and sharing |
| 9 | [Analysis: count objects and compare groups](09-analysis.md) | The Analysis tab: projects, train a classifier, check it, count particles, review, compare groups |

## Words in this manual

The manual uses one word for one thing. For example, a **slice** is one 2D picture of the volume, and a **pane** is one of the three pictures in the orthogonal views. The full list is in [the writing rules](STYLE.md#2-glossary-use-these-words-only).

## The example data

The pictures in this manual show a micro-CT scan of a specimen. The loaded volume has 2016 x 2016 x 878 voxels. One voxel is 7.08 µm. Chapter 8 uses its own example scans ([Before you start](08-tutorials.md#before-you-start)). Chapter 9 uses synthetic data.

## For maintainers

- The rules for the text and the pictures are in [STYLE.md](STYLE.md).
- Each picture comes from a tour script in `tours/`. See `docs/dev/tour-scripting.md`.
- `python docs/manual/build_html.py --check` makes `index.html`, the page that the **i** buttons open. It also makes sure that each help topic has an anchor.
