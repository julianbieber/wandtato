# Wandtato

A dummy project for trying out herdr and Herdr World. Names and numbers below are
starting points, not decisions.

## Game Concept (1-2 sentences)

A Brotato-like arena survivor: short waves, auto-firing weapons, a shop between
waves. The weapons are Noita-like wands, and the shop sells spells to slot into them
rather than finished weapons.

## Core Gameplay Mechanics

- **Arena waves** — the player only moves; wands aim at the nearest enemy and fire on
  their own. A wave ends on a timer.
- **Wands** — a wand has a number of slots, a cast delay, a recharge time, and a mana
  pool that refills over time.
- **Wand crafting** — spells sit in the slots in order and are cast left to right. A
  modifier changes the next projectile, a multicast casts the next few at once, and a
  trigger casts what follows it where its projectile hits.
- **Shop** — enemies drop gold and rooms hide it; between waves it buys spells, wands and
  stat items.

## Starting spells

| Spell | Kind | Effect |
| --- | --- | --- |
| Spark | projectile | fast, cheap, low damage |
| Bomb | projectile | slow, explodes on hit |
| Oil flask | projectile | drips oil on its way and bursts into a puddle of it, hurts less than a Spark by itself |
| Water flask | projectile | bursts into a puddle of water, which puts out fire and slows enemies, hurts less than a Spark by itself |
| Frost shard | projectile | freezes the water it meets to ice, which holds enemies and lets them slide, a weak shot on dry ground |
| Lightning | projectile | fast, hurts every enemy that stands in the puddle it meets, and only what it hits on dry ground |
| Gust | projectile | blows matter and light enemies away from the player, hurts nobody |
| Double cast | multicast | casts the next two spells together |
| Triple cast | multicast | casts the next three spells together |
| Damage up | modifier | next projectile deals more damage |
| Bounce | modifier | next projectile ricochets |
| Pierce | modifier | next projectile flies through the first three enemies it hits |
| Homing | modifier | next projectile turns towards the nearest enemy |
| Fire trail | modifier | next projectile drops embers on its way |
| Trigger spark | trigger | on hit, casts the next spell from the impact |

Six of them are made for matter. Oil flask lays oil between the player and a crowd, the
embers of a Fire trail light it, and a Gust clears the ground around the player of
everything that lies there, fire included, and throws it where it flies. Neither oil nor
embers fall right beside the player: a flask that bursts there spills beyond what it hit.
A Water flask lays a puddle between the player and a crowd or cuts a gap into a fire. It
bursts where it hits, beside the player too. A Frost shard springs the puddle as a trap: shot
after a flask it stops the crowd that wades in it. Lightning makes the puddle a weapon: one
bolt hurts the whole crowd in it. A Bomb or a Fire trail turns it to steam, which scalds the
crowd and keeps spitters from spitting. Grunts, runners and spitters are light: a
Gust takes them along and flies on. Brutes and the boss stand firm and stop it.

## Controls

- WASD or arrow keys to move
- Mouse for the shop and for dragging spells between slots
- Escape to pause or leave a screen

## Art Style

Dark, a horror look. The level lies in near darkness, and the player fights inside the
warm, flickering light of their own lantern. Enemies are barely visible shapes until
they step into it.

Light is the main thing to play with: every projectile and enemy bolt carries a small
light in its own colour, and an explosion lights up everything around it for a moment.
Walls stop all of it, so it falls through openings and swings as its source moves. Rocks
and trees throw shadows that swing the same way, and what stands in one is as hard to see
as what no light reaches, and no harder.

What walls hide from the player is black: no creature there is seen, not even its eyes,
and no light. In what they can see, the darkness is never complete, so nothing hits
the player unseen. Numbers and text stay bright and easy to read, also over the black.

