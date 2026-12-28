# Tutorial 12: Compare groups

Length: 3:16 minutes. Data: project `particle_study` after Tutorial 10, then the synthetic demo project (12 scans). Trial tour: `trial/12b.tour, then 12.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Why three regions of one specimen are not enough
- Read the dot plot and the test
- What a p-value can and cannot say
- Export the numbers with their origin

## Before you start

Do Tutorials 9 and 10 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Project particle_study, tab **Datasets**. Click **Groups...**. Add the groups A and B. Click **Close**. | Click Groups and type a name for each group: here A and B. | The groups A and B. | 10 |
| 2 | Choose A for specimen_03 and specimen_04, B for specimen_05. | In the table, choose the group of each scan. | A, A and B in the column **Group**. | 9 |
| 3 | Click the tab **Compare**. | Click Compare. Each dot is one scan: 53 and 46 in A, 66 in B. | Three dots and a test. | 8 |
| 4 | Highlight the numbers of the dots, then the column **Review**. | First problem: only the 53 is reviewed. The other two still hold wrong clumps. | reviewed, not yet, not yet. | 9 |
| 5 | Highlight the note about specimens at the right. | Second problem: these are three regions of one specimen. The test needs different specimens. | The note: two scans of one specimen are not two specimens. | 10 |
| 6 | Highlight **p 0.667 (exact)**. | The program cannot know this. You must know it. Do not use this result. | p 0.667. | 8 |
| 7 | Open the demo project. Show a title card: "Synthetic data. A computer made these 12 scans." | To show a comparison, the next 12 scans are synthetic. The result is an example, not a finding. | Three groups on the tab **Compare**. | 9 |
| 8 | Highlight the plot. | Group A has 4 specimens, B has 4, C has 2. The line is the middle value of the group. | Medians 12, 6.5 and 2. | 9 |
| 9 | Scroll down. Highlight **Scans without a value**. | C should have 4. The list below names the 2 scans without a result, and why. | specimen_11 and specimen_12: no result. | 9 |
| 10 | Scroll up. Select **Only reviewed counts**. | Select Only reviewed counts. Now only 5 scans are left: the others were not reviewed. | 4 dots in A, 1 in B, none in C. | 9 |
| 11 | Clear it. Tab **Datasets**. Click **Run on all 12...**, then **Run**. Wait. Click **Close**. | Clear it again. Count the missing scans with Run on all. | **Counted 2 of 2 scans.** | 11 |
| 12 | Click the tab **Compare**. | Now each group has 4 specimens. | Medians 12, 6.5 and 1.5. | 6 |
| 13 | Highlight **p 0.000173 (exact)**. | The test asks: how often does chance alone make groups that differ this much? Here: almost never. | Kruskal-Wallis, H 9.95, p 0.000173. | 11 |
| 14 | No action. | So at least one group differs. The test does not say which one, and not how much. | No change. | 8 |
| 15 | Scroll down. Highlight the column **p (Holm)**. | The table compares each pair. Use the column p (Holm): it corrects for three comparisons. | 0.0857 in each row. | 10 |
| 16 | Highlight the note below the table. | 0.0857 for each pair is the lowest possible value with 4 specimens. More specimens are necessary. | The note about the group sizes. | 10 |
| 17 | No action. | A p-value above 0.05 does not show that groups are the same. Look at the dots and at the numbers. | No change. | 10 |
| 18 | Scroll up. Highlight the section **Where the numbers come from**. | This section says which classifier, which limits and which scans made the numbers. | The section at the right. | 9 |
| 19 | Highlight the list **Counts**. | Do not mix picked counts and classifier counts without need: they are two ways to measure. | Three choices. | 9 |
| 20 | Highlight **Export table...**. | Export table writes the values, the test and all these lines into one CSV file. | The button. | 7 |

## Closing card

7 seconds. Title: "Use different specimens, enough of them, and count all of them the same way." Second line: "Next: Tutorial 13, Updates, shared projects and speed"

## Numbers and settings

| What | Value |
|---|---|
| Groups | A: specimen_03 and specimen_04, B: specimen_05 |
| Demo project | `make_analysis_demo`, a new one for each take |
| Results that must show | 53, 46, 66 and p 0.667; then medians 12, 6.5, 2; after the run 12, 6.5, 1.5; H 9.95, p 0.000173; Holm 0.0857 three times |

## Notes for the recorder

- Two recordings with two projects: join them at the title card. A tour cannot open a second project.
- The demo scans have the names specimen_01 to specimen_12. They are not the real scans. The title card must say so.
- Keep the words "synthetic" and "not a finding".
- After the first group is set, the first "-" of the table is in the column **Grey values**. The trial tour uses the second one.
