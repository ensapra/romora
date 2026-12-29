# Romora's look in videos and pictures

For the showcase film and any later one. The code that draws it is in `scripts/showcase/film/`
([how to use it](../showcase.md)); start a new film from there.

**In a sentence:** black hardware in a black room, drawn by thin green light, with the real interface
as the brightest thing in the frame.

| | |
|---|---|
| Name | `wordmark-dark-bg.svg` (also `-light-bg`, `-mono`): the logo's r, unchanged, is the first letter of "romora". The other letters are drawn from it, not set in a font: the same height, thickness, corners and flat ends. Never the logo followed by the whole word. |
| Black | `#0E1015` background, `#161920` and `#1E222B` surfaces |
| Green | `#3DDC84`, and `#087554` for the second lamp. Light on edges, focus, progress and the square; never a filled background. |
| Text | `#ECEEF2`, secondary white at 72% |
| Other colours | Only from game art |
| Type | Inter, from `fonts/InterVariable.woff2`: 600, 92 px on a 1080p frame, letter spacing -0.03em, line height 1.06. Small line 500, 38 px. |
| Android's own text | Roboto, `fonts/Roboto-Regular.woff2` |
| Captions | One at a time, five words or fewer, off the interface, readable at 800 px wide |

**Light.** A dark studio: a thin white softbox above and two green ones at the sides
(`paint(a, b)` in `stage.js`). The backdrop stays nearly black, with one soft fold of light.
No hard lines, floating shapes, particles or lens flares.

**Devices.** Modelled in `devices.js`, black and unbranded, tilted 15 to 25 degrees. The interface on
them is always a recording, and pictures are cropped to fit, never stretched.

**Movement.** On the beat. The camera moves only to reach the next thing, unhurried and with a soft
stop; it never pushes in on a device for its own sake. Things that travel (covers, a port, a save)
leave a real place and land on a real place in the interface.

**Sound.** One piece of electronic music from start to end, in one style: no solos, no sudden change of
instruments. Scenes change on its beats. The only effect is one quick, soft swish, always the same, when
the camera sweeps to a new scene or the logo comes together. Covers, buttons and downloads are silent.

Both fonts are under the SIL Open Font License (`fonts/*-LICENSE.txt`).
