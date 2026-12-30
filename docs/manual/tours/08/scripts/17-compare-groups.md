# Tutorial 17: Compare groups

Length target: 4:40 (at most 5:00). The waits of the draft tour add up to about 3:48. Data: project `particle_study`, all 12 regions. Tour: `../17-compare-groups.tour`.

## What this tutorial is going to discuss

Step 6, **Compare**, shows one dot for each scan and asks a question: do the groups differ? The test answers how often chance alone would give such a difference. It cannot say that two groups are the same.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Put the scans into groups
- See when there are too few scans
- Read the dot plot, the test and the pairs
- Export the numbers with their origin

## Before you start

State at the start: the project after Tutorial 15. Watch tutorial 15 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Title card, tour command `title`. | (title card) 12 regions of one specimen | The card. | 9 |
| 2 | Point down the column **Count**. | Six regions have hairs, six are thin sheet. (then) Do the parts with hairs hold more particles? | 12 rows with a count. | 7 |
| 3 | Open the project line, **Groups...**, type two names. | Open the project line, click Groups, name two groups. | Two groups. | 16 |
| 4 | Choose **Hairy part** for `specimen_03`, `04`, then `06` to `09`. | In the table, choose the group of each scan. | Six scans in the group. | 10 |
| 5 | Choose **Thin sheet** for `specimen_05`. | With one scan in a group, no test can help. | An amber warning. | 12 |
| 6 | Choose **Thin sheet** for `10` to `14`. | Add the other sheets. Now both groups have six. | No warning: 6 and 6. | 7 |
| 7 | Open step **6 Compare**. | Open step 6, Compare. Each dot is one scan. (then) The line is the median, the middle value of the group. | Two groups of dots. | 11 |
| 8 | Highlight the two medians. | The medians are 168.5 and 17 particles. | Two numbers. | 7 |
| 9 | Highlight p. | The test asks how often chance gives such a difference. (then) Here: less than one time in a hundred. | The p-value. | 10 |
| 10 | Highlight the effect. | The effect says how clearly the groups are ordered. (then) Near minus one: almost every sheet counts fewer. | -0.89. | 11 |
| 11 | Choose the measure **Mean particle diameter (µm)**. | Change the measure: the mean diameter barely differs. | Two almost equal medians. | 10 |
| 12 | Highlight the last note of the test. | A large p does not show that groups are equal. | The note. | 7 |
| 13 | **Particles per specimen**, tick **Only reviewed counts**. | Tick Only reviewed counts: one scan is left. | One dot, no test. | 10 |
| 14 | Clear it. | Clear it. This is an example, not a finding. | All dots are back. | 9 |
| 15 | **All scans**, **Add factor...**, `Shape` with three groups. | A second grouping: add the factor Shape. | A second column. | 17 |
| 16 | Step **6 Compare**, **Group by** > **Shape**. | Group by Shape. Three groups need the Kruskal-Wallis test. | Three groups. | 12 |
| 17 | Highlight **Pairs of groups**. | It says that a group differs, not which one. (then) The table of pairs shows which groups differ. | Three pairs. | 11 |
| 18 | Highlight **p (Holm)**. | Use p (Holm), corrected for testing three pairs. | Three corrected values. | 8 |
| 19 | Highlight the pair Narrow hairy and Sheet. | Corrected, no pair is below 0.05. (then) The groups are too small: one has two scans. | 0.0381 and 0.114. | 10 |
| 20 | Open **Advanced** of step 6. | Advanced shows where the numbers come from. (then) It names the classifier, the limits and the scans. | **Where the numbers come from**. | 10 |
| 21 | Highlight **Export table...**. | Export table writes values, test and origin to a CSV. | The button. | 7 |

## Closing card

7 seconds. Title: "Group the scans, look at the dots first, then at the test." Second line: "Next: Tutorial 18, Updates, sharing and speed"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Groups | Hairy part: 03, 04, 06 to 09. Thin sheet: 05, 10 to 14 | from the last recording |
| Shape | Narrow hairy: 03, 04, 06, 07. Wide hairy: 08, 09. Sheet: 05, 10 to 14 |  |
| Medians, two groups | 168.5 and 17 | to measure |
| Test | U 34, p 0.00866, effect -0.89 | to measure |
| Mean diameter | 35.24 and 34.05 µm, p 0.662 | to measure |
| Three groups | H 7.82, p 0.00519, Holm 0.143, 0.114, 0.143 | to measure |

## Notes for the recorder

- All counts follow from the strokes of Tutorials 9 and 14. Read every statistic again, and change the captions of scenes 8, 9, 11, 19 and the highlights.
- Do not leave out the title card.
- The group choices are made with `record pause`. Look at the table after the take.
- Keep the project after this tutorial (`after17`).
- The tour has 4 UNVERIFIED comments. `../RECORDING.md` lists them.
