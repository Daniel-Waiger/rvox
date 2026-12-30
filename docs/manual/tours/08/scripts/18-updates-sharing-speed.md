# Tutorial 13: Updates, sharing and speed

Length: 2:14 minutes (recorded). Data: project `particle_study` after Tutorial 12 (12 scans). Recording tour: `13-updates-sharing-speed.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Get a new version and go back
- Share a project with another person
- Test the speed of your computer

## Before you start

Do Tutorial 5 first for the part about projects.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Two programs on one project. The dialog **The project is in use** is open. | Two persons can use one project on a shared folder, but only one can change it at a time. | The dialog with user, computer and time. | 9 |
| 2 | Highlight the names. | The dialog says who has the project open, on which computer, and since when. | user, workstation. | 7 |
| 3 | Click **Open read-only**. | Click Open read-only to look at the project. | The project opens. | 5 |
| 4 | Tab **Datasets**. Move to **Run on all 12...**. | You can open scans, compare and export. Controls that change the project are grey. | A tooltip with the reason. | 9 |
| 5 | No action. | To change the project, the other person closes it. Then open it again. | **Read-only: nothing can be changed.** | 7 |
| 6 | Click **Project**, then **Close project**. | After a crash, the lock ends by itself: at once on the same computer, else after 1 hour. | The start window. | 9 |
| 7 | Click **Help**. | Now the updates. Click Help. | The menu. | 4 |
| 8 | Highlight **Check for updates...**. | RVox looks for a new version once a day. You can also click Check for updates. | The entry. | 8 |
| 9 | No action. | RVox shows what changed before it installs. It keeps the version that you had. | No change. | 7 |
| 10 | Click **What's new...**. | What's new lists the changes of each version. It needs no network. | The window **What's new**. | 8 |
| 11 | Close the window. Click **Help**. Highlight **Go back to the previous version...**. | After an update, this entry brings the old version back. | The entry is grey: no update was made here. | 8 |
| 12 | Click away. Show a title card: "rvox diagnostics --benchmark". | For speed, open a command window and type this command. It needs less than a minute. | The title card. | 9 |
| 13 | Title card with the result: "Run over a whole scan: 822 million voxels per second on 2 cards". | Look at the line Run over a whole scan. It says how many voxels get a class in one second. | The title card. | 9 |
| 14 | No action. | Example: a scan with 1000 million voxels then needs a little more than 1 second. | The title card. | 8 |

## Closing card

7 seconds. Title: "You can update without risk, share a project, and test a computer." Second line: "Next: the user manual, chapter 9"

## Numbers and settings

| What | Value |
|---|---|
| Names in the dialog | USERNAME=user, COMPUTERNAME=workstation for both programs |
| Benchmark on the test computer | 1 card 533, 2 cards 822 million voxels per second (synthetic data, 384 x 384 x 384) |

## Notes for the recorder

- `make.sh` starts `docs/dev/tours/analysis-lock-hold.tour` first, and this tour a few seconds later, both with the same project.
- A title card covers the captions. So scenes 12 to 14 are title cards: the large line is the command or the result, and the caption text is below it.
- The dialog shows the file name of the project. Use `particle_study.rvoxproj`.
- Do not show **Tools** > **Diagnostics...** or the folder of the project: they show folders and a user name.
- The window that offers a new version cannot be shown while `RVOX_NO_UPDATE` is set (FINDINGS.md, F8).
- The command window cannot be recorded by a tour. Use title cards.