Menus belong to the same night: near-black panels, letters the colour of bone, edges and
buttons of dried red, and a typeface with a touch of blackletter. The main menu lies over
a piece of the arena in the light of the lantern. Every spell has a symbol and a colour of
its own, and wears both wherever it is shown.

Creatures are seen from above. Each kind has a silhouette and glowing eyes of its own, so
it can be told apart in the dark by its eyes alone. The player is a hooded figure with a
lantern. What the player casts burns: a Spark is a small comet, a Bomb an iron ball with a
lit fuse. What hurts the player from afar is a green eyeball, and nothing else that flies
is green. Gold is a coin with a skull that glints in the dark.

Everything that is hit or blown up comes loose as matter: small square grains of blood,
earth, stone chips, slime, dead grass and embers, after Noita's falling sand, but thrown around instead of
falling, since the game is seen from above. Grains fly, slide, bounce off the rock and
heap up where they stop. They lie in the dark like the ground until the wave ends, so the
ground shows where the fighting was. Embers glow until they are ash. What lies there stays
loose: a blast blows it out into a rim around a crater, whoever walks through a heap leaves
a track, a shot flying low over one raises a little of it, and a heap dug too steep slides
apart. Slime, oil, water, ice and grass cling to the ground: only a blast or a Gust moves them. Matter must not hide
bodies, shots, gold or numbers.

Some matter burns. Dead grass grows in patches in every level, one of them near the start,
and a killed spitter and every bolt that ends leave slime, which is violet. Embers and
explosions set both alight. Fire runs from grain to grain, across small gaps too, burns out
within seconds and leaves ash, which does not burn again. Earth and chips that fall on it
smother it. Slime burns twice as long as grass. Whoever stands in fire, player, enemy or
boss, loses 6 health every 0.4 seconds, shown like any other hit. Oil, which is nearly
black and comes only from an Oil flask, burns twice as long as slime, and while it is fresh
it costs 10 health instead of 6. Fire is the only thing with flames that stand up from the
ground, it lights what is around it, and its flames are drawn over the bodies in it, but so
thinly there that each body can still be seen. Nothing sets the ground alight by itself.

Water comes only from a Water flask and is blue in any light, so that it is told apart from
oil, slime and the ground. It always lies on top: whatever falls into it sinks. So it puts out
what burns where it lands, no fuel in it catches fire, and fire does not get across. It stays
until the wave ends, a Gust moves it or something hot turns it to steam. Enemies of every kind
walk at half their speed in it, the boss too, but his charge is as fast as ever, so that the
red lane holds true. The player is not slowed.

A Frost shard turns water to ice: the puddle it starts in, flies over or ends in, all of it
unless it is very large. It leaves a cold spot where it ends, which freezes once more half a
second later, so a flask thrown together with it is caught too. Whoever stands in the water
when it freezes is held for 2 seconds, all but the boss. After that, and whoever walks onto the
ice later, enemies get going, turn and stop only slowly on it, the boss too while he walks; his
charge and its warning are as ever. The player is neither held nor slides. Ice is pale blue.
It lies on top as water does, thaws to water after about 5 seconds, or turns to steam where
something hot meets it.

Lightning runs through water. Where it starts in a puddle, flies over one or hits an enemy that
stands in one, every enemy in the same connected water takes its damage, the boss too, and
whoever it hits takes that of the hit as well. It flies on, and shocks each puddle only once.
Where it ends, its charge stays for half a second, so a flask thrown together with it is still
in time. Ice does not conduct, and the player is never hurt. The shock is seen as bright
strands that fork through the puddle from where it was struck, and lights up what is around.

Water and ice turn to steam where fire or an ember touches them, and wherever an explosion
reaches them. The water close around is used up, the fire there goes out, and whatever could
burn there is ash, so that a gap in a fire stays a gap. The steam stays where it rose and clears
after 5 seconds. Every enemy in it, the boss too, loses 5 health every half second, shown like
any other hit. The player is not hurt. Spitters hold their fire while there is steam between
them and the player or around either, so the player can hide in it. Wands aim through it as
ever. It is drawn as soft pale puffs beneath the bodies, and is as dark as the night around it.

