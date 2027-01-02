# Changes

What each release changed, as a player meets it. The commits have the detail, and `docs/CLIENT_UI.md` says how each
thing was read from the original client. The release workflow puts a version's section at the top of that release's
notes (`docs/RELEASING.md`). Releases before 0.1.4 have their notes on the Releases page only.

## 0.1.37 (2027-01-02)

Other players show their organization under their name, the nano programs window scrolls and is as tall as you make
it, and docked windows begin at the top of the screen when the mini toolbar is off.

### Other players

- Other players' organizations show under their names. Most players in an organization were shown with the name
  alone.

### Windows

- The nano programs window scrolls. It is as tall as you make it, from one row of programs up, with a scroll bar
  for the rest; it used to be as tall as all of a school's programs, docked or free. Docked, its grip sizes it
  again.
- Programs in a docked nano programs window stand in rows that fit it. A character's programs were first placed
  eight to a row, with a bar under them in the docked window. (Programs already placed stay where they are:
  "Auto Arrange" in the window's menu puts them in rows that fit.)
- With the mini toolbar switched off, docked windows begin at the top of the screen; a gap of the toolbar's height
  was left over them.

## 0.1.36 (2026-12-31)

Creatures that fight with a gun or a blade hold it in the hand; cyborgs and others attacked with empty hands.

### Creatures

- Creatures hold their weapons. Cyborgs, the Shadowlands' minions, the Hiisi and other creatures that fight with a
  gun or a blade went through the attack with empty hands; the weapon is in the hand now, and a gun's flash and
  tracer start at its muzzle.

## 0.1.35 (2026-12-25)

Trading with another player shows what they offer and asks a last question that lists both sides, an item taken
back out of a trade really leaves it, and a warning comes before a long nano program on you ends.

### Trading with a player

- You see what the other player offers. Their items show in the upper list with picture, count and quality as they
  put them in, and go as they take them out; in list mode with their names. Before, their side stayed empty.
- The last question before a trade goes through lists both sides: what you give and what you get, item by item with
  count and quality, and the credits written out ("2,500,000 credits (2.5 million)"). An empty side reads "Nothing"
  in yellow. A click on an item's name opens its page. An offered backpack carries a line that what is in it is not
  shown before the trade.
- When the other player changes their side, the window says "Offer changed", the changed list flashes, and the Yes
  of the last question waits two seconds.
- The last question comes whoever accepts first. It never came when the other player accepted before you did.
- An item taken out of a trade leaves it. Until now it stayed in the trade on the server while the window showed it
  gone, so a trade could go through with an item you had taken back.
- Items you put into a trade leave the inventory window while they are in it, and come back to the first free
  places when the trade is declined, where the server puts them. The inventory no longer shows them at places they
  have left.

### Nano programs

- A line on the screen and in the chat warns you a minute before one of the long nano programs on you ends, and
  another tells you when it has run out. Programs that end close together share one line. It covers every friendly
  program of five minutes or longer, with nothing to set up.
- The warning can be turned off, and its time changed, in the options (F10) on the Behaviour page.

### Inventory

- An item goes straight from one backpack into another. Take it up in the one and let it go on the other's window,
  on the cell where it should stand: it no longer has to pass through the inventory, which it could not with the
  inventory full.

## 0.1.34 (2026-12-24)

A Display page in the settings with a picture of your monitors to click the ones to play on, and the game across
several monitors at once.

### Display

- A Display page. The launcher's settings open on a new "Display" tab with the graphics device, the window's mode and
  size, the monitors to play on and the frame rate; "Visual" keeps the picture's quality. The client's own options
  window in the game has tabs now: Display, Quality, Interface, Keys.
- Choose your monitors in a picture of your desk. The Display page draws the monitors to scale where they stand, each
  with its number and size. Click one to play on it; click the one beside it to play on both, and so on along the
  row; click a chosen one to take it off. The chosen ones are lit, an outline shows the window the game will take,
  and the line under the picture says it ("Play on 2 and 3: 7040x1080"). The game is one window, so the monitors
  chosen are always neighbours: a click on a monitor further along takes those between as well. In the game a change
  is applied at once; in the launcher at OK. In the window mode the picture lights the monitor the window stands on,
  and follows it when the window is dragged to another.
- The game across several monitors. In the borderless mode the game's window covers every monitor chosen, the world
  drawn across all of them. They need not be of one size (a laptop's screen beside two others is a row), and where
  they differ the page asks which height to take:
  - "The height they share": the height every one of them shows, so nothing of the picture or the interface is
    where no monitor shows it; a taller monitor keeps a strip of the desktop.
  - "Fill every monitor": the height of the tallest, so every monitor is filled and the picture's lower or upper
    edge falls off the smaller ones.
  The login spans as well. F11 and Alt+Enter change the mode as before, and the framed window comes back at the size
  and place it had. In mao.ini, under `[window]`: `monitors = all`, or the numbers as `monitors = 2,3`, or `own` for
  whichever monitor the window is on; `span_height = shared` or `fill`. (`monitor = 2` of earlier versions is still
  read.)
- Full screen covers one monitor, as before: a click in the picture chooses it.
- The client now asks the graphics card for the largest picture it can draw (16384 pixels a side on most cards)
  where it asked for 8192, so three monitors of 2560 and more across can be spanned. A span that is still larger
  than the card draws is not taken: the game covers one monitor, and a line in the chat says why. The same under
  Wayland, where no program may place its own window.
- The framed window may be drawn out across the monitors of a row: its largest size is now what those monitors
  have together, less their taskbars, where it was one monitor's. On one monitor nothing changes.

## 0.1.33 (2026-12-23)

A stun that has ended lets the character go: a save in a Shadowlands garden no longer leaves it standing still.

### Movement

- A stun that has ended lets the character go. Saving in a Shadowlands garden holds the character still for seven
  seconds; the client could keep that hold after the server had ended it, and the character stood where it was
  until the next zoning or login. The character's hold is now kept as the original keeps it, in the state the
  server sets too, so the server's word that it is over always frees the character.

## 0.1.32 (2026-12-23)

Guns fire, blades of light glow and every special attack has its own name, move and look; attacks are swung with the
arms; camp bosses stand at their full size with their effects; and a storm intensity slider.

### Creatures

- Camp bosses stand at their full size and carry their effects. A creature or player that comes into view with
  programs already running on it now has those programs' own effects started, as the original does: the bosses of
  the camps on the map, which a program makes twice as large and wraps in a shell, were drawn at their plain size
  with nothing on them.

### Combat

- An attack from hiding ends the hiding. When the server takes a character out of the sneak mode, as it does when
  something the character did breaks its hiding, the character now stands up out of the sneak; until now it went
  on sneaking, at sneaking speed, until the Sneak tile was pressed again.
- Attacks are swung. A character's attack moved its legs and nothing else: the arms now swing the blade, club or
  fist and raise and fire the gun, in the right hand and the left, standing or running, as the original plays them.
- A character turned into a creature (a polymorph) or riding a mech now takes its fighting stance and swings that
  body's own attack.
- Special attacks are named. When a weapon's special goes off, its name floats in green over the one who made it,
  as in the original: "Burst!", "Full Auto!", "Aimed Shot!", "Fling Shot!", "Fast Attack!", "Sneak Attack!",
  "Backstab!", "Brawl!", "Dimach!".
- Brawl and Dimach have their own moves: Brawl throws two punches and Dimach winds up for a palm strike, whatever
  weapon is in the hand. They were swung as a plain attack.

### Effects

- Every special attack has its own look. Aimed Shot: a glint at the muzzle, one heavy tracer whose line hangs in
  the air a moment, a larger hit. Fling Shot: a quick short streak with a flick of light at the muzzle. Burst: the
  rounds land close together. Full Auto: a long run of rounds, the flash changing with each, the hits spread over
  the target. The bow's special: a heavier arrow with a pale trail. Fast Attack: two cuts crossing on the target.
  Sneak Attack and Backstab: a dark cut that stays a moment, with dark drops falling. Brawl: a blunt flash and a
  ring of dust at each punch. Dimach: a light gathers on both hands, and the strike opens a ring round the target.
  These are the client's own, on by default; the Effects options "Muzzle flash" and "Tracers" switch them off with
  the gun fire.
- A nano deck casts. An attack with a Cyberdeck is no gunshot: a glow gathers at the hand, a bolt of light in the
  colour of the deck's damage flies to the target with motes winding behind it, and a hit opens into a ring of
  motes, wider on a critical hit. No muzzle flash and no casing.
- Guns fire. Every round a gun shoots now shows: a flash at the end of the barrel, a tracer from the gun to the
  target, sparks where it hits (more on a critical hit) and, for bullets and shotgun shells, a spent casing thrown
  to the gun's right that falls, bounces once and lies a moment. Each kind of ammunition has its own look: bullets
  a pale streak, shotguns five pellets in a cone and a red shell, energy weapons a blue flash and a glowing bolt,
  flamethrowers a stream of fire, bows a dark shaft, grenades a lobbed glow that bursts where it lands, rocket
  launchers a rocket trailing fire. A miss flies past its target. Creatures fire too: one whose own weapon does
  projectile, energy, cold, fire, chemical, radiation or poison damage shows a bullet, a bolt, a flame or a green
  spit when it attacks from a distance (from more than three metres beyond the two bodies), from its own attack point
  (a turret's, a mech's), else its hand or its head; up close its blow stays the blow its animation shows. This is the client's own: the original shows
  nothing when a held gun fires. It is on by default; the Effects options "Muzzle flash" (the flash and the
  casings) and "Tracers" (the tracer and the impact) switch it off.
- Blades of light. The weapons whose blade is light and nothing else now have one: the Swords of Dawn and Dusk,
  Tamtor's Vorpal Rapier, the Kyr'Ozch energy rapier and the energy knives were a hilt in the hand; they now
  carry a bright blade in the weapon's own colour and length. Every other melee energy weapon (E-Blades, energy
  swords and hammers, crystals and the rest: 244 weapons) glows along its blade in the colour of its damage:
  energy blue, cold pale blue, radiation yellow-green, chemical green, poison violet, fire orange. A swing leaves
  an arc of that colour behind the blade, and a hit with a melee energy weapon flashes on the target with a cut
  of light and sparks, larger on a critical hit. The glows and arcs are the client's own drawing. On by default;
  the Effects option "Environment effects" switches the glow off and "Tracers" the arc and the hit.
- The rings of a running nano on a character turned into a creature (a leet, a wolf, a sabretooth, any polymorph), and
  on pets and creatures, fit the creature: they circle its body, level, as wide and as long as it is, from its feet to
  its head, with thinner ribbons on a small one. They hung in the air at a person's heights, far above a leet. (The
  original hangs them all at the creature's head, where a dozen running nanos make a knot of ribbons; these are our
  own.) A creature with a person's skeleton carries them on its limbs, as a person does.
- A buff that covers the whole body (Coalescing Energy Cascade's lattice, the shields) lies on the body again: it
  follows your own character's limbs as they are drawn instead of the pose a moment ahead, stands off a polymorph's
  body by the body's size (it sank into the fur of a leet drawn larger than its model), and covers the body's own
  mesh as the original's does, so wearing a helmet, pads and weapons no longer takes it away.

### Settings

- A "Storm intensity" slider in the option window (F10), on the Video / Environment page, with the storms' look
  (Modern or Original) beside it (also `/setoption storm_intensity 60%` and the search bar): how far the weather's storms build up, from 0% to 100%. It turns down the rain, the snow, the sand and
  dust storms and the fallouts together with their haze, the wind they blow and their sound, under both looks of
  the storms. 100% is the game's own weather and is the default: Rubi-Ka is a half-terraformed planet and its
  storms are meant to be hard. At 0% a storm is an overcast day.

### Fixes

- A window can be moved by the tabs in its title row, as in the original: press on the tab and drag. Until now only
  the strip to the right of the tabs moved a window, and a full bag's window, three slots wide with the bag's name
  as its tab, had almost no strip left: such bags stayed where they opened. A click on a tab still only picks it,
  and the right button still carries the tab away.
- The options window no longer shows an "AOReloaded" page. Where the game's folder has the AOReloaded mod for the
  original client, the mod adds a page of its own settings to the game's options file; those settings are the
  mod's and do nothing here, so the page and its entries in the search bar are left out. The game's file is not
  changed.

## 0.1.31 (2026-12-21)

Loot windows are never smaller than three slots by three, lists of items show each item in its rarity's colour, and
shops show their empty slots.

### Windows

- The window of what you loot (a corpse's remains, another's bag) is never smaller than three slots by three, however
  little is in it. A corpse with one thing in it opened a window one slot in size, too narrow for its title.
- A list of items names each item in its rarity's colour, as the original does: a mission's items blue, ordinary ones
  white, rare ones orange, social ones pink, junk grey, and those the game gives no rarity yellow. So a
  shop's list shows its mission items at a glance. The inventory, backpacks and the bank shown as lists do the same.
- A shop's Bought Items and Sold Items show their empty slots, and so does its stock shown as icons. They were bare
  until something was in them.

## 0.1.30 (2026-12-20)

Your own character's running, jumping and shooting move with every frame, and a Health and Nano Recharger works when
you sit.

### Your character

- Your own character's running, jumping and shooting move with every frame the game draws. They moved some 24 times a
  second whatever the frame rate, so they looked far slower than the rest of the picture.
- A jump rises and falls smoothly. Its height went in the same 24 steps a second.

### Fixes

- A Health and Nano Recharger works when you sit and have yourself selected. The game did not know its own character
  was sitting, so it refused the recharger with "You're unable to perform this action" however you sat.
- An item you cannot use says why before that line: that you must be sitting, that you need to select a target, or
  which skill is too low and what it has to be.

## 0.1.29 (2026-12-19)

Pets and creatures walk the paths the server sends them, round corners and on the ground, and the ignore list is one
list for all your characters.

### Pets and creatures

- Pets and creatures follow the paths the server sends them round corners. A pet sent round a building after its master
  used to stand still until the server's next message and then jump. It was reported for a bureaucrat's pets.
- A creature told to stop stands where the server stopped it, not where the game last had it.
- Walking creatures stay on the ground. They used to rise up to a metre toward each place of their path and drop again.

### Chat

- The ignore list is one list for all your characters: someone you ignore on one character is ignored on every
  character. The lists your characters had are joined into it the first time you start the game.

## 0.1.28 (2026-12-16)

Smoother play where many characters are about, and fixes to shops: what you buy shows at once, and the shop's window
closes when you leave.

### Shops

- A backpack bought in a shop is in the inventory at once. It used to stay unseen until the next zoning, and an empty
  container window opened in its place.
- A shop's window closes when you leave the playfield, and when you walk more than 8 metres away from where you opened
  it.

### Crowded places

- Places with many characters about run smoother. The client no longer builds the bodies of characters you cannot see,
  and it does less for the ones you can: with 100 players around, its work for each update of the picture is about a
  third of what it was.
- Characters coming into sight no longer make the game stutter. Their textures are read in the background, and each
  appears once its own are ready, a moment later; a whole crowd arriving at once appears a few at a time.

## 0.1.27 (2026-12-16)

A colour filter for colour-blind players, and fixes to a crash while walking along a wall and to what the client says
when its connection fails.

### A colour filter for colour-blind players

- A new setting, "Colour filter", for players who do not tell some colours apart: red-weak (protan), green-weak
  (deutan) or blue-weak (tritan), with a strength from 10% to 100%. It is in the game's options (Interface, under
  "Interface size") and on the launcher's settings (GUI page, "Colours"); `/setoption colour_filter deutan` and
  `/setoption colour_strength 60%` do the same, and the search bar finds both.
- It works on the whole picture of the game, the world and every window alike: the part of a colour that eye does
  not see is moved into the colours it does see. For the red-weak and green-weak filters reds turn pinker and greens
  darker and yellower, so the two no longer look the same; for the blue-weak filter blues turn violet and part from
  green. Greys, black and white stay as they are.
- Off by default, and with it off nothing is changed or slowed. The launcher, the login and character screens and
  web pages inside the game are not filtered.
- For larger text the "Interface size" setting is as before: 60% to 200% in the options and the launcher, Ctrl+=
  and Ctrl+- in the game.

### Fixes

- Walking along a wall that runs almost exactly the way you walk could end the connection to the server and put you
  back at the character screen. It no longer does.
