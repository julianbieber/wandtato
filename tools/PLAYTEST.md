# Playing the game to check a change

`tools/play` runs the real game on a display of its own that nobody sees, sends it
keys and the mouse, and saves screenshots for you to look at. It never touches the
desktop of the person whose machine this is.

## First run

From the root of your worktree:

```bash
tools/play start                # builds this worktree, returns once the menu is drawn
tools/play click 640 224        # Play!
tools/play shot /tmp/before.png
tools/play hold d 1             # walk right for a second
tools/play shot /tmp/after.png
tools/play stop
```

Open both pictures. The player is the hooded figure with the lantern: in the middle in
the first, further right in the second.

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

Set variables on `start`, and every run of that game begins where you want to look:

```bash
WANDTATO_WAVE=10 WANDTATO_GOLD=500 WANDTATO_IMMORTAL=1 tools/play start
```

| Variable | What it does | Values |
| --- | --- | --- |
| `WANDTATO_WAVE` | runs start at this wave | 1 to 10 |
| `WANDTATO_GOLD` | runs start with this much gold | 0 to 1000000 |
| `WANDTATO_IMMORTAL` | `1` keeps the player from losing health; hits still show | 0 or 1 |
| `WANDTATO_PLAYER_FEELS` | these surfaces affect the player as they do enemies | `all`, `none`, or some of `water,ice,lightning,steam` with commas between them |

- They work with `cargo run` too. Release builds ignore them.
- A value outside these stops the game at once, and `start` prints which variable it was.
- They are read when the game starts: to change one, `stop` and `start` again.
- **The break between waves, with something to spend:** start with gold and
  `WANDTATO_IMMORTAL=1`, click Play!, and `wait` until the countdown is over.
- **The won screen:** the same with `WANDTATO_WAVE=10`.
- **The boss:** `WANDTATO_WAVE=10`. He is there from the start, on the right of the player.
- **The death screen:** a late wave without `WANDTATO_IMMORTAL`, standing still.

## Letting the surfaces affect the player

Water, ice, lightning and steam affect only enemies. To try out how the game plays when
they affect the player too, in your own window:

```bash
WANDTATO_PLAYER_FEELS=all cargo run
WANDTATO_PLAYER_FEELS=water,steam cargo run      # only these two
```

- **water:** the player walks at half speed in it.
- **ice:** the player is held for two seconds where water freezes under them, and slides on
  ice after that.
- **lightning:** the player takes its damage when it runs through the water they stand in.
- **steam:** the player is hurt in it at a steady pace.

To get there at once, add `WANDTATO_GOLD=500` and buy Water flask, Frost shard, Lightning
and Bomb. With `WANDTATO_IMMORTAL=1` the hits only show.

## Judging whether a run can be won

`just autoplay` plays twenty whole runs without a window, in seconds, and prints how
each went. Use it after changing a number of the game, and compare the tables from
before and after.

```bash
just autoplay            # seeds 1 to 10
just autoplay 7 42 1000  # these seeds
```

Two players take every seed:

- **still** stands in the middle and buys nothing.
- **mover** keeps away from enemies, goes for gold, and between waves buys what it can
  afford and puts the spells into its wands.

A row shows the wave the run reached and whether it was won, then `kills/gold
collected/health lost` for each wave.

- **The same seed gives the same row** until the game changes. The seed decides the
  maze of every wave and what the shop offers.
- **The mover plays sensibly, not well.** A run it wins can be won; one it loses may
  still be winnable.
- It counts game time in steady frames, 60 to the second, and ignores the `WANDTATO_`
  variables but `WANDTATO_PLAYER_FEELS`. The mover does not know of it and walks into
  water, ice and steam as ever.
- To see a change on the screen you still need `tools/play`.
