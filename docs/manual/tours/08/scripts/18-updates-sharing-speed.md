# Tutorial 18: Updates, sharing and speed

Length target: 2:20 (at most 5:00). The waits of the draft tour add up to about 2:10. Data: project `particle_study`. Tour: `../18-updates-sharing-speed.tour`.

## What this tutorial is going to discuss

This tutorial is for a group that shares projects, and for the person who installs the program.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Get a new version and go back
- Share a project with another person
- Test the speed of your computer

## Before you start

State at the start: the project after Tutorial 17, held open by a second program. Watch tutorial 7 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | The dialog **The project is in use** is open. | Two people share a folder. Only one can change a project. | The dialog. | 8 |
| 2 | Highlight the names. | The dialog says who has it open, where, and since when. | user, workstation. | 7 |
| 3 | Click **Open read-only**. | Click Open read-only to look at the project. | The project opens. | 6 |
| 4 | Tab **Analysis**, **All scans**, point at **Run on all**. | Open, compare and export work. Changing controls are grey. | A tooltip with the reason. | 10 |
| 5 | Highlight the line about read-only. | To change it, the other person closes it first. | **Read-only: nothing can be changed.** | 7 |
| 6 | **Project** > **Close project**. | After a crash the lock ends by itself. (then) At once on the same computer, else after one hour. | The start page. | 12 |
| 7 | Click **Help**. | Now the updates. Click Help. | The menu. | 4 |
| 8 | Highlight **Check for updates...**. | RVox looks for new versions once a day. (then) Or click Check for updates. | The entry. | 7 |
| 9 | No action. | It shows the changes before it installs, and keeps yours. | The menu. | 7 |
| 10 | Click **What's new...**. | What's new lists the changes of each version, offline. | The window. | 9 |
| 11 | **Close**, **Help**, highlight **Go back...**. | After an update, this entry brings the old version back. | The entry is grey. | 10 |
| 12 | `Esc`, title card with the command. | (title card) rvox diagnostics --benchmark | The card. | 10 |
| 13 | Title card with a result. | (title card) 822 million voxels per second | The card. | 9 |
| 14 | Title card with an example. | (title card) 1000 million voxels: a little over 1 second | The card. | 8 |

## Closing card

7 seconds. Title: "You can update safely, share a project, and test a computer." Second line: "Next: the user manual, chapter 9"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Lock ends on another computer | after 1 hour | from the manual |
| Speed test | 822 million voxels per second on 2 cards | to measure: run it again with the released program |

## Notes for the recorder

- `make.sh` starts `docs/dev/tours/analysis-lock-hold.tour` first. It holds the project for 150 seconds: this tour must start within a few seconds.
- Set `USERNAME=user` and `COMPUTERNAME=workstation` for both programs.
- The command window cannot be recorded. Use title cards.
- The window that offers a new version cannot show while `RVOX_NO_UPDATE` is set.
- The tour has 0 UNVERIFIED comments. `../RECORDING.md` lists them.
