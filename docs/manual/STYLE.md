# RVox user manual - writing rules

Every chapter of the manual obeys these rules. They follow ASD-STE100
(Simplified Technical English) as far as a software manual can.

## 1. Language

1. Write short sentences. A procedure step has 20 words or fewer. A descriptive sentence has 25 words or fewer.
2. Give one instruction in each step. Start the step with a verb in the imperative: "Click **Fit**."
3. Use the active voice and the present tense. Write "The program shows the slice", not "the slice will be shown".
4. Use one word for one thing, always. Use the words in the glossary below. Do not use a second word for variety.
5. Use articles (a, an, the). Do not use contractions. Do not use "please", "simply", "just", "easily" or "of course".
6. A paragraph has one topic and six sentences or fewer.
7. Write numbers with their units: "7.08 µm", "2 seconds".
8. Write the names of controls in bold exactly as the program shows them: **Magic wand**, **By label**.
9. Write keys and mouse actions like this: `Shift` + left drag, `Ctrl` + wheel, double-click.
10. After a step that changes the screen, say what the user sees: "The program draws the line and adds it to the list."
11. Use these labels at the start of a paragraph, in capitals, when they apply:
    `NOTE:` information that helps. `CAUTION:` the user can lose work or data.
12. Do not name anatomy or biology in the example data. Call it "the specimen", "a dense structure", "a cavity".
13. Describe only what the program does now. Run it to make sure. When a function has a limit, state the limit.

## 2. Glossary (use these words only)

| Word | Meaning |
|---|---|
| dataset | The folder of slice files (or one volume file) that you open. |
| volume | The 3D data in memory after the program loads a dataset. |
| voxel | One element of the volume. |
| slice | One 2D picture of the volume, at right angles to an axis. |
| plane | The direction of a slice: XY, XZ or YZ. |
| tab | **3D view**, **Slices** or **Analysis**, at the top of the window. |
| 3D view | The picture of the volume in the **3D view** tab. |
| slice image | The picture of a slice, in the **Slices** tab or in a step of the **Analysis** tab. |
| pane | One of the pictures when **Ortho** shows three slices together. |
| side panel | The column of sections on the right of the window. |
| section | One block of the side panel with a coloured header, for example **Render**. |
| group | The sections with one heading in the side panel: **Look** or **Tools**. |
| step | One numbered part of the **Analysis** tab, for example **2 Train**. |
| tool | A function that takes the left mouse button over a picture, for example **Magic wand**. |
| control | A button, slider, field, check box or list that you can operate. |
| pointer | The mouse pointer. |
| click, double-click, right-click, drag | The usual mouse actions. "Drag" means: press the left button, move, release. |
| select | To make a control, a tool or a measurement the active one. |
| measurement | One line, freehand line, polygon or magic-wand region with its numbers. |
| id | The number of a measurement. Each measurement has a different id. |
| label | The name that you give to a structure. Many measurements can have the same label. |
| crosshair | The two lines in a pane that show where the other two planes cut it. |
| crop region, region | A part of the volume that you mark with a box, a cylinder or an outline in the **Crop region** section. |
| substack | The scan that the program saves from a crop region: a folder of slices with a voxel size. |
| handle | A small shape in the 3D view that you drag to change a crop region. |
| transfer function | The curves that change voxel values into colour and opacity. |
| preset | A transfer function that the program supplies. |
| keyframe | A stored camera position (and clipping) at a time in the section **Movie**. |
| tooltip | The short text that the program shows when the pointer stays on a control. |

## 3. Structure of a chapter

1. Start with a level-1 heading and a paragraph of three sentences or fewer that says what the chapter covers.
2. Add "In this chapter" with links to the sections.
3. Give each section, tool or group of controls this pattern:

   ```markdown
   <a id="render.mode"></a>
   ### Mode

   **In short:** One or two sentences. What it does and when you use it.

   **Details**

   Explanation, then a table of the controls, then a procedure, then pictures.
   ```

   The "In short" text must be complete without the details.
4. Put an anchor `<a id="TOPIC-ID"></a>` on its own line before the heading, table row or paragraph that
   documents each help topic of your chapter. The topic ids are in `docs/dev/help-topics.md`. The program
   opens the manual at these anchors, so every topic id that your chapter owns MUST have exactly one anchor.
   A group of small controls can share one table: put each control's anchor in the first cell of its row.
5. End each chapter with "See also" links.

## 4. Pictures

1. Make every picture with the program itself, from a tour script (`docs/dev/tour-scripting.md`).
   Do not edit pictures by hand. Commit the script so that the picture can be made again.
2. Prefer a small picture of the controls in question ("snippet") with numbered pointers
   (`rvox annotate`). Use a picture of the full window only to show the layout of the window.
3. When a control changes what the user sees, show the state before and the state after
   (`rvox compose ... --labels "Before" "After"`). Change one thing only between the two pictures.
4. Refer to pointer numbers in a table directly below the picture: | No. | Control | Function |.
5. Give each picture alt text that says what it shows, and a caption in italics below it.
6. Use the example dataset for all pictures of data. Use the synthetic phantom only when a known shape helps.
7. Files: `docs/manual/img/<chapter-number>/<name>.png`. Width 1400 pixels or less. Aim for 300 KB or less;
   reduce the size with Pillow if necessary (a JPEG at quality 85 is permitted for large 3D pictures).
8. Tour scripts: `docs/manual/tours/<chapter-number>/<name>.tour`, plus one `make.sh` that runs them all
   and the `annotate` / `compose` commands.

## 5. Links

- Link to another chapter with a relative link and the anchor: `[Mode](02-3d-view.md#render.mode)`.
- Do not link to the internet, except to the project page.