## Audio

None to begin with.

## Levels/Progression

One level, about three screens wide and three high, with a bank of earth around it. The
picture follows the player and stops at the bank.

The level is a maze of rooms with raised rock between them, another one in every wave. The
first has 6 large rooms, and every wave adds 2, so the ninth has 22 small ones. A wave starts
with the player in the middle.

The tenth and last wave is no maze but a fight against the boss, in one wide open room with
nothing in it but dead grass: no rocks, no trees, no gold and no guards. Other enemies keep coming. The boss
is four times as wide as a grunt and slow. Every few seconds he stops, and for a second a red
lane on the ground fills up to show where he will charge. Then he charges along it, straight
and faster than the player walks. The lane does not turn with the player, so a step aside is
enough. A bar across the top of the arena shows how much health he has left.

Rooms differ in size and shape, some are corridors, and in some stands a pillar. Every
room can be reached. Some are dead ends, and a few loops let the player escape a chase.
Every opening is wide enough for the largest enemy.

Eight things stand in the rooms of a maze, four rocks and four dead trees, in other places every
wave and where possible one of each near the start. They stop everybody and everything
that flies just as the rock between the rooms does, and light as well, but the player sees
past them. Of a tree only the trunk is in the way. The largest enemy gets around each of
them on every side, so they give cover from spitters and never a safe corner. None stands
where the player starts or on a pile of gold.

A small map in a corner of the screen shows the rooms entered in this wave, where the player
is, and which openings lead on: those not yet taken are bright. It shows neither enemies nor
gold, nor what stands in the rooms. It can be seen through, and changes corners when the
player comes near it.

Two rooms away from the start hold a pile of gold, later up to five, dead ends before
others. Three enemies stand guard at each until they see the player or are hurt. Guards
and piles are part of what a wave brings: a third of its gold lies in piles, and every
third enemy killed drops none.

Rock stops everybody and everything that flies: a Spark is spent on it, a Bomb and what a
Trigger spark carries go off at it, and Bounce ricochets off it. A blast does not reach
behind it. Wands aim only at enemies they can hit, and spitters spit only at a player they
can see. So an opening is a place to fight at.

Ten waves of 30 seconds, more and tougher enemies each wave. A wave is survived, not
escaped: there is no exit to find. Enemies arrive just out of sight, on every side from
which a way not much longer than the straight line leads to the player, and come through
the openings. Those the player leaves far behind arrive again, so running away does not
thin them out.

## Win/Lose Conditions

- Win by killing the boss of wave ten, which ends the run at once, or by surviving the wave.
- Lose when health reaches zero.

## Candidate tasks

Each one ends in something a player can see. Tasks 3, 4 and 5 only need task 2, so
they can go to separate agents.

| # | Task | Done when | After |
| --- | --- | --- | --- |
| 1 | Move in an arena | Play! shows a player that WASD moves and the arena edge stops | – |
| 2 | Survive enemies | enemies chase the player, a fixed wand kills them, and contact can end the run | 1 |
| 3 | Fire from wand slots | a wand holding Double cast, Spark, Spark visibly fires pairs and pauses to recharge | 2 |
| 4 | Waves | a countdown ends the wave, clears the arena and starts a harder one | 2 |
| 5 | Gold | killed enemies drop gold, walking over it raises a counter | 2 |
| 6 | Edit wands between waves | dragging a spell to another slot changes how the wand fires next wave | 3, 4 |
| 7 | Spell shop | gold buys one of three offered spells, which can then be slotted | 5, 6 |
| 8 | Triggers and modifiers | Trigger spark followed by Bomb explodes where the spark hits | 3 |

## Inspiration/References

- Brotato — wave and shop rhythm
- Noita — wand slots, cast order, modifiers and triggers