- When the part of the client that talks to the game server failed, the game went back to the character screen as if
  the character had logged out, and only `crash.log` said otherwise. The client now says that it ran into an error,
  and what it was, before the character screen comes back.
- An error in one part of the client no longer brings down the parts that share its data.

## 0.1.26 (2026-12-14)

Confetti in the winners' cities after a tower victory, an "All bags" window, inventory tidying, item tips that say what
you are short of, looking for team, the raid's menu and bars, and fixes to organizations, towers and pointing at things.

### Confetti after a tower victory

When an organization takes a tower base, confetti and ticker tape now fall for ten minutes over the cities of the
winning side: Old Athen, West Athens and Tir for the clans, Newland City and Borealis for the neutrals, Omni-1 and Rome
for Omni-Tek. Whoever stands outdoors in one of those cities sees it, of whatever side. Another victory of the same side
starts the ten minutes anew.

The client hears of a victory from the chat's tower channels ("Tower Battle Outcome" and "All Towers"), so it knows only
the victories won while you are in the game. A base that is lost with no attack heard before it celebrates nobody.

It follows the "Confetti parades" setting (Original: nothing falls). To see it without waiting for a war:
`/fxscript victory clan` (or `neutral`, `omni`), and `/fxscript victory off` to stop it.

### All bags in one window

- A new window, "All bags", shows everything you carry at once: the inventory and every backpack in it, each
  under its own heading with how many of its places are taken. Open it from the inventory's menu (the "i" at the
  window's title), with `/allbags`, or from the search bar.
- Type part of a name to narrow it, or press a kind (Weapons, Armour, Implants, Utilities, Crystals, Other) to
  see that kind alone. Items are ordered by kind and name.
- A backpack is shown as it was when last looked into, so the window still knows your bags after zoning. Bags
  never opened are listed as not looked into, with a button that looks into them all.
- Hover an item for its tip, click it for its description, click a heading to open that bag's own window. The
  window only shows: moving items is still done in the bags' own windows.

### Tidying the inventory

- "Join stacks" in the menu of the inventory and of your own backpacks (the "i" at the window's title) makes one
  stack of every two that would join by hand: the same item at the same quality, up to what a stack holds. They
  are joined one pair at a time, as fast as the game answers, and a line in the chat says how many were joined.
- The menu's Auto arrange has a new order, "By Kind": weapons, armour, implants, belts and other weapon-page
  items, nano crystals, bags, then everything else, each by name and quality. Like the original's orders by
  name, count and quality it only changes where the items are drawn; nothing is sent to the game. It is offered
  in the inventory, backpacks, the bank and other containers.

### Item tips

- An item's tip now says what you are short of to put it on or use it. Under the requirements, "Missing to wear",
  "Missing to wield" or "Missing to use" lists each requirement you do not meet, in red, with your own value and
  how far short it is: "Computer Literacy from 76 (you have 60, 16 short)". An item you can wear shows nothing
  new. Where either of two things would do, they are named together with "or".
- The values are the ones your Skills window shows, with what your worn items, perks and running nano programs
  add.
- This is the client's own addition and can be turned off: "An item's tip names what you are short of to wear,
  wield or use it" in the options' Interface part (`missing_in_tips` in the settings file).

### Pointing at things in the world

- A character can be pointed at and clicked by its head, helmet, shoulder pads, backpack and the weapons in its
  hands, each by its own shape, as in the original. Before, only the body counted.
- An open door no longer blocks the mouse where its leaves hang when shut: you can click through the doorway, and
  the leaf is clicked where it is now. Doors and machines that move are clicked where they are drawn.
- With the original's "bounding box targeting" option off, a character is clicked by its body's own shape and not
  by the box round it.
- Tab and the other targeting keys step only to characters you have a line of sight to, as in the original: a
  monster behind a wall, a hill or a shut mission door is passed over until you can see it.

### Looking for team

- The Team menu's "Find Team" window (`/lft`, Shift+F) now searches. Pick a side, a place (this playfield, anywhere,
  Rubi-Ka or the Shadowlands) and a profession, press Search, and the characters who marked themselves as looking for
  a team are listed with their level, side, profession, playfield and description. Before, Search found nobody.
- "Invite to team" asks the chosen character to join your team, and "Send tell" opens a tell window to them.
- Tick "Looking for team" to put yourself on the list with your description; untick it to come off. A changed
  description is sent a few seconds after you stop typing.
- As in the original client, Search rests for three seconds between searches, and the three choices are kept for
  the next time the window opens.

### Raid

- Raid window: a click marks a line. If you lead your team, a right click on a member offers to kick them, and on
  the first team's lines to make them the leader.
- Move a member to another team with the mouse: drag their line a little, then click the box of the team they
  should join. A full team gives an error box instead.
- Raid bars: drag a member out of the raid window and let go over the world to get a small bar with their
  profession, health and nano. A click on a bar targets the member, a right click closes it. Bars remember their
  place, and "Lock raid bars" in the options keeps them from being moved.
- "Raid Locks" and `/raid listlocal` now read as in the original client; `listlocal` lists all six teams.
- A member moved alone to another team no longer appears to take their old team mates along.

### Organizations

- `/org stopvote` sends its text, `/org bank add|remove` takes one amount and says the help for anything else,
  and `/org vote info` is only that exact line, all as the original client reads them.
- A name with `&amp;` in `/org create` and `/org name` is sent with `&`.
- The leave question has the original's words, and accepting an invitation waits for the organization lock.
- A character who left their organization no longer keeps its name under their own.

### Towers

- `/tower` works: `/tower create`, `/tower terminate` with a tower selected, and the service tower commands
  (`/tower all terminate`, `/tower <name> attack` and the rest of `/pet`'s commands).
- The tower build menu's line for a check that failed without a reason has the original's words.
- When the server refuses an attack, the game's own line says why: a tower's shield, its level, its gas, a
  district without PvP and the rest.
- A tower site too far away to show its tower shows its stand-in, as the original does; it goes when the tower
  appears or you come within 35 m.
- A tower that has just been planted plays its build effect.
- Towers standing within 50 m of each other throw lightning between them now and then: a thin beam with a pulse
  running along it, and its sound. It follows the Tracers switch of the effect options.
- A destroyed tower leaves its wreck standing for a while, as in the original.
- A tower's info page shows its level, danger level, alignment, type and what it gives; a creature's page has
  level, danger level and alignment in place of the health line.
- A character's info page lists the grid destinations its organization holds ("Masters of") and the modifiers of
  the towers it owns.
- The target-of-target button works on creatures' targets again, and as in the original does nothing on a tower;
  `/assist` on a tower does nothing; friend-only items are refused on towers with the game's line.
- Items and actions that ask about a land control area or a tower shield are judged by the district you are in.

## 0.1.25 (2026-12-12)

Inventory, bank, bag, NCU and nano program windows that keep to their slots, with a bag's slots laid out as the
original client lays them.

### Windows that keep to their slots

- The inventory, the bank, bags and looted containers can no longer be made larger than their slots. A window is at
  most as wide as all its slots in one row and as tall as the rows they make, and when the mouse lets go of its edge it
  comes to whole columns and whole rows, so there is no empty band beside or under the slots. Made smaller than its
  rows it keeps a scrollbar; large enough for all of them it has none.
- Where items stand in places of their own, the slots are laid out as the original client lays them: their columns
  come from the rows the items reach, not from the window. A bag of 21 with items down its sixth row is three columns
  by seven rows whatever width it was left at; with its items in the first two rows it can be made up to ten columns
  wide. Before, such a bag left four columns wide drew its slots four to a row under items standing three to a row,
  with the last items on no slot at all.
- A window left wider than its slots' columns comes in to them and shows all their rows.
- The inventory opens showing all 30 slots, five to a row. A bag opens showing all 21, the bank eight to a row.
- The NCU window shows two rows of slots, and one more row for each its running nanos need; the nano programs window
  shows three rows of the school chosen, and more as the school needs them. Neither is sized by hand in height any
  more: docked in the rollup column their pages grow and shrink by themselves, and as free windows only their width is
  dragged, by whole columns. Past what the screen holds, the rows scroll.
- The wear page in the rollup column is as tall as its five rows, so the lowest row is no longer cut off in the wider
  column.
- A grid that has room for all its rows no longer keeps a scrollbar it has no use for.

## 0.1.24 (2026-12-09)

Wing menus that open out of the wing's side, wings hidden from the options instead of a fold button, and a wider
rollup column that stays over the windows with the mini toolbar above it.

### The control center's wings and the rollup column

- The menus of the wing buttons in the game's own skin now come out of the wing's side, the left wing's to the right
  and the right wing's to the left, a little higher than before, instead of opening upward over the wing's other
  buttons.
- The wings no longer have a button that folds them away. As in the original, each wing is hidden or shown from the
  options' control center page: "Show Left Wing" and "Show Right Wing" ("Left Wing Dock" and "Right Wing Dock" in the
  AOU skins).
- The rollup column down the right edge, where the wear, NCU and nano programs pages dock, is a quarter wider (240
  pixels, the original's is 192) and stays over every window: a window dragged or clicked there goes under it.
- The column begins under the mini toolbar, as in the original, instead of at the top of the screen over it, so the
  mini toolbar shows at the top right when it is switched on. Its buttons are a little larger, so the toolbar is as
  long as the column under it.

## 0.1.23 (2026-12-08)

A healer window for doctors and anyone else who heals, morphed characters and creatures that swim, swimmers that
leave a wake, the NCU window's pictures as the original shows them, an aggression slider that sends at once, and shop
and mission floors that no longer flicker.

### A healer window

`/healer`, or "Healer" in the Team menu under "Raid", opens a window for doctors and anyone else who heals: every
member of the team, and of each team of a raid, as a health bar with how much health they are missing, the most hurt easy to spot (or sorted first). A click on a
member targets them and casts your heal at them; a right click casts a second heal (Complete Healing, when you have
it); a button casts your team heal. Each button takes the strongest heal you have unless you pick another, and the
picks are kept for each character. Members who are not in the zone, or are out of your heal's range, are greyed out.

### Morphed characters and creatures swim

A character turned into a creature (a wolf, a sabretooth) walked and ran on the water's surface when it swam,
and so did creatures in deep water. They now play their own swimming animation, and their treading-water one when they
stop, as the original does. A body that has neither goes on with what it was doing as it came into the water, as in the
original.

### Swimming leaves a wake

Swimming was meant to leave a ring on the water at each stroke, and a little spray at speed, but in the game it left
nothing. A swimmer is held at the water's surface, and the rings took a body at the surface for someone standing
ankle-deep, too shallow to splash. A swimmer over deep water now draws a wake of rings behind them, yours and
everyone else's.

### The NCU window shows every running nano's picture

The Lost Eden procs, as the Enforcer's Ignore Pain, Violation Buffer and Inspire Rage, showed as dark, empty squares in
the NCU window. These have no program picture at all. The NCU window, a target's NCU window and the pets' lists now
show what the original shows there: each running nano's effect picture, which every nano has (it is often another
picture than the one in the nano programs window), and the skin's default buff picture for one that has none.
An effect picture holds the nano's picture twice, in colour and in grey; as in the original, the colour one fills the
share of time left and the grey one the time gone, so each nano shows one picture.

### The aggression slider works

Letting go of the DEF/AGG slider in the control center now sends your new setting to the server at once, as the
original does; before, it waited until the next key you pressed, and the knob jumped back to the old setting in the
meantime. The knob stays where you let it go until the server says otherwise.

### Shop and mission floors no longer flicker

The floors of shops, the clan and omni markets and mission dungeons showed pale and dark wedges that jumped about as
you moved or turned the camera. Every room was given two floors in the same place: its pieces' own floor, lit by the
room's light map as the original lights it, and a second flat floor the original never draws. The two fought over
which one shows. The second floor is gone, so a room's floor is one even surface again, lit as the original lights it.

## 0.1.22 (2026-12-07)

Bag and bank rules that put your new items away by themselves, riding an ordered mech as the original does, AMD FSR 3
for the edges and the upscaling, faster storms, and quality presets that cover the modern looks. Also fixes for the
daily rewards freezing the game, pale wedges on shop floors, rooms' missing walls and the launcher's Visual settings.

### The daily rewards no longer freeze your character

After a click into the daily rewards page (or the item store), the game ran at 30 frames a second and took no key or
click until the window was closed. The web page is a window of its own, a click into it took the game's keyboard, and
the game took that for having been put behind another program. The game now knows the page from another program: it
runs at its full rate while a page is open, a click on a button or link of the page gives the keyboard straight back,
and a click anywhere on the game beside the page does too. A text field you click into, as the market's search, keeps
the keyboard for your typing until you click the game.

### Bag rules: new items go into the bags you choose

A new tool of this client's own, which the original does not have: say which bags things go into, and new items land
there instead of in the inventory's first free place. Open it with `/bagrules` or "Bag rules" in the inventory
window's menu (the "i" at its title). A rule puts into one of your bags the items whose name holds some text, the
items of a list of names (one a line), or a kind: weapons, armor, implants and spirits, nano crystals, or tradeskill
materials (clusters, patterns, compiled algorithms and the other items whose description speaks of making things). The
first rule that matches decides, and the rules can be put in another order. Loot from corpses and chests, purchases,
rewards and the items NPCs hand you are put away as they come; what you take out of a bag or the bank by hand stays
where you put it. "Sort now" puts away what is already in the inventory. When a bag is full or no longer carried,
the chat says so and the item stays in the inventory. The items are moved one at a time, exactly as if you dragged
each into the bag's window, and a bag you have not opened since logging in or zoning is opened quietly first. The
rules are kept for each character. Items from a trade with another player are not put away yet.

### Bank rules: chosen items go into the bank while it is open

The bag rules window has a second page, "Bank": open it with `/bankrules`, "Bank rules" in the bank window's menu, or
the page's tab. Its rules match the same way (part of a name, a list of names, or a kind) and say what goes into the
bank. While the bank is open, new items that match (loot, purchases, rewards) go straight into it, before any bag rule
is asked, and "Deposit now" puts in every matching item already in your inventory. Each item is put in exactly as if
you dragged it onto the bank's window, one at a time. When the bank is full, the chat says so and the item stays in
the inventory. Items you take out of the bank stay with you, and bags are never deposited. The rules are kept for each
character.

### Riding an ordered mech

When an ordered mech arrives, you now get into it as in the original. The client takes the mech's own stats from the
server: it moves at the mech's speed, it is drawn as the mech, and the health and stats the server tells while you sit in
it are the mech's. Getting in switches you to running, jumping and switching to walking do nothing in a mech, and
ordering closes the vehicles window, as in the original: open it again to find "Leave vehicle". Before, the client ignored
the mech entirely. You kept running at your own speed while the server moved the slower mech, so it pulled you back over
and over, and ordering a second mech failed with "You must have your normal form".

### The launcher's Visual settings fit their window again

In 0.1.21 the launcher's settings window ran off its left side on the Visual page, with its groups cut off: four of the
new looks (lava and ice, breath in the cold, mist and light shafts, footprints) had all been put on one line. Every look
now has its own row, with its Modern and Original choices lined up in columns.

### Shop floors without pale wedges

Shops, missions and other places built from rooms are now lit by their own lights, as in the original: the point lights each
room's zone file places (the Clan superior market has 20), with the colour, range and fall-off the original gives them. Their
light is added to the room's light map and clamped at each corner of the floor's triangles, as the original's Direct3D 7
lighting did. Before, these lights were not drawn, and since rooms stopped taking the sun's light, the light map alone left
pale diagonal wedges across shop floors.

### Ordering a vehicle no longer pulls you back over and over

Ordering a vehicle stuns your character for 17 seconds, and the client now holds it still meanwhile, as the original does. The
client used to let you walk on, and the server put you back where you stood after every step, which felt like heavy
lag. The same goes for any other program that roots or stuns you: the client now runs a program's own effects when the
server starts it on a character and when it ends, as the original does, so you stand still for as long as the server
holds you.

### Rooms' missing walls, and indoor light

Some rooms were drawn with holes: the Phasefront Display's four walls were missing, so the dark showed between its
pillars, and 52 places lost walls and floors in all, Alien Wrecked, the Crashed Kyr'Ozch Destroyer and the Pyramid of
Home among them. The tiles that use the first picture of a room's set were laid but not drawn; they are now. Indoors the
world is no longer lit by the outdoor sun and sky, which washed white floors and displays out flat: rooms are lit by
their own ambient light and the light baked into them, as in the original.

