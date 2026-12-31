# Playing the game to check a change

`tools/play` runs the real game on a display of its own that nobody sees, sends it
keys and the mouse, and saves screenshots for you to look at. It never touches the
desktop of the person whose machine this is.

## First run

From the root of your worktree:

```bash
tools/play start                # builds this worktree, returns once the menu is drawn
tools/play click 640 11         # Play!
tools/play shot /tmp/before.png
tools/play hold d 1             # walk right for a second
tools/play shot /tmp/after.png
tools/play stop
```

Open both pictures. The player is the light blue square: in the middle in the first,
further right in the second.

`start` can take minutes when other worktrees are building, so give it a timeout of
ten. The game keeps running between commands, so each one can be its own call, and
the fight goes on while you look at a picture. `tools/play press Escape` pauses and
resumes it.

Always finish with `tools/play stop`, also after something failed.

## Commands

| Command | What it does |
| --- | --- |
| `start` | builds this worktree and starts its game |
| `stop` | ends that game and its display; harmless when none is running |
| `click X Y` | clicks the left button |
| `drag X1 Y1 X2 Y2` | drags from the first point to the second |
| `move X Y` | moves the mouse, to hover something |
| `hold KEY... SECONDS` | holds keys together, then releases them: `hold w d 0.5` |
| `press KEY...` | taps keys one after another |
| `down KEY...`, `up KEY...` | keeps keys down until you release them |
| `wait SECONDS` | lets the game run |
| `shot FILE.png` | saves the whole window |
| `log` | prints the log of the game, panics included |

`just play start` and so on do the same.

Keys: `w` `a` `s` `d`, `Left` `Right` `Up` `Down`, `Escape`, `space`, `Return`.

## Finding where to click

The window is 1280 by 720 and a screenshot shows it pixel for pixel, `0 0` at the top
left. Take a screenshot, read the position of the thing in it, click there. Buttons
move when the layout changes, so take positions from a fresh picture.

If your image viewer shrinks pictures, scale the position back up to 1280 by 720.

## What to expect

- **The game may run in slow motion.** It is drawn without a graphics card, and below
  30 frames a second game time falls behind real time. A second of `hold` can move
  the player less than a second's worth, and a 30 second wave can take a minute or
  more. Read the countdown in a screenshot; do not measure speeds with `hold`.
- **Input is not lost to that.** Clicks, drags and taps wait for the game to draw a few
  frames after every step.
- **After changing code**, run `stop` and `start` again. A running game keeps the build
  it was started with.
- **One game per worktree.** Games of different worktrees do not disturb each other.
- **`the game has exited`** means it crashed or Quit was clicked. `tools/play log` tells
  which. Then `start` again.

## Reaching a later moment

To see the break between waves without playing a whole one, shorten `WAVE_LENGTH` in
`src/gameplay/waves.rs`, `start`, look, and undo the change before you commit. The
player starts with no gold; stand near the drops, or give some in the same temporary
way.