### Faster storms, and quality presets that cover the modern looks

A heavy downpour cost more than twice what clear weather does to draw: at 2560 by 1440 on a laptop-class graphics chip
the frame went from about 5 ms to 11. Nearly all of that was the noise behind the storm's haze, its puddles and the
cloud deck and its shadows, worked out afresh for every pixel. It is now read from a small texture instead, and the
same downpour takes about 7 ms. The lava and toxic pools use the same noise and draw a little faster too. The haze's
curtains, the puddles, the clouds and the lava's plates and streams keep their look, though they fall in different
places than before.

The Low, Medium, High and Ultra quality presets (the launcher's Visual page and the game's options window) now also set
the modern looks that cost the most: water, the lamps' light, storms, bloom, the effects' light, ambient occlusion and
the mist. Low has them all as the original, Medium has all of them modern but ambient occlusion and the mist, and High
and Ultra have them all modern. The looks that cost next to nothing (wind, smoke, under water, lightning, lava and ice,
fireflies and dust, breath, footprints, confetti) stay as you set them. Measured on the same chip at 2560 by 1440, with
the others on: ambient occlusion and the mist cost about 1 to 1.5 ms a frame each, bloom about 1, the storms 1.5 to 2
in a downpour, and the lamps, the effects' light and the water about 0.4 each.

### AMD FSR 3 for the edges and the upscaling

"FSR 3" is a new choice for the edges, next to Off, MSAA 4x and TAA (the launcher's Visual page and the game's
options window). It is AMD's FSR 3.1 upscaler, built into the client's own shaders, so it works the same on Windows,
Linux, macOS and the Raspberry Pi with any graphics card. Like TAA it blends each frame with the ones before along
their motion, but it keeps the fine detail TAA blurs: grass, floor tiles and fences stay sharp while the view moves,
without the smear. It also does the upscaling when the drawing scale is below 100%, and at Quality (67%) it looks as
sharp as TAA at full size. At 1920 by 1080 it costs about 0.5 to 1.3 ms a frame more than TAA at the same scale; at
Quality it is still cheaper than TAA or MSAA at full size. The sharpness setting works on it as on FSR 1. The Medium
quality preset now uses FSR 3 at Quality (67%) instead of TAA at Ultra quality (77%): a sharper picture for about
a quarter of a millisecond more a frame.

## 0.1.21 (2026-12-06)

A modern look for the world's liquids and air: lava, toxic pools and ice, mist and light shafts, fireflies, pollen,
falling leaves and dust, breath in the cold, footprints and splashes, ambient occlusion and confetti parades on the
game's holidays; and fixes for the Shadowlands' dungeon doors, the portal statues and the cliffs seen from afar.

### Confetti parades

On New Year's Day and on the game's anniversary (27 June), confetti and ticker tape now fall over the cities'
streets for the first five minutes of every hour, and for the first quarter of an hour of the new year (Settings and
the launcher: "Confetti parades", Modern by default; Original keeps the streets as the original has them). Thousands of
pieces of bright paper flutter down round you, tumbling as they fall so they flash light and dark, gold and silver
foil glinting in the sun, with long strips of ticker tape and streamers twirling down slowly among them; the wind
carries it all, and it thickens over a few seconds and thins out after. The cities are Old Athen, West Athens,
Newland City, Tir, Omni-1 (Headquarters, Entertainment and Trade), Rome (Park, Blue and Green) and Borealis, by your
computer's clock. To see it any day, anywhere outdoors: `/fxscript confetti` (`/fxscript confetti off` stops it).

### Ambient occlusion

Corners, creases and the ground under things are now shaded by how much of the scene closes round them (Settings and
the launcher: "Ambient occlusion", Modern by default; Original keeps the light alone, as the original has it). The
seams where walls meet floors and ceilings, room corners, the feet of terminals, benches and bollards and the ground
under overhangs are a little darker, so rooms and streets look solid and things stand on the ground instead of floating
on it. It shades the nearby scene and fades out in the distance. It costs a little speed; turn it to Original on a
small graphics device.

### Ambient particles

There is now a little life in the air (Settings and the launcher: "Ambient particles", Modern by default; Original
keeps the air empty, as the original has it). Among bushes and trees, fireflies blink on and off at dusk and by night,
drifting low over the ground; by day, specks of pollen and seeds float past in the sun; now and then a leaf comes loose
from a tree, tumbles down on the wind and lies a moment on the ground; and indoors, fine dust hangs in the air. The
fireflies and the pollen stay away in rain, snow and storms, and only come where plants grow.

### Lava, toxic liquid and ice

Lava, toxic pools and ice have a look of their own now (Settings and the launcher: "Lava, toxic and ice", Modern by
default; Original keeps the game's flat tinted sheets). Lava is a crust of dark rock plates with glowing cracks that
open and close, molten rivers and pools flowing downhill, and a hot edge where it meets the bank; it glows through fog
and lights the rocks round it. Toxic pools are a murky sludge with swirls, bubbles that swell and burst, an oily sheen
and scum at the edge. Ice mirrors the sky, glints in the sun and glitters close up; the change to ice is a subtle one.

### Breath in the cold

In the cold the characters' breath now shows (Settings and the launcher: "Breath in the cold", Modern by default;
Original shows none, as the original game does). Among Penumbra's snow and ice, and wherever snow is falling, a small
plume of vapour leaves each character's mouth every few seconds, quicker when they run, and drifts off on the wind.

### Mist and light shafts

A thin mist now hangs in the air, lit by the sun (Settings and the launcher: "Mist and light shafts", Modern by default;
Original keeps the original game's plain distance fog). The distance softens into haze, a low sun glows through it,
and at dawn and dusk the sunlight falls in shafts through the trees and past the buildings, dark where something
stands in its way. It lies thicker in the morning, the evening and the rain, and is off indoors and under water.

### Footprints and splashes

Walking now leaves its marks (Settings and the launcher: "Footprints and splashes", Modern by default; Original leaves
none, as the original game does). Everyone crossing the open ground, the characters and the creatures alike, leaves a
trail of footprints that fades after a while, darker in the rain and blue-grey in Penumbra's snow; wading through
water throws up splashes and leaves rings spreading on the surface, more of them at a run; swimming leaves a wake of
rings behind you, with a little spray when you swim fast.

### Clicking past your own character

A click on something just in front of you, past your own shoulder (the Shadowlands' portal statues, most often), now
takes that thing, not your own character. Your character is pointed at by its body alone, as in the original game;
until now its head, helmet, shoulder pads, backpack and weapon counted too, and its box reached over its head and out
in front of it.

### Cliffs in the distance

Seen from some eighty metres off, the cliffs and rock walls of the Shadowlands no longer turn into flat grey slabs
(Inferno's dark cliffs round the Hive looked broken, grey and full of gaps). The simpler far-off version of a cliff now
wears the same rock as the cliff itself, as in the original game.

### Shadowlands dungeons

Doors in the Shadowlands' generated dungeons could refuse to open: in the dungeon you enter from Inferno, the door
from the first room into the hall never opened, however long you stood at it or used things on it, and the rooms
beyond stayed dark and shut off. Each door the server places in a dungeon now opens and lets you through on
its own, wherever in the dungeon it stands, as in the original game. (Doors told of later, as you walked on, took the
place of the first ones, so a door could open somewhere else when you touched it, or not at all.)

## 0.1.20 (2026-12-05)

The game now starts on the Raspberry Pi 5 and other small graphics devices; and lightning that lights the
world, storms, swaying plants, bloom and light from glowing effects.

### Small graphics devices

The game now starts on graphics devices with less than the usual limits, such as the Raspberry Pi 5's (V3D, under
Vulkan): it failed there with "max_color_attachments value 8 is better than allowed 4" once past the launcher. The
client now asks such a device only for what it has, and says in the console which limits are lower. It has been checked
here by holding a desktop card to the Pi's limits (`MAO_SMALL_GPU=1`), not yet on a Pi.

### Lightning

Lightning now lights the world (Settings and the launcher: "Lightning", Modern by default; Original keeps the original's
flashes in the clouds only). Each strike flickers bright for a moment over the ground, the buildings and the clouds,
strongest near where it struck and at night, then the storm goes dark again. Each strike's bolt is now drawn as real lightning
looks: a leader forks down from the clouds, then one crooked channel blazes white-hot to the ground in a blue glare,
flickering with each stroke and glowing after, the cloud base lit wide above it and seen near and far. Strikes also
fall nearer, and often come in pairs, each with its thunder. The original's bolts were small and low, and a strike more than a few hundred metres off
showed only as a speck on the horizon, if at all. For anyone sensitive to flashing or motion,
three new settings: "Lightning flashes" turns the flashes down (to none at 0%), "Soft lightning flashes" makes each one
a single soft rise and fall instead of a flicker, and "Lightning shakes the view" can be turned off.

For trying weather in the game: `/fxscript strike [metres] [count]` makes lightning strike ahead of you,
`/fxscript storm` (or `storm off`) holds a thunderstorm, `/fxscript weather <entry>:<value>,...` (or `off`) holds the
weather by hand, and `/fxscript test` lists these.

### Storms

Storms now look like storms (Settings and the launcher: "Storms", Modern by default; Original keeps the original's
lines, tints and fogs). A downpour fills the air with streaks of rain slanting with the wind, curtains of rain drift
through the distance, and the world goes grey behind them; the ground and the roofs turn dark and wet, puddles gather on
the flat with rings where the drops land, and the sea is roughened. Sand storms, dust storms and the red and green
fallout swallow the world in billowing dust of their colour, thickest at the ground, with sand streaming over it in
gusts and the sun dimmed to a glow; grit races low along the wind in a sand storm and ash drifts down in the others
(these follow the storm-particles setting, as the original's storm lines do). Snow falls as flakes in a white haze.

The sky storms too: as the weather clouds over, a deck of cloud gathers and drifts over the sky, broken at first, then
a grey overcast, its edges silvered by the sun and its shadows sweeping over the ground. Under rain it hangs low and
dark with scud racing beneath it, and lightning lights it from inside. Storms: Original keeps the original's sky.

### Wind

Trees, bushes and grass now sway in the wind (Settings and the launcher: "Wind", Modern by default; Original keeps the
original's plants, which stand still). They lean with the weather's wind and swing in its gusts, tall trees slowly and
bushes quickly, their leaves fluttering; a calm day barely stirs them, a storm bends them, and the gusts roll over a
grove so the trees bow one after another. To try it: `/fxscript weather 7:20` holds a strong wind (`off` lets it go).

### Bloom and exposure

Bright light now glows (Settings and the launcher: "Bloom and exposure", Modern by default; Original draws as the
original does). Lit windows, signs and lightning shine past white with a soft glow round them, most at night, and the
view adapts like an eye: a dark room brightens a little after a moment, a sunlit plain is toned down a touch, and the
brightest light rolls off to white instead of clipping. By day the world looks much as before.

### Effect lights

Glowing effects now light what is round them (Settings and the launcher: "Effect lights", Modern by default;
Original keeps the original's effects, which light nothing). A campfire throws a warm, flickering pool on the ground
and the stones round it, a nano program's glow lights the caster and the floor, and sparks light the walls near them,
in their own colours; the light fades as an effect ends. It shows most at night and faintly by day.

## 0.1.19 (2026-12-05)

A modern look under water, with light rippling over the sea floor and shafts of sunlight slanting down through it; and
downloads for Linux on ARM64 and for Intel Macs.

### More downloads

The releases now also carry a Linux build for ARM64 machines (`linux-aarch64`: an archive and an AppImage) and a macOS
build for Intel Macs (`macos-x86_64`: an archive and a disk image), beside the x86-64 Linux and Apple-silicon macOS
ones. Neither has been played yet.

### Under water

Under a water surface the game now looks like being under water (Settings and the launcher: "Under water", Modern by
default; Original keeps the original's fog). The view loses its red within a few metres and fades to a blue-green with
the distance; the sunlight ripples across the ground in moving caustics and slants down through the water in shafts,
dimmer the deeper you go; the surface overhead shows the sky in a bright circle, as from under real water. Silt drifts
in the water, and your character breathes out bubbles. Adonis Abyss's sea floor looks this way too: the original showed
the open sky over it.

## 0.1.18 (2026-12-05)

Shops and dungeons lit by their lamps, with no more dark wedges across their floors; Shadowlands missions built where
the server puts you and their lift buttons easy to click; a modern look for water and smoke; zoning about twice as fast;
and much more of the original client's preferences brought over on import.

### Lighting in shops and dungeons

- Fixed: shops, dungeons and mission rooms were crossed by long diagonal dark wedges, the sun's shadows cast through their walls, which looked like stray triangles on the floors and walls. No sun shadows are drawn inside them now; they are lit as the original lights them
- New: a modern look for light. The lamps, torches, fires and candles placed in a playfield now light what is round them, in their own colour: warm pools under a shop's lamps, the Condemned Subway's green and orange floor lamps along its tunnels, street lamps lighting a plaza at night. Indoors the rooms keep the original's light, a little lowered so the lamps' pools stand out from it. The original's look is kept as a setting (Lamps: Original, or `/setoption lighting original`)

### Web pages in the game

- Fixed: a web page opened in the game (the daily rewards, the item store) took the keyboard as it opened, so the game ignored every key until the page was shut. The game keeps the keyboard now; click into the page to type in it

### Item slots on dark skins

- Under dark skins (AOU CYT, Slim and Translucent) item slots are a shade lighter under the icon, in the skin's own colour, so black items no longer vanish into them: the inventory, bags, bank, loot, the wear window, the trade, mail, market deposit and tradeskill slots, and items on the shortcut bars. The game's own skin looks as before

### Interface

- Fixed: with Interface size set above or below 100%, the windows placed by themselves at the start (the compass, the target bars, the control center's pieces, the chat) were pushed to the right and bottom edges of the screen. They now stand where they do at 100%, only larger or smaller
- New: a click on the target's target under a target bar selects it, as in the original. As there, it works when a monster is one of the two (a monster's target, or what a player is fighting), not for a player's target when both are players
- Changed: the window places, bars and corner map are now written so that a crash or a cut power while they are written leaves the last ones whole, where it could leave an empty file and every window back at its default place
- Fixed: the control center's menu buttons are now framed and sized as in the original. Buttons with a picture (AOU Slim CNI, ndGUI) have their frame round the picture and stand where the original puts them; ndGUI's Char, Info and Misc row no longer hangs off the bottom of the screen; a pictured button shows its name under the pointer. The game's own skin shows its menus as two columns of buttons, as the original lays them out
- Fixed: a skin with a picture larger than the graphics card can take (AOU Slim's 6,000-pixel strip) could stop the client. Such a picture is now shrunk to fit
- Changed: the health, nano and experience bars stand in the control center's wings only where a wing is tall enough to hold them, else at the top of the screen until moved. The experience bar no longer stands across ndGUI's hotbar numbers
- New: the attack, nano, item and reload timer bars can be dragged anywhere, all together, and stay where they were put. Until moved they stand at the top left as in the original
- New: "Hide Credit Sellers" in the chat window's menu (or `/filter sellers`) hides credit sellers' advertisements in the channels with one click and counts them. Players' own trade lines are shown as before
- New: a Legend button under the planet map shows the map's own legend in a window of its own, for the game's map, Saavick's, the Atlas of Rubi-Ka and SLmap. The legends were in a far corner of the closer levels only
- Fixed: switching the theme (or the skin folder) in the options kept the old skin's control center: its menu rows, buttons, wings and strips stayed where the old skin had them and were drawn with the new skin's pictures, so they overlapped or went missing (AOU_CYT's Team / Maps / Options row stayed under the original's wings, the original's item buttons never came). The control center, the option panel's pages and every window laid out by the skin (Skills, info, LFT, laser target, mail, market deposit, research, shop and trade, tradeskill, and the login, character select and limbo screens) are now made again from the new skin the moment you switch, as if the game had started in it. What you had typed or picked in an open window (a mail being written, credits, the LFT text, the password) stays
- Fixed: after a theme switch the compass at the top of the screen sat off the middle when the new skin's compass frame was of another width. It now keeps its middle where it was
- The names on closed tabs (the chat window's other tabs, the research and option pages, and the rest) are light grey under skins whose closed tabs are dark (AOU CYT, Slim and Translucent), where the original's black could hardly be read. Under the game's own skin they stay black, as the original has them

### Input

- Changed: a game window that is not in front no longer takes key presses, mouse clicks, wheel steps or typed text. Tools that send one keyboard to many game windows at once (multi-boxing by broadcasting) no longer drive the windows behind; playing two characters by switching between their windows works as before
- Changed: a script that starts itself (or a script already running) is not started again until the running scripts are done, so a script can no longer loop for ever
- Changed: the released client no longer has the test hooks that let it play by itself (`MAO_AUTOPLAY`, `MAO_CAMERA_SCRIPT`); a build for working on the client keeps them

### Items

- Fixed: an item's info window and tooltip showed its modifiers (and its other effects) at the lowest quality of its kind, whatever its QL. They are now worked out at the item's own quality, between the low and the high template, as the original does (a QL 100 piece of QL 1-200 armour adds 105, not 10)
- Fixed: a social item put on the social page of the wear window was refused for a level, skill or attribute it names. As in the original, the social page asks only for what the item says of the body and the side (sex, breed, faction, profession, fatness); the same item on another page is judged in full

### Shops and dungeons

- Fixed: the clan shops' diagonal walls had a slit at every step, with the outside showing through. Rooms are now built as the original builds them: the corner cell of a wall's step gets its floor piece and the walls that close the step, a cell whose piece is all wall stands on its floor, and the floors of ramps meet without seams
- Fixed: the baked lighting of shop and dungeon walls landed on the wrong places in most rooms (the colours were dealt out to more corners than the original's rooms have). It now falls where the original puts it in 2106 of the game's 2247 rooms, among them every room of the clan shops
- Fixed: Shadowlands missions were drawn in the wrong place. Their buildings have floors side by side rather than stacked, and every floor was put on the first floor's spot, so where the server puts you there was nothing: you fell through to the sky's flat yellow and blue horizon, saw the dungeon floating in the air, and the camera slid into your head (the white dome was your own helmet). Each floor now stands where the original puts it, its rooms, props, walls and floors with it
- Fixed: in Shadowlands missions the lift's button could hardly be clicked: the click went to the platform under it, so changing floors took many tries. The mouse now meets the things the server places by the shape they are drawn with, as in the original, so the arrow is the arrow and the platform is the platform on the floor. Shops and doors the server places are met by their shapes too, rather than by a pillar of one size

### Movement

- Fixed: a character that logged off normally (sitting down, the logout countdown) came back standing; it now comes back sitting, as in the original, and stays seated until you stand up (the sit key). After a `/quit` or a lost connection it comes back standing, as the server has it. The client no longer stands every character up as it enters the world
- Changed: standing up from sitting now asks the server, as the original does, and you rise when it agrees (a moment later); a logout countdown under way is ended by the server's word, with the same line as before
- Fixed: turning with the right mouse button (or the turn keys) while running lagged: the body turned at once but you kept going the old way for a moment, your path swinging round over half a second or more. As in the original, the way you run now turns the moment you turn, at the same speed

### Creatures

- Fixed: see-through creatures are see-through again: Upper Scheol's Len-Dosa, the Redeemed and Unredeemed spirits and others whose body material asks for its texture's alpha (wings, hair, leaves, slime) were drawn as solid figures. Creatures whose skins carry meaningless alpha, as Arete's Garbage Fleas, stay solid as in the original

### Water, smoke and steam

- New: a modern look for water. Lakes, rivers and seas now mirror the sky and what stands around them (more so the flatter you look across them), show the bed through the shallows and fade to the water's own colour with depth, catch the sun on their waves, and break into a little foam where they meet the shore; waterfalls run as streaked white water. The water's places, colours, light and flow are the original's. The original's look is kept as a setting (Water: Original); under water it is always drawn the original's way
- New: a modern look for smoke and steam. Chimney smoke, spreading smoke and the vents' steam keep the original's places, sizes, colours and timings, but each puff is now a soft, billowing shape shaded by the sun across itself, and fades where it meets the ground, a wall or the stack it leaves instead of being cut off by it; steam glows where the sun shines through it. Setting: Smoke and steam (Modern or Original)

### Zoning

- Changed: zoning takes about half as long into a new place and a tenth as long into one already visited this session (timed offline, playfield read to first frame: Newland City 1.5 s to 0.9 s, Nascense Frontier 2.2 s to 1.0 s, Jobe Research 1.6 s to 0.4 s, Borealis 1.0 s to 0.4 s, back to Newland City 1.0 s to 0.1 s). The textures already on the graphics card are no longer decoded and packed again, the collision surfaces are read while the textures are decoded and filled in far quicker, the map's ground picture is made beside the playfield instead of after it, and the window's upload hands its work to every core. What is drawn is the same, pixel for pixel

### Settings

- Fixed: after importing the original client's preferences, most characters started with the default screen layout instead of their windows, docks, chat windows and shortcut bars from the original. The original keeps a character's layout in its account's folder (older versions kept it in a shared "derived" folder), and only that older place was looked in
- Fixed: a backup of the original's Prefs folder kept under another name (unpacked from a .zip, "Anarchy Online Prefs" for example) was refused by the import as "no preferences of the original client"; it is now taken like the Prefs folder itself, whether you name the backup's folder or the folder it was unpacked into
- Fixed: when several installs of the original had played a character, the copy written last was taken, even when that install had run the character only once and held none of your layout; the copy where you laid your windows out now wins (then the newest), for the layout, the keys and what the import takes over. Import again once to replace places saved while the layout was not found
- The import of the original client's preferences now takes over much more: each character's shortcut bars with their actions, perks, nano programs and macros; the macros of every character (merged into one list, the same macro once); the account's camera, effects and world settings and each character's (the original's Login.cfg and Char.cfg: no-bob camera, buffs and tracers effects, view distance, names over heads, fading your character ...); the chat font, the chat filter's rules and the sound switch; the ignore lists; the tips switched off; the planet map's zoom; where the items stand in your inventory. Fixed keys changed in the original (camera, targets, chat) are used too. Not taken: the bank's and backpacks' item places, and shortcuts to an item carried or worn (the original keeps those by their slot)

### A clean screen

- New: Alt+Z hides the whole interface (windows, bars, chat, name plates, combat numbers, web pages) for screenshots or just the view; Alt+Z again brings it back. You can still move, look, target and use your shortcut keys while it is hidden; Escape, Enter or a window's key shows the interface again. The key is `hide_interface` in the key settings.

## 0.1.17 (2026-12-02)

Your settings travel: keep them in a cloud drive's folder for every computer, back them up and restore them, bring
them over from the original client, and window places that fit any screen size.

### Settings

- New: Import on the launcher's settings (Files page), and `mao-client prefs-import [folder]`, bring your preferences over from the original client: its folder on this computer, or one you pick (another computer's, a backup, an install's Prefs folder). Window places, docks, the rollup area, chat windows, keys and scripts are read from the copy kept beside the settings, so they stay when the original is gone; the option settings of the account and of each character are taken over. Each character found takes the original's window places again; the files of this client's that are replaced go to a backup folder beside the settings
- New: the settings can live in a folder of your choosing, such as one a cloud drive keeps (OneDrive, Dropbox, iCloud Drive), so every computer that uses it has the same windows, bars, keys, chat windows and options: Move to a folder... on the launcher's settings (Files page), or `mao-client settings-folder <folder>`. Each computer keeps its own display, graphics device and game folder. A folder that already holds another computer's settings can be used as it is, or given this computer's (theirs are backed up first). Back to this computer brings them home again
- New: backups. Back up... saves every setting (not the display's) as one .zip file you can keep or carry anywhere, and Restore... puts one back (the settings it replaces are backed up first). A backup is also made by itself at each game start when something changed, and before a restore, an import or a move; the newest 10 of each are kept, listed under The automatic backups. From the command line: `mao-client backup [file]`, `mao-client restore <file>`
- Window places fit any screen: each window, the shortcut bars, the hotbars and the corner map are kept by the screen edge they are nearest (or the middle), so a layout made on a wide monitor comes up right on a laptop, and the windows go with the edges when the game's window is resized or the interface size changes. Places saved before keep their old points until the window is next moved

### Security

- The library the in-game web pages keep their cookies with is updated (cookie 0.18.3) for a published advisory: private cookie nonces could repeat in processes that fork

## 0.1.16 (2026-11-30)

Turning with the mouse is smooth at high frame rates; perks on shortcut bars show their recharge, and the skins'
Perk Actions menus work.

### Perks

- Fixed: a perk on a shortcut bar or a hotbar showed no recharge after it was used. Its slot now fades and counts down the seconds left, as weapon special attacks and the Actions window already did
- New: the skins' "Perk Actions" menus work: the game's own skin's in its Command menu, and the AOU skins' in their Other menu and their control center's perk button. Each lists your perk actions with their icons and the seconds left on one that is recharging; a click uses a perk, and a perk dragged out of the menu goes onto a shortcut bar or a hotbar. They were empty and hidden before

### Turning

- Fixed: turning with the mouse (or the turn keys) looked laggy at high frame rates, and the character's facing jumped as you moved. Your character and the camera turned only when the game's picture of the world was rebuilt, thirty times a second; they now turn at every frame, and the running character is carried on the way it now faces

## 0.1.15 (2026-11-29)

A Mac left with its screen asleep no longer runs out of memory; the launcher can be read in macOS's light mode; two
fixes to items.

### macOS

- Fixed: the game left running while the Mac's screen was asleep or locked used more and more memory, until the Mac swapped and stopped answering (a player's twenty minutes away in ICC). The game kept every update's models waiting for a picture that macOS does not let a sleeping screen's window draw; they are now handed to the graphics card whether or not a picture is drawn
- Fixed: with macOS set to Light appearance, the launcher's lists and dialogs, those of the game's installation among them, came up white with pale text that could hardly be read. The interface is now dark whatever the system's appearance

### Items

- Fixed: a Fixer's special bullets (Cluster Bullets, Homing Permorpha Bullets) said "You're unable to perform this action; please check the requirements of the item." with a submachine gun in hand. They ask for an SMG in hand, which the game works out on your own computer from the weapons you hold (the server never sends it); this client now works it out as the original does
- Fixed: quick clicks on a corpse's items, or auto loot, could take more items than the inventory had room for. Each item taken now holds its place until the server answers, as the original puts the item in your inventory at once; the rest say "Inventory full" and stay in the corpse

## 0.1.14 (2026-11-29)

A search bar, a controller, an implant designer and a find in the inventory and the bank; the Shadowlands' vortex and
the trees seen from afar drawn as they should be.

### The Shadowlands' vortex

- Fixed: the vortex over Nascense and the other Shadowlands playfields swung round the light as it turned, and its side showed as wide pale sheets with straight edges across the sky. It now turns about its own middle and stays behind the light, its open side towards the player
- Changed: Rubi-Ka's moons stand a quarter of their orbit from where they stood before (the sky's meshes are now read so that the vortex and the horizons both come out as their scripts draw them); where they belong is not yet checked against the original game

### Trees seen from afar

- Fixed: trees seen from some eighty metres on stood out of place: crowns hanging in the air without their trunks, trunks sunk into the ground, and in the Shadowlands a great tree shown as a small one lying on its side in the sky. Past that distance the game draws a simpler copy of a thing, and this client put that copy where the first piece of the full one belongs, not where the copy itself belongs. Most of Rubi-Ka's trees are among them (207 kinds of things, some 349,000 of them placed across the world); near by nothing changes.

### Screenshot notes

- The notes written beside a screenshot (the `.txt` of the same name) now also say what was drawn round you that is no part of the land: each layer of the sky with its picture and where it lies, the widest of the effects' sheets, the largest sparks, the fog and the view distance. Made to find a fault in the sky over Nascense that shows in the game and not in pictures made outside it.

### Bags taken out of the bank

- Fixed: a bag taken out of the bank opened a container window by itself, and once that bag was opened from the inventory its window could not be closed: the close button did nothing. The server sends what such a bag holds just before the bag arrives, and the client kept that list as some other container's; the bag was then there twice. The list is now the bag's own, no window comes for it until the bag is used, and what it holds is known to the item finder and to "Find" at once.

### Find in the inventory and the bank

- New: "Find" in the menu of the inventory's window and of the bank's (the button at the left end of the title). It puts a line over the items; type part of a name there.
- An item found is framed bright and comes first. A bag that holds something found is framed in gold with how many, and comes next; the line under the field names what the bags hold. A bag never looked into is framed faint with a question mark, since it may hold some; everything else is drawn faint.
- What a bag holds is what it held when it was last open, as the item finder keeps it. In the inventory, "Look into them" opens the bags never looked into, quietly, one after the other. The bags of the bank are kept the same way from now on, once each has been opened there, and the item finder (`/find`) finds what is in them too.
- The items stand in that order only while something is looked for: emptying the field, Escape, the line's button or the menu's entry again puts them back in their own places. While something is looked for, an item let go on the window is not given a new place by it.

### Nano programs refused that should run

- Fixed: "NCU error: Better nano program already running. Unable to execute nano program." for a program that nothing better was running of. Nearly half of the game's nano programs have no stacking line of their own, the ones that make a pet among them, and the client took all of those for one line: any of them was refused while another with a higher number ran. An Engineer could not make a robot by it. Each such program is now a line of its own, as in the original. In every version since the client began refusing casts by itself (0.1.10).

### The implant designer and twinking guide

- New: `/implants` (or `/twink`, or "Implant designer" in the search bar) opens a designer for a set of implants. For each of the thirteen places you pick a Shining, a Bright and a Faded cluster from those that fit there, and a quality from 1 to 300 (above 200 it is a refined implant). The design is kept, each character its own.
- New: an "Implant Designer" entry in the menus opens it, under "Skills": in the first menu of the AOU skins, and in the character menu of the game's own skin.
- Everything it says is read from the game's own files, which hold every implant there is (11,007 of them): what each adds, and what it asks of you to put it in (Treatment and one ability; a refined one a title level too). Each requirement is green or red against your character as it would be with the rest of the set in, with the value you would have beside a red one.
- "Totals": what the whole set adds, and what each stat would be with it in place of the implants you wear now. Skills that rise only because an ability does (the trickle-down) are listed too.
- "Twinking guide": the order to put the set in. Starting with no implant in, round after round every place gets the best quality of its implant that the others then allow, until nothing rises any more; an ability raised also raises Treatment, and that is counted. Where a place stops short of the quality you want, it says what the next quality needs and what you would have. Seven fields take what buffs add to Treatment and the abilities while you do it.
- Under the guide, the nano programs of the game's files that raise Treatment and each ability, the largest first. Not all of them can be had by a player.
- It does not know yet: the skills for putting a cluster into an implant (they are not in the game's files), implants put in only to climb and taken out again, the ability caps of breed and level, or buffs other than the numbers you give it.

### A controller

- New: the game can be played with a controller (an Xbox-style pad, a Steam Deck's own controls). The left stick walks and steps sideways; the right stick turns the character and looks up and down. A jumps, B is Escape, X attacks, Y uses the target; the bumpers go through hostile targets, the pad's left and right through friendly ones, up targets yourself, down sits or stands. Pressing the left stick is auto-run, the right stick first person.
- The shortcut bar: with the right trigger held, the pad's left, up, right and down are slots 1 to 4 and X, Y, B, A slots 5 to 8; with the left trigger held, X and Y are slots 9 and 10, B shows the target's info, A is walk or run, and the right stick zooms. A line over the bar says so while a trigger is held.
- A wheel of windows: hold the View (Select) button, point at one of eight windows with the left stick, let go. The window opens and the controller goes to pointer mode for it.
- Pointer mode (the Menu / Start button, and back): the left stick moves the mouse's pointer, A is the left button, X the right one, the right stick scrolls, B goes back to playing. A Steam Deck's trackpads and screen already are a mouse and need none of it.
- Nothing of the keyboard's or the mouse's is changed, and nothing happens without a controller. `/setoption gamepad off` (or "Controller" in the search bar) turns it off. `mao-client controller` says in a console what the client reads of a controller.
- The buttons cannot be changed yet, and typing still needs a keyboard (a Deck's own on-screen keyboard does).

### The search bar

- New: one line that finds things by a few letters. Ctrl+K (or `/search`) opens it over the game; type, choose with Up and Down, and Enter does the fitting thing. Esc, Ctrl+K again or a click elsewhere puts it away. The key is `search_bar` in the key settings.
- It finds windows (Enter shows the window; its own key is written beside it), your nano programs (Enter runs one, Ctrl+Enter shows its description), what you carry and what the item finder knows of your bags, bank and other characters (Enter shows the description, Ctrl+Enter uses a thing you carry), settings, chat commands (Enter puts the command on the chat line; a command is found by what it does, too), friends (Enter starts a tell), the places on the planet map (Enter opens the map there) and emotes.
- Settings: an on/off setting is switched by Enter and a chat line says its new state. The game's own settings are found where the skin has the option panel's pages (the AOU skins); Ctrl+Enter, or Enter on a setting that is not on/off, opens the panel at the setting's page. Of this client's settings seven are switched and seven have their `/setoption` line put on the chat line.
- A name that begins with what you typed comes first; the first letters of a name's words find it too ("pm" is the planet map). With two letters or more the list ends with three ways further: the item finder, the tradeskill guide and the help assistant.
- Nothing of the original's windows, clicks or keys is changed by it: Ctrl+K has nothing on it in the original.

### The damage meter

- New: a "Damage" entry in the menus opens the damage meter, under "Stats": in the View menu of the AOU skins, and in the command menu of the game's own skin. `/damage` works as before.
- A fight is now your own: it is made of those who hit one another, so what other players near you do to creatures of their own is a fight of theirs. It used to be one fight for everything near, which never ended in a busy place and made your damage a second too low. Two fights become one when someone of the one hits someone of the other.
- New: "My fights only" (ticked at first). "Latest fight", "All fights" and the list of fights are then of the fights you or a pet of yours have a part in. Unticked, the others' fights are there too.
- New: a third list narrows the rows to one other: "On <a creature>" for the damage done to it alone, "From <someone>" for the damage that one did, "To <someone>" for the healing that one had. The damage a second is then over the time from the first such blow to the last.
- A click on a row now says whom the damage was done to under what it was done with, and works for damage taken (what did it, and who) and healing (with what, and whom) as well. A click on a name there narrows the rows to that one.
- In "All fights" a row's damage a second is over the fights that row has a part in, not over everyone's.
- The window no longer grows down the screen while no row is chosen.
- New: the fights are kept from one run to the next, each character its own. The window opens on your last fight, marked with how long ago it was ("Rollerrat, 3 hours ago"), and the earlier ones are in the list until Reset or until 40 newer ones have come.
- New: the window's choices are kept too, each character its own: damage done, taken or healing, the latest fight or all, and the three ticks.
- A loss of health the server gives the character itself as the source of is no longer counted as damage that character did; it is in its damage taken.

## 0.1.13 (2026-11-25)

The launcher installs and patches the game itself, so a machine that cannot run Funcom's Windows installer and
patcher can get it; and the chat's links can be pressed again.

### The game's files, without Funcom's installer and patcher

- New: the launcher can get the game itself, for a machine that has no Anarchy Online on it or cannot run Funcom's Windows installer (Linux, macOS). When it finds no Anarchy Online folder it opens on a window with two ways on: "Choose its folder" for a game that is installed, or "Download and install" into a folder you name (`C:\Funcom\Anarchy Online` on Windows and `Games/Anarchy Online` in your home folder elsewhere, unless you name another). PLAY's place holds INSTALL, which opens the window again.
- The install fetches Funcom's own installer from Funcom's servers (2.1 GB), shows Funcom's licence and asks, unpacks the game from the installer without running it (3 GB), and patches the game to the version the servers run. It needs about 5 GB while it works; the downloaded installer is deleted at the end. When the game is in, the launcher starts again with PLAY.
- PATCH now patches the game in the launcher's own window, and turns into PLAY when the patch is in. The launcher used to close and start Funcom's patcher, which only Windows can run and which asks for an administrator's rights.
- On Windows Funcom's patcher is still there: "Patch with Funcom's patcher (AnarchyPatcher.exe)" on the settings' Connection page, and a "Use Funcom's patcher" button if the client's own patch fails. A game under Program Files needs it, since the client's patcher does not ask Windows for an administrator's rights.
- An install or a patch can be stopped at any time, by its Stop button or by closing the launcher, and goes on from where it stopped the next time. A patch step that has begun to change the game's files is finished first, so the launcher may stay a few seconds after it is closed.
- Changed: with no game found, the launcher used to open on its settings. The game folder's field is where it was (SETTINGS, the GUI page), and "Choose its folder" in the new window opens it.
- The same two as commands, for a machine without a screen or for a script: `mao-client install <folder>` and `mao-client patch <folder>` (`docs/INSTALL_WITHOUT_WINDOWS.md`).
- One record of a game as Funcom's installer leaves it could not be read: its entry in the resource database's index has a stray number in it, which the original ignores and this client now ignores too. A freshly installed game has that entry.

### Chat

- Links in the chat work again: an item's link, a name, a channel's name. Since 0.1.11, when links were made to act as the mouse button goes down, a press on one did nothing.

## 0.1.12 (2026-11-25)

A mission tracker, the pet window as the original's with a nano bar, and fixes for what was met in play.

### Missions

- New, this client's own: the mission tracker (`/tracker`, or "Mission Tracker" under "Mission" in the AOU skins' Team menu). Pick one of the missions you hold from its list and its place is uploaded to the map; under the list it says where the mission is, the time left, its steps and what it pays, and has the mission's text.
- For a mission that wants an item brought back, the mission terminal to bring it to is marked in blue on the compass, the planet map, the corner map and the area map while the mission's waypoint is up, and the chat says so when the place is uploaded.

### Pets

- With a pet out, the Pets menu and its "Pet Info" entry, which opens the pet window, are in the control center's menus again. The menu is shown while the character has pets, and the client never counted them, so it was never there.
- The pet window looks like the original's: its "Pets" tab stands in the title row with the window's own menu button, the pets are listed from the top, and the row under a pet's bar shows its empty program cells across the window.
- New in the pet window, not in the original: a pet's nano pool as a thin blue bar along the bottom of its health bar, under the name. It is full until the server tells the pet's nano, and its full length is the most the pet was seen to have, since the server never tells the pool's size.

### Items

- The time left on a locked item counts down in the inventory, in bags and on the nano programs. It stood still at the number it had when the window's items last changed (a recharger said "15s" for good), and so did the icon's fade. Items in bags show the time and the fade now too.

## 0.1.11 (2026-11-25)

Every click in the windows gone through against the original, the keyboard's Shift, Ctrl and Alt reaching the windows,
tabs in the title row, and a chat that is easier to read.

### Clicks and keys, as the original has them

- Shift and Ctrl held with a click count in the interface's windows: Shift+click on an item shows its info, Ctrl+click on a stack splits it, Shift + right click combines, Ctrl + right click puts an item into a trade. The keyboard's Shift, Ctrl and Alt never reached the windows, so each of these was taken for a plain click.
- Clicks in the windows were gone through against the original, window by window (`docs/INTERACTIONS_ORIGINAL.md`: 634 of them, with what still differs). What follows now does what the original does. Some of it takes away a way this client had and the original has not: the box that asked how many of a stack, the menu on a right click beside a window's items, the button that put a window into the side column, Alt+Enter for the window mode (now F11) and the wheel's zoom on the planet map.
- Shift + click on a nano program, on an action in the Actions window and on a shortcut of a bar shows its info. It cast the program, performed the action or used the shortcut.
- A nano program, an action and a shortcut are taken up by holding the left button on them for a moment (0.3 seconds), moved or not. A quick press that moves a little is a click now; it used to drag the thing away.
- In the NCU window a right click on a running nano takes it off, with the line "Deactivating friendly timed nanoprogram."; a hostile one stays, with "Can't remove hostile timed nanoprogram.". Holding the right button on a nano opens its menu, "Look at". A plain click does nothing and Shift + click shows the nano's info (any click did).
- Asking for the info page that is already shown puts the info window away: a second Shift + click on the same item, a second click on the same mission.
- Ctrl + click on a single item takes it up, like a plain click. It did nothing.
- With an item in hand, Shift + click puts the item down like any click and no longer opens an info page as well.
- With an item in hand, a right click beside the items of the inventory, the wear window, a bag or the bank puts the item back. It did nothing, or opened the window's menu and left the item in hand.
- An item let go on a wear place that will not take it goes back to its place, with the line that says why. It stayed in hand.
- With an item of a bag in hand, a right click on another item of that bag uses the one on the other. It used or took the item clicked and left the other in hand.
- Escape puts back what is in hand: an item, a split of a stack, a window's tab or a chat tab being carried. The key never reached that test.
- Shift + click on an item in the Inspect window shows its info.
- The right button on a shortcut bar's end strip turns the bar upright or flat (not while the bars are locked); a double click no longer does. A locked bar can still be moved by its strip, and a shortcut pushed out of its slot by another dropped there comes into hand on a locked bar too.
- At a mission terminal a click on the selected offer deselects it (its mark on the map goes), and Shift + click on an offer shows its page.
- A stack is split with the mouse, as in the original: hold Ctrl, press the left button on the stack and move the mouse right for more or left for fewer; the number stands at the pointer in yellow, and letting go takes that many in hand. The box that asked for a number is gone.
- A right click beside the items of a window no longer opens the window's menu (inventory, wear window, Inspect, bags, bank, nano programs, NCU, shop, Stats, the target's NCU windows, the map). The menu is on the button at the left end of the window's title, or of its header in the column at the screen's edge; the NCU, Stats, target NCU and map windows did not have it there and do now.
- The NCU window's "Cancel this nano" entry is gone: a right click on the nano takes it off.
- The button in a window's title that put it into the column at the screen's edge is gone. A window goes there as in the original: take its tab up with the right button and put it down on the column; hold the right button on a page of the column to take it out. The Faction and Stats windows have such a tab now. The pet window no longer goes into the column.
- The chat window's menu no longer has "Move to a window of its own" and "Move into the window of ...": a chat tab is moved by carrying it.
- Tips are the original's. The pointer has to rest for half a second; the tip then stays where it came up and goes when a button is pressed. A nano program's tip is its info page without the name, the skills and the requirements; a running nano's says Friendly, Hostile or Team, its NCU, the time left as hours, minutes and seconds, and what it changes; an item in a bag or the bank has the same tip as one in the inventory; a shortcut's is its name, a macro's its name and command. An item's tip no longer lists the nanos it casts nor the "if" conditions of its effects.
- Alt+Enter starts typing, like Enter, and while you are typing takes the typing to the next chat window (with Shift the one before). It used to switch between window, borderless and full screen: that is F11, the options window (F10) and the launcher's page.
- Tab on an empty chat line, or Ctrl+Tab, opens the list of the channels the window can talk to; pick one to talk there.
- The middle mouse button does nothing in the world. It reset the camera, which keeps its key (numeric pad 5).
- Planet map: the wheel moves the map up and down and no longer zooms. A double left click zooms in a level and a double right click zooms out, the place clicked brought to the middle. Dragging moves the map one and a half times as far as the mouse. "Zoom in" and "Zoom out" bring your character to the middle and are greyed at the last level. The coordinates under the pointer are no longer written on the map.
- Enter in a player trade's credits field no longer sends the credits at once; they go a second after you stop typing, or when you press Accept.
- Check boxes, radio buttons, the pin and the menu button in a window's title and the buttons of a page's header in the column act as the mouse button goes down, as the original's do, and so do links in text. An ordinary button still acts when the mouse button is let go over it, and now does so however long you held it (holding it for a second, or moving a little while pressing, lost the click).

### Interface

- The chat window, the inventory, the mission list, bags and the other windows that dock as tabs carry their tabs in the title row, as the original's do, where they had an empty title row with the tabs in a row of their own under it.
- The chat is set in the original's chat font, Verdana of the size the `ChatFontSize` option gives (14 as the game ships), its lines as close together as the original's. It was set in a small pixel font the original's chat does not use, which was hard to read.
- Text in Verdana is drawn sharp, each letter fitted to the pixels, where it was soft at the edges; the tabs' names have the original's size (they were a fifth larger).

### Options

- The option panel's looks options do something: "Helmet visible", the four shoulder pad boxes, the two social tab boxes (Equipment page) and the PvP title shown (Character page) are sent to the server, which changes how your character looks to you and to everyone else, and the boxes show what the server has for the character when you log in. They only wrote a number into the settings and nothing happened. As in the original, the social tab is not switched while something fights you.

### Items and creatures

- An item you cannot use says so: "You're unable to perform this action; please check the requirements of the item.", as the original does, where a right click did nothing at all (a mission item whose mission was already given, for one). The client now judges an item's use requirements itself before it sends the use.
- 535 items were read wrongly from the game's data and came out with a garbled name, no icon and part of their numbers missing: the box of launcher ammunition, the Subturbine and Heavy Grinner weapons and others. A number among an item's own values was taken for the length of its name.
- A creature that comes at you to fight faces the way it runs. One that was already fighting kept the facing it had, came up sideways or backwards and often did not turn to you at all.

## 0.1.10 (2026-11-24)

The sky's haze as the original draws it, each character's own settings, and fixes for what was met in play.

### Sky and haze

- The sky and the distance are hazed by the atmosphere's fog, as in the original: far land fades into the haze (lightly on Rubi-Ka, more in the Shadowlands), skies by day are deeper, and Rubi-Ka's night sky and clouds are as dark as the original's. The atmosphere's fog was taken for its colour only and drawn on nothing, and the sky's colours were mixed as amounts of light where the game means colours as shown.
- The Shadowlands' sky shows its vortex again: a pale swirl melting into the blue round the sun by day, a deep blue one at night, where a flat white, grey or brown sheet, or a dark disc with hard edges, covered the sky. The vortex is see-through but for its swirl and was drawn solid; it and the atmosphere around it now fade evenly into the haze, and its flare glows evenly instead of in wedges.
- The sky's far layers fade into the haze as the original's do: Jobe's cloud ring is a soft band on the horizon where it stood dark and hard-edged, and the painted sea and sand under the horizon, seen from a height, are hazed instead of standing out in full colour. The original leaves its distance fog on for every sky layer that does not switch it off; this client fogged only those that switched it on.
- Borealis's mountains stand on the horizon the right way up: their ring hung over the sky upside down, and its dark underside hid the sky above the city.

### World

- ICC's chimneys smoke again: dark smoke rises from the stacks beside the tall chimneys, thin at the stack and widening as it drifts. Smoke was added to the picture like a glow, so black smoke could not be seen, and it left its stack sideways; it is now laid over the picture and rises along its stack. The steam of the ground vents is kept as it was.
- Casting a nano that takes time no longer leaves the caster lying on the ground as if dead: after the cast the character stands (or walks) again. It struck everyone who cast, buff bots included.
- Name tags, floating numbers and spell effects over other characters stay on their bodies: a following pet's name tag shook about it (the tag went to each place the server told while the body moved smoothly between them).
- The black band printed with "Brink" along the edge of Nascense Frontier is gone: it is an editor's marker on the ground, see-through in the game's data, and the land now ends at the brink as in the original.
- After zoning, your character is no longer drawn as a red box for a moment: your own look is kept across the zoning, and your character is never drawn as the client's stand-in box.

### Each character's own settings

- Each character keeps its own window layout, as in the original: where the windows stand and their sizes, their tabs and list columns, the windows left open, the side column, the docked windows, the pins and the chat windows are kept for each character apart (in `chars/<character id>/` beside `mao.ini`). Moving a window on one character no longer moves it on the others. A character's first start after this update takes the layout all characters shared until now, so nobody loses theirs.
- Each character keeps its own shortcut bars (or smart hotbars), with how many bars show and whether they are locked, as in the original: what one character puts on its bars no longer turns up on the others'. Its first start takes the bars all characters shared until now.
- Each character keeps its own keys, as in the original: a key changed on one character no longer changes on the others. The pet window's switches (the buttons beside each pet, the pets in fixed rows, remembering pet names) and the choice between the original's shortcut bars and the smart hotbars are each character's own too. A character's first start takes the keys and switches all characters shared until now.
- The option panel's fight and character options are each character's own, as in the original: showing the fight target's and nano target's NCU windows, the hostile and friendly health bars and the rest of the control center's parts; the equipment lock and the PvP title shown. The account's options stay shared by all your characters, also as in the original: target's target, targeting by bounding boxes, auto-reject duels, the double-click action, the mouse, the sounds and what Escape closes. A character's first start takes the options all characters shared until now.
- Each character keeps its own ignore list, pet names and bag names, as the original keeps them in the character's folder: ignoring someone on one character no longer hides them from the others, and a name given to one character's pets or bags is not offered to another's. A character's first start takes the lists all characters shared until now.
- Each character keeps its own hidden nano programs, knowledge board, corner map (its place, size and land-control button) and the tips it switched off, as the original keeps them with the character. Tips on or off as a whole stays the account's, as in the original. A character's first start takes what all characters shared until now.

### Interface

- The names over characters have the original's colours: blue for the friendly people of the towns (merchants, colonists, those who hand out tasks: the characters the game marks so), green for the few it marks the other way, white for everyone else. They were all white.
- Credits given or taken in a trade with another player show in your total as the trade completes, as in the original: the total stayed as it was, so after giving credits away the client still showed them (the server leaves that sum to the client). The credits you type into a trade reach your partner a second after you stop typing, as in the original, where they went only with Enter or Accept, and the partner's credits show with their thousands grouped.
- Zoning closes every container window, your bags included, as the original does: open the bag again in the new playfield before using what is in it. The bags stayed open, but the server no longer counted them as open, so a Shadowlands key taken from a bag was refused at the statues, or accepted with nothing happening.
- A key in a bag works: taken up from the bag and clicked on its statue or door with either mouse button, it is used on it, as one from the inventory. A right click on the statue did nothing with a key from a bag, and also used the statue without the key. A right click on a usable item in your own bag now uses it there, as in the original, instead of taking it out.
- The side column's pages (wear, NCU, nano programs, team ...) are all the column's width and stand one under the other without overlapping, as in the original: the wear page grew wider than the others to fit its tabs, and a page taller than its room ran over the next one.
- The health, nano, experience and alien experience bars, and the compass, stay where you dragged them the next time you play. Only the alien experience bar was remembered; the others went back to the control center's wings at every start. A compass put near the bottom of the screen also kept its place now: it was pushed up while the game window was still at its first size, and stayed there.
- The list of slash commands over the chat bar works with the mouse: a click takes a command, the wheel or the list's bar scrolls through every match, and a row under the pointer lights up. The list is at most 15 rows high and sits right on the bar (it filled the screen above it and could not be scrolled).
- The nano programs window's school buttons (Misc, Combat, Medical, Prot, Psi, Space) flow in rows across the window again, as in the original: they stood one under another, each in a row of its own.
- The nano programs window's menu button (the "i" at the left of its title) shows the window's menu, with its sorting (Order: by name and the other columns, ascending or descending), List Mode and Show Hidden, then Close Window, as in the original; it showed only Autofade and Close.
- No white box when the login window opens: it now appears with the login hall already drawn. It was put on the screen empty for about half a second while the graphics started, and Windows filled it white.

### Camera

- The camera is locked behind your character by default, as in the original (it was the trailing camera).
- Inside shops and other rooms with fixed camera points, a locked or rubber camera stays behind your character: it was pulled to the room's camera point whatever mode was set, and setting locked did nothing there. Only the trailing camera goes to those points, as in the original.

## 0.1.9 (2026-11-21)

The fixes for a tester's first report.

### Sound

- The sound settings of the option panel work: moving the master, effects, music or voices volume, or ticking a sound switch, changes what is heard at once and is kept for the next start. A change made in the option panel was thrown away before it reached the game, so nothing was heard to change and nothing was saved; this held for every option of the panel, and for `/dvalue` and `/setoption`, which now take effect and are kept too.
- "Sound on/off" turns all the sound off and back on, as in the original: it silenced the effects only, and the music and voice lines played on.
- Your sound settings hold from the moment the game starts: the music on entering the game, and the character creation's sounds, played at the game's default volumes until the interface had loaded.
- The option panel's "Hear voices from" boxes (vicinity, team channel, guild channel) and "Your voice" choose what is heard and how your `/voice` lines sound; the game's default settings were read instead, whatever was ticked. ("Known friends" does nothing, as in the original.)

### Windows

- A window size larger than the screen (Run In Window) no longer makes a game window that runs off the screen and jumps when a corner is touched: the window is made to fit the screen's free area (beside the taskbar, wherever it stands) and centred, as the original does.
- A game window (Run In Window) opens where it was when you last closed it, as the original's does, as long as it fits on your screens there; otherwise, and the very first time, it opens centred.

### Launcher

- PATCH no longer just closes the launcher: the game's patcher must run as an administrator, and the launcher started it in a way Windows refuses for such a program, so nothing came and the launcher was gone. It is now started as the original launcher starts it, so Windows asks for that permission; the launcher closes either way, as the original's does, and if the patcher could not be started a message box says why.
- The launcher's settings are easier to read: their window is no longer see-through over the launcher's picture, the text is lighter, and settings that do not apply (the window size in a borderless mode) are faded less.
- The Anarchy Online folder the client reads the game from is now the first thing on the settings' GUI page, with a line saying it is found by itself and that Browse picks another (it was at the foot of the page, under three other groups).

### Graphics

- Lamp halos are soft glows round the lamp again: they drew as big pale see-through boxes with the glow pushed into a corner (a random piece of the halo's picture each frame, cut off by the quad's edges). The same was wrong for every single-quad effect: the tower beams and the halos over a character.
- A nano program that takes time to cast has its caster work the nano with both hands for the whole of the cast, then throw it at the target (or take it in, cast at oneself), as in the original; before, the throw played once as the cast began and the caster stood still through the rest. (Programs the original casts at once, such as the Bureaucrat's Commanding Presence, still show no casting, as in the original.)

### Movement

- Other players move smoothly between the server's messages, at their own speed along their facing, instead of standing still and then jumping metres on every few seconds; a correction from the server is eased into rather than jumped to.
- Other players show their running or walking animations from the moment they start until they stop, and stand idle while they stand, instead of flickering between running and standing as each message came.
- Turning with the right mouse button turns the character by exactly as far as the mouse goes, and the camera comes round behind it: with the locked or rubber camera the character swung on further than the mouse went and drifted the next time the button was held.

### Interface

- The control center lies behind every window, as in the original: a window moved to the bottom of the screen goes over its buttons, wings and strips alike, no longer between its buttons and the NCU/credits strip.
- The option panel's "Number of shortcut bars", "Lock shortcut bars" and "Hide/show shortcut bars" work: more bars appear when the number is raised (the options set values the bars did not read).
- Shortcuts on the bars show their icons: special actions (Start Combat, Walk, Sit ...) no longer show their names' first letters until the Action window has been opened, and nano programs and used-up items get their icons too.
- The pointer shows what is under it in the world, as in the original: a blue arrow with a cog over terminals, doors and other things to use (grid, mail, market, mission terminals), a hand for things to pick up, coloured arrows over characters (green yourself and your team, red what you can fight, talk and trade pictures), with the mouse buttons that do it.

## 0.1.8 (2026-11-20)

### Performance

- The skills window no longer halves the frame rate while it is open: it took 8 ms of every frame (measuring its whole view twice and searching it by name a thousand times); now about half a millisecond.
- The chat window no longer searches the disk every frame (for the script names its command list offers): the interface takes about 0.6 ms a frame where it took 6.3, and the game ran at about 165 frames a second where it ran at about 80 in the same test.
- Characters coming into sight no longer freeze the game for a tenth to a fifth of a second: their textures are decoded and compressed ahead on every core, not on the frame's thread.
- The performance overlay no longer makes a hitch of its own every second: it reads the processor and memory on a thread of its own (it took about 10 ms of every second's frames, and opened with a 0.6 s freeze).

### Graphics

- Sky flash cones sized by the body (a negative radius) take the body's real torso size, not a fixed half unit.
- Effect meshes held at the feet of a bigger or smaller character are scaled with the body, as on its attractors.
- Fire effects with a gate (rage flames and the like) come in small bursts as in the original, not as an even stream.
- Spiral buff effects are sized by the body: bigger on large creatures and on characters scaled up, smaller on small ones.
- Creatures and players sitting on the ground now loop their idle there instead of freezing on its last frame.
- The ripple of a body struck by a deforming hit now has the original's shape.
- Shield effects' textures and shimmer turn with the character instead of staying fixed to the world.
- The star bursts of mode-2 nano effects flicker through their colours as in the original.
- Mode-3 star effects circle the character as in the original (they turned the other way and drifted off).
- Repeating toggled effects (flag 0x400) play again each time they end instead of only once.
- Thick clouds no longer darken the daylight beyond what the original does.
- The halo suns over a character (e.g. template 43768) are eight turning halos as in the original, not 32 still ones.
- An NPC whose update names its own head no longer shows its template's head through it (Pamela Borroel's dark hair and black wedge in Arete Landing).

### World

- Going away (/afk, or by itself after three idle minutes) on a battlestation leaves the battle, as in the original.
- While your character lies dead it no longer goes "Auto-away" by itself, and a key pressed meanwhile still brings you back from being away.

### Movement

- Sneaking backwards plays the sneak animation in reverse, as the original does.
- Taking off into flight now shows the original's short burst of light around the character, for others too.

### Fights

- Combat text floats over characters again, now as the original shows it: the amount of each hit, nano damage, heal and
  experience gain rises briefly over the one it is about, in that kind of event's colour (your own only in third person).
- A hit that lands just as a creature dies is told with the creature's name, not its remains'.
- The alien experience gained with an alien level-up is told (it was not).
- While crawling, your weapon is drawn, held and fired with the crawling animations.
- A stunned creature stops where it is instead of walking on along its path.
- Entering or leaving a PvP district now gives the original's grace and disgrace periods with their messages, and the server's changes to districts' fight modes are followed.

### Nanos

- Every nano program running on a character shows its effect, not only the first six.

### Items

- With an item in hand, a right click in the world uses it there as a left click does (on a character, an object, or the
  ground's question), as in the original. It did nothing.
- An item used on one of the playfield's built-in objects (a lock pick on a strongbox, a key on a statue) reaches the
  object: it was sent under the client's own number for it, which the server does not know, and nothing happened.
- A bank item dropped on a bag, chest or corpse window now says it can only go to the inventory, as the original does.
- More of the original's reasons are told when an item cannot be worn or used (combat mode, team, side, profession and others).

### Windows

- The knowledge window no longer refuses an item when its 30 cells are full: the board grows a row and scrolls.
- The planet map opens at the zoom level you last used (the first level the very first time), as the original does.
- Research window: a goal's requirements read as in the original, without the "Wear:"/"Use:" headings.
- Skills window: a skill set for a while by a temporary effect can no longer be raised, as in the original.

### Interface

- The camera no longer creeps towards your character on slopes; it rests against the ground as in the original.
- Dragging an entry of the control center's menus that runs a chat command (the Social menu's emotes, for example) makes a macro of it that can be dropped on a hotbar, as in the original.
- The inspect, mail, nano programs, maps, signup terminal, teleport target, laser target and mech select windows and the compass first open where the original client left them for the character.
- The control center's right target button attacks the target, as in the original (it selected the next enemy).
- A new level shows the game's notice buttons near the lower right: new skill points, and when they come, a new perk or research; a click opens that window.
- The skills window lists all its groups one under another, as in the original; a folded group kept its room, so only Abilities and Body & Defense showed, with a gap between.
- An item handed to an NPC leaves its trade bar once the trade is done; the reward that came to the same inventory place showed in the bar instead, and pressing V again would have given it away.

### Chat

- Renaming a chat window uses the original's name box; a name another chat window has is refused and asked again.
- /voice now speaks in the chat window's output group (a channel set with /ch, the team, the organization), as in the original; channels that take no voice lines refuse it.
- Emotes are refused while swimming, as in the original.
- Ctrl-clicking a name or a chat group in a chat line now acts as a plain click; Shift-click still types the tell or /group line, as in the original.
- Chat lines that hold a tab or another control character are shown instead of silently dropped.
- A chat window's menu (right click on it in the friends list) can turn off "Deactivate On Send", so the input bar stays active after a line is sent, as in the original.
- Every chat window frame, not only the first, starts where the original client left it for the character.

### Sound

- Changing the battle music setting in the options takes effect at once, as in the original.

### Documentation

- The README lists the system requirements: what the client needs, what was measured, and which parts of the minimum
  are still an estimate.

## 0.1.7 (2026-11-20)

### World

- Garbage Fleas and Waste Collectors are drawn again: since the last build only their names showed. (A creature skin
  whose picture carries see-through areas was drawn see-through; the original draws it solid.)
- It rains and snows: the weather's rain was not drawn at all (only heard, and seen as fog). Sand, dark, red and
  green storms are wind-blown streaks in their colours and tint the screen, flickering, as in the game.
- Overcast weather dims the sky and the fog; the dimming used to follow the wrong weather value.
- Lamps glow: the lights whose colour and size are set by the building itself (most of Jobe Research's, some in
  Andromeda and elsewhere) have their halos, in their colours.
- Mission buildings and shop interiors have their smoke, fire and lamp effects; missions had none, and a shop's
  were drawn somewhere far off.
- Corpses that were already lying when you arrived (or that you walked away from and back to) are drawn. They
  were only a name floating over empty ground.
- A locked door opens for a character who may pass it, as in the original: a door that needs a key item when you
  carry the item, and the locked doors inside your own apartment or organization building. A door the server
  unlocks also opens when you walk up to it now.
- Your run speed is the original's: the attributes' share of your skills no longer makes you run faster than the
  original client lets you (it did since 0.1.5).
- The mouse turns as fast as in the original (its sensitivity setting, 10 by default, now counts), the wheel zooms by the
  original's step, and letting go of either button ends a mouse look.

### Windows

- A city controller of land that is for sale opens the buying dialog: the price and upkeep, Purchase and Cancel,
  and the city's map. **Purchase buys at once, as in the game: there is no second question.** (Using such a
  controller used to open nothing and block every controller until you zoned.)
- A building item placed on the city map is locked in the inventory (a small padlock) until it is built or taken
  off the map, and the map tells the pointer's coordinates as a tip.
- The inventory, backpacks, the bank, corpses and chests have their window menu (right click beside the items):
  **List Mode** shows the items as a list with name, count and quality, sortable by its header; **Auto arrange**
  orders the grid by name, count or quality, and "Don't Auto Arrange" gives hand placing back with the items
  where they are.
- A corpse's or chest's items are shown sorted by name, as in the game.
- The wear window's menu (right click on an empty slot) has **Labels On Top**.
- Pictures inside text are drawn: the bullets before an NPC's answers, and the item icons of a mission's rewards in
  its description.
- Every window has the small menu button at the left of its title, as in the original: it shows the window's own
  menu (list mode and ordering for the inventory and containers, the labels for the wear and inspect windows) and
  Close Window.
- The inspect window has its own "Labels On Top".
- The battlestation's signup terminal has its window: your place in the queue, the side, Sign up and Leave queue.
  (Built from the original's code alone: it has not met a server yet.)
- The vehicles window (Shift+V): the vehicles your side has researched, with their descriptions, Order Vehicle and
  Leave vehicle. (Built from the original's code alone: ordering has not met a server yet.)
- More of the options act: "Zoom in and out of first person", the mouse wheel over the world (zoom or nothing),
  "Show my character in first person view", the fading of your own character when the camera is close to it, and
  the view distance and character distance sliders.
- Notum Wars: the map has its Build and War buttons, and using a tower, controller or shield disabler item opens
  the build menu with its checklist instead of doing nothing. The battlestation has its small map with the points
  and scores, the invitation to a battle and the end's message. The laser target and airstrike window is there
  too. (All built from the original's code alone: none of it has met a server yet.)
- Shops work by the original's clicks: **one** click (left or right) on a stock item puts it into the purchase
  and one click on a bought or sold item takes it out; Shift + click shows the item. Two clicks buy two. An
  inventory item is offered for sale by Ctrl + right click (or by dropping it on the window, as before).
- A shop's window no longer closes by itself when the character walks away from the shop (the original keeps it
  open; the server refuses what is tried from too far).
- Items are picked up the original's way only: **click to take an item up, click again to put it down**.
  Pressing on an item and dragging it no longer lifts it (the original ignores that gesture).
- With an item in hand, a right click on another item **uses** the one on the other, worn items and items in
  bags included; **Shift + right click is the tradeskill combine** (it was the plain right click). This is the
  original's.
- An item let go over the ground now brings the original's box: for nearly every item "this is not a fixture,
  delete it instead?" with Delete and Cancel (**Delete destroys the item**); furniture is asked whether to drop
  it. Let go over a character, an item is used on that character with the original's message.
- The skill window counts only what a worn item gives while worn: bonuses from an item's use or aura effects no longer
  show, and bonuses that depend on your profession, breed or a skill now do.
- Doors open when you touch them and shut as soon as you leave, as in the original, instead of within 4 m and for five
  seconds. Doors the game marks as locked now stay shut until the server unlocks them.
- Characters show their real bare skin: each breed, sex and Solitus race has its own instead of one tan for everybody.
- Creatures' eyes, lamps and other lights glow from their textures, and see-through parts of characters are see-through.
- The Action window lists only what your character has, in the original's order. The Sit/Stand, Walk/Run, Sneak, combat and
  Suspended Animation tiles change with what you are doing, on the shortcut bars as well.
- Each corpse, chest or other container opens in a window of its own, as in the original, instead of one shared window.
- The shortcut bars are the original's now: up to ten bars (set in the client's settings) of ten slots and ten pages each.
  1 to 0 press the primary bar's slots, Shift+1 to 0 pick its page and Alt+1 to 0 pick the primary bar. The smart hotbars
  are still there as a setting.
- Windows fade when the mouse leaves them, as in the original; the pin keeps a window solid (and the frame menu's
  "Autofade Window" does the same). Escape closes pinned windows too now.
- The windows that have a help page in the game (skills, perks, pets, research and others) have its "?" button.
- Chat tabs can be dragged as in the original: right-click a tab to pick it up, then left-click on another chat
  window's tabs to move it there, or anywhere else to give it a window of its own.
- The map is the original's playfield map window (the control center's Map menu): north up, following you, dragged to
  look round, with the characters near by side. The client's round corner map and overlay are a setting now.
- The round corner map is the default again; the original's square map window is in the control center's Map menu.
- A character the original client never played no longer starts with another character's window layout: its windows open at their own places.
- The wear window is a window of its own again: Ctrl+1 and the Wear icon open it, I opens only the inventory.
- The mission booth window's slider labels and buttons use the game's own texts.
- The control center's Team > Team, Vehicle and Windows > Chat Config entries open their windows.
- The organization's leave and promotion questions come up in the middle of the screen, as in the original.
- The planet map window first opens 300 by 400 at the top left of the screen, as in the original.
- The mail inbox remembers its column widths and sort order.
- The mail window no longer shows its own status line ("Sending ...", "Mail sent.", inbox count text); the "n/30" inbox size remains, as in the original.
- The Inspect window is titled "Inspect" as in the original, and right-clicking an item opens its menu (Look At, Create Reference) instead of its info page.
- The skills window no longer shows "Changes sent." or "Reset asked for."; refusals (disabled skill, cap, not enough IP) still show.
- Inventory, backpacks, bank, loot, missions, info, tradeskill kit, knowledge and actions windows now have tabs: right-click a tab to pick it up, left-click on another window's tabs to dock it there, or elsewhere to give it a window of its own, as in the original.
- Framed chat windows fade when the pointer leaves them like other windows (pin them to keep them solid); borderless chat windows fade as a whole to their "inactive" level unless being typed in.
- The mission journal remembers your active mission between sessions and puts its waypoint back on the map when the journal opens or after zoning.
- "Update Team Members" in a team mission's menu now works (sends the original's request to the server).
- With the AutoCloseWindows preference on, opening a window from the menus closes the other character windows, as in the original.
- The shop window's lists are the original's item lists: icons in a grid with their prices (or a sortable list with Name, Count, Price and Quality columns from the window's menu), the bought and sold items in one row each.
- The NPC give-trade bar is the original's: a "Trade" tab window docked to the right of the NPC chat, an item grid of the NPC's slots, the NPC's request in place of the answers; V gives no more credits than you have and leaves the bar up, X (or Give again) closes it.
- The options window's Key bindings tab is now the original's key editor: a list of actions and their keys with Reset All, Add, Change and Clear, and the "Bind Key" box.
- The rollup column down the right edge works as the original's: 192 wide, the original's page headers, a grip under each page to size it, double click to roll a page, right-click to pick a page up and put it elsewhere (or a window's tab onto the column to dock it), the fade level from the options.
- Windows have the original's inner border and solid dark-teal body under the title.
- The planet map shows the Shadowlands map in every Shadowlands playfield, dungeons included, as the original does.
- With land control shown on the map, a light grey circle marks where a tower would stand while the tower build menu holds an item.
- Right-clicking a mission booth offer opens its menu: Look at Mission and Upload to map.
- With the mouse wheel set to scroll the side bar, the wheel over the world scrolls the rollup column; the column keeps its scroll between sessions.
- The nano programs window lays its school buttons in rows as wide as the window and shows as many program columns as fit, as in the original.
- Windows are moved by their title strip only, as in the original; dragging a window's body no longer moves it.
- A tab strip too narrow for its tabs narrows the long tabs first, as in the original, instead of shrinking every tab alike.
- The pet window's options (show buttons, fixed pet buttons, remember pet names) are on the window frame's menu icon, as in the original.

### Items

- A worn item can be locked to its place: hold the right button on it and choose Lock Item. It then cannot be taken
  off, swapped or have another item put in its place by mistake, and shows a small lock. Unlock Item, or Unlock All
  Items in the wear window's menu, frees it. "Delete" is no longer offered for an item you are wearing.
- The bank's items can be placed by hand: its menu has "Don't Auto Arrange", and it starts that way. Each item stays
  in the cell you put it in.
- `/pet` takes pet names before the command (`/pet Rex guard`, `/pet all attack`) and the commands with an argument
  (`cycle a|w`, `social <name>`, `chat`, `script`), as in the original, and says when you have no pet.
- A mission's item (Arete's "Plant a Bug" recording device and the like) now comes into your inventory.
- Items placed by hand in the inventory and backpacks are remembered for each character on its own.
- An item let go on an empty spot of the wear window goes to its own place on that page.
- Item and nano pages show skill locks (with your own lock time), stat sets and lock reductions.
- Item pages show the effects on nearby friends and foes and the personal effects, and armour and implants show the skills they are used with.
- Starting a trade with a player too far away says the target is out of range, as the original does.
- Wear and use checks now judge requirements written "on self" instead of letting them through.
- Breed and sex requirements in item tips and pages read as names instead of numbers.
- A right click on a corpse's item no longer takes it, as in the original; click it instead.
- Item tips show what the original's show: the name in its rarity colour and the item's info (damage, modifiers, locations ...) under it.
- Destroying an item waits for the server; a bag with something in it is refused with the game's line.
- The tradeskill window names the result as it will be at the chosen quality.
- An item dragged into an open backpack lands in the cell it was let go on.
- Right-click wearing an item always uses its own place, swapping out what is there, as in the original.
- Corpse, chest and overflow windows no longer have a "Take all" button, as in the original; take items by clicking them (or turn on the auto-loot option for corpses).
- Item requirements "on target" are judged against the selected target: with nothing selected such an item is refused, as in the original.
- More item and nano requirements are judged by the client: wielding a given item, having or running a nano, a perk lock, free backpack space.
- Requirement lines in item and nano descriptions read as in the original for items, nanos, perks, pets, teams and places.
- Items placed by hand in the inventory, bank and bags keep their column and row when the window is resized, as in the original.
- The wear window shows the "can't drop" pointer over places an item in hand cannot go, and a refused item stays in hand instead of going back to the inventory.
- Item and nano pages list more of their effects: casts (with a link to the nano), procs, damage and healing, nano drain, faction changes, perk locks, anchors and more.
- Walking away from the bank or from a corpse you are looting now closes its window, as in the original.
- Item pages show the shop's price (from a shop), insurance cost, a building's upkeep and size, a tower's type, fixtures, and an NF crystal's formula.
- A combine's "you need at least ..." lines from the server show in the tradeskill window's build text, not in the chat, as in the original.

### The launcher

- The character you pick in the list is alive: it breathes, and now and then waves, bows, scratches its head, as in
  the original.
- Character creation: the far suns, the stars and the intro's shuttle move, and the character being made stands
  breathing and fidgeting instead of frozen. A short or tall character is shown at the original's size, and the
  heads offered are the original's list (more of them with Shadowlands, a few odd ones gone).
- The dimension list marks a dimension newer or older than your game, and PLAY becomes PATCH, which starts the game's
  own patcher and closes the launcher, as the original's does.
- The game's licence is shown once, until you accept it.
- The Connection page's time-outs accept any number of seconds (5 at the least, as in the original), and the time-out for entering the game now follows the page too.

### Fights

- While your character lies dead the game takes no input, as the original: no keys, no clicks, no typing, until the
  character is back.
- Brought back by another player's resurrection (from level 15), your character is in resurrection shock: skills
  and abilities are lowered, by half at first, and recover over about six minutes.
- The special attacks shown are confirmed to be built the way the original builds them (the server's three plus
  what each weapon in a hand gives); two small corner cases of it were made the original's.
- A special attack out of reach says so at once instead of going to the server: Brawl reaches about 5 m and Dimach about 12 m
  between the two characters, as the original's client checks.
- The attack key refuses while swimming or flying with the original's lines, and a refusal is followed by "Unable to attack target" as in the original.
- A hit followed late by the target's health no longer shows a second "unknown damage" line for the same damage.
- Attack swings vary at random as in the original instead of in a fixed order.
- The attack key refuses team and raid members, and refuses while flying, with the original's lines; a refused attack also says "Unable to attack target" as the original does.
- The friendly targeting keys pick team and raid mates of another side and one's own pets; the hostile keys skip them.
- A special attack at a target behind a wall or out of view says "no line of sight" at once and is not sent, as the original's client checks.
- A refused nano program says why and then "unable to execute on this target", as the original does.
- Creatures' life bars are coloured by their level again, as the original colours them: the level is taken from each creature's announcement, and a monster's info packet (whose level byte is always 1) no longer greys the bar.
- Districts' fight modes are read: coming into a district of another suppression level tells its line, an attack at someone in a district of more suppression says so, and where the gas allows fights between sides a friendly nano goes only to one's own side or team.
- A nano weaker than one of its line already running on the target is refused with the game's "better program running" line.
- Nano programs are checked before they are sent as the original checks them: sitting, crawling, a vehicle, a target that is no character, a creature that is not your pet for a friendly nano, a target out of range or out of sight each have the game's line.
- While the character is feared, its special attacks, nano programs and attacks are held back as the original holds them back (a fight it is in cannot be stopped either), and the game's "fear activated" line shows when the fear begins.
- At one's own death the world turns wholly white at once when the death has played out, and is clear again the moment one lives, as in the original (no slow fade).
- Damage and healing numbers no longer float over characters; the fight is told in the chat's combat lines, as in the original.
- A special attack at an item is sent as at that item (it was sent as at a character), and an item that cannot be attacked says so, as in the original.
- The attack key now refuses as the original does: characters that cannot be attacked, surrendering NPCs, dead targets, and items that are not attackable or whose requirements are not met.
- Tab targeting now counts team mates' pets as friendly and skips characters that are still zoning in.

### Targeting and clicks

- **The mouse now works in the world as in the original.** Characters are clicked by the box of their posed body and
  terminals, doors and booths by their actual mesh; walls and the ground block the click. Your own character is on
  the click line by its distance, so a click through it takes it first and the next click what stands behind.
- **Right click no longer changes your target.** Double click uses the thing clicked; Shift + click shows its info
  page; Ctrl + click on a character switches your attack to it. Shift + right drag turns the character as a plain
  right drag does (only Ctrl keeps it to the camera).

### Login

- Play on an inactive character asks to activate it first, or says no slot is free.
- A character just created goes straight into the game, without the character list being fetched again first.
- Play shows the progress window until the character is logged in, then the loading screen, as in the original; if it takes longer than the game's dimension time-out you are back at the login.
- Deleting a character needs its name typed exactly as it is written, capitals included, as in the original.
- The loading screen's picture is shown in its own colours, as in the original (it was tinted blue).
- Character creation leaves out spaces and signs typed in a name and fixes its capitals, as the original does, instead of refusing it.
- A character the server refuses to enter now brings you back to the login with the game's error page, as in the original, instead of the launcher just closing.
- A login error's page stays until you close it, and is there again when you go back from the character list, as in the original.
- A character creation you leave keeps its choices for the next time, even after the launcher was closed, until a character is made.
- A new account with no characters now opens the character screen (with New Character) instead of being sent back to the login form.
- A character still in the world after a disconnection shows the limbo window with a countdown and Login, as the original, instead of an error.
- Character creation: the opening lines fade in and out slowly as in the original, the two lines about docking and continuing the DNA show on the way down, and after making a character the "boarding shuttle" line and the fade to black follow the original's six seconds.

### Graphics

- Creatures that fight with natural weapons (robots, automatons) swing their own attack animation, as the original does.
- A few playfields without water of their own (the Uturn and Foundry playfields among them) no longer show a flat sheet of water over their low ground.
- Far campfires, chimneys and lamps keep their fire, smoke and halo out to the view distance instead of only within 150 m.
- Effect meshes and trails attached to a body part (an arm, a leg, the spine) now show there.
- Some placed objects stored with a slant (ramps and tilted pieces of the second statel layout) now lean as in the original instead of standing level.
- Effects that the game shows only on certain playfields now appear there.
- Interiors (shops, dungeons) are seen against black, as in the original, not a very dark blue.
- Creatures without a standing or running animation keep playing their last movement, as in the original, instead of borrowing the walk.
- Far scenery no longer fades into a haze in areas without fog; it stays clear to the view distance, as in the original.
- Trees and grass no longer sway in a wind of the client's own or bend away as you walk through them; plants whose meshes have their own animation now play it, as in the original.
- Nano hit effects no longer ease in and out by the client's own fade; their particles fade as the effect itself says.
- Other players are drawn thin, medium or fat as they were made, and robed when they wear a robe; a hoverboard rider does a trick when jumping.
- The Whom-Pah pillars' blue beams and the Shadowlands' veins are drawn, as are the engine trails behind the effect scripts' ships.
- The asteroid that has its own way of being drawn (no fog) is drawn that way.
- Four dungeon layouts (playfields 1186, 1187, 4221, 9070) no longer show stray or missing props: their statel zones are read the way the original reads them.
- Cast sparkles now stream from the caster's moving hands, and hit and buff effects sit on the body part they are made at.
- Effects made by some spell lists (such as the Shadowland Anvian's smoke and sparks) now take the spell's own colours.
- In a heavy thunderstorm at most two lightning flashes, ten bolts and twenty rocks of each kind show at once, as in the original.
- The world is drawn out to the view distance and no further, as in the original (the far plane is the view distance setting).
- Tall halls and low rooms now count as "inside" up to their real height, so which rooms are shown (and the room you count as in) is right when you jump, fly or stand on high floors.
- The night sky over Rubi-Ka's outdoor playfields has its small dot stars again (with the first expansion).
- The sun's rays shimmer as in the original: each ray brightens and fades slowly on its own wave.

### Interface

- Locked actions, nanos and items show their time left over the icon in the Actions, nano and inventory windows too, as on the shortcut bars.
- The Pick-Up and Crawl action tiles work: Pick-Up asks for the selected item (or says the inventory is full), and Crawl starts and stops crawling, its tile showing the other half meanwhile.
- Shift+Enter also opens the chat input and the numeric pad's / also starts a chat command, as in the original (new settings files; an existing mao.ini keeps its keys).
- Bold and italic interface texts (the BOLD, HUGE, CC17 and ITALIC fonts of the skins) are drawn bold and italic, as in the original.
- A character's info page names the profession title and the defender rank instead of showing their numbers.
- Links in info pages, NPC dialogue and tips open as the mouse button goes down, as in the original.
- Dark skins (AOU Translucent) draw buttons, check boxes and tabs in the skin's own Default colour, as the original does.
- In-game web pages are told the system's language and country, as the original tells them.
- Stat names in tooltips and item requirements are the game's own (no more "Stat 123" for stats the game names).
- The control center's experience bar shows shadowknowledge from level 200 and stays full past the next level's figure, as in the original.
- Health and nano bars show the computed maximum even when the current value is above it (the bar stays full), as the original's bars do.
- The Stats window's duel, solo and team score bars fill toward the next PvP rank's score.
- The original-style shortcut bars start where the original client had them for the character, when it has a layout for it.
- The camera's rotate and zoom keys go at the original's speeds and follow the mouse turn and zoom speed settings.
- Talking to an NPC asks it once, as the original does; the client no longer re-asks a silent NPC after two seconds.
- Choosing a camera mode no longer prints a "Camera: ..." line.
- The message box at the bottom left is gone: messages appear in the chat window as feedback lines, as in the original, and the client's own notices (screenshot saved, Whom-Pah destinations, walking/following, nano cancelled, zoning) are no longer shown.
- The CC17 and TT_MIN12 fonts grow with the window's height as in the original (for example the control center's large numbers at 1080 lines).
- The character info page (/inspect, own info) shows the side experience bonus, your tokens, veteran and victory points, ICC commendations, Freelancers Inc. tokens, specializations, and the duel, solo and team ranks.
- Text in info pages and other read-only text views can be selected by dragging the mouse (copying it waits for the right-click menu).
- Zoning no longer shows the loading picture: the screen holds its last picture until the new area is drawn, and "Changing area" is said in the chat, as in the original.
- Window art from the skin is drawn crisp (unfiltered), as in the original, instead of smoothed when scaled.
- Reload and perk tiles show their own pictures, as in the original.
- Selected text in the interface's text views is on the original's light grey.
- Links in NPC chat and info pages answer clicks over the whole height of their line, beside the line's start, and past the end of a line that wraps into the same link, as in the original.
- Scroll bars in the game's own views (info, inventory lists, chat and the like) show the skin's pictures in their own colours, no longer tinted with the theme's colour.
- The logout bar and the attack/nano/item timer bars use the skin's timer bar pictures, with their label on the bar, as in the original.
- Popup menus too long for the screen show a scroll bar, as in the original.
- A selected row in the game's lists (friends, mission, list-mode programs and the like) is filled with the original's solid light blue, no longer a pale tint.
- /viewdist takes the original's percentage (/viewdist 60 = 600 m) and /chardist the original's value, with no limits of the client's own; the option window follows them.
- The original's window keys for the team (Ctrl+5), raid (Ctrl+Shift+R), looking-for-team (Shift+F), research (Shift+O) and knowledge (Ctrl+3) windows work and can be rebound, as can keys for the daily login and item shop.
- A key bound to two actions in the key editor does both, as in the original; OK with no key pressed adds an "Inactive" bind.

### Chat

- /ignore follows the original: /ignore alone ignores your target, /ignore list shows who is ignored, and the messages are the game's own.
- /tell with no name does nothing, as in the original (it no longer opens a window for the target).
- /inspect alone no longer describes the target; it takes a character's number, as in the original.
- Fight lines about your own pet go to the "Your pet hit by other" and "Your pet hit by nano" chat groups, as in the original.
- /help opens the game's command help in the info window, and /help <topic> (org, pet, team, raid, ...) the page for that topic.
- Using a target or a perk no longer adds a "Using ..." line, and the use key with nothing targeted no longer says so (the original says nothing).
- /fxscript with only a script's name no longer runs it (type `/fxscript <name> #`, as in the original), and no longer reports in chat what the script did.
- Sending items or credits to the market no longer adds a "Sent ... to the market." line.
- Inspecting a character no longer adds a level and health line to chat; the info page opens as before.
- /macro, /waypoint, /befriend, /viewdist, /chardist, /char&viewdist and /bug no longer add a confirmation line in chat.
- The NPC chat window no longer says how many items were given back, and its answers disappear once one is clicked, as in the original.
- /version asks the server for its version, as the original client does, instead of printing this client's version.
- The friends list flashes a character's row while their tells are unread, turns its folder's label red, and selects the row while their tell window is open; a press on the row opens or closes the tell window.
- The friends list's "Chat Windows" lists every chat window; right-click one for its menu (show, log, rename, delete, copy, new window).
- A channel's name in a chat line is a link: press it to talk in that channel, or Shift/Ctrl+press to start a /group line.
- An invitation to a private chat group asks which chat windows should show the group, and flashes the inviter's row in the friends list; with the invitation option at 2 the question waits until you press that row.
- A chat window that has no saved place first comes up where the original's does: the main one across the bottom of the screen, others and tell windows in the middle.
- With the original's chat font on, chat lines are as close together as in the original (9 pixels), and accented letters are spaced by the font's own widths.
- A friend logging on or off no longer writes a line in the chat; the friend list shows it, as in the original.
- A line typed while the chat server connection was down is sent once it is back, instead of being lost.
- Game texts with numbers are filled as the original fills them: widths, hex and decimals print right, and doubled spaces in a filled text are one space.
- A chat line from someone whose name the chat server has not sent yet shows just the text, as in the original, instead of a hex number.
- With "fade messages" on, chat lines fade away even while the window is under the mouse or being typed in, as in the original.
- A script's arguments in double quotes are one word (quotes kept), as in the original.
- The arrow keys recall the last 200 lines sent, and a line sent again moves to the newest place; a chat window shows its last 200 lines.
- The chat settings can disband your own private chat group (right button on its row), as in the original.
- Voice lines from ignored players no longer play.

### Movement

- Other characters' walk and run animations follow their walk/run mode instead of their measured speed.
- One's own character is no longer pulled back to a place the server's echo names; the server's own put-backs (teleports) still move it.
- Creatures near death run slower, as players do.
- A character without Shadowlands no longer gets a message box at the Jobe whompah booth; as in the original, nothing happens.
- The /sit command is gone (the original has none); use the X key to sit down and stand up.
- Flight now also ends where the original ends it: near certain Notum Wars tower sites, when the server's action or a state flag says so, and for a jetpack or a program as well.
- Creatures chasing a target now stop about 4 m from it, as in the original client, instead of 1.5 m.

### Nanos

- The NCU in use no longer counts hostile nanos or heals running on the character.
- The NCU window's list shows self-only nanos as such.
- A nano's cast effect lasts as long as the cast itself; instant nanos show no cast effect.
- Nano programs no longer draw the client's own coloured rings over their target; only the program's own effect shows, as in the original.
- The "Nano programs available." chat line after a long recharge is gone (the original has no such line).
- The nano programs window keeps programs where you put them: drag a program onto another cell, and "Don't Auto Arrange" works; each school keeps its own order.
- The NCU window's menu has the original's Auto Arrange choices (sort the icons by any column, ascending or not), kept between sessions.
- A program that changes your character's build or profession now does so (it was ignored).
- Nanos that the game marks as instant (such as the Lend Nano line) no longer show a cast bar or casting pose.
- A program that needs an attackable target now says so when it lands on something you may not attack, as the original does.

### Sound

- The music's random choices are no longer the same every time the game starts.
- Indoors, the district music follows the room you are in.

## 0.1.6 (2026-11-18)

### The launcher

- The launcher no longer closes a second after opening ("Invalid surface") on machines that draw with Direct3D 12,
  and the login no longer closes there at a refused password.
- The graphics device chosen in the launcher's settings is now used by the game itself, not only by the launcher
  and the login.

### Items

- A right click on an item one cannot wear or wield no longer takes off what is worn in its place. The item is
  judged first, as the original judges it, and the game's own line says what is missing ("Your Computer Literacy
  is required to be at least 76!"). A swap is also judged without what the item coming off adds.
- Requirements are judged on the values the skill window shows (with what worn items, perks, nanos and the
  attributes add), not on the trained values alone.
- An NCU unit is refused when the belt has no deck place for it, and a belt is not taken off or changed while
  units are in it, each with the game's line; both used to be tried and refused by the server.
- A worn item's penalties at a quality between its two templates are rounded as the game rounds them (off by one
  at times).
- An item whose quality lies between two templates shows its own values on its page (deck places, ranges, price),
  and at the top quality it carries the higher template's name and icon, as in the game.
- Stacks can be joined and split inside a backpack: drop a stack on a like one to join them, Ctrl+click a stack
  to split some off into an empty cell.
- An item's timer bar starts when the server allows the use, not at the click.
- Bag, bank, corpse, chest and overflow windows have the item menu: hold the right button on an item for Look at
  Item, Create Reference and Delete Item; on a corpse, in a team, also who may loot it.
- A tradeskill piece used up inside a backpack now leaves the backpack's window.

### Shops

- A shopkeeper who talks can be bought from: the Shop button of the NPC's window opens the shop, as the original's
  does. It was switched off, and Arete Landing's shopkeepers could not be bought from at all.

### Fights

- In a fight a click on one's own character selects it (to use a stim on oneself); the creature fought was always
  taken instead.
- What is locked is shown grey for as long: items in the inventory and on the hotbars while the skill their use
  locks is locked (a stim while First Aid is), special attacks, and the nano programs while one is cast or
  recharges; "Nano programs available." is said when they are free again, as the game says it of a skill.
- Back from a death the character is itself again. It used to come back with no health shown, could not be healed
  and could not log off until the next login.
- Every creature killed turns into its remains: one that died while running at the character kept its own name,
  could not be looted and lay there for good, as did one that left no corpse.
- A creature sent running by the server runs at its own speed, with its run; it used to follow at a walk, metres
  behind where the server had it, and fought from there.
- Creatures that hold no weapon (most of them) swing when they attack, and stand in their fight stance for as long
  as they fight; they used to stand still while they hit.
- Perk actions show their lock: a used perk fades until it can be used again, and "... can be used again" is said
  when it can. (The lock's message was read wrongly, so no perk ever looked locked.)
- A click on a locked special attack or perk in the Actions window says how long it still takes, as the keys and
  the hotbar do; it used to do nothing.
- Lock times follow the character's lock modifier (a stim's wait on a character with -20 % is shown as 32 s, not
  40 s).
- The Actions window's Use, Start/End Combat, Sit/Stand, Walk/Run and Suspended Animation tiles work (they do
  what their keys do); most of them only said their message was not known.
- Brawl and Dimach say "Special attack is unavailable" when only ranged weapons are held, as in the game, instead
  of being sent and refused.
- Nano programs show their real time in the NCU window (it showed a tenth), and your own programs no longer drop
  off the client's list, with their bonuses, after a tenth of their time.
- A program another player casts on you now appears in your NCU window.
- Other players' polymorphs, vehicles and auras end when the program ends instead of lingering for thirty seconds,
  and a target's NCU window shows the programs' real times.
- Your death by a nano program, a damage shield or a special attack now says what you died of (only a weapon's
  hit did).

### Windows

- The NCU, nano program and mission lists keep their column widths and the column they are sorted by between
  sessions.
- The factions window starts with the standings' titles, as the game's does, and remembers the choice between
  titles and numbers.
- The raid window's "Convert To Raid" and "Raid Locks" buttons work, and in a raid it shows all six teams. Outside
  a raid its teams are empty, as in the game.
- The pet window shows the programs running on each pet as a row of icons under its bar; click one for its page.
- "Remember Pet Names" in the pet window's menu: a pet you renamed gets that name again when you call one of its
  kind. `/pet rename <name>` now sends the name.
- Right-click menus are the original's: sub-menus open beside their entry, separators, the tick at the right, and
  typing a few letters jumps to an entry. The chat window's menu is one menu with its sub-menus, and a borderless
  chat window's transparency is set with two sliders.
- Escape closes the raid window, the team search and the city terminal (by their options), and your own backpacks'
  windows.

### Missions

- A terminal with no missions says so in the chat and empties the window's old offers.
- A level-up says the experience that made it, and a new title when one comes with it.
- For characters of level 200 to 220 a mission's page shows its pay in shadow knowledge when read in the
  Shadowlands.
- The mission terminal's window remembers where its sliders were left.
- Zoning while in a team no longer empties the perk list.

### Flight

- In the air the sit key, the walk/run key and the sit, pace, sneak and crawl tiles say "Action is not available."
  and do nothing, as in the game; `/camp` asks you to sit. A seated character gets up when it starts to fly.
- A flight item is refused where flying is not allowed (Arete Landing among them), with the game's line, instead
  of being tried and refused by the server.
- Steps are quiet while sneaking.

### World

- Doors make their sounds as they open and close.
- Other players are drawn at their own height (most are a tenth shorter or taller than the middle size) instead
  of all the same.
- Other players on a Yalmaha or another craft are drawn in it, flying, and polymorphed players as the creature
  they are, when they come into view or mount in view. Players who are sitting when they come into view are drawn
  sitting.

### Chat

- `/raid` now carries out the raid's commands (`create`, `locks`, `list`, `listlocal`, `move`, `lootaccess`) as in
  the game, and the server's lock list is shown in the chat. It no longer opens the raid window: that is
  `/open raid` or the control center's menu.

### Settings

- Keys rebound in the original client are taken over for that character (the keyboard keys of the actions this
  client has), unless the key was changed here too.
- Five default keys now match the game's: walk/run on Backspace (was Numpad /), sneak attack J, fast attack N,
  aimed shot O, bow special attack Period. The map overlay, which had O, is on Ctrl+P. Keys you had changed
  yourself are kept.
- Options that did nothing now act: fog "off" thins the fog to a tenth, "all effects" switches every effect option
  at once, both cloud options off hides the single clouds, and "wait for vertical sync" sets the client's VSync.
- The helmet, shoulder pad and social tab boxes each keep their own setting (ticking one overwrote the others).

## 0.1.5 (2026-11-17)

### The launcher

- No flash at its start: the window opens with its picture in it, and the news page comes in whole instead of as a
  white sheet first.
- When the launcher or the login cannot go on, a box says why and where the details are; they used to end with
  nothing on the screen. The launcher's own window keeps a crash log now, as the login and the game did.
- The launcher opens on a machine whose graphics device cannot be started as usual (at the last with the system's
  software device), so that another device can be chosen in its settings; a picture or the news page that fails
  leaves the plain window with its settings and PLAY.

## 0.1.4 (2026-11-17)

### Character creation

- Creating a character is now the original's four scenes aboard the station: breed, appearance, profession and name,
  with the camera's flights between them, the opening sequence (Escape skips it), the sounds and the question before
  leaving. It takes the place of the client's own plain window. Characters have been made with it on a live account.
- The Keeper and the Shade can be chosen only on an account that has Shadowlands.
- The character list says how many of the account's character slots are free, and offers Create only while one is.
- Not there yet: the figures and the ships do not move, the chosen figure has no glow, the expansions' extra heads
  are missing, and the choices are not kept between visits.

### A new character's first hours

- On a new character's first arrival the inventory was one place off from the server's until the next login, so
  wearing things and using the starter nano crystals failed. Fixed, and confirmed in play.
- A thing handed to an NPC leaves the inventory when the trade is over; it used to stay shown.
- Stacks (stims, rechargers) show their count from the start, and using one takes one off.
- A helmet that covers the head is drawn with the face of the head it stands in for: no more blue patch under the
  mining helmets.
- A shop that only the server puts into a playfield is drawn and named (Arete Landing's Junk Shop).
- A creature the server announces on the ground is on the ground: Arete Landing's wounded lie, seated NPCs sit.

### Other players

- A player's info page has the Inspect Equipment link, and `/inspect <character number>` asks the same; the window
  is named after the inspected character.

### Windows

- Mail: cash on delivery, the questions before sending and before taking, and Return To Sender.
- Shops that only sell open in the buying view.
- An item with several actions has every action's requirements read and shown: some 1,900 items (a jetpack among
  them) said nothing of what they ask.
- The organization's question boxes: leaving, disbanding, an invitation, a promotion and the two tax questions.
- The options window has the original's tabs and the skin's fixed keys.
- Equipment is locked by the original's own wear check.
- Every Whom-Pah booth is named from its sign and has no tag over it; Jobe's tells an account without Shadowlands
  that it needs it.
- A planet map can be made of one's own pictures (the `planetmapbuild` example, `tools/planetmap_fit.py`).

### Chat

- The commands `/cc`, `/cc info`, `/rp`, `/name`, `/gfx` and `/bank close`; `/name`, `/invite`, `/kick`, `/leave`
  and `/ignore` send what follows them the way the original cuts a command's line.
- The server's own lines are shown, and a friend taken off the list leaves it.

### Movement

- Turning sends the original's turn messages, by the keys and by the mouse. Every turn used to end, for the server,
  in a left turn begun, and the server walked its own copy of the character in a circle: one could be zoned by a
  Whom-Pah some metres away.
- One's own death is told to the server three seconds after the fall, as the original does; a dead character used
  to lie a minute.
- No take-off before the server has taken the flying item.
- The name over one's own character holds still at a run.
