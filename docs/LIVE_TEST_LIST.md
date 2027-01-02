# What still needs trying live

Written 2026-11-10. Everything here is built and passes its tests or previews, but has not been used against the live
server. Each item says what to do and what should happen. Tick one off by deleting it (and the "not tried live" note
in `CLIENT_UI.md` it came from).

Needs: **1** = one character is enough, **2** = a second character on line, **org** = a character in an organization,
**team** = two characters teamed.

## Tried live on 2026-11-10 (scripted, one character, nobody else involved)

Run with the test script's new interface steps (`MAO_CAMERA_SCRIPT` with `open@`, `rclick@x;y`, `click@x;y`,
`type@<line>`, `key@Enter`: see `CLIENT_UI.md`, "Scripted clicks"). Nothing was sent to other players and nothing
irreversible was done. The numbers are the items below.

**Passed**
- 1: the chat window's menu, in the original's order.
- 4, 6 (in part), 8: `/ch` and `/g` with an unknown group, `/ch system` (read-only) and `/t` outside a team answer
  with the game's own texts; `/ch vic` sets the output group without a word.
- 10: New Window opens a second chat window with its own input bar; "Move into the window of Default Window" makes
  it a third tab.
- 13: Show timestamps.
- 18 (opens only): the chat configuration window with the windows' list and the channel tree.
- 22 (menu only): a friend's menu (Befriend, Invite, Delete, Ignore).
- 29: the stats window's menu; Experience turns its bar on.
- 34: the NCU window's "List Mode" (as a page of the right-edge column).
- 36: `/setoption ShowNanoTargetNCU on` and `/selectself` show "Nano Target NCU" with one's own nanos.
- 40 (in part): the nano window's menu and its Auto Arrange list; a school's button shows its programs.
- 42 (icons only): the perk window's status icons and idle timer.
- 43: three bags of the inventory used one after another each open their own window, titled with the bag's name,
  all three open together. (Two used in the same instant open only one: the server is busy with the first.)
- 44: an inventory item dragged onto a bag's window goes in (it leaves the inventory when the server confirms), and
  a right click on an item in the bag brings it back to the inventory's first free place. A bag shows its items in
  the order of the server's places, so an item put in is not always in the last cell. The two items moved for the
  test were put back where they were.

**Passed with two clients at once** (Humility on the paid account, Brasscasings on the free one; the runner starts
the second with the `.env`'s free login)
- 9: `/tell` both ways; each side's line and the other's "tells you" line are in the chat log.
- 25: a tell from a character not on the list puts it under Recent Messages in the friends window, with its light.
- 19, 20 (in part): the owner's invitation brings the "Private Group Invitation" box and the chat line; Yes joins
  ("You joined private group", and the owner is told who joined); lines typed with `/g <owner's name>` on either
  side arrive on both as `[owner] who: text`. Not tried: No, leaving, the group's end.
- 18: with the fix below, every announced channel is ticked for the main tab in the chat configuration, and a
  channel of the saved list that was not announced this session is red.
**`/duel` between two clients** (Ballbearing, a level 22 engineer on the paid account, and Brasscasings, a level 25
soldier with a gun on the free one, side by side in playfield 540; nobody else involved)
- `/duel` with the other targeted: the challenger gets the "Duel Challenge" box with Cancel, the challenged one the
  box with Accept and Reject and the same text as a chat line.
- Accept, pressed in the box or typed (`/duel accept`): the server counts "Duel starts in 5 seconds." down to
  "Fight!" on both sides, and the challenger is told the duel was accepted.
- The fight: each side's attack runs on its own weapon's timer; hits, misses and a weapon's own nano strike are
  told once each on both sides, the target's frame and the health bars follow. A duel does not kill: the last hit
  is cut so that the loser stays at 1 health, and the server ends it (won on one side, lost on the other).
- `/duel stop` by one side ends it at once: the one who stopped has lost, the other has won.
- `/duel draw`: "proposed, waiting" on the one side, "your opponent proposes" on the other; the other's
  `/duel draw` ends it as a draw on both.
- Reject pressed in the box: the challenger's box goes and it is told the refusal.
- Cancel pressed in the challenger's box: the challenged one's box goes, with the text for a challenge taken back.
- Not tried: the `AutoRejectDuel` option (nobody has it on), a duel between characters far apart, a challenge to
  someone already duelling, `/petduel`.
Found and fixed on the way: every weapon hit between players was told twice (see `CLIENT_UI.md`, "Duel").
Left as it is: Brasscasings walked about 215 m to stand next to Ballbearing; both are at full health again.

**Special attacks, in a duel between the same two** (2026-11-10)
- The Action window lists what the weapons in the hands give: Burst and Reload for Brasscasings' Neutrino Flash;
  Burst, Fling Shot and Reload for Ballbearing's two pistols; Full Auto for neither (it was shown to everyone).
- Burst by either, Fling Shot by Ballbearing: the hit is told on both sides with the skill for the damage type, the
  special opens the fight (the plain attacks follow by themselves), and a second Burst inside its recharge gets
  the server's "wait" text.
- Reload: the reloading line, then the one for its end a second later.
- Not tried: Full Auto, Aimed Shot, Sneak Attack, Fast Attack, the bow's attack (no weapon for them), a special
  that misses, a weapon swapped while the window is open, Brawl and Dimach.

**`/petduel` between the same two** (2026-11-10)
- `/petduel` with the other targeted: the server answers that a duel pet is needed, with or without the engineer's
  automaton out. `/petduel accept` and `/petduel reject` with nothing asked: the server answers that nobody asked.
  `/petduel stop` with no pet duel on: no answer.
- Not reachable: a pet duel itself (neither character has a duel pet, and the game's files name no such thing), so
  the challenge's line on the other side, the accepting and the results are untried.
- For the test Ballbearing ran his smallest automaton program, used the shell it made and sent the automaton away
  again with `/pet terminate`: the pet's lines came on both sides, and the inventory is as it was.

**More with the same two, and alone** (2026-11-10, third round; the second character only standing by, started
first so that the first one's window is the one in the screenshots)
- 33: `/inspect` with the other player targeted opens the info window with his page (breed, gender, title level,
  profession, level, the invader and duel figures, alignment, the "Inspect Equipment" link) and the one-line
  answer in the chat. The profession title's name is still missing (only its level is shown, as noted in
  `charinfo.rs`).
- 38: "Nano Target NCU" with the other player targeted and Hostile Only off lists his running nanos at once.
- 23, 22: `/befriend <name>` puts him under Online Friends with the two chat lines; right-click → Delete brings
  the warning box at the pointer, Yes removes him, and he is still gone after a relog. 25: the Recent Messages
  names are still there after a relog.
- A nano run with nothing targeted (older note): **found and fixed**, see below; after the fix it lands on the
  caster, the NCU window gets its icon and the strip's figure goes up.
- `/follow` (older note): the follower walks after a player who walks away, and stops 3.5 m from him when he stands.
- 45: a bag's Rename box. **Found and fixed**: the box did not take the keys (the original's gives its field the
  focus when it comes up); now the name can be typed and Enter keeps it, and the window's title changes.
- 12 (in part): a second chat window's bar and the first's each keep their own text. Nothing was sent from the
  second (its output group may be the vicinity).
**Found and fixed in this round**
- A buff run with nothing targeted landed on another player. The test client is stopped without logging out, so
  the character stands in the world for a while with the target it had; the next session takes that character
  over, shows no target, and the server still has one. The client now tells the server on entering that nothing is
  selected (and again when a target is lost).
- The rename boxes (a bag's, a chat window's) take the keyboard when they come up.
What was still not reached after this round is in the fourth round's list above.

**Team between the same two** (2026-11-10)
- The team window's Recruit: with nobody selected and with oneself selected the game's two texts; with the other
  selected the request goes and is told, and the other gets the invitation.
- 8: after the other's Yes both are listed with bars and the team's level; `/t <text>` from each arrives on both as
  the team's channel; after Leave, `/t` answers with the game's text for not being in a team.
- Found and fixed: one's own health and nano bars in the team window were empty.
- A member's right-click menu: three entries for the leader on the other member, the info alone for a member.
  "Make leader" hands the leadership over (the other's name in the leader's colour, one's own Recruit gone); Kick
  puts the other out, which ends a team of two.
- Not tried: the invitation's No, a third member, the menu's info entry and a left click on a member, and what the
  one put out is told.

**The rest of the list** (2026-11-10, fourth round)
- 14: Visual → Disable text input takes the bar away and brings it back; Autohide inputbar hides it while the
  pointer is elsewhere and a click in the window shows it with the keys in it.
- 16: Visual → Timeout messages: ten seconds with the pointer elsewhere and the lines are gone; with the pointer
  on the window they are back.
- 15 (in part): Mode is grey for a window of two tabs, as it should be.
- 18: Chat Configuration: New Window adds a window and its row; Rename Window's box takes the keys and the row
  takes the name; Clone Window adds a copy and Remove Window takes it away; "Hide channels subscribed to other
  windows" shortens the tree.
- 39: the nano window's schools show their programs (sixteen over Medical, Prot, Psi and Space for this
  character); a program's menu is Look at and Hide; Hide takes it out of its school, Show Hidden Items lists it, and
  there its menu's second entry puts it back.
- 40 (in part): the window's menu (List Mode, Show Hidden Items, Auto arrange); List Mode shows the list's header.
  Not tried: the list with programs in it, sorting by a label, Auto arrange.
- 19: the private group's invitation answered No: the box goes and the original's packet is sent (GUI.dll
  FUN_100a74cb sends the same one, 0x35); the server tells the inviter nothing. Answered Yes: joined, as before.
- 20: lines in the group; leaving it from the Chat Configuration's tree (right click on the group under Private
  Channels) tells both sides. **Found and fixed**: the group stayed in the tree as if it were still there (the tree
  was only built again when a window changed): now also when the channels do.
- Team: the invitation's No is told to nobody; a click on a member's row makes it the target; the menu's info
  entry opens the member's page.
- Still not reached: 17 (always on top, always behind), 15 for a window alone in its frame (borderless and its
  transparency), 24 and 26 (ignore, mail from a friend's menu), 41 (a program's Look at page), 46 and 47 (a bag
  window's kept place, a corpse or the bank beside it), and the private group's end when its owner leaves.

**A new player's first steps** (2026-11-10: a fresh character, Maotesttwo, a Solitus soldier made on the free
account with `net <game> create`, in Arete Landing; scripted, other new players about and left alone)
- Made and entered: the starter items come into the inventory over the first sessions (a bag came a session later,
  moving the others' places).
- Wearing: the rifle goes into the right hand and the server confirms it; a nano crystal dragged there is refused.
  **Found and fixed**: the refused item stayed shown in the hand until the next login (the client showed every
  move at once and never took one back).
- Nano crystals used from the inventory: both are learnt and gone from the inventory.
- Skills: "Suggested IP distribution" hands the points out and lists the changed skills; Save Changes sends them
  (1500 points down to 347, health 34 to 52, the same after a relog). The first IP spent live.
- A fight: the nearest cleaning robot targeted, shot dead, "You received 145 xp", the remains opened and both
  items taken; the experience bar and the credits follow.
- Zoning: into the cargo shuttle's room and back out through its door, each a new connection, the room's map and
  its two NPCs there. **Found and fixed**: a target followed before the zoning was still followed after it.
- Talking to an NPC: the window with the NPC's lines and the answers. **Found and fixed**: an answer clicked on a
  space between two of its words did nothing (the words were clickable, the gaps not). One NPC answers that the
  character is too low in level, as it did the original's player in the capture.
- The four things found and left at first, looked at again the same day:
  - An NPC whose chat was open when the client was stopped answers no new opening until it is told the old one is
    closed. **Fixed** (this client's own way round it): an NPC silent for two seconds is told so and asked once
    more. Seen live: the window opens two seconds late and fills.
  - An item could be dragged to a place it cannot be worn in. **Fixed**: the original's own check before anything is
    sent (`N3Msg_IsItemPossibleToWear`: the item's class, its placement mask, its "wear" flag, its requirements).
    Seen live: glasses dragged to the right hand stay where they are.
  - The character was taken into the shuttle's room while fighting about 8 m from its door. Checked: the client
    asked for no zoning there (its log has no teleport try), so the server did it by itself; walking right up to
    the Shuttle Door also goes in. Nothing to fix; why the server did it during the fight is not known.
  - The camera stood outside the shuttle's room once, looking at its walls (279 of the room's 296 parts drawn, 97
    in a normal view). **Not reproduced** in two tries of the same walk, with and without the NPC's window: left
    open.
- **Found and fixed** (the user saw it in a screenshot): the blue ring at the shuttle's door stood on its edge and
  did not move; it lies on the ground now and its band runs outwards, and since the blended materials it fades
  as the original's does (compared with the original's capture screenshots).
- **Found and fixed** (the user saw it): the cargo crates' doors swung open and shut by themselves; a thing's model
  plays only as its `AnimPlay` stat says now, and the crates stand shut.
- **Found and fixed**: the things announced while entering the first playfield of a run had no name and no model and
  could not be used (the cargo box of the first quest among them).
- The first quest's second step: the cargo box selected and used from 3 m, the mission's line changes to the return
  to its giver.
- The return: the quest's giver followed and used, the reward told (experience, 1040 credits, the credits shown go
  from 5 to 1,045) and his window with the next question. **Found and fixed**: the reward's line showed the text's
  markup for "credit or credits" (the texts' choices were not known to the client).
- The second quest (its giver is under attack and answers only between the attacks): his talk, the fire
  suppressant from him, **the item dragged from the inventory onto a gas fire** (the fire is put out and the quest
  moves on), the return, and **the item handed back through the NPC's trade slot** (dragged in, Accept): the reward,
  1080 credits and an item. **Found and fixed**: the fire went on burning after the server took it away; the
  busy NPC said its line twice.
- A level gained (twice: by a reward and by a kill). **Found and fixed**: the experience bar was empty after it
  until the next login (the level's own message was not read). Health and nano grow with the level as told.
- Nine robots shot on the upper deck, 260 experience each at level 2.
- The way down to the ground (twenty waypoints taken from the original's capture, `/waypoint` each: ramps and
  decks, no place where the character was caught) and the third quest's giver; his talk and the quest.
  **Found and fixed**: a `/waypoint` while following somebody went nowhere.
- A shop: **found and fixed**: the machine answered "too far away" from 4 m (the client used another machine's
  id). Now its window opens with the list and the prices; a row double clicked and Accept buys it (100 arrows, 105
  credits).
- Not a fault after all: a corner where the character seemed caught (the test's own route cut through stacked
  crates the original's player walked round; `net <game> caught <playfield> <x> <y> <z>` shows whether a place can
  be left).
- The third quest's robots (2026-11-11): six of the seven junkyard robots shot, each telling how many are left;
  their remains opened and what was in them taken. A fight from 3 m where the server let no shot through for 80
  seconds (something between the two, it seems: one step nearer and it shot).
- **Dying** (three times with the client running): the killing hit, the death, a minute lying dead, then the
  server's move to the arrival pad with part of the health. **Found and fixed**: nothing was told and the client
  went on sending attacks while dead (and the server took them); now the game's line for the death is told, the
  health is nothing, and the attack and use keys do nothing until the character is alive again.
- The third quest's last robot and its item (the mission's line is the delivery now). Not done: the delivery.
- **Found and fixed** (the user said what it was and sent the original's picture): the junkyard's boss robot was
  drawn as a blue box. A creature's size comes in its update and sizes of 256 percent and more lost the creature
  its model; creatures are also drawn at their sizes now (they were all at their templates' own).
- Level 4 reached by kills (the level's own message not yet seen with the fix in).
- **Found and fixed** (the user saw them): the rifle was not in the character's hands; the health, nano and
  experience bars were drawn off their frames (they are the original's upright bars in the wings now).
- [ ] The mouse on items (2026-11-12; by script: take up, put down, Escape, use, use on, a bag's three right
  clicks; later the same night also Shift+click in the inventory and in a bag, an item put into a bag and taken
  out of it by clicks, an item set on a hotbar slot by a click). Left to do by hand: a worn bag, a shop's list,
  the bank, a corpse, Shift+T. The whole list as it was: the pictures stand on their slots with no square behind them; a click takes an item up and a
  second click wears it (a wear cell), sets it on a hotbar slot, puts it into an open bag, sells it (a shop's
  list), uses it on something in the world; a right click on another item with one in hand combines the two (try
  both orders); Shift+click shows the info (inventory, wear window, a bag); a worn bag opens and closes by right
  clicks; in a bag a click takes an item up and a click on the inventory takes it out; in a corpse a click takes
  the item; Shift+T opens and closes the tradeskill window.
- [ ] Flight as the original has it (2026-11-13; `docs/FLIGHT_ORIGINAL.md`): a Ganimedes jetpack worn: the hover
  pose standing and moving, a half-metre rise, the right button's up and down pitching the flight and forward
  climbing along it, the flight's own speed; a Yalmaha worn: the craft in the character's place at a fifth of
  its size; a hoverboard no longer flies (its program has no fly spell), a hoverbike does. Tried by a forced
  flight on the test character only (it climbed at a set pitch); the pose seen in offline pictures.
- [ ] Placing by hand and stacks (2026-11-13; by script: a move to an empty cell, a swap, a split and a join):
  by hand: items stay where they are put after a relog; the same in a bag's window; Ctrl+click on a stack, the
  count box, and the split stack on an empty cell; a stack onto a like stack joins them.
- [ ] The special attacks (2026-11-15): Brawl, Burst, Aimed Shot, Sneak Attack and the rest go off at the target
  fought; pressed again while recharging the game says the skill is locked with the time left; the icon counts
  down on the hotbar and in the Actions window; "ready again" is said when it is; a key or slot for a special the
  weapon does not give says it is not available. Search says it is searching.
- [ ] Inside a city's buildings (2026-11-15): through a building's door the rooms are there (the silo, the
  headquarters), with their doors, and the way out leads back to the city. The log's "an owned building's inside ..."
  line is wanted for a test.
- [ ] The city's controller (2026-11-15): a click anywhere on it selects it ("City Controller" in the target bar); a
  double click uses it and its window opens: the upkeep tab shows the owner, the next bill's date, the upkeep and the
  charge; "Dump city advantages" lists them in the chat; the close cross closes it (a moment later: the server's
  answer does). The cloak's button shows the device's state. **Pressing it switches the cloak at once.** The log's
  "city: signal ..." lines are wanted for tests.
- [ ] Clicking past what stands in front (2026-11-15): at the shuttle in Tir County (1814, 2644), click the ring
  under the shuttle's door with an NPC before it: the first click takes the NPC, a second one in the same place (after
  half a second) the ring; a right click then uses the ring and the shuttle takes the character to ICC. A double click
  on a lone booth or NPC still uses it.
- [ ] Missions at ICC's neutral terminal (2026-11-15; at Old Athen's clan terminal the user's log of 16:33 has three requests with the fixed sliders, each answered): use the right one of the two (the individual's), Request
  Missions: offers come. The log has "missions: asked (0xdac1, ...) for kind 1 with [6, 0, 0, 0, 0, 0, 0]" (the
  sliders untouched) and the server's answer. (Tried by the user the same day with the first byte put right: no
  answer at ICC nor at Old Athen; the sliders' bytes were out of the server's range. Fixed after, not tried.) Then
  with sliders moved to both ends: offers come still, and the easy end gives lower missions than the hard end.
- [ ] A clicked offer on the planet map (2026-11-15): at a terminal with offers, click one: the chat says the
  waypoint is uploaded, the planet map (P) has a white dot at the mission's place (its Mission button centres on it),
  and in the mission's own playfield the compass has the yellow mark. Another offer moves the dot. Closing the window
  without accepting takes the dot away. Accept one: the window closes (and has no offers when a terminal is used
  again); when the mission is in the journal its place is uploaded by itself (the lines come again) and stays.
- [ ] The missions stack (2026-11-15): with one mission in the journal (Ctrl+4), accept a second at a terminal: both
  are listed, the chat says a new mission was got, and the new one's place is uploaded. Zone: both are still listed.
  Delete one: the other stays.
- [ ] A shop that only sells (2026-11-16): at a vendor paid in points (the veterans' vendor, an Ofab vendor, a
  Phasefront vendor, the ICC reward terminal: `shopkinds` lists them) the window has no "Sold items" list and an
  inventory item dropped on it stays where it was; buying works as elsewhere, **costs points, so only with the
  user's say-so**. A plain shop still has all three lists. Also to look at there: how the cost reads (it is a
  plain number; nothing says points).
- [ ] Mail with cash on delivery (2026-11-16; a paying account's test character writing to another test
  character): a number in C.O.D. asks before sending and the receiver sees it in the C.O.D. field; Take All asks
  before paying; Return To Sender sends the mail back and it leaves the list. A negative number in either money
  field is refused with the game's line. A mail with money sent along still shows it in Credits.
- [ ] The booths' names from their signs (2026-11-16): the Whom-Pah window's list at a station never visited
  (and the map's dots) names every booth's destination, the same as the sign over it; take one: it leads there,
  and the log has no "has a sign to ... and led to ..." line.
- [x] The equipment's lock (2026-11-16, the test character, scripted): `/setoption LockEquipment true`, then a
  helmet to the head: the game's line about locked equipment, nothing moved; `/setoption LockEquipment false`:
  the helmet went on. Not tried: taking something off, and a move between two backpack places with the lock on.
- [x] The mouse's turn messages (2026-11-16, the test character, the script's `face@` step): 10 as the
  steering starts to the right, 13 as it swings left, 14 as it is let go, nothing in between. The rest of the
  next item is still open.
- [ ] Steering with the mouse (2026-11-16): run with the right button held and swing the mouse left and right
  near a Whom-Pah cluster and along a wall: no rubber-banding, no zoning from beside a booth; another client
  sees the character turn smoothly. With the button held, the turn keys step sideways. The log's "sent move"
  lines show 10 and 13 as the mouse changes sides and 11 or 14 as the button is let go.
- [x] The chat server's commands (2026-11-16, the test character, scripted): `/cc addbuddy <name>` adds the
  friend and `/cc rembuddy <name>` takes it off, each with the server's line in chat and the friends list
  following (two unread packets found and read: 37 and 41); `/cc help` lists the commands; `/cc info <name>` gets
  no answer; `/rp`: the server sets stat 673 (543, then 31).
- [ ] Still open of those: the `Befriend` script file; the role-play mark as another character sees it;
  `/gfx disable <number>` of a running effect's template stops new ones of it, `enable` brings them back;
  `/bank close` shuts the bank's window. **`/name` is not to be tried on a character that is to keep its name.**
- [x] `/name` (2026-11-16, on the character the user named for it): `/name help`, `policy` and `status` are
  answered by the name service in tells; `/name nick <name>` was taken into its queue ("may take up to 24 hours
  ... changed while you are offline"). The first try sent one word and was refused: fixed (the whole of what
  follows the command goes). Not seen: the name changed afterwards, and `/name delete all`.
- [x] `/org leave` on a character in no organization (2026-11-16, the test character): the warning box, Yes
  sends the command and the server says the character is in none.
- [ ] The organization's boxes (2026-11-16), **only in an organization made for testing, with test characters**:
  `/org leave` asks in a warning box (No sends nothing, Yes leaves); `/org disband` asks with the game's text; an
  invitation from another character comes as a box naming the organization and its tax; a promotion asks the
  leader to confirm. The log has "organization box: ..." and "organization question from the server: ...".
- [ ] The Jobe Whom-Pah without Shadowlands (2026-11-15): a free account's character walks into the booth to Jobe
  (Old Athen's southern one, ICC's eastern one): an error box says the Shadowlands expansion is needed, once a touch;
  the log has "the booth to Jobe: the account's expansions (stat 389) are ...". A character with Shadowlands gets
  no box and zones. The other booths: no box.
- [ ] No take-off on a refusal (2026-11-15): use a flying item the character cannot wear (the jetpack under the
  skill): the server's line comes, the item goes back, and the character never leaves the ground. Put a Yalmaha on
  and take it off: it lifts and lands as before, a moment after the click.
- [ ] The name at a run (2026-11-15): select yourself and run, turn, jump: the name and its brackets stay over the
  head without shaking and can be read; others' names do not bob as they run either.
- [ ] An item of several actions (2026-11-15): the Ganimedes Personal Jetpack's window (and any item that had no
  "To wield" or "To wear" lines before) lists what it asks, the unmet in red: Vehicle Navigation, Airborne 81 among
  them.
- [ ] Turning and the teleporters (2026-11-15): run and jump round a Whom-Pah cluster (ICC's four) turning with the
  keys, close by but never in a booth: no zoning. Walk into one: it zones as before. A second character watching
  sees the first turn and stop turning as it does (no spinning, no walking in circles).
- [ ] Dying (2026-11-15): die: the character falls, the world goes white over three seconds once it lies, and the
  server sets it down at the place of return right after (seconds, not a minute); the log has "the death has played
  out: telling the server".
- [ ] The planet maps (2026-11-15): the planet map's list (P) has Saavick's, Saavick's 2x, the game's default,
  Dovve's and the Atlas of Rubi-Ka v1.3.1; in the Shadowlands SLmap v2.22 Normal and Wide and the game's. With the
  Atlas chosen: its four levels by zoom, and the arrow is where the character stands (try a place the map names: a
  Whom-Pah, a grid terminal, a bridge) in a few playfields, a town among them.
- [ ] Leaving a Yalmaha (2026-11-15): put it on, fly through a zone border or a door, take it off: the character has
  its size again. In the air the craft is faster than running was by its 300 `RunSpeed` (about one unit a second), and
  running on foot is faster than in earlier builds (worn items, programs and the attributes count now); the server
  does not pull the character back while running. Then log out on the craft, log in and take it off: is the character
  small? (Not known what the original does; the log's "own stat 360 from the server" lines will tell.)
- [ ] The org headquarters' inside (2026-11-15): the lobby has its red carpet, chequered floor and the fish tanks
  behind glass at both sides, and the tunnel's arches stand whole; the bar's bottles stand on the shelves and its
  curtains hang at the booths; walking into either elevator in the hall puts the character in the tactical room or
  the laboratory and it stays there, and the elevator there brings it back; each door opens as the character comes to
  it (the right one); logging out and in again inside the building shows the building.
- [ ] Scenery elsewhere after the same change (2026-11-15): about 1,200 scenery meshes moved to where their stored
  matrix puts them (bottles, grass tufts, pipes, rubble, poles). Anything that now floats or stands beside where it
  should be is worth a screenshot.
- [ ] The controller's map (2026-11-15), looking only: the Build and Demolish tabs show the city from above with its
  plots (blue), the houses where they stand (yellow) and their door dots; north is up; a drag scrolls; a click on a
  house selects it. **"Demolish Building" and "Construct Buildings" act at once and cannot be undone.** A building
  item let go on the map (Build tab) shows green on a free plot and red elsewhere; "Rotate" and "Delete" work on it.
- [ ] The Grid's "Organisation City" and "Notum Controller" exits (2026-11-15): a window titled "Vehicle" lists the
  places (the city, the tower fields) with their playfields; "Go!" with a row selected takes the character there;
  "Close" does nothing more. The log's "grid: the destinations' list ..." line is wanted for a test.
- [ ] A corpse looted with a full inventory (2026-11-15): the game says the inventory is full and the item stays in
  the corpse. A looted stack joins the stack of the same item.
- [ ] Walking and running on hillsides (2026-11-15): no sudden throw forward (Shadowlands, playfield 4310, the slope
  north of the lake near 807, 1171).
- [ ] Jobe Harbor (2026-11-15): a ring hangs under the "Jobe Platform" sign and pulses when walked under; the same
  under the other signs.
- [ ] A mail's item taken (2026-11-15): the item's picture leaves the mail, Cash shows 0, Take All goes off and
  Delete comes on.
- [ ] The overflow (2026-11-15): with a full inventory, something given (a mission reward, a claim) opens a window
  titled "Overflow" with the game's line about it; after room is made a click on the item brings it in; nothing can
  be worn while it holds something.
- [ ] ICC's landing platforms (Andromeda, 2026-11-15): the bridge pieces between the platforms lie flat and can be
  walked. The clan shops' tradeskill part: dark triangular walls beside the ramps, no slabs lying about.
- [ ] A player city (2026-11-15): its buildings stand on their plots, facing as in the original, each door the
  server shows in a doorway; the walls stop the character. The log's "city: house ..." lines name each door's place.
- [ ] A city's controller (2026-11-15): the band under its head is solid dark machinery.
- [ ] A daily reward claimed (2026-11-15): the item comes into the inventory and no second window with the
  inventory's items opens; the log says "items: the server's list of the character's own items".
- [ ] The inventory, from the original's code (2026-11-13): a right click on armour, a weapon or an implant in the
  backpack wears it and on a worn one takes it off; on a consumable or a bag it uses or opens; the menu comes by
  the right button held about a third of a second (Look At, Create Reference, Delete); a bag picked up closes its
  window. A Ganimedes jetpack worn puts the character into flight.
- [ ] The camera (2026-11-13): `/setoption camera_mode free` and how it feels against `rubber` and `lock` at
  turning, running and jumping; whether the jitter is still there in the free camera.
- [ ] From the session of 2026-11-13 morning: the Male Watchers of Old Athen wear their helmets and hold their
  cannons (and other NPCs their tools, the right way round); an item sold to a shop is gone from the inventory as
  the trade completes; a shop's window closes about 8 units from where it was opened; `game-log.txt` begins with
  "message log: on" and holds "server n3" lines.
- [ ] The user's list of 2026-11-13: a loot line in the chat reads as a sentence (not `~&!!!...`); the right
  button held on an inventory item opens its menu (Look At, Use, Create Reference, Delete), and Create Reference
  puts the item's link into the chat's line, which others can click once it is sent; `game-log.txt` appears beside
  the settings after a game. Open, each wanting a log: a shop sale, the shop window at walking away, a Yalmaha or
  Ganimedes equipped, the camera's jitter at running and jumping.
- [ ] A screenshot's notes (2026-11-13): a screenshot in the game leaves a `.txt` of the same name beside the
  picture, with the selected target's look first. Wanted: one of the Male Watcher in Jobe, selected (it is drawn
  without its gear; the cause is not known yet).
- [ ] The market's search (2026-11-13): the name field is a field (not three dots), a name typed into it finds
  items; the Advanced fields (quality, price) are wide enough to read; the page opens on a second and a third
  login without "403 Invalid session".
- [ ] The statels' own effects (2026-11-12): campfires and bonfires burn, chimneys and vents smoke, plain halos
  glow (Newland Desert, Andromeda, Arete's camps); the frame rate near many of them; nothing odd where a red halo
  now stands (a name the original's table lacks gets one). Lamps whose halo has a colour of its own (Jobe) still
  have none.
- [ ] The helpers named "invis" (2026-11-12): no light-blue slabs under the Market Search terminals of Rome Blue,
  Rome Green and West Athens, no white floors or coloured blocks in the ACG and Temple of Three Winds dungeons, no
  grey pyramid in a campfire or red cross where a halo belongs (seen gone in offline pictures of Rome Blue only).
  Walking is not changed by it: what blocks a walker is the playfield's collision surfaces.
- [ ] The occluder's bodies (2026-11-12): no pink or purple see-through boxes in Jobe Research, Nascense Frontier,
  South of Elysium, the ICC Shuttleport and Adonis City (seen gone in offline pictures of Jobe Research only).
- [ ] The launcher's own background (2026-11-12): in its settings, GUI page, Launcher group, choose "Stars and the
  steel emblem" and OK: the sky comes at once, the emblem small at the lower left under the page; untick the news
  page: the emblem large in the middle; a few stars change their brightness; "A picture of your own" with a file;
  back to "The game's pictures". PLAY works the same with each.
- The launcher (2026-11-11, `mao-client <game> launch`): the page, the dimensions downloaded, the settings' three
  pages, PLAY into the login with the hall behind it. Not tried: a login from it by hand, a changed device.
- **Found and fixed** (the user played the character, 2026-11-11): a seated character stood up at any key (now
  only the sit key, and it turns where it sits); the recharger kit could not be used for that reason (sit, F1,
  right click: heals); the camera was left behind at a return from death (a new one behind the character now);
  the world fades to white while dead (the times a guess); a recharger's use and the auras played the casting
  animation (only nanos that take time to cast do now). All seen live after the fixes, with two more deaths.
- Not reached: the item's hand-over to Alex, level 5 and the way into ICC, a
  team with a second new character. The character is level 4 with 2,070 credits on the arrival platform.

A screenshot is a grab of the screen, so with two full-screen clients it shows the one on top; the other side was
checked through the chat log (`chat/<date>.txt`), which both write.

**Found and fixed**
- The Action window's tiles were blank unless it was opened with its key (its pictures were loaded on the key press
  only): now loaded whenever it is open.
- The control center's strip said "NCU 0/51" while the NCU window said 20: the strip now sums the running nanos as
  the window does.
- **The character's main chat tab showed no system lines, speech or tells.** The original's config for a window
  that takes new channels by itself lists the groups it does NOT show (GUI.dll FUN_1009e379);
  the reader took the list for the ones shown, so "Default Window" showed only fight messages and Other Pets. Fixed
  (`chatgroups::parse_config`); the built-in groups are also read by their numbers now.
- A channel the chat server announced counted as a group only once a line arrived in it, so the menus showed it
  unticked: now from the announcement.

**Not reached this time**: ticking channels on and off (2), sending to a channel (3, 5, 7), typing in a second
window's bar (12), the other Visual switches (14 to 17), the configuration's buttons (18), friends' actions (22 to
26), renaming a bag and its kept place (45, 46), a corpse or the bank beside a bag (47), nano hide and list sorting
(39, 40), and everything that needs a second character.

## The unattended pass of 2026-11-11: to look at together

Done while the user was away; each is in `CLIENT_UI.md` under the same date.

- **Creatures' sizes.** Name tags and click areas follow each creature's mesh: a large creature's tag above its head,
  a small one's close over it; clicking a large creature anywhere on its body targets it; small creatures next to
  one another are told apart.
- **Remains.** A killed creature's body lies where its remains are (never in a wall or under a floor), and can be
  clicked there.
- **The Shadowlands' sky.** Towards the horizon the area's fog colour, the vortex overhead; no opaque blue sheet.
  Found and fixed off the game only: the first thing to look at.
- **The orbital strike.** `/fxscript EP03_Orbital_Attack`: rings, a column and a white flash where the camera
  stands, with its sound. Other scripts whose meshes carry effects show them too.
- **The frame limit.** With a limit set: steadier than before.
- **Casting.** A character whose nano initiative brings a nano's time to nothing casts it without the stance.

## Tells: `%t`, tell windows, the menu on a name (2026-11-11)

Tried live (two of the user's characters): `/tell` alone with the other selected, a line typed in the tell window
with `%t` in it, `/r` back, the right button's menu on the name in the tell window ("Send Tell", "Ignore" twice),
an unknown name and `%x` as a name (the connection stayed).

To try by hand:
- The left button on a name in a chat line: the tell window. With Shift or Ctrl held: `/tell <name> ` typed.
- The right button on a name in the main chat window while lines are coming in (the menu must be the name's, and
  the window's own menu anywhere else).
- The friends list's left button on a character: the tell window.
- A tell window closed and opened again: the earlier tells are in it. Two tell windows at once.
- `/tell %t` and `%t` in a plain line with nothing selected: the original's "no target" words go out.
- The chat connection ending (not seen): "The chat connection ended", then "Connected to the chat server again."
  within some seconds, and tells work again.
- A busy chat window (a city, OOC channels): scrolling and the frame rate with every line marked up.
- A buff bot's `help`: its second tell, the list, shows as a link; the link opens the page; the page's own links send
  their tells.

## Macros, scripts, the chat filter (2026-11-12)

Seen in a scripted run (the chat log): `/macro Hello /text the macro ran` said the macro was on the pointer, a
click on an empty hotbar slot set it down, a second click ran it; `/script nosuchscript` said "Unable to find
script"; `/aou_about` (a script file of the original's folder) ran without a word; `/filter add`, `list`,
`clear`; `/dvalue AutoAFK` shown, set, and a name that is not there. Left for a person:

- `/macro Assist /assist`: the name rides beside the pointer; set it on a slot; the slot shows "Assist" in yellow;
  its tip says the line; it is still there after a restart. Clicking somewhere else instead drops the macro
  nowhere (it is still saved, but on no bar).
- A script of your own in `%APPDATA%/ModernAnarchyOnline/scripts` with `/delay 1000` between two `/text` lines:
  a second between them. With `%1` in a line and a word after the command: the word in its place.
- Typing `/` and the first letters of a script file's name: it is in the list.
- `/filter add ^WTS`, `/filter enable`: lines of a trade channel that begin so are gone; tells are not.
  `/filter disable`: back.
- `/start https://www.anarchy-online.com`: the system's browser opens it.
- `/char&viewdist 100 800`.

## Commands taken out on 2026-11-12, and put back the same day

These were first written to go to the server as `/stuck` does, tried once (`/played`), refused by the server ("You
are not authorized to perform that command. (Your request has been logged)") and taken out. They are Gamecode's
text commands (`N3Msg_TextCommand` 0x10017743, its FUN_1003fe10), each a `CharacterAction` of its own
(`mao_net::n3::text_command`), and were put back that way and tried on the test character Maotesttwo:

- [x] `/played`: its time and date line, then the server's "<name> has played 0 days 4 hours 20 minutes 50
  seconds" (2026-11-12).
- [x] `/born`: the server's "<name> was born on Wed Nov 11 02:04:38 2026" (2026-11-12).
- [x] `/team` and `/team loot` outside a team: "You are not a member of a team!", nothing sent (2026-11-12).
- [ ] `/team` alone in a team: the three lines of help. `/team loot` in a team: the server's answer with the loot
  order. `/team loot all`, `leader`, `alpha` as the team's leader: the order changed and told to the team; as
  another member: "Only team leader can change loot order!", nothing sent. (Needs two characters in a team.)
- [ ] `/bank info`: sent on 2026-11-12 away from a bank, not refused, and nothing was shown in answer. To try with
  a bank open, and to find what the answer is (it may be a message the client does not show).
- [ ] `/tower <word>`: still not carried out (Notum Wars: `create`, and `terminate` with a tower selected, are
  Fanatic's own; the other words are another of Gamecode's text commands, not read yet). `/terminate` with its
  yes/no box the same.

- [x] `/org info`, `/org ranks`, `/org contract` outside an organization: "You are not a member of an
  organization." and "You're not in an organization." (2026-11-12).
- [x] `/org ranks` in an organization: "Governing form: ... Ranks: ..." (2026-11-12).
- [x] `/org info` and `/org contract` in an organization: the answers are read (2026-11-12, by the log: the
  organization's name, no areas, a page made; the contract with no items). Left for a person: the info window
  comes up with the page; the container window comes up titled "Organization contract" and empty.
- [x] `/org info` of an organization that controls areas, and `/org contract` of one whose contract has items
  (2026-11-12, by the log: two areas with their playfields, names, levels and types; three items). Left for a
  person: the areas at the page's end; the three items in the container window with their pictures (a click on
  them does nothing in this client).
- [ ] `/org info` with another member, or a member of another organization, selected.
- [ ] Every other `/org` command (`invite`, `kick`, `promote`, `demote`, `bank`, `tax`, the votes, `debt`, `city`,
  and the ones that set a text: `name`, `description`, `objective`, `history`, `governingform`): never sent
  except `history` once, by mistake (below). **To be tried only in an organization made for testing**, not in the
  player's own.
- [ ] `/items`: sent on 2026-11-12, not refused, nothing shown in answer.

**A command is not passed to the server before its handler is read down to the message it sends. And a command
is not tried on a character of the player's own before what it does is known: `/org history` was sent on
2026-11-12 in the belief that it only read, and it sets the organization's history (empty before and after, so
nothing was lost). The client sends such a command with an empty text when none is typed, as the original does:
`/org history`, `description`, `objective`, `name` or `governingform` alone empties that text.**

Also not carried out, and to be tried live when they are (none was ever sent): `/cc info <name>` and `/cc addbuddy
<name>` (the original's `Befriend` script file is such a line), `/rp` (seen by another character: the role-playing
mark), `/reclaim` (its window, at a reclaim terminal), `/gfx <n> on|off`. `/name <request>` asks the name service
to rename the character (sent live 2026-11-16, see above): not to be tried on a character that is to keep its
name.

## Away from the keyboard (2026-11-12)

Seen in a scripted run with two characters (the chat log of both): the lines of `/afk <text>`, `/afk status` and
`/afk`, "is afk" and "is back" in the other's vicinity chat, a tell marked "(AFK reply sent)", the reply in the
sender's chat, no reply to a reply, going away after the (shortened) time without input, coming back when the
mouse moved; and the box's keys (a text and Enter, Escape, the count's end) by their lines. Left for a person, who
can see the box:

- `/afk` alone: the box in the middle of the screen with the count running down from 30; typing stops the count;
  Enter or Ok takes the text ("Changed AFK message from ... to ..."); with the field emptied, "Using default AFK
  message."; Escape, "AFK off.". Left alone for 30 seconds it goes with the default message.
- While the box is up, moving the mouse does not end being away.
- With `AutoAFK` on (the default): `/afk brb`, hands off the mouse and keyboard, have someone send a tell (the
  reply names the hours and minutes); touch the mouse: "AFK off.".
- `/setoption AutoAFK off`, `/afk brb`, move about: still away until `/afk`; and three minutes of nothing does not
  set "Auto-away".
- Three minutes without touching anything (the real time, not the trial's): "is afk" for those around, and a tell
  is answered with "Auto-away".
- An away reply from someone using the original client: shown in their tell window without their name in front.
- A tell window open with the character: the marked tell and the reply both show in it.

## The tradeskill guide (2026-11-12)

- `/crafting nano crystal`: after about two seconds the list, the book on creating nano crystals first; its page
  reads as a text with its paragraphs. "Books and manuals only" with the box empty lists all 416.
- A page of an item of a chain (an instruction disc of some nano program): the stated step, the books that speak of
  its kind, the others of the same name in brackets; each name opens its page, Back returns.
- A thing in one of your bags or the bank (after `/find` has seen it): its name is green in the guide, the hover
  says which character and where.
- The tradeskill window (Shift and a right click on an item onto another, or the window itself) with two items that
  combine: afterwards the pages of both show "What the tradeskill window told you" with the result, its qualities
  and the skills; `tradeskills.txt` appears beside `mao.ini`. A pair you lack the skill for: the requirement is
  written down too.
- `/open assistant` and a crafting question: the results say "the game's crafting texts".

## The help window's own model (2026-11-12)

- `/open assistant`, "Sources and the model", the tick for the small model, "Fetch the model (1117 MB, once)": the
  megabytes count up; Stop and the same button again goes on from there; at the end "The model's files are here".
- A question: "The model is reading the results..." for a few seconds, then the answer growing word by word above
  the results. The game should stay smooth meanwhile; say how it feels on a machine with fewer cores.
- A question the help does not answer (a weapon's damage formula): "The sources do not say."
- Five minutes without a question: the client's memory goes down by about a gigabyte again.

## The mission helper (2026-11-12): needs a hand, it costs credits

- At a mission terminal, Request Missions: each offer in a line under the button (rewards, place by name, credits).
- "Looking for": a part of a reward's name that one of the offers has: that offer's line and box turn green.
- "Keep asking until one fits" with a part that is not on offer and a limit of 3: three requests about a second
  apart, then "Nothing fitting in 3 requests"; the credits go down by three times the level.
- The same with a part that does come up: it stops on the fitting offer and selects it.
- "Stop asking" in the middle, and closing the window in the middle: no more requests.

## The item finder (2026-11-12)

- `/find kit` on a character: its kits with where they are; then the same from another character of the account:
  the first one's things are still found, with "seen ... ago".
- "Look into my bags": no bag window opens, the button's number goes to nothing, and the bags' things are found.
  Then a bag opened by hand still gets its window.
- A bank terminal used once: the bank's things are found afterwards, also from another character.
- A thing moved from the inventory into a bag or the bank: found at its new place within a few seconds.
- A click on a row: the item's description.

## The damage meter (2026-11-12)

- `/damage` in a fight: one's own row grows with each hit; the figures a second look right against the fight's
  length; a critical hit and a miss show in the row's tip.
- With a pet out (an engineer's): its damage under one's own row with "Pets with their owners" ticked, and its own
  row without.
- In a team or beside other players: their rows, and whether what they do with nano programs is counted (a nano's
  damage comes as a health message with the program's name).
- A second fight after a pause: "Latest fight" changes, the first stays in the list; "All fights" adds them.
- Copy, then paste into a chat line: the rows as text.
- (2026-11-26) Beside another player's fight: one's own fight ends 12 s after one's own last hit, whatever the other
  does, and the other's fight is in the list only with "My fights only" unticked. Then hit the other's creature: the
  two fights become one.
- (2026-11-26) Two creatures in one fight: "On <the one>" shows the damage on it alone, with the time from its first
  hit to its last; "Damage taken" and a click on one's own row says who did it; a click on a name there narrows the
  rows to that one.
- (2026-11-26) "Damage" under "Stats" in the game's own skin's command menu opens the Damage window. (In the AOU
  skin's View menu the user saw it work the same day.)
- (2026-11-26) Another character has its own fights and choices in the Damage window. (Seen live the same day with
  one character: the fights and the choices back after a restart, the last own fight marked "... ago", Reset
  emptying the file, others' fights near by kept apart from one's own, the window's height.)

## Mission terminals (2026-11-12)

- A team mission terminal while in no team: an error box ("You need to be in a team ..."), no mission window.
  (Tried by script; worth one look by hand for where the box comes up and how it reads.)
- The same terminal while in a team: the window opens, and Request Missions brings a team's missions.
- A neutral or an Omni-Tek terminal (Borealis, Omni-1): Request Missions brings missions (the request now names
  the terminal's own kind; before, only clan terminals could answer).
- With fewer credits than the character's level: Request Missions says so in an error box.

## A wrong password, the loading screen after Play (2026-11-12)

- A wrong password: a Browser window over the login window with the site's page ("Please try to re-enter your
  username and password"), the login window its usual size under it; its links open the system's browser; the
  window's close box puts it away; the right password then logs in and the page is gone.
- No connection (the network off): the page of error 1, or the words if the page cannot be had either.
- Play: the loading screen at once, in the same window as it seems (borderless), until the world shows through its
  fade; no desktop in between. In a plain window: the game's window where the list's was.
- The exclusive full-screen mode, if used: what the change between the two windows looks like.
- A new character made and played: the welcome picture's turn as before.

## Doors among rooms (2026-11-11)

- A shop: each doorway has a dark sliding door; it opens as the character comes up to it (about 4 m), the room behind
  shows and can be walked into; it shuts again some seconds after.
- Which side the door's keypad is on, against the original.
- A mission's doors: an unlocked one opens at a touch now; a locked one stays shut until it is opened as before.
- A city's building doors and the Whom-Pahs': open on approach as before.

## Helmets, interiors, running with a rifle (2026-11-11)

- A character with a helmet on: no hair through it, no second head; with glasses: the head and the glasses.
- Taking the helmet off and putting it on again: the head comes back and goes.
- Any interior (the Fair Trade shop, a flat, a mission): walls and ceilings there from inside, in every room. The walls behind the shops' terminal rows are whole (they were holes into the next room).
- Running and walking with a rifle in hand: the stride goes on without stopping; stopping and starting look right.

## Deleting a mail (2026-11-11)

- A mail with its item still in it: Delete asks, then says the attachments must be taken first; the mail stays.
- Take All, then Delete: the question, then the row goes at once and the message window closes.
- Delete in the message window answered No: the window stays.

## Item store, daily rewards, pending rewards (2026-11-11)

Seen live: the item store's lists and tabs; a daily reward claimed and delivered; both claim requests sent.

To try by hand:
- Daily Rewards on the main account: press the day's square, then Claim; close the window; the item arrives.
- "Pending Rewards" in the menu with something waiting.
- The item store: "Claim Items", and a purchase carried through (costs points: the user's call).
- Customer Service's page.

## The wear window's squares (2026-11-11)

- The wear window, each tab: the squares reach from side to side, no scroll bars; dragging an item onto a square and
  the tooltips still find the right square.
- The inspect window of another character (not photographed): the same.

## `/fxscript` (2026-11-11)

`/fxscript <script>` runs an effect script of the game's `cd_image/twk` folder (the name without `.txt`). To try:
`EP03_Orbital_Attack`, `EP03_Bomber_Event_01`, `Alien_Event_Flyby_01` to `_05`, `Alien_Event_Mother_01`,
`Alien_Event_Landing_01`, `Unicorn_Event_Lander_01`; the atmospheres (`Tweak_Shadowlands_Atmosphere_SubSea`,
`_Lavaland`, `_Penumbra`, `Tweak_Rubi-Ka_Atmosphere`) for fog and under water. The chat says whether the script ran;
what does not show is an effect kind not drawn yet (start the client with `MAO_FXS=1` to see the kinds started).

## The camera while running, the login's window (2026-11-11)

Both were found by the user and fixed the same day. To look at again: running, at a high run speed above all, with
the camera behind and to the side: no shake, no judder. Entering the game from the character list: no login window
left behind the game's. Still open: what is wrong with the Shadowlands' sky.

## Compressed textures (2026-11-11)

On by default (the launcher's Visual page, "Compressed textures"). To look at while playing: the sky at dusk and at
night, glows and beams of nano effects, water and lava, faces close up: banding or blocks that the plain textures
(the box cleared) do not show. And whether a zone with many players stutters more as their textures come in.

## The faces turned away (2026-11-11)

Back faces are no longer drawn, as in the original. Seen without fault in Aegean, Arete Landing, its shuttle room
and the login hall. To look at while playing elsewhere: a wall, a floor, a piece of clothing or of a creature that is
missing or see-through where the original shows it, above all in mission dungeons, city interiors, shops, vehicles
and the Shadowlands. `MAO_CULL=show` paints what is left out magenta; `MAO_CULL=off` draws both sides as before.

## Do not test without deciding first

- **Skill reset** (skills window, "Reset" / "Reset all"; `n3::reset_skill`, action `0x9a`). The message was built from
  the decompile and has never been sent. It spends a reset point and cannot be taken back. Try it only on a character
  you do not mind changing.
- **Raising skills and "Save Changes"** spends IP for good. The numbers shown were compared live (Body Development
  247 + 249 = 496, cap 107), the spending itself was not.

## Chat (2026-11-10)

| # | Needs | Do | Should happen |
|---|---|---|---|
| 1 | 1 | Right-click the chat window | The menu: Visual, Talk to Channel, Subscribe Channels, Autosubscribe, Chat Configuration, Rename, Delete, New |
| 2 | 1 | Subscribe Channels → Public Groups, tick a channel off and on | Its lines stop and come back in that tab; the list stays up while ticking |
| 3 | 1 | Talk to Channel → a channel, then type a plain line | The line goes to that channel (comes back in its colour) |
| 4 | 1 | `/ch "<start of a channel name>"` then a plain line | Same as 3; a channel the tab does not show is refused with the game's text |
| 5 | 1 | `/g <channel> <text>` to a channel the tab does not show | The line is sent and the warning about an unshown group appears |
| 6 | 1 | `/g` with a name two channels begin with | The list of matches in white, silver and red |
| 7 | org | `/o <text>` | The line appears in the organization's channel |
| 8 | team | `/t <text>`; then leave the team and `/t` again | Team line in the team colour; afterwards the "not in a team" text |
| 9 | 1 | `/tell <name> <text>` | Still a private message (`/t` no longer is) |
| 10 | 1 | New Window, then "Move into the window of …" and "Move to a window of its own" | A second chat window appears, joins as a tab, splits off again; its place is kept after a restart |
| 11 | 1 | Close a second chat window with its X | Its tabs go back into the first window |
| 12 | 1 | Type in a second chat window's own input bar | The line goes to that window's output group; each bar keeps its own text |
| 13 | 1 | Visual → Show timestamps | Lines led by `(hh:mm)` |
| 14 | 1 | Visual → Disable text input; Visual → Hide input bar when inactive | The bar goes; with "hide", it shows on a click in the window and hides after sending |
| 15 | 1 | On a window alone in its frame: Visual → Mode → Borderless, then Transparency | No frame or title; the background more solid under the pointer than away from it; the percentages change it |
| 16 | 1 | Visual → Fade messages, then wait 8 s with the pointer elsewhere | Old lines fade out; they return when the pointer is on the window |
| 17 | 1 | Visual → Always on top / Always behind | The window stays over / under the other windows |
| 18 | 1 | Chat Configuration: tick groups in the tree, "Hide channels subscribed to other windows", New / Rename / Clone / Remove Window, Log messages | Each does what it says; a channel not heard of this session is red |
| 19 | 2 | Second character: friends window → Invite on the first | The first gets the "Private Group Invitation" box; Yes joins, No declines and the inviter is told |
| 20 | 2 | Talk in the private group both ways; right-click it under Private Channels → Leave | Lines as `[owner] who: text` in the private colour; joining and leaving are told |
| 21 | 1 | Restart the client | Tabs, frames, looks and output groups are as left (`chatwindows.ini`) |

## Friends, dialogs and menus (2026-11-10)

| # | Needs | Do | Should happen |
|---|---|---|---|
| 22 | 1 | Friends window: right-click a friend → Delete, answer Yes | The box opens at the pointer; the friend leaves the list and stays gone after a relog |
| 23 | 1 | `/befriend <name>` of somebody on line | The name appears under Online |
| 24 | 1 | Right-click a name → Ignore, then again | Their lines are hidden, then shown |
| 25 | 2 | Get a tell from a character not on the list | The name appears under Recent Messages, and is still there after a relog |
| 26 | 1 | Right-click → Mail | The mail window opens addressed to the name |
| 27 | 1 | Delete an item, a mission, a mail; disable the tips | Each asks in the original's dialog box and does it on Yes only |
| 28 | 1 | Right-click in the inventory, a bag, the NCU window, the nano list | The original's popup menu, working with mouse and keys |

## Stats, skills and character page (2026-11-10)

| # | Needs | Do | Should happen |
|---|---|---|---|
| 29 | 1 | Stats window: right-click, toggle the optional bars | Bars appear and go; the choice is kept after a restart |
| 30 | 1 | Skills window: hold a "+" button on a spare character | One point at the press, then repeating; the IP left goes down by the shown cost |
| 31 | 1 | "Suggested IP distribution" on a character below level 20 with IP | Points handed out and listed; nothing is sent until Save Changes |
| 32 | 1 | Compare a few skill costs and caps with the original client | The same numbers |
| 33 | 2 | `/inspect` with another player targeted | The character page as the original lays it out |
| 34 | 1 | NCU window with a few nanos running: right-click → List Mode | The list with its eleven columns; times count down; pressing a label sorts; the choice is kept after a restart |
| 35 | 1 | Compare the list's nano cost, NCU cost, range and delays of two nanos with the original client | The same values (the radius shows `---` here) |
| 36 | 1 | `/setoption ShowNanoTargetNCU on`, select yourself, right-click the new window → untick Hostile Only | "Nano Target NCU" lists your own running nanos with their time left; with Hostile Only ticked it is empty |
| 37 | 1 | `/setoption ShowFightTargetNCU on`, fight a creature and land a debuff or damage-over-time nano on it | "Fight Target NCU" lists the hostile nano; it goes when the fight ends; closing the window turns the option off (it stays closed after a restart) |
| 38 | 2 | Select another player who has buffs running, Hostile Only unticked | Their nanos appear within about twenty seconds; compare with the original client's window (the times here are estimates) |
| 39 | 1 | Nano programs window: right-click a program → Hide; right-click the window → Show Hidden; there right-click it → Unhide | The program leaves its school's grid, is in the hidden list, and comes back; hidden ones stay hidden after a restart |
| 40 | 1 | Right-click the window → List Mode; press a column label; → Auto Arrange → By NCU Cost, Sort Ascending (in grid mode) | The ten columns with values as in the original client; the list sorts by the label; the grid reorders; mode, school and order are kept after a restart |
| 41 | 1 | Right-click a program → Look at; left-click one | The nano's page opens; the left click still casts |
| 42 | 1 | Perk window on a character with perks: look at the rows; on a spare character remove a perk (it costs the perk; decide first) | Round status icons (green owned, grey available, red not yet); after a removal the timer bar fills and counts down two hours |
| 43 | 1 | Use two different bags in the inventory | Each opens in its own window with its 21 places and the bag's name; both stay open together |
| 44 | 1 | Drag an item from the inventory onto a bag's window; double-click an item in a bag | The item goes into that bag, and comes back to the inventory; the other bag's window does not change |
| 45 | 1 | Right-click beside the items in a bag's window → Rename; type a name; later Reset to default | The window's title changes and is kept after a restart; reset gives the bag's own name back |
| 46 | 1 | Close a bag's window, use the bag again; move a bag's window and restart | It shows again; it comes back where it was left |
| 47 | 1 | With a bag window open, open a corpse and the bank | They use the shared container window; taking from each still works |
| 48 | 1 | Open the Action window on Humility and on a character with a gun that has burst or fling shot | Dimach and Brawl are there as in the original; the gun's attacks are the original's rule (traced 2026-11-18: each weapon's stat 30 bits, `WeaponItem_t` FUN_1009e84b) |
| 49 | 1 | On a character with aimed shot, fast attack or sneak attack: compare the Action window with the original's, and use the extra attack on a target | The same attacks listed; the attack goes off |

## Older notes still marked untried in `CLIENT_UI.md`

These were written before this list; some may have been seen working since without the note being removed. Search
`CLIENT_UI.md` for "Not tried live" to find each one's details.

- Clicking in the world: click to select, second click to use.
- Adding and removing friends (packets 40 and 41) — covered by 22 and 23 above.
- Running a nano from the programs window or a hotbar, and the NCU window filling from the server's answer.
- Dragging items: onto a wear cell, into a bag or container; right-click Use and Delete; splitting a stack is not wired.
- Auto-run key; `/follow`; `/chardist`.
- Cancelling a running nano from the NCU window; nano times updating as nanos are added.
- "Take everything from a corpse as soon as it opens".
- Facing the target in a fight.
- `/inspect` on a creature and the "wears N items" answer.
- Open windows remembered between starts.
- Absorb and damage shield lines, the reload line, friends coming and going told in chat.
- Organization names on nameplates, worn clothes on other characters, polymorph forms.
- Cast animations, nano glows, buff auras.
- Camera modes of the Camera sub-menu.
- Talking to an NPC (`KnubotOpenChatWindow`) and the mission booth window (the booth answered "too far away" on the
  one try).
- The market's deposit window.

## The help assistant, "Ask the guides" (2026-11-12, branch `agent/help-assistant`)

- `/open assistant` and the Help menu's "Ask the guides" open the window; the field takes the keyboard (the
  character does not walk while typing); Enter and Ask both ask.
- A question the game's help covers ("how does insurance work"): numbered results from the game's help, the right
  page first; a click on a title shows the whole piece and again the short one.
- Under "Sources and the model": the game's help can be turned off and on (the results change); AO-Universe's
  checkbox shows its terms; turned on, "Read its guides now" counts pages up slowly, Stop stops it, the pages read so
  far are searched afterwards and are still there after a restart (`help/ao-universe.jsonl` beside `mao.ini`).
  A second reading fetches nothing that has not changed.
- "open the page" on an AO-Universe result opens the guide in the system's browser.
- `mao.ini` keeps the `[help]` section (sources as ticked) across a start.
- With a model server on the machine and `endpoint` / `model` set under `[help]`: "Asking the model...", then an
  answer above the results that names its sources by number; with a wrong address, the reason in red and the
  results still there. Which small model answers well is for trying.
- The game does not hitch when the window opens or while a site is being read.
- [ ] Character creation in the original's scenes (2026-11-16), from New Character on the character list: the
  intro in space with its music and two lines of text (Escape ends it, and Escape again the way down); the breed
  scene: the mouse over a figure names it, a click chooses it (its voice line, it steps to the front left), Next;
  appearance: the head's arrows, the three heights and builds, the camera at the face while the mouse is at the
  head, Back and Next; profession: a button flies the camera to that profession's figure and plays its line; name:
  Suggest Name, a bad name's text, the Rubi-Ka button makes the character, then the walk to the shuttle and the
  game. The exit button asks first; after No nothing changed, after Yes the list is back and New Character has the
  choices still. To judge by ear: the sounds' loudness, and whether the ambience keeps running.
- [ ] Inspecting a player (2026-11-16): target a player, `/inspect` (the info page), click "Inspect Equipment"
  at its end: the Inspect window with what the player wears, the player's name in its title. (The command behind
  the link was tried live; the click was not.)
- [ ] Keeper and Shade on a free account (2026-11-16): in the profession scene the two buttons are dark and do
  nothing; on the paid account they work. The launcher's log has "account: N character slots, expansion flags".
- [ ] A new character's first arrival (2026-11-16): make a character, and in the first session, without a relog:
  the survival pack shows in the inventory (fifth), right click on the nano crystals uploads the program (it is
  in the nano window at once), casting it works, the belt then goes on, the weapon goes to the hand. Before the
  fix all of these went to the wrong item until a relog.
- [ ] The character list's slots line (2026-11-16): after a login it reads as the original's, slots left of
  slots in all (the free test account: 8 in all); New Character is dark when none is left.
- [ ] Quest hand-ins on a new character (2026-11-16): the thing given to the NPC leaves the inventory when the
  trade is taken; the next reward lands where the freed place is; Alex Gibbs takes the Bio Analyzing Computer;
  the recharger and the stims show their numbers from the first arrival on and count down with each use.
- [ ] Helmets' faces (2026-11-16): Flint Novak and the dockworkers in Arete Landing have a face under the mining
  helmet, not a blue patch; a player's helmet with an open face likewise.
- [ ] The Junk Shop (2026-11-16): in Arete Landing beside the ICC Ammunition machine near Alex Gibbs, a small
  vending machine named "Junk Shop" stands the right way up and opens as a shop.
- [ ] The wounded lie (2026-11-16): Arete Landing's Wounded Dockworkers and Wounded Clan Protesters lie on the
  ground; the standing dockworkers and Flint Novak stand; a seated NPC (the ICC Secretary) sits.
- [ ] Still open from the user's list of 2026-11-16: bounding boxes (which ones was not said).
- [ ] Lists keep widths and sort (2026-11-18): in the NCU window's list mode drag a column wider and press a label
  to sort; close the game and start it again: the width and the sort are as left, and the icon grid is still in
  the order of the time left. The same for the nano programs' list and the mission journal.
- [ ] Locks (2026-11-18): use a perk action: its tile in the Actions window fades for its lock and a click on it
  says "Unable to perform action, ... perk is locked" with the time; when it is over the game's line says so.
  Click a special attack's tile while its skill is locked: the wait line. Open and close the daily rewards'
  window twice within a minute: the second close says the wait line and asks nothing.
- [ ] Missions and level-up (2026-11-18): a terminal that has no missions: the line is in the chat and the six
  boxes are empty. At a level-up the experience line comes before "You gained a new level"; at a title level (15,
  50 ...) a line with the new title: **read from the code only, tell me what the game says there**. The factions
  window opens with titles, a click shows numbers, and the choice is there after a restart.
- [ ] Flight (2026-11-18): flying, press the sit key, the walk/run key, and click the Sneak tile: each says "Action
  is not available." and nothing changes; `/camp` says you must be sitting. Sit down and switch a flight item on:
  the character stands and flies. At Arete Landing a right click on the jetpack says flying must be allowed on
  the playfield and nothing moves; in Borealis or Andromeda it is worn. Sneak: the steps are much quieter.
- [ ] The belt's deck (2026-11-18): with two deck places, a third NCU unit is refused with "This item requires a
  computer deck" (the game's line) and nothing moves; a right click on the belt, or on another belt, with units
  in the deck says the deck must be empty and nothing moves. **Tell me if a unit is refused that the game takes.**
- [ ] Small ones (2026-11-18): move the mission window's sliders, restart: they are as left. In exclusive full
  screen `/start https://...` asks first; in a window it opens at once.
- [ ] An item between two templates (2026-11-18): the mission belt's page (quality 30) says 3 deck places; compare
  a few such items' pages with the game's (value, range, price).
- [x] Action tiles, tried live the same night on Maotesttwo (pictures of the client's own window): the Stand tile
  sat the character down; the Suspended Animation tile started the timed logout ("Timed logout started", the bar)
  and a second click stopped it ("Timed logout aborted": the server answered the 0x79). The Faction window opened
  with titles. Still to try: Use, Start/End Combat, Walk/Run, and Brawl with a pistol.
- [ ] Action tiles (2026-11-18): click Use with a target, Start Combat (and again to stop), Stand (sits, then
  stands), Walk (the pace changes), Suspended Animation (the logout bar starts; again: it stops). With only a pistol
  in the hands click Brawl: "unavailable"; with a melee weapon or bare hands it goes out.
- [ ] Doors' sounds (2026-11-18): walk through Arete Landing's doors and a shop's: each opens and closes with its
  sound (some doors are silent in the game too). Tell me if a door chatters.
- [ ] Stacks in a backpack (2026-11-18): in an open backpack drop a stack on a like stack: one stack, the sum.
  Ctrl+click a stack, give a number, click an empty cell: two stacks. Then close and open the bag again and relog:
  the stacks are where they were shown (if not, tell me: the server's place for the new stack is a reading).
- [ ] Other players' sizes (2026-11-18): in a crowd the players are of three heights, and none walks through the
  floor or hangs above it; a player on a Yalmaha is not shrunk to a fifth.
- [ ] The item timer (2026-11-18): use a stim: the bar starts a moment after the click and ends as the stim
  works. A use the game refuses shows no bar.
- [ ] `/raid` (2026-11-18, needs a team of your own two characters; `create` makes the team a raid for both):
  `/raid locks` says the lock list or that there is none; `/raid listlocal` says the team; `/raid create` as the
  leader says the raid was made. Send me the log: no raid message was ever sent to the server before.
- [ ] Keys from the original (2026-11-18): rebind a key in the original client for a character, log that
  character in here: the Keys list shows it and the log has a "keys:" line.
- [ ] The five default keys (2026-11-18): Backspace switches walk and run; in Options, Keys: Sneak Attack J, Fast
  Attack N, Aimed Shot O, Bow Special Attack Period, the map overlay on Ctrl+P, and any key you had changed
  yourself as you left it.
- [ ] Others on crafts (2026-11-18): where players fly Yalmahas (a city, Borealis): they are small crafts in the
  air, not people standing on the ground; one who lands and takes it off is a person again (that half was never
  seen on the wire: tell me if a craft keeps walking about). Sitting players sit.
- [ ] The raid window (2026-11-18, your own two characters in a team): `/open raid`: empty teams, "Convert To
  Raid" enabled; as the leader click it: "raid" line, Team 1 fills with both; "Raid Locks" says the lock list. Zone
  with the team: the perks window still has its perks.
- [ ] Program times (2026-11-18): cast a long buff on yourself: the NCU window shows its full time (hours, not
  minutes) and it is still there, with its bonus in the stats, half an hour later. Have another player (your
  other character) buff you: it appears in the NCU window. Watch somebody's polymorph or hoverbike end: the form
  goes at once.
- [ ] The container item menu (2026-11-18): hold the right button on an item in a backpack: the three entries;
  Look at Item shows it; Delete Item on a **junk** item asks, and on Yes the item goes (a capture has this one).
  The bank's and a corpse's delete and the corpse's Looter entries (in a team) were never on the wire: try the
  Looter one with your second character and send me the log.
- [ ] Death reasons (2026-11-18): die to a nano program or a damage shield: the line says so.
- [ ] The pet window (2026-11-18): with a pet out and buffed, its programs are a row of small icons under its
  bar, fading as they run out; none when it has none. `/pet rename Rex` with the pet targeted: the name changes
  in the window (if not, the server's name message is not what the code says: send me the log). Call the pet
  again: it is named Rex by itself, and the log has the "pet ...: command 15" line.
- [ ] Popup menus (2026-11-18): right-click a chat window's tab: Visual, Talk to Channel and Subscribe Channels open
  sub-menus beside the menu when rested on; with a borderless window, Visual > Transparency has two sliders and the
  window follows the knob; typing the first letters of an entry highlights it. On a corpse in a team, hold the right
  button on an item: Looter opens a sub-menu.
- [ ] Options (2026-11-18): Preferences: fog Off leaves a thin fog (not none); the helmet and shoulder pad boxes
  can be ticked one by one and stay as set after closing the window; Escape closes the raid, team search and city
  terminal windows and an open backpack.
- [ ] Direct3D 12 (2026-11-18): on the launcher's Display page (Visual before 2026-12-24) choose the device's "(Dx12)" entry, restart: the
  launcher stays and shows its page, a wrong password shows the error page, and the game draws (its log's first
  lines name the device). Then choose your own device again.
- [ ] Weather (2026-11-18): in rain (you hear it) thin blue-grey streaks fall round you, straight down whichever way
  you look; in a sand or toxic storm short coloured streaks are blown past and the screen is tinted and flickers.
  If the streaks hang sideways or sit behind you, tell me. `MAO_WEATHER=0:0.9,8:5`
  (an environment variable at start) forces rain.
- [ ] City map (2026-11-18): rest the pointer on your city's map: a tip with its coordinates. Put a building item
  on the map (do NOT press Construct): the item shows a padlock in the inventory and cannot be picked up; Delete
  on the map takes the padlock off.
- [ ] Buying dialog (2026-11-18), only if you ever use the controller of land that is for sale: the window with
  the price shows. **Do not press Purchase unless you mean to buy**; Cancel closes it. Send me the log either way
  (the opening's numbers were never seen).
- [ ] Item window menus (2026-11-18): right click beside the items in the inventory: List Mode gives a list (name,
  count, quality; click a header to sort); Auto arrange > By Name packs the grid in order, Don't Auto Arrange
  lets you place by hand again with nothing moved. **Try letting an item go in list mode and in an arranged
  grid**: it must stay where it was (no move), stacks must still join, and a Ctrl+click split must land in a free
  place. Same in a backpack. On a corpse the items are sorted by name. In the wear window, right click an empty
  slot: Labels On Top.
- [ ] Lamp halos (2026-11-18): in Jobe Research (and Andromeda) the lamps have a glow, white or coloured, at dusk
  and at night. In a mission building, vents smoke and lamps glow inside the rooms.
- [ ] Corpses found lying (2026-11-18): walk up to corpses somebody else left (or leave your own kill out of sight
  and come back): a body lies there, lootable as before. Tell me if one stands upright or floats.
- [ ] Pictures in text (2026-11-18): talk to an NPC: each answer has a small orange bullet before it. Open a mission
  with item rewards in the mission window: the rewards show as icons you can click for the item's page.
- [ ] Locking worn items (2026-11-18): hold the right button on a worn item, choose Lock Item: a small lock shows on
  it. Try to take it off, to right-click it, to wear something else in its place: nothing happens or "Equipment
  tabs are locked." Unlock Item frees it; Unlock All Items is in the wear window's menu (the i button at the left
  of its title). Relog: the lock is still there.
- [ ] The bank by hand (2026-11-18): open the bank: items stay where they are, and one can be moved to an empty cell
  or change cells with another. Put an inventory item on an empty bank cell: it should stand there. Tell me if an
  item jumps elsewhere or two end up on one cell.
- [ ] The frame's menu button (2026-11-18): the small "i" at the left of a window's title: the menu under it, Close
  Window closes the window. Tell me of any window whose title is cut or overlapped by it.
- [ ] Locked doors (2026-11-18): the key doors of Will To Fight or The Crypt of Home with the key item on you, a
  mission's locked door with its key, and the doors inside an apartment: they should open as you walk up. Tell me
  of a door that opens here and the server then pulls you back from, or one the original opens and this does not;
  the log says "door ... locked, key ..." when the server locks one.
- [ ] The battlestation's signup terminal (2026-11-18): use one: the window should come up with your place in the
  queue. Sign up with a side, leave the queue. Send me the log either way: it says "battlestation queue: ..." for
  what was asked and for the server's answer; nothing of this was ever captured.
- [ ] The vehicles window (2026-11-18): Shift+V outdoors: the window lists the vehicles your side's global research
  has finished (greyed where you lack the requirements). Choose one: its description shows. Order it if you like,
  and Leave vehicle after. Send me the log either way ("vehicles: Spawn(...)" and whatever the server says next):
  nothing of this was ever captured.
- [ ] The character list's figure (2026-11-18): at the character list, watch the picked character for half a
  minute: it should move (breathing) and now and then play a gesture. Tell me if it jerks, slides or freezes.
- [ ] Options that act now (2026-11-18): in the options, turn "Zoom in and out of first person" off: zooming in
  stops just behind the character. Set the mouse wheel to "No effect": the wheel does nothing over the world. In
  first person, look down: no body unless "Show my character in first person view" is on. Zoom right up to the
  character in third person: it turns slightly see-through. Tell me what looks wrong.
- [ ] Dying (2026-11-18): let Maotesttwo die: for the seconds the character lies there, keys, mouse and typing do
  nothing and the pointer is gone; all of it comes back when the character stands at the reclaim. **Tell me at
  once if it does not come back** (the window's close button still works).
- [ ] The tower build menu (2026-11-18): with the Notum Wars expansion, the map's Build button opens the menu;
  right-click a tower or controller item: the menu comes up with it and its checklist. **Send me the log
  whatever happens** ("notum: checklist asked for ..." and the answer): the exchange was never captured. Do not
  press Build on land you do not mean to build on: it uses the item at once.
- [ ] The battlestation (2026-11-18): after signing up, the invitation box, the small map at the top with the
  points and scores, the end's box. Send me the log: none of its messages was ever captured.
- [ ] Character creation (2026-11-18): the intro's shuttle flies, the stars and suns drift; on the appearance
  scene the character moves, and its feet are on the floor at each build and height. With a Shadowlands account
  the head arrows go through more heads than before.
- [ ] A shop's clicks (2026-11-18, Maotesttwo: it costs credits): one click on a stock row adds one to "Bought
  items", a second click a second one; a click on a bought row takes it out; Shift + click opens the page; the
  right button held for a moment and let go does nothing. Ctrl + right click on a backpack item puts it under
  "Sold items"; a plain right click still uses it.
- [ ] A shop left open (2026-11-18): open a shop, walk 20 m off: the window stays; a click on a stock row there
  brings the server's "too far away" line and nothing else; Decline closes it. Send me the log if the server
  does anything else.
- [ ] Items by clicks (2026-11-18): press on a backpack item, move to another cell, let go: nothing happens. A
  click takes it up and a second click puts it down, in the inventory, the wear window, a bag and the bank; a
  click on a corpse's item still loots it.
- [ ] Combining by Shift (2026-11-18): take a tradeskill piece up, Shift + right click its partner: the combine
  goes through as before. A plain right click instead: send me the log of what the server says (the use
  message's action 5 between two backpack items was never tried here).
- [ ] An item over the ground (2026-11-18, Maotesttwo): take a cheap item up and click the ground near the
  character: the box offers to delete it; Cancel leaves it; far away the box says it cannot be dropped there.
  On a character: send me the log line of the use (action 0x20). A piece of furniture, if one is at hand, is
  asked about and dropped: **send me the log whatever happens**, the drop's message was never captured.
- [ ] The mouse in the world (2026-11-18): a terminal is clicked on its screen and not beside it; an NPC behind a wall
  cannot be clicked; a click through one's own body selects oneself, the next what stands behind. Right click on an
  NPC talks to it and leaves the target. Double click on a terminal uses it. Shift + click shows the page. **Ctrl +
  click on a second mob in a fight: send me the log** (the attack's flag 2 was never captured).
- [ ] Worn items' bonuses (2026-11-18): compare the Skills window with the original on an item whose bonus depends on the
  profession or a skill. Tell me of any number that changed for the worse.
- [ ] Doors (2026-11-18): walk up to a shop's door: it opens as you reach it and shuts behind you at once. Walk through
  a shut door's doorway between rooms: nothing stops you. **Tell me of any door that used to open and no longer does**,
  with the playfield: 684 doors count as locked now until the server says otherwise.
- [ ] Bare skin and glowing creatures (2026-11-18): hands and arms of players and human NPCs in their own breed's skin, no green anywhere, also on remains; an African or Asian Solitus has matching hands; creature eyes and lamps glow, and no creature has holes in its body
- [ ] Action window pairs (2026-11-18): sit, switch walk/run, sneak, fight, `/camp`: the tile shows the other half (also on a shortcut bar) and a click does it; before the server lists specials there are only nine tiles; a character without perks has no perk tiles
- [ ] Special attack range (2026-11-18): Brawl at a monster 6 m away says it is out of range and sends nothing; at 4 m it goes; Dimach from 10 m goes
- [ ] Container windows (2026-11-18): open two corpses: two windows, each taken from on its own; the bank's window keeps a place of its own; Escape closes the corpses' windows
- [ ] Original shortcut bars (2026-11-18): the first start fills bar 1 (Start Combat, Walk, Sit, Follow, Suspended Animation); keys 1-0, Shift+n page, Alt+n primary; drag by the strip, double-click it upright; wheel pages; drop, swap and drag out; the settings' Smart hotbars switch back
- [ ] `/pet` lines (2026-11-18): `/pet <name> follow` moves only that pet; `/pet attack` all; `/pet social wave`; with no pet the game's line
- [ ] Run speed (2026-11-18): a character with high attributes runs without rubber-banding back; compare a run's length with the original
- [ ] Mouse look (2026-11-18): turning speed as the original's at the same sensitivity; hold right, press left, let go of left: the look ends; A/D strafe while a left-button look moves
- [ ] Window fading (2026-11-18): a window fades two seconds after the mouse leaves it and comes back at once; a pinned one stays; the pin survives a restart; Escape closes a pinned window; "?" on Skills opens its help page
- [ ] Chat tab drag (2026-11-18): right-click a tab, left-click on another window's tab strip: it moves there before that tab; right-click again and left-click on empty space: a window of its own at the pointer; Escape lets go
- [ ] Playfield map window (2026-11-18): the control center's Map menu opens it; the ground shows at the original's scale; drag and let go comes back; other players' squares by side; the round corner map is there too (the default), and the client settings turn it off
- [ ] Mission item (2026-11-18): take "Plant a Bug" on Arete Landing: the recording device is in the inventory and can be used
- [ ] Inactive character (2026-11-19): Play on an inactive character opens the activation question; Cancel closes it
- [ ] Launcher licence (2026-11-19): the first start shows the licence; I accept goes on and it does not come again
- [ ] Uturn Canyon (6550) or Foundry of Nightmares: no water sheet over the low ground; a playfield with real water (Arete Landing coast) still shows it.
- [ ] In a city with many lamps or fires, the far ones show their effects; check the frame rate stays fine.
- [ ] Cast or watch a nano whose effect hangs on a limb (an effect mesh or trail on an arm or leg): it shows on the moving limb.
- [ ] Find a statel the old client drew level that should slope (a ramp or a tilted piece): it leans now and its ends meet what they should.
- [ ] City terminal map: door (blue) and guard (red) dots still show as small dots of the right colour.
- [ ] In a shop or a dungeon, what lies past the rooms is black and the fog fades into black.
- [ ] In a shop or dungeon playfield, nothing new appears inside the rooms; any statel that now shows outside them stands where the file puts it.
- [ ] Create a character: after the shuttle the game starts at once (no return to the character list), with the welcome loading screen
- [ ] With a fresh mao.ini, Shift+Enter opens the chat input and numeric-pad / starts a command
- [ ] Play a character: "Please wait" progress window over the hall for a moment, then the loading screen, then the game
- [ ] Cancel in that progress window: back at the login form, no game window appears
- [ ] Delete confirmation: the name in small letters gives the match error; typed exactly, the character is deleted
- [ ] A character with no folder under the original's Prefs: windows open at their default places, not another character's
- [ ] Entering the game: the loading picture in its own colours, not blue
- [ ] Character creation, profession scene: the text box under the professions is about 193 px high at 768 lines (234 at 1080)
- [ ] (if it can be provoked: Play a character already logged in elsewhere) the login form comes back with the error page above it
- [ ] Fail a login (wrong password), log in rightly, press Back at the character list: the error page is over the login again until closed
- [ ] Entering a playfield: the sky is right once the server's time comes (a moment of night before it, as in the original)
- [ ] Start a creation, pick a breed and profession, Back, quit the launcher, start it again, New Character: the same choices are there
- [ ] /ignore with a player targeted ignores them (game text "Ignoring character ..."); /ignore list shows them; /ignore on your own name is refused
- [ ] Another player toggles walk (the walk key) near you: their walk animation shows even when the server's reports make them look fast; creatures on paths walk/run as before.
- [ ] Walk about for a few minutes (stairs, slopes, a door): the log shows no "server names us at" line, or if it does, the character stays and later uses are not "too far away".
- [ ] Press the attack key with oneself selected: two lines ("can't attack yourself", then "unable to attack target"); in water: "can't attack in this state".
- [ ] With a debuff from a creature running on the character, the NCU window's "NCU (x/y)" stays the sum of one's own buffs.
- [ ] Zone through a door or Whom-Pah: the character stands still until the new playfield loads and then moves (no change expected when the server answers).
- [ ] Cast a nano with a cast time of a few seconds: the hand flares last the whole cast; an instant nano shows none.
- [ ] Open a window whose XML uses font="BOLD" (e.g. a control-center label or a title) and see the text bold; an ITALIC one slanted.
- [ ] Press I: only the inventory opens. Press Ctrl+1: the wear window opens alone; close the inventory and the wear window stays. Drag an item from the wear window into the inventory and back.
- [ ] Open a mission booth's window: the slider ends and the Request / Accept / Cancel buttons read as in the original.
- [ ] In the control center open Team > Team (team window), the Vehicle icon (with the expansion), and Command > Help > Chat Config: each opens its window and shows pressed while open.
- [ ] Right-click a player > Info: the Title line reads e.g. "<title name> (TitleLevel 3)", the Defender rank line a rank name.
- [ ] Click a link in an item info page and an NPC dialogue answer: it acts on the press, once.
- [ ] With the AOU Translucent theme, look at a window with buttons, check boxes and tabs (Options, Wear): controls tinted in the skin's Default, inactive tab texts black; compare with the original's look under that skin.
- [ ] /org leave: the question box comes up in the screen's middle; an organization invitation's box comes up at the pointer.
- [ ] Open the item store or market page; nothing changes for an English system (the page sees "en-US"); with MAO_BROWSER_TRACE the script object's AcceptLanguage shows the system's language.
- [ ] Hover an item with unusual requirements and a stat breakdown: names read as the game's (e.g. "Max Health", "Duck-Exp"), none as "Stat N".
- [ ] On a level 200+ character, the XP wing bar fills with shadowknowledge; on a character at the level cap it shows full, its tip "value / span".
- [ ] With no kept place for PlanetMap (or a fresh layout), open the planet map (P): it opens at the top left, about 300 by 400.
- [ ] With a nano buff that raises max health, compare the Stats window's health bar text with the server's current health: a computed maximum short of it shows as "current / max" with a full bar.
- [ ] Open the mail window, widen the Subject column and sort by Sent; close it and reopen (and restart): widths and sort are kept.
- [ ] Turn on the score bars in the Stats window's menu: each shows "score / next rank's score" (2000 for a score of 0) and fills accordingly.
- [ ] Place items by hand with one character, log in with another: the second keeps its own layout; back on the first, its layout is as it was left.
- [ ] Drag an implant onto an empty corner cell of the implant page: it goes to its own implant place.
- [ ] Open the info of a stim or a nano that locks a skill: "<skill> skill locked for N seconds" (with a second number in brackets for a character whose skill lock modifier is not 0).
- [ ] Open the bank, shut its window: the log says "the bank's window shut: told the server (action 0x6a)"; open the bank again from the terminal: it opens as before.
- [ ] Open the info of an armour piece or implant with "skills to use" (a tradeskill tool or an implant): the line shows after the modifiers.
- [ ] Use another player from more than about 6 m away: "out of range for trade" and no trade window; walk closer and use them: the trade opens.
- [ ] Wear an item whose requirements start with "On Self" (shown in its tip) without meeting them: the original's refusal lines, and the item stays where it was.
- [ ] Open the info of an item limited to one breed or sex: the requirement reads as the breed's or sex's name.
- [ ] Open a corpse, right click an item: nothing; left click it: it is taken. Right click an item in a chest: it is taken.
- [ ] Hover a weapon, an armour piece, an implant and a stack of ammunition in the inventory: the name in its rarity colour, then the info page's lines without the name repeated; compare with the original's tips in the reference shots.
- [ ] Destroy a backpack item from its menu: it leaves a moment later, with no "Item deleted" line. Try a bag with items in it (opened once): the game's refusal.
- [ ] Combine two items whose result changes name with quality (a tradeskill with a QL range): move the slider: the result's name follows.
- [ ] Drag a chest armour piece onto the implant page's chest place: nothing is sent, the item stays; onto the clothes' chest place: it is worn.
- [ ] Drag an inventory item onto an empty cell in the middle of an open backpack: it appears in that cell.
- [ ] With a ring worn on its own place and the other ring place free, right click a second ring: the worn one comes off and the new one goes on its place.
- [ ] Start the game twice in the same place: the music's first pieces differ between the runs
- [ ] Playfield map window on a Notum Wars playfield, land control on: the district and "Lvl Rng" text at the map's top left
- [ ] A character with original Prefs and no place in shortcutbars.ini: its bars appear where the original client showed them
- [ ] Attack key on a team mate: "not allowed to attack team members" and "Unable to attack target"; on oneself: both lines; while swimming: "can't attack in this state".
- [ ] In a team with a player of another side: the friendly Tab key picks the mate, the hostile one skips it; one's own pet likewise.
- [ ] Die: the world goes white at once after the death animation, the windows stay visible; on arrival at the reclaim point the white is gone at once.
- [ ] Watch a creature with no standing animation (a flier) stop: its last movement keeps playing rather than a frozen pose.
- [ ] Bring a fleeing creature below 15% health: it runs visibly slower and stays with the server's place.
- [ ] With a pet fighting: its hits and the hits on it show in a window subscribed to "Your pet hit by other", not in "Other hit by other".
- [ ] Hold the camera rotate keys and the zoom keys with the default settings: compare their speed with the original client's.
- [ ] In an interior with rooms of different districts (a city's buildings, a dungeon with a boss room), the music changes as you pass between them.
- [ ] Talk to a few NPCs (and one right after a relog): the chat opens at once; note any NPC that stays silent.
- [ ] /help, /help pet, /help nothing: the index page, the pet page, and the error line.
- [ ] Watch the journal after accepting a second mission and after a team member's mission update: note whether a mission is ever listed twice.
- [ ] Open a corpse and the overflow: no "Take all" row; a click takes one item.
- [ ] Open a mail terminal and send a mail: no line under the inbox list, "n/30" still shown.
- [ ] Inspect another player: the title reads "Inspect"; a right press on an item opens Look At / Create Reference, and both work.
- [ ] Raise a skill and Accept: no "Changes sent." line; try a disabled skill: its line still shows.
- [ ] Log in with an account that has no characters: the character screen comes up and New Character works.
- [ ] With a character lacking Shadowlands, step into a Jobe booth: no box, no teleport.
- [ ] Zone a few times running, and after a session that ended in walk mode: the server does not pull the running character back (no rubber-band).
- [ ] Cast a nano on yourself and on a target: no coloured rings, the program's own hit effect still shows.
- [ ] Outdoors in an area without fog (e.g. a clear desert): the far hills are drawn clear to the view distance, no haze; in a fogged area the fog is as before.
- [ ] Walk through grass and past trees (e.g. a park in a city): nothing bends away; plants with an animation of their own move by it, the rest stand still.
- [ ] Cast a damage nano with a particle hit effect: the hit's sparks appear at full strength on landing and fade by the effect's own timing.
- [ ] Fight a creature and heal: no numbers rise over anyone; the Combat chat lines still tell each hit and heal.
- [ ] Press the use key on a door or terminal: it opens with no "Using ..." line; with nothing targeted nothing is said.
- [ ] `/fxscript EP03_Orbital_Attack` does nothing; `/fxscript EP03_Orbital_Attack #` runs it; neither adds a chat line.
- [ ] Send an item through Deposit to Market: no client line appears.
- [ ] /inspect a player: the info page opens and no line appears in chat.
- [ ] `/viewdist 1000` and `/macro test /say hi` change the distance and put the macro on the pointer without any chat line.
- [ ] Pick another third-person camera mode in the menu: it changes and nothing is printed.
- [ ] Cast a nano with a long recharge: no "Nano programs available." line when it is over.
- [ ] Talk to an NPC and click an answer: it shows as your line once (no duplicate), the answers go until the NPC replies; give an unwanted item: it returns with no line.
- [ ] Typing /sit does not sit the character (the unknown-script line comes instead); X still sits and stands.
- [ ] No box appears at the bottom left; F12 saves a screenshot silently; /follow with a target says "Following <name> ...", without one "Cannot follow selected target."; /logout-in-fight and similar feedback lines show in chat once (not twice).
- [ ] Open inventory and a backpack: each has one tab; right-click the backpack's tab, left-click on the inventory's tab strip: one window with two tabs; relog: still together (docks.ini).
- [ ] Right-click a tab of a two-tab window, left-click on empty screen: it gets its own window there; closing a two-tab window closes both views.
- [ ] A borderless chat window: faint when not typing, solid while typing; a framed chat window fades when the pointer leaves it, not when pinned.
- [ ] A thin and a fat character (own and another player) look so in the world; a robed one wears the robed body.
- [ ] Jumping on a hoverboard plays a trick, then the board's run on landing.
- [ ] Log in again soon after a character was cut off in the world: the limbo window shows that character and counts down; Login enters it; letting it run out returns to the login form.
- [ ] A Whom-Pah pillar on Rubi-Ka shows its blue beam climbing from the top, with a small fire at its foot.
- [ ] A Shadowlands vein (e.g. playfield 4885) shows its swaying blue strands; compare with an original screenshot.
- [ ] An ICC shuttle (script ship) leaves an engine trail behind it as it flies.
- [ ] Fly with a jetpack, then take it off and put it on again: flight comes back after an ended flight only by that.
- [ ] On Arete, press the attack key at another newcomer player: "can't be attacked" and the unable-to-attack line, no attack sent.
- [ ] In a team with a pet owner, the friendly Tab key picks their pet; the hostile one does not.
- [ ] Pull a creature and stand still: it comes to about 4 m from you and fights from there; when the server's next path places it, the jump is small.
- [ ] Nano programs window: drag a program to an empty cell and onto another program (the other follows the pointer; click a cell to put it down); relog and see the cells kept; pick "By Name" and back to "Don't Auto Arrange".
- [ ] NCU window: right click, Auto Arrange > By Name and Sort Ascending reorder the icons; dead in list mode; kept after a relog.
- [ ] Type /version: the log shows "text command 0x9d" and the server's answer appears in chat (note what it says and how it comes).
- [ ] At 1080 lines high, look at whatever uses the CC17 and TT_MIN12 fonts (control center numbers, small headings) and compare with an original shot at the same height.
- [ ] Open your own character's info page: tokens, side XP bonus, veteran/victory points, ICC and FI tokens, specializations and the three ranks are there with believable numbers; inspect another player: no own-only lines, ranks 0.
- [ ] Upload a mission to the map, relog, open the journal: the mission is selected and its waypoint returns with the "uploaded" lines; zone and check again.
- [ ] In a team with a team mission: right click it, Update Team Members; the log shows "update team members of mission ..." and teammates get the mission.
- [ ] In the info view (an item page), drag across some text: it shades as selected, clicks on links still open them, and a new page clears the selection.
- [ ] Use or wield an item whose requirements start with "On Target" with and without a target selected: refused without one.
- [ ] Wear or wield items whose requirements name a running nano or a worn item: the refusal comes as in the original.
- [ ] Wear-effect lists that depend on a running nano still sum as before on the skills window.
- [ ] Open the info of a perk-locked item and a nano crystal: the requirement lines name the perk and the nano.
- [ ] Zone through a zone line and a grid exit: the picture holds still (no loading picture) and the new area appears; the chat says the changing-area line. Check the window does not stay frozen if a zoning is refused.
- [ ] `/setoption AutoCloseWindows 1`, then open Skills, then Perks from the character menu: the skills window closes; with 0 both stay.
- [ ] Place an item in the inventory's fourth column, narrow the window to three columns: the item stays in the fourth column (the grid scrolls sideways); widen it again: nothing moved.
- [ ] Take up an item you cannot wear (requirements too high) and move it over its wear place: the "can't drop" pointer shows; let it go there: the refusal is told and the item is still in hand.
- [ ] Take up a weapon you can wield: the plain pointer over a hand cell, the "can't drop" one over the belt's and beside the cells; letting it go in the hand wears it.
- [ ] Open the info of a nano or item with a proc or a cast (a weapon with a proc, a stim): the line shows "Offensive proc (x%): <nano>" or "Cast <nano>", and clicking the nano's name opens its page.
- [ ] Open the bank and walk away: about 5 m from where you stood the bank window closes (log: "walked away from the bank").
- [ ] Open a corpse and walk away: its window closes about 5 m out (log: "walked away from the container"), and the server answers without complaint.
- [ ] In a team, have a mate come into view: the log/trace shows a CharacterAction 0x80 naming them, and nothing odd follows.
- [ ] Shift+click a stock item in a shop: its page shows "Price" with the price the shop window shows.
- [ ] Open the page of a city building item or a tower and of an NF crystal: upkeep/size, tower type (Roman numerals), and the formula's nano page appear.
- [ ] In a dungeon or shop interior, ask a player standing in the next room behind a shut door for a trade: "out of range for trade" is told; with the door open it starts.
- [ ] Enter playfield 4221 (a generated-building template; its first room) and 1186: the room props stand where the walls are, none floating or missing.
- [ ] Cast a nano with a cast time of a second or more: the sparkle streaks come from both hands and follow them through the casting animation.
- [ ] A hit effect on a target (stars or lightning of a nuke) and a running buff's sparkles sit at the body part (head, chest, hands) rather than at fixed heights; check on a small and a large body.
- [ ] With the chat window shut (or no window showing Tell Messages), receive a tell: the sender's row in the friends list flashes and its folder label turns red; opening the tell window stops it.
- [ ] Right-click a chat window under "Chat Windows" in the friends list: the menu comes up and Show/Log/Rename/Delete/Copy/New work.
- [ ] Press a channel's name in a chat line: the window now talks to that channel; with Shift, "/group <name> " is typed.
- [ ] Get invited to a private chat group: the question lists the chat windows; choose one, answer Yes, and only that window shows the group.
- [ ] With ChatPGInviteAction 2, the inviter's row flashes in the friends list and pressing it brings the question.
- [ ] Open a shop booth: the stock is a grid of icons with yellow prices at the bottom right, the bought and sold lists one row high; the window can be resized and the stock grid fills it.
- [ ] Right click beside the rows (or the frame's menu button): "As a list" turns the stock into the column list; clicking a header sorts; the choice is kept the next time a shop opens.
- [ ] Buying (click a stock item), taking out (click a bought/sold item), dragging an inventory item onto a list to sell, and Shift-click pages work as before.
- [ ] Ask an NPC that takes items (Give): the "Trade" tab window appears right of the chat window, top aligned, and moves with it; the NPC's request shows where the answers were.
- [ ] Drag an item onto the grid (stops at the slot count), click it to take it out, Shift-click for its page; type more credits than you have and press V: the field drops to your credits and the trade is sent; press X: the bar closes.
- [ ] Options (F10) > Key bindings: the list shows Category / Function / Key with the keys in aqua; select "Attack", Add, press F, OK: a second Attack row with F, and F attacks in the game; Change it to G; Clear it; Reset All brings Q back; the keys survive a restart (mao.ini).
- [ ] While the Bind Key box is up, keys do not move the character or open windows (they go to the box); Cancel leaves the keys as they were.
- [ ] Fixed keys tab: the camera and target keys in aqua (NUMPAD_4 ...), chat reply/history "No Key".
- [ ] Rollup column: pages touch, 192 wide at the right edge; header shows i, title, roll and X; the wear/NCU/nano pages look right at their kept heights (rollup.ini) and the grip below each sizes it.
- [ ] Double-click a page header rolls it; holding the left button on a header and moving scrolls the column when the pages are taller than the screen.
- [ ] Right-press a page header, click on another page: it moves before that page; right-press, click in the world: it becomes a window there; right-release on a dock window's tab, click on the column: it becomes a page there.
- [ ] The "i" button on the Wear page shows the wear window's menu; on a rolled-up page, "Close".
- [ ] Option panel rollup fade level slider darkens the column.
- [ ] Without rollup.ini, the first login of a character the original played takes its RollupArea.xml pages and heights.
- [ ] A body-shape program (if one is found) changes one's own character's build on screen at once.
- [ ] Casting a nano of the instant kind (e.g. a Lend Nano program) shows no cast bar and the character does not take the casting pose.
- [ ] Near a Shadowland Anvian whose "Angry Smoke and Sparks" runs: its sparks are faint and dark, not the template's bright ones.
- [ ] In a thunderstorm with strikes close together: no more than two sky flashes at once, and the thrown rocks thin out during a long burst.
- [ ] Open a few windows and look at their frames and buttons: crisp edges, no blur; check at the usual UI scale that no piece shows uneven doubled pixels.
- [ ] Outdoors with the view distance at its lowest and highest: the world ends at the view distance (the sky shows past it), with no flicker of distant ground and no hole near the camera; the sky's domes and moons still show.
- [ ] In a tall indoor hall (e.g. a shop or a mission hall with a high ceiling), climb or jump high: the room stays shown and the camera keeps to it; in low corridors nothing changes.
- [ ] Outdoors on Rubi-Ka at night (a character with the expansion): small single-pixel stars twinkle over the star dome; nothing changes by day beyond what the dome shows.
- [ ] Look at the sun in daylight outdoors on Rubi-Ka: the ray fan's spokes fade in and out slowly, each at its own rhythm (a full cycle about 7 seconds); the centre stays steady.
- [ ] Launcher, Options, Connection page: set the dimension time-out to 45 and OK; enter a character: the loading bar runs over 45 seconds. Set a time-out to 2 and restart the launcher: it shows 5.
- [ ] Make a character from the start: the two opening lines take about five seconds to appear and stay some fourteen seconds; on the way down two new lines (docking completed, continuing DNA) appear about four seconds in; after Done the walk starts, a line shows after a second, and about six seconds after Done the picture is black and the game starts loading.
- [ ] Open a few windows (inventory, skills, options, chat with its frame) with the game's skin: the body is an even dark teal inside a thin light line, starting just under the title row; compare with a shot of the original. Try an AOU skin too.
- [ ] With no saved layout (or a new character), the main chat window spans the bottom of the screen 224 points in from each side; open a tell window and a new chat window: both come up in the middle.
- [ ] Open the Actions window (K): Reload has its own picture (not Aimed Shot's); a Reload shortcut put on a bar before this change still shows a picture; perk tiles look as in the original.
- [ ] Open the planet map (P) in a Rubi-Ka playfield (Rubi-Ka map), in a Shadowlands one such as Nascense (Shadowlands map), and in a Shadowlands dungeon (Shadowlands map).
- [ ] Select text in an info window and in an XML window's text field: the selection is light grey with the text readable over it.
- [ ] In a Notum Wars playfield, turn the map's Info (land control) on, open Build and put a tower item in: a light grey circle shows just in front of the character and follows its turns; it goes when the menu closes.
- [ ] At a mission booth, ask for missions and right-click an offer: "Look at Mission" shows its page (text, pay, reward items) in the info view; "Upload to map" marks its place again and says so. Take a mission with tips on: a mission tip may show.
- [ ] With a character whose original layout moved or sized the notification window, notifications show in that frame; without one, in the top third.
- [ ] Combine two items with a skill short (e.g. lock picks on a nano interface): the server's line shows in the tradeskill window's build text and not in the chat.
- [ ] Set the mouse wheel option to scroll the side bar, dock enough windows in the rollup column to overflow it, and turn the wheel over the world: the column scrolls 40 a notch and the camera does not zoom; restart: the column is scrolled as it was left.
- [ ] In an NPC chat with a long answer that wraps, click right of the first line's end and left of an indented line: the answer is chosen; a click below the last answer does nothing.
- [ ] Nano programs window docked in the rollup and free: the school buttons wrap into rows spread over the width; widening the free window puts more buttons on a row and more columns in the grid; it can be narrowed again.
- [ ] Open the info view and a long list on both skins: the scroll bar arrows and knob show the skin pictures' own colours (not tinted).
- [ ] Drag a window (inventory, chat, a dock area) by its title strip: it moves; drag it by its body or an empty part of its content: it stays; pin, close and the frame menu still click; resize from the corner still works.
- [ ] With "The original's chat font" on: chat lines sit 9 pixels apart without overlapping; a line with accented letters (é, ü, ø) is spaced evenly; the logout timer's "Logout" and the loading text still sit right.
- [ ] Start /logout and use an attack or nano: the bars are the skin's 113x10 timer pictures in white (logout) or the kind's colour, emptying from the right, the label in black on the bar.
- [ ] Open a menu longer than the screen (a long chat channel or friends list menu at a small window size): a scroll bar shows at its right; the arrows, the track and the knob scroll it, and pressing the bar does not choose the highlighted entry.
- [ ] Select a row in a list view (nano programs in list mode, the friends list): the row is solid light blue (0x88aadd) behind its text, as in the original.
- [ ] Narrow a window with many tabs (chat with several tabs, a dock area with four views): short tabs keep their width, long ones shrink, and at the narrowest each tab shows at least its first letter.
- [ ] With a pet out, press the pet window's frame icon: a menu with Show buttons, Fixed Pet Buttons and Remember Pet Names, each ticked as set; choosing one toggles it.
- [ ] A friend logs on or off: no chat line; the friend moves between the online and offline rows of the friend list.
- [ ] With the chat connection lost (e.g. the network cable out for a moment), type a line in vicinity and a tell; after "Connected to the chat server again." both go out.
- [ ] Right after logging in, vicinity or group lines from characters not yet named show no hex number (only the text, or the group and the text).
- [ ] `/viewdist 60` then open the options: the view distance slider shows 60 % and the world is seen to about 600 m; `/chardist 40` shows characters out to 40 m; `/viewdist` alone says the too-few-arguments error.
- [ ] A chat window with "fade messages" on: lines fade about 8 s after they come, also while typing in that window or with the mouse over it.
- [ ] With your own private group up (someone invited and joined), right button on it in the chat settings: "Disband" is taken, "Leave" greyed; Disband removes the group and the members are put out. On another's group only "Leave" is taken.
- [ ] Ignore a player who uses /voice in vicinity: neither the line nor the voice comes.
- [ ] Ctrl+5, Ctrl+Shift+R, Shift+F, Shift+O and Ctrl+3 open and close the team, raid, LFT, research and knowledge windows.
- [ ] In the key editor, Add the key F to both Attack and Use: F attacks and uses. Add with no key pressed shows an "Inactive" row, still there after a restart (mao.ini has `Inactive`).
- [ ] An item is judged before anything is taken off (2026-11-18): a right click on the mission belt (Belt
  Component Platform, quality 30) with too little Computer Literacy says "Your Computer Literacy is required to be
  at least 76!" and the worn belt stays on; with enough (the skill window's number) it is swapped. A weapon or a
  utility one cannot wield says its own line the same way; armour says its line and "You're unable to wear this
  item." Watch for a refusal of something the skill window says is met (a bonus the client does not count).
- [ ] A shopkeeper who talks (2026-11-18): Antonio Stacklund's window has the Shop button (the fourth); a press
  opens his shop with its list and prices, and buying works; the same for Barry the Food Vendor and Marco Spida.
- [ ] Oneself in a fight (2026-11-17): fighting something in melee, a click on one's own character selects it (the
  fight goes on), a stim then heals, and a click on the creature selects it again.
- [ ] Locked things (2026-11-17): after a stim the stims and kits in the inventory and on the hotbar are grey
  until "First Aid skill available."; a special's slot is grey with its seconds; after a nano the programs are
  grey for the cast and recharge and "Nano programs available." follows.
- [ ] Back from the dead (2026-11-17): after a death and the arrival at the reclaim terminal the health bar shows
  the health the server gives and rises again, a heal can be used on oneself, and `/camp` logs off; the own
  corpse lies where the character fell under its "Remains of" name.
- [ ] Creatures' attacks (2026-11-17): a docker or a waste collector that attacks swings at each hit, stands in a
  fight stance between them (the docker crouched with its arms up), and stands up straight again when the fight
  is over; one that chases runs, not walks; a humanoid NPC fighting without a weapon swings something sensible.
- [ ] Remains and running creatures (2026-11-17): every creature killed turns into "Remains of ..." where it
  fell, also one shot while it ran at the character; one killed by somebody else that leaves no corpse is gone
  some ten seconds later; a creature that attacks stands next to the character when it hits, not metres away.
- [ ] The launcher (2026-11-17): it opens with its picture in it, the page comes whole with no white or black
  flash, also after the settings were open over it; closing it shows no white. On the machine that reported the
  crash: what the box says, and that machine's `crash.log`.
- [ ] Fleas and collectors (RND-020, 2026-11-19): in Arete Landing's junkyard the Garbage Fleas (orange bugs) and Waste Collectors (green ball drones on legs) are drawn solid, not only their names. Creatures with glowing eyes still glow.
- [ ] A special's line of sight (CMB-022, 2026-11-19): a special attack (Brawl, Fast Attack ...) at a creature in plain
  view goes out as before; at one standing behind a wall, a rock or round a corner of a building, the game's "no line of
  sight" line shows and nothing is sent. Inside a dungeon, one in the next room behind a shut door is refused too.
- [ ] Feared (CMB-022, 2026-11-19 evening): when a creature or a player fears the character (the game's "fear
  activated" line shows), a special attack does nothing and says nothing until the fear ends; then specials go out again.
  While feared, a nano says "unable to execute on this target" and is not cast; the attack key says "please wait until
  previous action" and neither starts nor stops a fight; sitting down does not stop a fight.
- [ ] A refused nano (2026-11-19): casting while running, swimming or short of nano shows the reason and then "unable to
  execute on this target", two lines.
- [ ] Nano checks (CMB-039, 2026-11-19): a buff cast while sitting says you must be standing up; a buff with a terminal or
  door selected says the target is not found; a buff on a creature that is not your pet says its molecular structure
  prevents it; a nano at a player far off says out of range, at one behind a wall not in line of sight; a buff with
  nothing selected lands on yourself as before; an attack nano at a fair target still goes out. If a nano you could cast
  before is now refused, note which nano and the line.
  New to the client: no capture has a fear.
- [ ] Pick-Up and Crawl tiles (WIN-112, 2026-11-19): Pick-Up with an item on the ground selected takes it into the
  inventory (with a full inventory the game's "inventory full" line, nothing sent); what the server answers to it is
  new (no capture had the message). Crawl starts crawling (others see it), the tile then shows the stop, and a second
  click stands up; while swimming it does nothing.
- [ ] Launcher PATCH (LCH-036, 2026-11-19): only when a dimension really is newer than the game folder (do not fake
  it: the patcher changes the game folder). PATCH opens AnarchyPatcher.exe for that dimension and the launcher closes.
- [ ] Item in hand, right click in the world (2026-11-20): with an item taken up from the inventory, a right click on a
  character uses it on them, on an object uses it on that, on the ground asks the drop question, exactly as a left click
  does; the hand is empty after. A right click on another item in the inventory still uses one on the other.
- [ ] Item on a built-in object (2026-11-20): the starter mission's Lock Pick let go (left or right click) on the
  Merchant's Strongbox picks the lock; the log says `items: ... used on ... (sent for ...)` with the server's id.
- [ ] Combat text (CMB-038, 2026-11-20): hits, nano damage, healing and experience float their amount over the character
  at about head height, rising briefly (1.3 s), in the event's colour; your own only in third person. Compare the size,
  height and font with the original's (the font is the client's own here).
- [ ] Life bar colours (2026-11-20): creatures' bars over their heads and in the target bar show green (easy) to red
  (hard) by their level against yours, grey only for those too low to give experience; selecting one keeps its colour.
- [ ] Suppression fields (fight mode, 2026-11-19): walking from a city into the wilds (and zoning in) tells the district's
  suppression line ("...75%..." and the like) once at each change; compare where and how the original shows it (a screen
  text rather than a chat line is likely). Attacking a player standing in a district of more suppression first says so.
- [ ] Nano stacking (NAN-041, 2026-11-19): casting a weaker buff of a line already running stronger (on yourself or a
  team mate) says a better program is running and nothing is cast; recasting the same buff to refresh it still works.
- [ ] Natural weapons (CMB-016, 2026-11-19): a creature with weapon points that fights with its own weapons (Engineer
  Automatons, cleaning robots at Arete Landing) swings its own attack animation, not the generic unarmed push.
- [ ] NPC heads (2026-11-20): Pamela Borroel in Arete Landing's shop has one blonde head, with no dark hair or black
  wedge through it; other NPCs' heads unchanged.
- [ ] Morphed bodies (RND-142 taken out, 2026-11-20): a polymorphed character shows the creature's body and face alone,
  no human head or face on it.
- [ ] Icon time text (CMB-023, 2026-11-19): after a special or a nano, the Actions window tile and the nano programs'
  icon show the yellow time left (" 9s", then minutes over 60 s), as the shortcut bar does.
- [ ] A sky flash with a negative lower radius on a usual character: its foot about half as wide as before (0.25 for 0.5).
- [ ] A buff whose mesh stands at the feet (flag 0x200) on a creature or character of Scale above 100: the mesh is that much bigger.
- [ ] A fire effect of template 2202/2203/2207/2208 (rage flames): flames come in uneven small bursts, about as many as before.
- [ ] A spiral buff (Spiral2, e.g. template 71108) on a character at Scale 100: as before; on a scaled or large-torso body: wider and taller in proportion.
- [ ] Sneak (/sneak) and walk backwards: the legs move in reverse; forwards they move as before.
- [ ] Walk over hilly ground outdoors and up to buildings: the character keeps to the ground as before, no sinking or floating.
- [ ] Arete Landing's Wounded Dockworkers: they lie and breathe (the idle loops), no frozen pose.
- [ ] Open the bank and a bag; drag a bank item onto the bag's window: the line about bank items shows, the item stays in the bank.
- [ ] Try to equip an item with a profession or side it refuses: the refusal line names it.
- [ ] Knowledge window: fill all 30 cells, drop one more item on a full cell: it lands in a new sixth row and the board scrolls.
- [ ] Chat window menu, Rename Window: the box shows the prompt over a field with the name, OK/Cancel; typing the other window's name and OK brings the box back with the "already exists" prompt.
- [ ] Planet map: zoom in twice, close and reopen it (and restart the client): it opens at that level.
- [ ] Research window: hover a goal with requirements: the Requirements part lists the criteria with no "Wear:" or "Use:" heading.
- [ ] Outdoors on a steep slope, swing the camera down into the hill: it rests on the ground without being pulled in towards the character, and the ground does not vanish (no sky showing through it).
- [ ] Open the control center's Social menu, drag "Bow" onto a hotbar slot: a macro "bow" sits there and pressing it bows; a plain click on Bow still bows.
- [ ] With a chat window's output set to the team or organization channel (/ch), type /voice heal: the line shows in that channel and the others in it hear the voice; with no output group it is still said in the vicinity.
- [ ] Swim in water deep enough to swim and type /wave: the game says it cannot be done while swimming and no emote is sent.
- [ ] Shift-click a name in a chat line: "/tell name " is typed; Ctrl-click the same name: its tell window opens.
- [ ] Play an evening with the chat open: no garbled line shows up (one would mean a packet the client reads with the wrong layout).
- [ ] On a battlestation, type /afk: the character leaves the battle (the server takes it out as with the end box's button).
- [ ] Right-click a chat window in the friends list, untick "Deactivate On Send", type a line and press Enter: the bar keeps the cursor for the next line; ticked again, Enter gives the keys back to the game.
- [ ] With a character whose original layout has a second chat frame (Window3 and its tabs), log in: that frame opens at the original's place.
- [ ] In the option panel's sound page change the battle music mode, then start a fight: the battle music follows the new setting without a restart.
- [ ] With a character the original has played with the planet map or mail window moved, delete that window's place from layout.ini and open it: it opens at the original's place.
- [ ] A hit with a deform effect (the hit templates of kind 3001) ripples the target's body in a fine, fast pattern, not a slow wave up the body.
- [ ] A buff with a shield shell keeps its texture pattern on the body when the character turns.
- [ ] A mode-2 stars effect (template 13000) flickers through its colours, groups of stars changing together.
- [ ] A mode-3 stars effect circles its point clockwise seen from above, stars bobbing up and down and flickering.
- [ ] An effect built on a repeating toggle (kind 3036 with flag 0x400, no vehicle flag) keeps replaying its child while it runs.
- [ ] Outdoors under thick clouds (a stormy area) the ground is lit as brightly as under a clear sky of the same hour; the fog still greys it.
- [ ] A mode-0 suns effect shows eight halos two units above the character, turning, some clockwise and some anticlockwise, one still; check the sense of turn against the original.
- [ ] Gain an alien level: the "alien experience" line tells the full amount gained.
- [ ] Crawl with a pistol and a rifle drawn: the weapon idles and fires in the crawling poses.
- [ ] Stun a walking or chasing creature: it stops at once.
- [ ] Start a fight with a weapon whose template has no start animation: the character plays idle-stand once.
- [ ] Click the right target button with an enemy selected: the fight starts.
- [ ] A character with more than six buffs running: every buff's effect shows, and the frame rate holds.
- [ ] Walk from a suppressed district into a PvP one (e.g. a land control area): the suppression line, then about 60 s (15 s outside land control) later "grace period ended"; walk back: disgrace for 60 s and its ending line
- [ ] In a playfield that sends a fight-mode update (Pandemonium's areas), the log has no "fight mode update dropped" line and the suppression line follows the change
- [ ] Die, wait over three minutes without touching anything: no "Auto-away"; alive again, three idle minutes later it goes away as usual.
- [ ] Level up: the new-IP button stands near the lower right; a click opens the skills window and the button goes.
- [ ] Take off on a hoverboard/Yalmaha (and watch another player take off): a brief pale burst of streaks fans upward at the body, then is gone.

## The performance overlay's hitch (2026-11-20)

- [ ] **1** With the performance overlay up (`/perf`), the frame graph has no spike every second and the "1% low" sits
  near the average frame time, not at about twice it. Opening the overlay no longer freezes the game for half a second.

- [ ] **1** Walk into a crowded place (a city, Arete Landing's shops): characters coming into sight no longer freeze the
  game for a moment, and their clothes and skins look as before (compressed ahead now).

- [ ] **1** Type `/` in the chat: the command list still offers the script files (from the client's `scripts` folder and
  the original's beside its `Prefs`), and a script made while playing shows within five seconds. The frame rate with the
  chat window up is about what it is with it closed.

- [ ] **1** Open the skills window and play with it up: the frame rate stays about what it is with it closed. Raise a
  skill with +, open and fold a group, press Suggested IP distribution: the values, colours and the list follow at once.

- [ ] **1** Hand an NPC a quest item through its trade bar and press V: once the NPC has it, the bar is empty, and the
  reward that comes is in the inventory, not in the bar.

- [ ] **1** Skills window: the eleven group buttons stand one under another (Abilities ... Disabled / Legacy); a press
  opens a group's rows under its button and another press folds them away again.

## The tester's launcher report (2026-11-21)

- [ ] **1** With a game folder older than the dimension (the list says "(needs a patch)", PLAY shows PATCH), press
  PATCH: Windows' consent box comes; Yes starts Funcom's patcher and the launcher closes; No closes the launcher too,
  and a "Modern Anarchy Online: Patch" box says the permission was not given.
- [ ] **1** Launcher, SETTINGS: every page's text reads clearly on your screen, the window is solid (nothing of the
  launcher's picture shows through), and the faded window-size fields (borderless mode) are still readable.
- [ ] **1** Launcher, SETTINGS, GUI: "Anarchy Online folder" is the first group; Browse to another copy of the game and
  OK: the launcher starts again with it (its version in the title), and the next start keeps it.
- [ ] **1** Launcher, SETTINGS, Display (Visual before 2026-12-24): Run In Window without Borderless, Predefined the monitor's own size (or Custom
  larger than the screen), OK, PLAY: the login and the game windows fit above the taskbar with their title bars on the
  screen; dragging a corner resizes from that corner without the window jumping. Again with the taskbar on the left
  (or set to hide itself): the window fills the free area beside it, no strip lost and nothing under the taskbar.
- [ ] **1** Run In Window: move the game's window somewhere, quit, start again: the login's and the game's windows open
  there. Move it onto a second monitor, quit, unplug or turn that monitor off, start: the window opens centred.

## The tester's bugs of 2026-11-21: movement, doors, others, casting

- [ ] **1** With `camera_mode = lock` (and again with rubber and trail), hold the right button and swing the mouse
  quickly left and right, then stop: the character turns exactly with the mouse and stops when it stops; the camera
  stays behind it (lock) or comes round behind it (rubber). Let go and drag again: no jump or drift at the new drag's
  start. Up and down tilt the camera. Pressing the right button without moving turns nothing.

- [ ] **1** Stand in a busy place (Arete Landing, Old Athen's square) and watch other players run past: they move
  smoothly the whole way, at about the pace they really run, with no jump every few seconds; they run while they move and
  stand idle when they stop, with no burst of running on the spot. A player who turns while running curves smoothly.
- [ ] **2** A player already running as they come into sight runs on (not standing until their next message).

- [ ] **1** Cast a program that takes a second or more (a heal, a buff with a cast time) at yourself and at another: your
  character works it with both hands for the whole cast, then releases it (towards the target, or into itself); watch
  another player cast too. Commanding Presence and other programs the original casts at once show nothing, as there.

- [ ] **1** (The tester's "dropped back to character select when a door opened in battlestation area".) Walk through
  the doors of a battlestation's area again; if the game drops to the character list, send `game-log.txt` (and the
  chat log): its last "door ... opens" line, the "connection ended in playfield ..." line's time and any "can't follow the
  redirect" line say which door and what came of it.

## The tester's sound settings (2026-11-21, branch `fix/sound`)

Options menu → the option panel's Audio page, in the game with music and effects playing (a district with music, a few
steps run, a fight).

- [ ] **1** Slide "Master volume" to 0: everything goes quiet (effects, music, voices); back to 100: it all comes back.
  Slide "FX volume" down: footsteps, shots and ambience get quieter at once; untick "Sound FX": they stop, the music goes
  on. Slide "Music volume" down: only the music gets quieter; untick "Music": it stops; tick it again: it comes back
  within a moment (the next district check).
- [ ] **1** Change a few of them, quit and start again: the panel shows the values set and they are what is heard
  (`prefs.xml` is beside `mao.ini` and holds them).
- [ ] **1** Untick "Sound on/off": effects, ambience and music all stop; tick it: effects come back at once and the music
  within a moment. Untick it, quit and start again: the game starts silent (no music on entering).
- [ ] **team** With Notum Wars: tick "Team channel" under "Hear voices from", have a team mate `/voice heal`: it is
  heard; untick it: not heard. With "Vicinity" ticked, a `/voice` said nearby is heard. Pick "Your voice: Military" and
  `/voice heal`: the military line plays (if your breed and sex have one).

## The tester's interface bugs (2026-11-21, branch `fix/interface`)

- [ ] **1** Drag the chat window down over the bottom of the screen: it covers the control center's buttons (the menu
  row, the target buttons, the rollup) as it covers its wings and strips. The buttons still work where nothing covers
  them, and a menu a button opens shows over the windows.
- [ ] **1** In the option panel (Options menu), set "Number of shortcut bars" to 3: two more bars appear, stacked up from
  the bottom left (or where the original's prefs had them). Tick "Lock shortcut bars": a bar's strip no longer drags.
  Untick the hide/show box: the bars go; tick it: they come back. Restart: the number and the lock are kept (`mao.ini`).
- [ ] **1** A fresh start, the Action window never opened: the first bar's Start Combat, Walk, Sit and Suspended
  Animation show their icons. Drag a nano program onto a bar: its icon shows. Use up a stack that is on a bar: the
  icon stays.
- [ ] **1** Point at a grid terminal, a mail or market terminal and a door: the pointer is the blue arrow with the
  cog beside it and both mice under it (left and right do the use). Point at oneself: green arrow; at a hostile monster:
  red; at a friendly NPC: blue (a talking one with the speech bubble on the right). Hold Shift: the eye on the left. Over
  a window the pointer is the plain one again.

## The tester's lamp halos (2026-11-21, branch `fix/lights`)

- [ ] **1** Old Athen, by the Dreadloch Arms & Gear sign (about x 410, z 380), day and night: each street lamp has a soft
  round glow centred on its head, with no pale rectangle or straight edge round it, and the glow does not flicker or
  jump about. The same at Jobe Research's lamps and a whom-pah's or a tower's beam.

## The nano programs window (2026-11-21)

- [ ] **1** Nano programs window: the school buttons flow in rows across the window (two rows when it is narrow), and
  widen or narrow with the window. Its "i" button shows As a list, Show the hidden ones, Order (by name, the other
  columns, ascending or descending) and Close Window; each works as from a right click on the window's empty part.
- [ ] **1** Chat bar: type `/`: the command list sits on the bar, at most 15 rows; the wheel and its bar scroll it,
  the row under the pointer lights, a click puts `/command ` in the bar with the keys still in it.
- [ ] **1** Drag the health, nano, experience and alien experience bars and the compass somewhere else, play a minute,
  quit, start again: each is where it was left. Put the compass near the bottom edge too (it was pushed up at start).
- [ ] **1** Press PLAY in the launcher: the login window comes up with the hall drawn, no white box first; logging in
  and going to the character list shows none either.
- [ ] **1** Zone a few times (a Whom-Pah, a door into a building, a grid exit): no red box where your character stands
  as the new playfield appears; your character is there in its clothes from the first picture.
- [ ] **1** Borealis by day and night: the mountain ring stands on the horizon the right way up all round, the sky is
  clear above the city (no dark band over it), the moons where they were.
- [ ] **1** A new settings file starts with the locked camera. In a shop interior (Borealis's basic weapon shop) with
  camera_mode lock or rubber: the camera stays behind the character; with trail it goes to the room's camera points.
- [ ] **1** The side column (wear, NCU, nano programs, team, faction): every page the same width, one under the other,
  none over another; the grip under a page makes it taller and the pages under it move down.
- [ ] **1** Nascense Frontier's edge (near x 685, z 1980): no black "Brink" band; the ground ends at the brink.
- [ ] **1** With a pet following you as you run and turn: its name tag rides steady over its head; the same for other
  players' tags as they run past, and the floating numbers of a fight over a moving target.
- [ ] **1** Cast a nano that takes a second or more, standing still: the character gathers, releases and stands again,
  never lying on the ground; the buff bots of a city square stand between their casts.
- [ ] **1** Jobe Research and a Shadowlands playfield, day and night: the vortex in the sky fades evenly, no pale
  sheets with straight edges; its flare glows without wedges.
- [ ] **1** Zone with a bag's window open: every container window closes. Open the bag again, then use a Shadowlands
  key from it on a Statue of Transit or a garden statue: you are taken in.
- [ ] **1** A Shadowlands garden key (or the Temple of Three Winds key) inside a bag: take it up from the bag's window and
  right-click (then, another time, left-click) its statue: you are taken in. A usable item in a bag (a stim, a
  recharger) right-clicked in the bag's window is used there and stays in the bag.
- [ ] **1** Nascense Frontier by day, against the original's shots: the vortex a pale blue-white swirl melting into the
  sky round the sun, no dark blue disc or black edges; far land hazed light blue, near land clear. On Rubi-Ka the
  distance hazes only lightly.

## Each character's own preferences (2026-11-23)

- [ ] **1** Enter the game with one character: `chars/<its id>/` appears beside `mao.ini` holding copies of
  `layout.ini`, `sizes.ini`, `open.ini` ... (the log says which files it started from). Move and size a few windows,
  pin one, change the side column, log out. Enter with a second character: its windows stand where they all stood
  before, not where the first character left them. Move them elsewhere, log out; each character finds its own
  places at the next start.
- [ ] **1** Shortcut bars per character: on one character put something new on a bar, show a second bar from the
  option panel (Number of shortcut bars) and lock them; log out. A second character starts with the bars as they
  all were before, one bar, unlocked (or as `mao.ini` had them). Each keeps its own bars at the next start;
  `chars/<id>/character.ini` holds `hotbars` and `lock_hotbars`.
- [ ] **1** Options per character: on one character turn on "Show Fight Target's NCU" and "Show Target's Target" in
  the option panel; log out. A second character has no fight target NCU window (its own option, off as before) but
  has target's target on (the account's). Each keeps its own fight target NCU setting at the next start;
  `chars/<id>/prefs.xml` holds only the character's values, `prefs.xml` beside `mao.ini` the account's.
- [ ] **1** Pet names and bag names per character: on one character rename a pet and a backpack; log out. A second
  character has its own pet and bag names (those all shared before). `chars/<id>/` holds `petnames.ini` and
  `backpacks.ini`.
- [ ] **1** One ignore list for all characters (2026-12-19): on one character `/ignore` someone; log out. A second
  character ignores them too (`/ignore list`), and un-ignoring there un-ignores them for the first. Names ignored on
  either character before are on the one list: `ignore.ini` beside `mao.ini`, the old `chars/<id>/ignore.ini` files
  renamed `ignore.ini.merged`.
- [ ] **1** Keys per character: on one character change a key in the option panel (say Jump); log out. A second
  character still has the key as it was for all before; change another key there. Each keeps its own keys at the
  next start, and `chars/<id>/character.ini` holds a `[keys]` section. A character whose keys were rebound in the
  original client still gets those (the log's `keys:` line).
- [ ] **1** Pet window and bars per character: on one character turn off the pet window's buttons and "Remember
  Pet Names", switch to fixed rows, and switch between shortcut bars and smart hotbars; a second character has
  them as they were.
- [ ] **1** Hidden nano programs, knowledge board, corner map and tips per character: on one character hide a nano
  program, drop an item on the knowledge board, move and size the corner map, and tick "Do not show this tip
  again" on a tip; a second character has none of that (only what all shared before). Disabling all tips on one
  character disables them on the other too (the account's).

## Clicks and held keys (2026-11-25): to try by hand, with a real keyboard and mouse

From the review of every click against the original (`docs/INTERACTIONS_ORIGINAL.md`). **A script cannot stand in
here**: the scripted steps `sclick@`, `cclick@` and the picture's `MAO_CLICK_KEYS` hand the held key to the
interface themselves, which is how the keyboard's Shift and Ctrl went unseen until 2026-11-24. Every Shift or Ctrl
click noted above as tried by script is untried for a real keyboard and is listed again here. One character is
enough unless said.

**Items (inventory, wear window, bags, bank)**
- [ ] **1** Shift + click on an item in the inventory, on a worn item, on an item in an open bag and in the bank:
  its info page each time, and the item is not taken up. Shift + click on the same item again: the info window
  closes. A third time: it shows again.
- [ ] **1** Ctrl + click on a single item (not a stack): it is taken up like a plain click. Ctrl + click on a stack
  without moving the mouse: one of it is in hand (the split; see "The ten questions" below for the count by the
  mouse). Ctrl + Shift + click on a stack: the same.
- [ ] **1** Take an item up, then Shift + click on an empty cell: the item is put there and no info page opens.
- [ ] **1** Take an item up, then right click on an empty cell of the inventory, beside the cells of a wear page,
  and on an empty cell of a bag: each time the item is back in its place and no menu opens.
- [ ] **1** Take up something that cannot be worn in the right hand (a ring, a tool) and click the Right Hand place:
  the refusal's line is said and the hand is empty, the item back in the inventory.
- [ ] **1** In a bag: take an item up and right click another item of the same bag (a tool on what it works on):
  the one is used on the other; with Shift held the item only goes back.
- [ ] **1** With an item in hand (from the inventory, then from a bag), press Escape: it is back in its place.
- [ ] **1** Hold the right button on an item for a third of a second: its menu (Look At, Create Reference, Delete;
  Lock on a worn item). A short right click uses or wears it. Shift + right click is a plain use too.
- [ ] **1** With an item in hand: right click on another item (used on it), Shift + right click on another item of
  the inventory (the tradeskill combine).
- [ ] **2** With a trade open: Ctrl + right click on an inventory item puts it into the trade.
- [ ] **2** Inspect another character: Shift + click on one of their items shows its info; a plain click does not.

**Nano programs, NCU, actions, shortcut bars**
- [ ] **1** Shift + click on a nano program: its info, and nothing is cast. A plain click casts.
- [ ] **1** Hold the left button on a nano program without moving for a third of a second: it is in hand; let go
  over a bar's slot and it is a shortcut there. A quick press that slides a few pixels casts instead of dragging.
- [ ] **1** The same two for an action in the Actions window (Shift + click: info; a hold takes it up).
- [ ] **1** On a shortcut bar: a click uses the slot, Shift + click shows the info (nothing for a macro), a hold of a
  third of a second takes the shortcut up; with the bars locked the hold does nothing and the click still works.
- [ ] **1** Right click on a bar's end strip (where the page number is): the bar turns upright, again and it lies
  flat; not while the bars are locked. A double click on the strip does nothing. A locked bar still moves when
  dragged by the strip.
- [ ] **1** Drop a nano on a filled slot of a locked bar: the shortcut that was there is in hand.
- [ ] **1** NCU window: right click on one of your own running nanos: "Deactivating friendly timed nanoprogram." and
  the nano goes. On a hostile one (get debuffed by a monster): "Can't remove hostile timed nanoprogram." and it
  stays. Hold the right button on a nano: a menu with "Look at". A plain left click does nothing; Shift + click
  shows the nano's info.
- [ ] **1** With `/setoption ShowNanoTargetNCU on`: in the target's NCU window a plain click does nothing and
  Shift + click shows the info.

**Info window, missions**
- [ ] **1** In the mission journal click a mission: its page; click the same one again: the info window closes.
- [ ] **1** In the info window follow a link, then the same link again from the page (back, and click it): the
  window stays open (only a request from outside closes it).
- [ ] **1** At a mission terminal: click an offer (selected, its place marked on the map), click it again (not
  selected, the mark gone, Accept dead); Shift + click an offer: its page, the selection unchanged.

**Tabs and Escape**
- [ ] **1** Take a tab up by the right button (a dock window's, a chat window's) and press Escape: it stays where it
  was.
- [ ] **1** Escape with windows open and an item in hand: the item goes back and the windows that close by Escape
  close in the same press.

**The world** (these read the keys on their own and did see a real keyboard; listed to be sure)
- [ ] **1** Shift + left click on a character and on a terminal: the info page. Ctrl + left click on a monster while
  fighting another: the fight goes to it.

## The ten questions settled as the original has them (2026-11-25): to try by hand

After the user's answer ("Yes, as the original") to the click review's questions. Nothing of this was tried in the
game; none of it can be tried by a script (the pointer is moved by the client itself in the first, and the others
are about real key and button timing). One character unless said.

**Splitting a stack**
- [ ] **1** Hold Ctrl and press the left button on a stack in the inventory (do not let go): nothing shows yet. Move
  the mouse a little to the right: a yellow number stands where the button went down and the pointer stays there;
  the number goes up about one for each pixel moved, down again to the left, never under 1 and never over one fewer
  than the stack. Let go: that many are in hand; put them on an empty cell: a new stack of that many.
- [ ] **1** The same on a stack in an open backpack. On a stack of two: the number stays 1.
- [ ] **1** During the count let go of Ctrl, then of the button: the split still happens. Press Escape during the
  count: nothing changes (the original has no way out but the release; with the split in hand Escape puts it back).
- [ ] **1** If the pointer runs away from the stack while counting instead of staying put, say so: the client asks
  the window system to put it back after every move.

**Menus**
- [ ] **1** Right click on an empty cell of the inventory, beside the cells of the wear window and of the Inspect
  window, on an empty cell of a bag and of the bank, beside the programs in the nano programs window, beside the
  nanos in the NCU window, beside the rows of a shop's lists, on the Stats window, on the target's NCU window and
  on the playfield map: nothing opens anywhere.
- [ ] **1** The menu button at the left end of each of those windows' titles opens the window's own menu (List Mode
  and Auto Arrange, Labels On Top, the Stats bars, List Mode and Hostile Only, Show buttons), with "Close Window"
  last. For a window docked in the column, the menu button of its header does.
- [ ] **1** NCU window: hold the right button on a nano: the menu has "Look at" only.
- [ ] **1** Chat window's menu: it ends at "New Window"; no "Move to ..." entries. A chat tab still moves by the
  right button let go on it, then a click where it is to go.

**Docking**
- [ ] **1** No window has a dock button in its title. Open Stats and Faction as free windows: each has its tab in
  the title row; take the tab up with the right button and put it down on the column at the right edge: it is a
  page there. Hold the right button on the page and put it down in the open: a free window again.
- [ ] **1** A pet window that was docked before this change comes up as a free window.

**Tips**
- [ ] **1** Rest the pointer on an inventory item: after about half a second its tip, right of and under the pointer
  (left of it in the right half of the screen, over it in the lower half). Move within the item: the tip stays
  where it is. Press a button: it goes, and comes back only after the pointer has moved and rested again.
- [ ] **1** The same tip on an item in a bag, in the bank and on a corpse: the name in its rarity's colour, then the
  item's values (no "QL n" line and cut description as before).
- [ ] **1** Nano programs window: a program's tip is its info page's body (nano cost, NCU, duration, what it
  changes, the description) without its name line, "Skill to use" and requirements.
- [ ] **1** NCU window: a running nano's tip: its name; "Friendly" (or "Hostile" in red, "Team" in green); "NCU
  usage: n"; "Remaining: hh:mm:ss"; "Modifies:" and what it changes. The time in the tip moves on about once a
  second while the pointer rests.
- [ ] **1** Shortcut bar: a slot's tip is the name alone (in the rarity's colour for an item), a macro's its name
  with its command under it.
- [ ] **1** An item with a nano it casts (a nano crystal, a stim): its tip has no "Cast ..." line, its info page has.

**Chat keys**
- [ ] **1** Not typing, Alt+Enter: the chat's input line opens, as with Enter. The window does not change its mode;
  F11 does, and the options window (F10) and the launcher's page.
- [ ] **1** With two chat windows that take text: type in one, press Alt+Enter: the typing is in the other (the next
  by its name); Alt+Shift+Enter goes back. What was typed stays with its window when the two are separate windows.
- [ ] **1** In an empty input line press Tab: a list of the channels the window can talk to opens over the line, the
  current one ticked; pick another and the next line goes there. Ctrl+Tab opens it with text in the line too. Tab
  never moves the typing out of the line.
- [ ] **1** Type "/" and some letters: the client's own list of commands still shows (kept; see the review's head).

**World and maps**
- [ ] **1** Middle button on the world: nothing (the camera stays). Numeric pad 5 resets the camera.
- [ ] **1** Planet map: turn the wheel: the map moves up and down a little and does not zoom; nothing when the whole
  level fits the window. Double left click on a town: one level closer with that town in the middle. Double right
  click: one level further. "Zoom in" at the closest level and "Zoom out" at the furthest are greyed. After a
  button's zoom the character is in the middle. No coordinates are written at the lower left.
- [ ] **1** Drag the planet map with the left, then the right button: it moves faster than the mouse (1.5 times).
- [ ] **1** Playfield map: a right click on it opens nothing; "Show buttons" is on the title's menu button.

**Buttons**
- [ ] **1** Press a check box (options window, any window with one) and hold: it flips as the button goes down, not
  when it comes up. The same for a radio button, the pin in a window's title, the title's menu button (the menu
  opens on the press) and a column page's roll and close buttons.
- [ ] **1** Press an ordinary button (Accept in a trade's window is NOT to be pressed in a test: use Close or a
  dialog's Cancel), hold it for two seconds, let go on it: it acts. Press it, move off it and let go: nothing, and
  the button stops looking pressed while the pointer is off it. Press, move off, move back, let go: it acts.
- [ ] **1** Perk window: a perk line's button acts as the mouse button goes down.
- [ ] **2** Player trade: type credits and press Enter: the typing ends and nothing is sent at once; the other side
  sees the amount about a second after the last key. Press Accept right after typing: the amount goes first.

## The looks options (2026-11-25): helmet, shoulder pads, social tab, PvP title

`visualflags.rs`. With the game log open (`text command 0xa6 (<number>)` is each change sent):

- [ ] **1** Wear a helmet. Options (F10), Equipment: untick "Helmet visible": the helmet goes and the head shows;
  tick it: the helmet is back. A second character nearby sees the same.
- [ ] **1** The shoulder pad boxes, with pads worn: right, left, and the two doubled ones.
- [ ] **2** Log out and in: the boxes show what was set (they follow the server's stat 673, not the settings file).
- [ ] **2** The social tab on, with something worn on the social page: the social clothes show; off: the combat
  ones. While a creature fights you the box goes back and the chat says the original's line.
- [ ] **3** Character page, "Display PvP title": each choice sends a number with bits 7 and 8 changed.
- [ ] **3** `/rp` still turns its mark over, and the boxes keep their state after it.

## The Pets menu (2026-11-25)

- [x] **1** (the user, 2026-11-25) Make a pet (an engineer's or a bureaucrat's): the control center's menu (the Actions menu in the
  original's skin, the Other menu in the AOU skins) gets "Pets", and in it "Pet Info" opens the pet window.
- [ ] **2** Terminate the pet, or let it die: the entry goes. Zone with a pet out: it is still there after.
- [ ] **1** The pet window beside the original's: the "Pets" tab in the title row, the chevron button (its menu:
  Show buttons, Fixed Pet Buttons, Remember Pet Names), the pets from the top, a row of empty cells under a
  pet that has a program running, the window sized small.
- [ ] **2** (the log, 2026-11-25: the server told the healing pet's nano after its heal and at each step back
  up; whether the bar was seen to move was not said) The nano bar: with a pet that casts (a meta-physicist's or
  a bureaucrat's), does the thin blue bar under its name fall and rise with the pet's casting? It is full until the server tells the pet's nano; with an
  engineer's robot it may stay full for good (the server told nothing of the robots' nano in the capture).
  `MAO_PET_NANO_LOG=1` writes each number told into `game-log.txt` (`pet nano: ...`).
- [ ] **2** A healing pet's row stands under an attack pet's: bars and buttons in line.

## A locked item's time (2026-11-25)

- [x] **1** (the user, 2026-11-25, the inventory) Use a recharger or a stim with the inventory open: the yellow
  time on its stack counts down each second and goes at nothing, the icon's fade running with it.
- [ ] **1** The same on a recharger in an open bag.
- [ ] **2** Cast a program with the nano programs window open: the time on the programs counts down.

## The mission tracker and the terminal's marker (2026-11-25)

- [x] **1** (the user, 2026-11-25: "tracker works") `/tracker` with missions held: the list has each once;
  picking one says the upload's lines and the waypoint moves; the summary's place, time left and reward agree with "Look at Mission".
- [x] **1** (the user, 2026-11-25: "button works") The Team menu's "Mission Tracker" (AOU skins) opens the
  tracker and closes it again, lit while open.
- [ ] **1** The steps of each kind of terminal mission (kill, find item, find person, repair, bring back an
  item): does each line say what the mission wants? Only the kill and the bring-back kinds were in a capture.
- [ ] **1** A bring-back mission: the second step names the terminal's area and place in blue; the compass has a
  blue indicator in that area, and the planet map, the corner map and the area map a blue dot at the terminal.
  Does the item go back at that terminal (and at another)?
- [ ] **2** A story mission (from a character, not a terminal) in the tracker: its steps and place.

## Links in the chat (2026-11-25)

- [x] **1** (the user, 2026-11-25: "links work now"; which kinds were tried was not said) A click on an item's
  link in a chat line opens its info page; on a name it starts a tell; on a
  channel's name in brackets it picks the channel. The right button on a name opens the name's menu. The same in
  a tell window.

## The search bar (2026-11-28)

- [ ] **1** Ctrl+K opens the bar over the game and the letters go to it; Esc, Ctrl+K again and a click on the world
  each put it away. With the chat's line being typed in, Ctrl+K does nothing.
- [ ] **1** "inv" and Enter shows the inventory; "pm" the planet map; the keys written beside the windows are
  the ones that open them.
- [ ] **1** A nano program by part of its name: Enter runs it (as its icon would), Ctrl+Enter shows its description.
- [ ] **1** A carried item: Enter shows its description, Ctrl+Enter uses it (a bag opens). An item in the bank or on
  another character says where and when it was seen.
- [ ] **2** A setting of the game's (an AOU skin): Enter switches an on/off one and a chat line says so; is the
  change in force at once, and is it still there after a restart? Ctrl+Enter opens the Preferences at its page.
- [ ] **2** "vsync", "interface scale": this client's settings, switched or put on the chat line as `/setoption`.
- [ ] **2** A command ("away" finds `/afk`), a friend (a tell starts), an emote (done at once).
- [ ] **2** A place on the planet map: the map opens with the playfield in view at each zoom level.
- [ ] **2** The mouse: a row under the pointer is chosen as the pointer moves, a click does it.

## A controller (2026-11-28)

- [ ] **1** `mao-client controller` with a pad plugged in: is it named, and does each button and stick show under
  its right name (South is A on an Xbox pad)? On Windows, does it read anything in a console at all?
- [ ] **1** In the game: the left stick walks and steps sideways, the right stick turns the character (the camera
  comes round behind it) and looks up and down. Are the speeds right? Letting go of the stick, does the character
  keep its new heading?
- [ ] **1** A jumps, B closes windows, X attacks the target, Y uses it; the bumpers and the pad pick targets; the
  left stick pressed runs on by itself and the right one goes to first person.
- [ ] **1** Right trigger held: the line shows over the shortcut bar, and the pad and X, Y, B, A press slots 1 to 8.
  Left trigger: slots 9 and 10, the target's info, walk or run, and the right stick zooms.
- [ ] **1** View (Select) held: the wheel; pointing and letting go opens the window and pointer mode is on.
- [ ] **1** Pointer mode: the pointer follows the left stick at a usable speed; A clicks a button in a window and
  drags a window by its title; X opens a right-click menu; the right stick scrolls a list; A on a creature in the
  world selects it and X uses it; B goes back to playing.
- [ ] **2** Flying: the right stick up and down pitches the vehicle.
- [ ] **2** The window not in front, or the controller unplugged while walking: the character stops.
- [ ] **2** A Steam Deck (Game Mode, added as a non-Steam game): the sticks and buttons play, the trackpad is the
  mouse, and the Deck's keyboard types into the chat and the search bar.
- [ ] **3** A PlayStation or a Switch pad: the buttons by their places.

## The implant designer and twinking guide (2026-11-28)

- [ ] **1** `/implants`: the window reads the game's implants (a second or two the first time) and shows thirteen
  places. A cluster picked in a place: the requirement beside it is the one the game shows on that implant at that
  quality (compare with an implant you own or one in a shop).
- [ ] **1** A requirement is green when you meet it and red with your value when not. Wearing implants now: are
  the values "you" those of your character without them (take one out and compare)?
- [ ] **1** Totals: "Without" is your stat with your implants out, "With the set" what the Skills window would
  show with the set in. Check one skill after really putting an implant in.
- [ ] **1** Twinking guide: the first round's qualities are ones you can really put in with empty slots; a buff's
  number raises them.
- [ ] **2** The design is still there after the window is closed, and after a restart; another character has its own.
- [ ] **2** A refined implant (201 and over) asks a title level.
- [ ] **1** The menus' "Implant Designer" under "Skills" (both skins) opens the designer and closes it again, lit
  while it is open.

## Nano programs refused that should run (2026-11-28)

- [ ] **1** An Engineer's (or another pet profession's) program for a pet is run and the shell or the pet comes;
  no "NCU error: Better nano program already running".
- [ ] **1** A buff weaker than one of its own line that runs is still refused with that line (the rule itself).

## Find in the inventory and the bank (2026-11-28)

- [ ] **1** The inventory's menu (the button left of the title) has "Find": a line comes over the items, and the
  letters typed go to it. An item by part of its name is framed and stands first; the others are faint.
- [ ] **1** A bag that holds a thing looked for is framed in gold with how many, and the line names it. A bag never
  opened has a question mark; "Look into them" opens them quietly and the marks follow.
- [ ] **1** Emptying the field, Escape, the x or the menu's entry again: every item is back in its own cell.
- [ ] **1** While the line is up an item can still be used, taken up and moved to the wear window; let go on the
  inventory it is given no new cell.
- [ ] **2** The bank's menu has "Find" too. A bag in the bank: can it be opened there? Once it was, is what it holds
  found (gold frame), also after a restart, and by `/find`?
- [ ] **2** List mode: the rows found first, in the marks' colours.
- [ ] **1** With the line up, and after it is put away, the inventory's and the bank's window are the size they
  were: no wider, no taller, however long the line of what was found is.

## Bags taken out of the bank (2026-11-28)

- [ ] **1** A bag taken out of the bank (right click on it there): no window opens by itself. Used from the
  inventory, its window opens; its close button and a second use both close it, and it stays closed.
- [ ] **1** Right after such a bag came into the inventory, "Find" in the inventory already knows what it holds
  (a gold frame, no question mark).

## Trees seen from afar (2026-11-29)

- Rubi-Ka, a wooded place (West Athens, Athen Shire): the trees a hundred metres and more off stand on their trunks; none is a crown in the air or a trunk in the ground. Walking towards one, it does not jump as it becomes the full tree (some eighty metres off).
- Nascense Frontier at 773, 1335, looking south-west and up: the great tree on the cliff (163 m off) stands upright.

## The Shadowlands' vortex (2026-11-29)

- Nascense Frontier (at 801, 1932 or in the ring of arches at 947, 1852), looking at the sun for two minutes: the vortex stays round the sun, its open side towards you, and turns about its own middle; no pale sheets with straight edges cross the sky.
- The other Shadowlands playfields with a vortex (Elysium, Scheol, Adonis, Penumbra, Inferno, Pandemonium): the same.
- Rubi-Ka (any outdoor playfield) and Jobe Research, looking out at the horizon and up: the sky as before, the horizon level, no hard-edged band down one side.
- The moons by night (Rubi-Ka): they stand a quarter of their orbit from where they stood before; a shot of the same place and hour in the original game settles where they belong.

## A Fixer's special bullets and a full inventory (2026-11-29)

- [ ] **1** A Fixer with a submachine gun in either hand uses Cluster Bullets or Homing Permorpha Bullets: they are used, with no "unable to perform this action" line. With no SMG in hand (or a rifle) the line comes as in the original.
- [ ] **1** Two free places in the inventory, a corpse with five items: click all five quickly. Two come in, the others say "Inventory full" and stay in the corpse.
- [ ] **2** The same with auto loot on (`/setoption auto_loot on`): a corpse with more items than free places fills the free places and says "Inventory full" once.

## Turning between the world's updates (2026-11-30)

- [ ] **1** At 144 fps (or the highest the screen takes), hold the right button and turn with the mouse, standing and running: the character and the camera turn smoothly, with no steps, and the running character does not jump sideways or back.
- [ ] **2** The same with the turn keys, standing and running; then stunned (or dead) with the right button held: the character does not turn on screen.

## Importing the original client's preferences (2026-11-30)

- [ ] Launcher, Settings, Files page: Import with the original's folder filled in asks first, shows Importing... and then what it took (66 characters and 91 account settings on the developer's computer, about 30 s)
- [ ] A character imported plays with the original's window places, docks, rollup area and chat windows, and its option settings (hotbars, NCU target windows, ...)
- [ ] Browse to a Prefs folder copied from another computer: the import finds it, and the windows come from the copy with the original's own folder renamed away

## The settings folder, backups and places that fit any screen (2026-12-02)

- [ ] Files page: Move to a folder... (a OneDrive folder) asks, moves, and the game plays with every window, bar and key as before; device.ini beside the old mao.ini holds the display settings
- [ ] A second computer: Move to a folder... on the same OneDrive folder offers Use the settings there; the game there has the first computer's windows and chat, at its own screen size
- [ ] A layout made on the 5120x1440 monitor, played on a 1920x1080 or a laptop screen: the windows by the right edge and the bottom stay by them, none off the screen
- [ ] Resizing the game's window, and changing the interface size: the windows, the shortcut bars and the corner map keep to their edges
- [ ] Back up... then Restore... from that file (in the launcher, no game running): the windows come back as backed up, the display settings stay this computer's
- [ ] An automatic backup appears in the list after a game start, none again after a start with nothing changed
- [ ] Restore while a game runs is refused with the reason
- [ ] The cloud folder away (OneDrive signed out): the Files page says so, and the game uses this computer's own settings

## The import's shortcut bars, macros and the rest (2026-12-02)

- [ ] An imported character's shortcut bars hold the original's actions, perks, nano programs and macros in the same slots and pages, with their icons; the primary bar and each bar's page and upright/flat are the original's
- [ ] An imported macro on a bar runs its line; /macro lists every character's macros once
- [ ] The no-bob camera, the effects switches and the view distance set in the original are set here after an import (Options window)
- [ ] The chat font size from the original; an ignored name's lines are hidden; the planet map opens at the original's zoom
- [ ] The inventory's items stand in the cells they had in the original

## See-through creatures (2026-12-04)

- [ ] Upper Scheol's Len-Dosa are faint see-through figures, as in the original
- [ ] A Redeemed or Unredeemed spirit is see-through; Arete's Garbage Fleas and Waste Collectors stay solid

## The social page's requirements (2026-12-04)

- [ ] A social suit whose level or skills the character lacks goes onto the social page; one for the other sex is still refused with its line

## Item modifiers at the item's QL (2026-12-04)

- [ ] An item between its kind's lowest and highest QL (an implant, a piece of armour) shows modifiers between the two in its info window and tooltip, the same numbers as in the original

## Room walls and baked light (2026-12-04)

- [ ] In a clan shop the diagonal walls are closed at every step: no slit with the outside showing through
- [ ] The steps of those walls look as in the original (here they show thin streaks of stretched texture: compare)
- [ ] The baked light on a shop's and a dungeon's walls falls as in the original: dark and lit patches in the same places
- [ ] Walking up and down a dungeon ramp, the floor has no seams or lighting jumps between cells

## Imported layouts from account folders (2026-12-04)

- [ ] Import a backup of the original's Prefs whose characters sit under account folders (`Prefs/<account>/Char<id>`): logging in with one of them shows its windows, docks, chat windows and shortcut bars where the original had them, not the default layout
- [ ] A character kept only under `Prefs/derived/Char<id>` still gets its layout
- [ ] A Prefs backup under another name (a .zip unpacked to `Anarchy Online Prefs`) imports from the settings' import button too, not only `mao-client prefs-import <folder>` (checked offline 2026-12-04: the user's backup, 40 characters, every one finds its frames, docks and rollup area; it holds no display size, so frames are placed as saved, unscaled)
- [x] (2026-12-04, the user: "the layout is correct now") Re-import, then log in with Fallacy (310401): its layout comes from the `9486bac5` copy (208 dock areas), not the `17d207a6` one run once on 2026-10-24 (a rollup area only), and the places saved in the session before (default layout) are gone

## Turning while running (2026-12-04)

- [ ] Run forward and turn with the right mouse button: the way you run turns with the body at once, no swing round; the same with the turn keys, and running backwards
- [ ] Other players see the turn where you made it (the server is told by the same messages as before)

## Modern water, smoke and steam (2026-12-04)

- [ ] A lake by day (Borealis, south of the whom-pah): the sky's clouds are mirrored in it, the bed shows in the shallows, the sun glints off it; no hard white rim along the shore
- [ ] The sea at a beach (The Coast of Peace): the island across the water is mirrored under it, and the mirror ripples as you move
- [ ] A waterfall (Borealis): streaked white water down the fall, the pool above it see-through
- [ ] Turning the camera: no mirror image sticks at the screen's edge or jumps as things come into view (the mirror is traced across the picture, so what is off screen cannot show)
- [ ] Under water the picture is the same as with the original look
- [ ] ICC's chimney smoke: dark, soft where it leaves the stack, lighter on its sunny side; the vents' steam as bright as before, soft against the ground
- [ ] Settings, Water and Smoke and steam set to Original: the picture is the same as before this change; switching back and forth takes effect at once (also `/setoption water original`, `/setoption smoke modern`)
- [ ] The frame rate at a sea view and in ICC is about the same with both looks (offline: up to half a millisecond a frame more at 1920x1080)

## Switching themes in the game (2026-12-04)

- [ ] In the client's own settings window switch the theme from `original` to `aou_cyt` and back: the control center at the bottom changes at once to the new skin's whole layout (CYT: the View / Team / Maps / Options / Skills / Implant Designer / AOU row and NCU / credits at the top; original: the item buttons under the wings and NCU / credits at the bottom), nothing of the old one left over (checked offline 2026-12-04 by `MAO_THEME_SWITCH`: the same pixels as starting in the theme)
- [ ] With the Skills window open, switch the theme: the window takes the new skin's look and the points you added but had not saved are still there
- [ ] With the option panel (Preferences) open, switch the theme: its pages and the Fixed keys tab are still there and the page picked stays picked
- [ ] The control center's own values (wings shown or rolled, the bars, AGG/DEF) are the same after the switch as before it
- [ ] With a mail half written (to, subject, text), switch the theme: the mail window takes the new skin's look and keeps what was written; the same with credits typed in the market deposit or in a shop / trade window, and with the LFT window's text and choices (info, laser target, research and tradeskill were checked offline: the same pixels as starting in the theme; mail, shop, trade, LFT and the login screens have no preview and were not)
- [ ] With an item in each tradeskill slot, switch the theme: both items and the share slider are still there
- [ ] Where the theme can be switched while the login, character select or limbo screen is up: the screen takes the new skin at once and a typed user name and password stay (if no switch reaches those screens, they simply open in the theme picked)
- [ ] Under aou_slim_cni (and aou_cyt, aou_translucent) the chat window's closed tabs (Combat, Chat) read in light grey; under original and built-in they stay black on the lighter tabs
- [ ] The compass stays at the screen's middle after switching between skins whose compass frames differ (original <-> AOU_CYT); a compass you dragged elsewhere keeps its middle where you put it

## Under water (2026-12-05)

Checked offline with `mao-client map 4873 --image` (Adonis Abyss) and `MAO_UNDERWATER=original|modern`, the camera on the sea floor (`MAO_CAMERA=2165.8,1554,64,2.2,0.6,-0.25` looks up at the surface, `...,63,10,0.6,0.9` down at the floor); `MAO_UNDERWATER_DEBUG=1..6` shows a part alone (1 the caustics, 2 no shafts, 3 the shafts alone, 4 no water between the eye and the world, 5 the sunlight, 6 the ambient). The offline picture's breath bubbles rise from the camera's target.

- [ ] Adonis Abyss (Under water: Modern): the sea floor fades to blue-green with the distance, with no open sky above; caustics move across the ground near you; light shafts slant down when looking toward the sun
- [ ] Looking up from the Abyss's floor: the surface shows the sky in a bright circle overhead, the rest of it a darker mirror; its rim ripples
- [ ] Your character breathes out a few bubbles every few seconds; they wobble up and vanish at the surface (not through it)
- [ ] Silt drifts round you; it stays put in the water as you walk (it does not follow the camera)
- [ ] Swimming in deep water elsewhere (a lake in Newland, the sea off Omni-1, Lush Fields' river): the same look under the surface; above it, the modern water as before
- [ ] Coming up through the surface and going down again: the look switches at the surface, no flash of the old fog
- [ ] Under water at night: the water darkens with the day, the shafts and caustics fade
- [ ] Under lava or toxic liquid: the original's fog as before (the modern look is for water only)
- [ ] Under water: Original (settings, launcher, `/setoption underwater original`): the original's fog and sky as before, no bubbles or silt; switching takes effect at once

## Lightning light (2026-12-05)

Checked offline only: `MAO_STRIKE=<dx>,<dy>[,<seconds>[,soft]]` (or `ahead,<metres>,…`; `MAO_LIGHTNING=original` for the original's bolts) with `mao-client map <pf> --image` lights a picture as a strike that far from the camera's target shines that long after it (with `MAO_DAYLIGHT=0.1` for night). The live strikes come from the weather's schedule: a thunderstorm (weather entries 2 at least 0.4 and 9 above 0).

- [ ] In a thunderstorm at night (Lightning: Modern): each strike flickers the ground, buildings and characters bright for a moment, two to four quick flashes, then dark; the thunder still comes after, later the farther the strike
- [ ] `/fxscript strike` (and `strike 400 3`): lightning strikes ahead of the camera, with thunder; the chat says so. `/fxscript storm`: rain, clouds and lightning come and stay; `/fxscript storm off` lets the weather go. `/fxscript test` lists the words; `/fxscript <a real script>` still runs the script
- [ ] Lightning: Modern: a dim forked leader comes down from the clouds, then one crooked channel blazes white to the ground in a blue glare, flickers again two to four times and glows a moment after; its branches only at first; the cloud base lit wide above it; near and far strikes alike (far ones thinner and shorter, never gone), the sky not blown out white
- [ ] Lightning: Modern in a real storm: strikes come nearer than before and often in pairs, each with thunder; note if it feels too often
- [ ] Lightning: Original: the original's small bolts again, from just above the character
- [ ] A strike beyond the view distance (View distance turned low): its bolts still show, not cut off, and are not drawn over the near buildings oddly
- [ ] The sky brightens with each strike and glows toward it, with the playfield's sky domes as well as the plain sky; the rain's haze flashes too
- [ ] By day the flashes are faint; a far strike lights less than a near one
- [ ] The strike light casts no shadows: under a roof or inside a building in an outdoor playfield the floor still flashes; note it if that looks wrong
- [ ] Lightning: Original: only the original's flashes in the clouds and the bolts, as before
- [ ] Lightning flashes at 0%: the bolts show, the clouds and the world do not flash; at 50% half as bright
- [ ] Soft lightning flashes on: each strike is one smooth brightening and fading, no flicker, the clouds' flashes steady
- [ ] Storm intensity at 50% in a sand storm or heavy rain (`/fxscript storm` holds one): about half the fall and haze, less wind in the plants, quieter rain and storm wind; at 0% an overcast day with nothing falling; at 100% as before
- [ ] Storm intensity moved in the option window (F10, Video / Environment) changes the storm at once and is kept for the next start; the Storms look beside it switches the storms' look; `/setoption storm_intensity 60%` changes it in the game at once
- [ ] Lightning shakes the view off: a strike close by no longer jolts the camera; on (the default) it does, as before
- [ ] The frame rate under water is close to the frame rate above it (the shafts are marched per pixel)

## Storms (2026-12-05)

Checked offline only, with `mao-client map <pf> --image`, `MAO_WEATHER=<entry>:<value>,...` (`0:0.8,8:6` a downpour, `3:1,7:1` a sand storm, `4:1`, `5:1`, `6:1` the dust storm and the fallouts, `0:1,8:-2` snow) and `MAO_STORMS=original|modern` (the offline picture now shows the weather's fog for both, as the game does). The live storms come from the weather the server sends; Mort and the deserts have sand storms, the fallout comes in the wastelands. In the game `/fxscript weather <entry>:<value>,...` holds any of these by hand (`/fxscript weather off` lets the server's weather back).

- [ ] Rain (Storms: Modern): dense streaks slanting with the wind round you and curtains of rain in the distance; far hills and buildings grey out; the ground, roofs and roads darken and gleam at a low angle; puddles only on flat ground near you, with rings and small splashes; the sea is roughened
- [ ] Walk and turn in the rain: the streaks stay round you, no gap or edge of a box shows, none of them pop in or out at once
- [ ] A sand storm (Mort, or another desert): the distance swallowed in billowing sand-coloured dust, thickest at the ground; sand streams over the ground in gusts; the sun a dim glow; with storm particles on, grit racing low along the wind and big soft billows driven past
- [ ] The dust storm and the red and green fallout: the haze in its colour, ash drifting down (with storm particles on)
- [ ] Storm particles off (`UseStormParticles`): no grit, ash or billows; the rain, the snow and the hazes stay, as the original's rain and tints do
- [ ] Snow: flakes drifting down and a white haze; no wet ground
- [ ] A storm at night: the hazes darken with the day; the rain is faint, not glowing
- [ ] Indoors (a shop, a dungeon) while it storms outside: no rain, haze or wet floors inside
- [ ] Under water while it rains above: the under-water look as before, no storm haze
- [ ] Storms: Original (settings, launcher, `/setoption storms original`): the original's lines, screen tints and fogs as before; switching takes effect at once, and back to Modern
- [ ] The frame rate in a downpour and in a sand storm with storm particles on is close to the frame rate in clear weather (about ten thousand streaks, a few hundred motes)
- [ ] With a thunderstorm (Lightning: Modern) the strikes still light the world through the rain's haze
- [ ] Storm skies (`/fxscript weather 2:0.6`, then `2:0.95`): broken cloud, then a grey overcast over the sky and the effect scripts' domes; no strip of clear sky along the horizon; the deck drifts slowly with the wind and changes shape
- [ ] Cloud shadows: on a sunny day with broken cloud (`2:0.6`) shadows of the clouds move over the ground and the water; under an overcast the sun's shadows fade
- [ ] In rain (`/fxscript storm`): the deck hangs low and dark, scud moves under it, the rain's haze over it; with `/fxscript strike 300 3` the deck lights up from inside round each strike and the bolts come out of it
- [ ] The deck at sunset: thin edges toward the sun lit warm; at night the deck is a dark grey, not black, not glowing
- [ ] Flying high (a yalmaha) under a deck: it stays above, never cuts through the camera; going indoors or under water hides it
- [ ] Storm skies cost little: the frame rate under an overcast is close to the clear-sky one

## Wind (2026-12-05)

Checked offline only, with `mao-client map <pf> --image` and `MAO_SWAY=<metres a second>,<seconds>[,<way in degrees>]` (Athen Shire 540's garden, `MAO_CAMERA=240,235,14,40,5.2,0.3`): `AnarchyReimagined/handoff/wind-sway-before-after.png` and `.gif`. In the game `/fxscript weather 7:<0 to 33>` holds the wind (entry 7), `/fxscript weather off` lets it go.

- [ ] Wind: Modern on a calm day (a garden, Athen Shire, or the trees round Tir): the trees and bushes barely stir, the leaves move a little; nothing jitters or shakes
- [ ] A strong wind (`/fxscript weather 7:20`): the trees lean along the wind and swing in it, tall ones slowly, bushes faster; neighbours do not all move in step; a gust rolls over a grove
- [ ] Trunk and crown stay joined while a tree sways (no crown sliding off its trunk, no gaps in a palm or a big tree of several parts, Nascense's great trees); the foot stays in the ground
- [ ] Far trees (their low-detail copies, past some eighty metres) sway the same as when near: no jump in their lean as they switch
- [ ] Under the modern storms a sand storm or a downpour bends the trees even with no wind of the weather's own
- [ ] The trees' shadows on the ground stay still while the trees sway (the shadow map holds them at rest); no flickering on their own leaves
- [ ] With temporal anti-aliasing the swaying leaves stay sharp, no smearing or ghosting behind them
- [ ] Indoors (a shop, a dungeon with plants): the plants stand still
- [ ] Wind: Original (settings, launcher, `/setoption wind original`): the plants stand still as before; switching takes effect at once, and back to Modern
- [ ] The frame rate in a forest in a strong wind is the same as with Wind: Original

## Confetti parades (2026-12-05)

Checked offline only, with `mao-client map 540 --image` and `MAO_CONFETTI=<seconds>` (Old Athen's park at
`MAO_CAMERA=404.5,370,18,14.43,1.452,0.05`): `AnarchyReimagined/handoff/confetti-before-after.png`. The calendar was
checked by unit test, not on a real New Year's Day.

- [ ] `/fxscript confetti` in a city street: confetti and ticker tape thicken over a few seconds round the camera, fall
  and drift with the wind; turning and running do not show the edges of the boxes; `/fxscript confetti off` thins it out
- [ ] The foil pieces glint in the sun by day; at night the paper is dim but still seen under the street lamps
- [ ] Indoors (a shop, a dungeon) and under water nothing falls; out again it comes back while held
- [ ] The frame rate with the parade on is close to without it (offline it took about 1.2 ms of the processor a frame)
- [ ] Confetti parades: Original (settings, launcher, `/setoption confetti original`): no parades on their days;
  `/fxscript confetti` still shows it
- [ ] On 1 January or 27 June in a city: the parade comes on the hour for five minutes (set the computer's date to try)

## Ambient occlusion (2026-12-06)

Checked offline only, with `mao-client map <pf> --image` and `MAO_AO=original|modern` (a room of Clan interior 1180 at
`MAO_CAMERA=202,170,4,7,3.9,0.3`; Omni-1 Trade 655 at `MAO_CAMERA=824,608,4,9,2.5,0.3` with `MAO_SKY=13`):
`AnarchyReimagined/handoff/ambient-occlusion-before-after.png`. Every anti-aliasing (off, MSAA, TAA) with bloom on and
off drew without errors offline.

- [ ] In a room and a city street: wall-to-floor seams, corners and the feet of terminals and benches are darker; flat
  floors and open ground are not darkened; no dark halos round characters against the far scene
- [ ] Under TAA, walking and turning: the shading holds still (no crawling pattern or ghosting trails behind moving
  characters); under MSAA and with anti-aliasing off it holds still too
- [ ] Water, smoke, effects and glass in front of a shaded corner are not darkened by it
- [ ] Far away (past about 120 m) the shading fades out; no line where it stops
- [ ] The frame rate with it on is close to off (Settings: Original; `/setoption ao original`), at full and lower
  drawing scales

## Lava, toxic and ice (2026-12-06)

Checked offline only, with `mao-client map <pf> --image` and `MAO_LIQUIDS=original|modern` (lava: Avalon 505 at
`MAO_CAMERA=3255,741,12,45,0.6,0.45`, Inferno 4605 at `2783,1771,21,...`; toxic: Mort 560 at `1460,1020,8,7,0.8,0.5`;
ice: Penumbra Forest 4320's ponds near `1855,102,15`, Penumbra Valley 4321's bergs near `1628.7,104.9,52`; by day
`MAO_SKY=13`, by night `MAO_SKY=23 MAO_DAYLIGHT=0.03`): `AnarchyReimagined/handoff/lava-toxic-ice-before-after.png`. In
motion it was not seen.

- [ ] Lava (Avalon, Inferno, Burning Marshes): dark plates with glowing cracks; the cracks and the molten rivers move
  slowly and flow downhill; no hard seams between the liquid's patches; the edge at the bank glows, no gap of sky
- [ ] Near lava the ground and rocks pick up a flickering orange light, also by day; the light does not pop on and off
  as you walk along a lava river
- [ ] Toxic pools (Mort, Wailing Wastes, Perpetual Wastelands): murky green sludge, bubbles swell and burst within a
  few tens of metres; not a bright neon green; a faint glow at night
- [ ] Walking or swimming into lava or toxic liquid (if you can): under the surface it looks as before, no error
- [ ] Ice (Penumbra, Adonis): ponds and bergs shine in the sun and glitter close up, no black or white patches, the
  grey tile under a pond is covered; indoors ice does not mirror the sky
- [ ] The frame rate near a big lava field is close to Original
- [ ] Lava, toxic and ice: Original (settings, launcher, `/setoption liquids original`): the flat tinted sheets and plain
  ice, as before

## Breath in the cold (2026-12-06)

Checked offline only, with `mao-client map <pf> --image` and `MAO_BREATH=<seconds>[,<speed>]` (a head at the camera's
target: Penumbra Forest 4320 at `MAO_CAMERA=1862,96,18.2,2.0,2.95,0.05`, by day `MAO_SKY=13` and by night `MAO_SKY=23
MAO_DAYLIGHT=0.03`): `AnarchyReimagined/handoff/snow-breath-before-after.png`. No character's head was seen breathing:
which way a head faces (the body placement's third row) is read from the entities' markers, not seen on a body.

- [ ] In Penumbra Forest or Valley: a small plume of breath leaves your character's mouth every four seconds or so, in
  front of the face (not behind the head or from the top of it), and drifts off; others' too, and the creatures'
- [ ] Running: the breaths come quicker and are left behind; no puffs hanging in front of the runner
- [ ] By night the breath is a faint grey, not a glowing white
- [ ] Warm places (Rubi-Ka's cities, Adonis's beaches): no breath; in a snowfall on Rubi-Ka: breath
- [ ] Walking out of Penumbra or into a building: the breath fades out over a few seconds, nothing pops
- [ ] Breath in the cold: Original (settings, launcher, `/setoption breath original`): none

## Mist and light shafts (2026-12-06)

Checked offline only, with `mao-client map 540 --image` and `MAO_FOG=original|modern` (Old Athen's park at
`MAO_PLAYER=404.5,370,16.5 MAO_CAMERA=404.5,370,18,14,2.6,-0.3` looking into a dawn sun with `MAO_SKY=6`, the same at
yaw 2.1 and pitch -0.1, in the rain with `MAO_WEATHER=0:0.9,8:5`, and Athen Shire at `MAO_PLAYER=240,235,13
MAO_CAMERA=240,235,14,40,5.2,0.3` at midday): `AnarchyReimagined/handoff/volumetric-fog-before-after.png`. The frame
rate was not measured: it walks 32 steps for every pixel.

- [ ] At dawn or dusk in a park or a forest, looking towards the sun: a glow round it, and lighter shafts through the
  tree crowns; no stripes or rings that crawl, no shimmer that stays when the camera stands still
- [ ] Turning away from the sun: only a faint haze in the distance; near things keep their colour
- [ ] Midday in a city: the far buildings a little softer, nothing greyed near the character
- [ ] Night: no glow, no lighter air; in the rain the air thicker and grey
- [ ] Indoors, in water (swimming, the camera under the surface), in the Shadowlands' dungeons: no mist
- [ ] Frame rate with it on against `/setoption fog original` (Settings or the launcher): note the difference
- [ ] Mist and light shafts: Original: the picture as before

## Footprints and splashes (2026-12-06)

Checked offline only, with `mao-client map <pf> --image` and `MAO_FOOTPRINTS=<seconds>[,<speed>]` (a walker ending at the
camera's target: the Wailing Wastes 551 at `MAO_CAMERA=1000,1000,25.4,4,2.95,0.75`, Old Athens 540's canal at
`MAO_CAMERA=270,300,5.3,5,2.95,0.45` at 1.6 and 5 m/s): `AnarchyReimagined/handoff/footprints-splashes-before-after.png`.
Penumbra's snow was not pictured (its ground is meshes the offline picture cannot stand a walker on).

- [ ] Walking over sand, grass or dirt outside: a trail of prints behind you, left and right in turn, lying on the
  ground (not floating, not sunk out of sight on slopes), fading after half a minute
- [ ] Others and creatures leave theirs; a large creature's prints larger and further apart
- [ ] On roads, floors, bridges and roofs of the cities (Rubi-Ka): no prints
- [ ] In Penumbra's snow: blue-grey prints, on the snow banks too, lying on the snow where it slopes
- [ ] Wading in a river or a canal: rings spreading and drops thrown up at each step, more when running; standing in
  the water, a slow ring now and then; swimming (deep water): a wake of wider rings (fixed 2026-12-08: there were none)
- [ ] Teleporting or zoning: no line of prints across the map
- [ ] Polymorphed (Calia's Form: Wolf, Sabretooth and the like) in deep water: the creature swims (its own swim
  animation), and treads water when standing, instead of walking on the surface (fixed 2026-12-08)
- [ ] Swimming in deep water: a ring spreads on the surface at each stroke, a wake behind; a little spray when swimming
  fast; treading water, a slow ring now and then; nothing while under the surface
- [ ] Footprints and splashes: Original (settings, launcher, `/setoption footprints original`): none

## Ambient particles (2026-12-06)

Checked offline only, with `mao-client map <pf> --image` and `MAO_MOTES=<seconds>[,indoors]` (Old Athen's park 540 at
`MAO_CAMERA=404.5,370,18,14.43,1.452,0.05`, by night with `MAO_SKY=23 MAO_DAYLIGHT=0.03` and by day with `MAO_SKY=13`;
a room of 1180 for the dust): `AnarchyReimagined/handoff/ambient-particles-before-after.png`. In motion it was not seen.

- [ ] At night in a park or the wilds among bushes and trees: fireflies blink on and off low over the ground round the
  plants, drifting; none on bare ground or in a desert; none in rain or snow
- [ ] By day among plants: a few specks of pollen drift past near the camera on the wind (not like snow); none in rain
- [ ] Under trees: a leaf now and then tumbles down and lies a few seconds on the ground before it fades; leaves do
  not sink into the ground on a slope or hang in the air
- [ ] Indoors (a shop, a dungeon): faint dust hangs in the air round the camera
- [ ] Moving between day and night, outdoors and in, and into the water: each kind fades in and out, nothing pops
- [ ] Ambient particles: Original (settings, launcher, `/setoption ambient original`): nothing of it

## Effect lights (2026-12-05)

Checked offline only, with `mao-client map <pf> --image`, `MAO_EFFECT_LIGHTS=original|modern` and the statels' effects
(`MAO_GFX=<game>/Setupf/gfxtweak.bin MAO_STATEL_EFFECTS=3`): the fire in Omni-1 Trade 655 at
`MAO_CAMERA=824,608,4,9,2.5,0.3`, at night, with Lighting and Bloom both Original and both Modern, and by day:
`AnarchyReimagined/handoff/effect-lights-before-after.png`. No nano program was seen lighting anything: they need a
played game.

- [ ] Effect lights: Modern at night by a fire (Omni-1 Trade's fire pit, a camp in the wilds): a warm pool on the ground
  and the stones round it that flickers a little with the flames; no hard edge to it, no popping as the camera moves
- [ ] Casting a nano program at night (a heal, a buff, a nuke): its glow lights the caster and the ground round them in
  its colour while it plays, and fades as it ends; a running buff's aura lights the character a little
- [ ] A fight with many effects at once (a team, pets): the lights stay calm (twelve at most), nothing flashes on and
  off; lamps near by keep lighting as before
- [ ] Smoke and steam (chimneys, vents) light nothing
- [ ] By day the effects' light is faint; indoors (a dungeon, a shop) it shows as at night
- [ ] With Lighting: Original the effect lights still show, and a room playfield is no darker than before
- [ ] Effect lights: Original (settings, launcher, `/setoption effect_lights original`): the effects light nothing, as
  before; switching takes effect at once, and back to Modern
- [ ] The frame rate in a big fight is close to Original's

## Bloom and exposure (2026-12-05)

Checked offline only, with `mao-client map <pf> --image` and `MAO_BLOOM=original|modern` (Omni-1 Trade 655 at
`MAO_CAMERA=3162,949,66,45,2.3,-0.3`, by night, in a storm with `MAO_STRIKE=ahead,300`, and by day), with anti-aliasing
off, MSAA, TAA and FSR (`MAO_RENDER_SCALE=0.67`): `AnarchyReimagined/handoff/bloom-before-after.png`.

- [ ] Bloom and exposure: Modern at night in a city (Omni-1, Newland): the lit windows and signs glow softly; no halo
  flickers or crawls as the view moves
- [ ] A lightning strike at night (`/fxscript strike`): the bolt and the lit clouds glow; the view does not pump darker
  and back with each flash more than a little
- [ ] By day (a plain, a garden, snow, a desert): the world looks as with Original, the sky not washed out, white
  walls and snow not glowing
- [ ] Walk from a bright street into a dark shop or dungeon: the view brightens a little over a couple of seconds; walk
  out: it tones down within about half a second; after a zone change it starts right, with no fade
- [ ] The interface (windows, chat, the map) is not touched by the glow or the exposure
- [ ] With each anti-aliasing setting (off, MSAA, TAA) and with a render scale under 100% (FSR) the picture is right,
  and resizing the window or switching full screen does not break it
- [ ] Bloom and exposure: Original (settings, launcher, `/setoption bloom original`): the picture is as before; switching
  takes effect at once, and back to Modern
- [ ] The frame rate with Modern is close to Original's (the passes are small: a few at half size and below)

## Lighting in shops and dungeons (2026-12-05)

Checked offline with `mao-client map <pf> --image` and `MAO_LIGHTING=original|modern` (the clan shop 1180, the Condemned Subway 127, Newland's plaza at `MAO_DAYLIGHT=0.1`); `MAO_LAMPS_LIST=1` lists the lamps found and where they fall on the picture, `MAO_LAMP_GAIN=<times>` makes them stronger to see their reach.

- [ ] Into a shop (any clan or omni shop): no long dark diagonal wedges across the floor and walls, with Lamps set either way and with shadows on
- [ ] Lamps: Modern, in a shop: a warm pool of light round the orange wall lamps and under the ceiling plates; no dark diagonal wedges or light triangles across the floor (the Clan superior market's middle aisle showed them in the first build)
- [ ] Lamps: Modern, in the Condemned Subway (or another dungeon with lamps): the tunnels tinted green and orange near their floor lamps, not washed white where many stand in a row
- [ ] Lamps: Modern, a city at night (Newland, Omni-1): the street lamps light the ground and walls round them; by day they hardly show
- [ ] Lamps: Original (settings, launcher, `/setoption lighting original`): rooms lit as before, no lamp light; switching takes effect at once
- [ ] Zoning from a lit shop into another playfield and back: the new playfield's lamps light it (none left over from the last)
- [ ] The frame rate in a shop and in the subway is about the same with both looks

## Zoning times (2026-12-05)

Timed offline with `mao-client net <game> zonetime <playfield>...` (the playfields entered in turn on a headless card, stage by stage; `MAO_PROFILE=1` for the stages within). Live, with `MAO_PROFILE=1`, the log's `[profile] area`, `surfaces of` and `upload` lines give the same stages.

- [ ] Zone through a few whom-pahs (Newland City, Omni-1 Entertainment, Borealis): the loading picture stays up for about half as long as before; the new playfield looks the same as before (ground, buildings, water, the map's ground picture)
- [ ] Go back to a playfield visited earlier in the session: the zoning is short (offline 0.1 to 0.2 s once the server has answered)
- [ ] Into a shop and a mission or dungeon and out again: walls, floors and doors as before; walking into walls and up ramps as before (the collision is built the same, only quicker)
- [ ] Into the Shadowlands (Nascense, Jobe): no stutter in the first seconds after the loading picture goes, and walking and the camera's lines of sight work as before
- [ ] A city with houses: the houses are there after the zoning, as before

## Logging in sitting after a normal logoff (2026-12-05)

- [ ] Log off normally (sit, `/camp` or the logout button, let the 30 s run out), log back in: the character is sitting on the ground from the first picture, without sitting down again, as in the original
- [ ] Seated after that login, the movement keys only show the tip about moving while sitting (turning still turns); the sit key stands the character up, then it walks
- [ ] Standing up from an ordinary sit (and a camp countdown given up by standing) works as before: the logout line says it was aborted
- [ ] `/quit` (or end the client while standing), log back in: standing
- [ ] Sitting, end the client from the task manager (a crash), log back in: standing, unless the server kept the character sitting (then it comes in sitting, as the original would show it)
- [ ] Zone while standing: still standing in the new playfield

## Shadowlands missions (2026-12-05)

- [ ] Enter a Shadowlands mission (playfield "SL ACG(dng)"): you stand on the room's floor where you arrive, with walls and props round you, not over a flat yellow and blue plain with the dungeon floating in the air; the camera stays behind you (no white dome: that was your own helmet with the camera in your head)
- [ ] Walk through the mission's doors to its other floors: each floor's rooms are there, and the doors the server places stand in their doorways
- [ ] The monsters stand on the floors, not in the air
- [ ] The game log has a line `a generated building: ... floor step 0 ... the message's N bytes: <hex>`: keep it (`MAO_GENERATED=<hex> mao-client <game> map 362 --image out.png` draws that very building off the game; the fix was checked only with a building made up for the test, since the 2026-12-05 log kept 28 of the message's 255 bytes)
- [ ] A Rubi-Ka mission (floors stacked, floor step 128) is as before

## Item slots on dark skins (2026-12-05)

- [ ] Under aou_slim_cni (and aou_cyt) the inventory, a backpack and the bank show lighter teal slots, and a black item (a black armour piece, a dark gun) is easy to see on them
- [ ] Under aou_translucent the same slots get a light gold layer; over a bright sky the windows still read
- [ ] The wear window's pages: the place names (Head, Deck 1, ...) stay readable on the lighter cells
- [ ] An item on a shortcut bar gets the lighter layer under its icon; an empty cell and a nano or action keep the skin's look
- [ ] Under original and built-in every slot looks exactly as before

## Shadowlands mission lifts (2026-12-05)

- [ ] In a Shadowlands mission, right click the floating arrow of a lift ("Button (up)" or "Button (down)"): the first click uses the button and you change floors; no left click needed first
- [ ] Hover over the arrow: the pointer and the name say "Button (up)" / "Button (down)", not "Platform 1"
- [ ] Hover low over the round platform on the floor under it: that is "Platform 1" (as in the original, it can be pointed at; its use does nothing)
- [ ] A shop booth and the doors of a Rubi-Ka mission are still easy to click (they are now met by their own shapes rather than a pillar)

## Clicking past your own character (2026-12-06)

- [ ] Stand close in front of a Shadowlands portal statue (a garden's "Passage to ...", a Statue of Transit) with the camera behind you, and right click the statue just over your own shoulder: the first click uses the statue (the game log's `click (right): on the line [...]` has the statue, not your own id, first)
- [ ] The same with a rifle or a big weapon in your hands and with a backpack or shoulder pads on: the weapon and the pads are not clicked as you
- [ ] Click your own body (the chest, the legs): it is still taken as you (your head, helmet, pads, backpack and weapon too since 2026-12-14, each by its own shape: see "The mouse in the world: worn meshes, door leaves")
- [ ] Other players and monsters are still easy to click by the body

## Shadowlands dungeon doors (2026-12-06)

- [ ] Enter the dungeon from Inferno (its way in near 2840, 3273): walk to the door of the first room that leads on (at 1870, 75 inside): it opens at your touch and you walk through into the hall, the rooms behind it showing as it opens
- [ ] Walk on through the hall's doors and down to the lower floors: each door opens where it stands (the game log's `door 0x10cbb2.. (number ..) opens (touched)` names the door you are at, and no two doors share a number)
- [ ] The way out (the door you came in by) still takes you back to Inferno
- [ ] A Shadowlands mission and a Rubi-Ka mission: their doors open as before
- [ ] A shop and the org headquarters: their doors open as before (they keep their table's numbers)

## Bag rules (2026-12-06)

- [ ] **1** `/bagrules`, then "Bag rules" in the inventory's "i" menu: the window opens; the bag list shows the bags carried with "not looked into" or their count
- [ ] **1** A rule "Name contains <part of a loot name>" into a bag that was not opened since login; kill and loot a creature with such an item: the bag is used quietly (no window), then the item goes into it (`MAO_ITEM_TRACE=1`: `bag rules: ... into ...`), and the server keeps it there after a relog
- [ ] **1** A kind rule (nano crystals or tradeskill materials) and a shop purchase or a mission reward of that kind: the item lands in the bag
- [ ] **1** Take an item out of that bag by hand: it stays in the inventory (not put back)
- [ ] **1** A full bag (21 items): a matching loot item stays in the inventory and the chat says "Bag rules: <bag> is full; ..." once
- [ ] **1** Put the rule's bag into the bank, then loot a matching item: the chat says the bag is not in the inventory; the window shows the rule in red
- [ ] **1** Sort now with several matching items in the inventory: they go into their bags one after another; zone and do it again (the bags are looked into again first)
- [ ] **1** Relog: the rules are still there (per character: another character has its own)

## Bank rules (2026-12-07)

- [ ] **1** `/bankrules`, and "Bank rules" in the bank window's menu: the rules window opens at its "Bank" page; with the bank open it says how many places are taken
- [ ] **1** A bank rule (e.g. tradeskill materials), the bank open: "Deposit now" puts the matching inventory items into the bank one after another (`MAO_ITEM_TRACE=1`: `bank rules: ... into the bank`), the bank window shows them, and they are still there after closing and opening the bank again
- [ ] **1** With the bank open, get an item a bank rule names (a purchase, a mission reward or a trade-in near a bank terminal): it goes into the bank, not into a bag a bag rule names for it
- [ ] **1** The same item with the bank shut: it goes where the bag rules say (or stays)
- [ ] **1** Take an item out of the bank by hand: it stays in the inventory
- [ ] **1** A full bank (102 items): a matching item stays in the inventory and the chat says "Bank rules: the bank is full; ..." once
- [ ] **1** A temporary item a rule names (if one is at hand): the server refuses it and it stays; note what the server says

## Healer window (2026-12-08)

- [ ] **1** `/healer` alone: the window shows your own character with its health; the buttons name your strongest heal, Complete Healing (if you have it) and your strongest team heal
- [ ] **1** In a team, hurt (a fight): a click on a hurt member targets them and casts the click's heal ("Executing ..."); a right click casts the second heal; a middle click only targets
- [ ] **1** "Heal the team": the team heal is cast and every member near you gains health
- [ ] **1** A member far away or in another zone: drawn grey; a click says why the cast cannot be made (out of range / not found)
- [ ] **1** Pick other nanos for the buttons, log out and in: the picks are kept for that character
- [ ] **1** A raid: each team under its number, every member's health moving as they take damage
- [ ] **1** Team menu: "Healer" under "Raid" opens and closes the window, its button lit while it is open

## Control center wings and rollup column (2026-12-09)

- [ ] **1** Game's own skin: a left wing button's menu opens to the right of the wing, a right wing button's to the left, a little above the button, and an entry's menu goes on to the same side
- [ ] **1** No fold button at the rollup dock; Options, control center page: Show Left Wing / Show Right Wing (AOU: Left Wing Dock / Right Wing Dock) hide and show each wing, kept after a restart
- [ ] **1** The rollup column is wider (240 px) and stays over a free window dragged across it or clicked while under it; menus and tooltips still show over the column

## The mouse in the world: worn meshes, door leaves (2026-12-14)

- [ ] **1** Point at another player's or a monster's head, helmet, backpack, shoulder pad or held weapon where it sticks out past the body: the pointer changes and a click selects the character (before, only the body's box did)
- [ ] **1** Point at the air beside a character's weapon or between its head and shoulder: nothing is under the pointer (the shapes are the meshes' own, not a box round them)
- [ ] **1** With the camera behind you, click a monster on pixels where your own head, backpack or weapon covers it: you are selected (as in the original, a character met by something it wears is first); click it beside your own model: the monster
- [ ] **1** Right click a statue or terminal past your own shoulder on pixels that show the statue: it is used, as since 2026-12-06
- [ ] **1** Open a door (a city shop's, a mission's) and point through the doorway at someone inside: the character is under the pointer, not the door; point at the open leaf where it now hangs: the door
- [ ] **2** While a door swings, its leaf is under the pointer where it is drawn
- [ ] **2** A shop terminal, a mission booth, a lift button: clicked as before
- [ ] **3** Untick "Use bounding boxes for targeting" in the options (or `/setoption BoundingBoxTargeting 0`), then point just beside a character's legs or under its arm, inside its box: nothing is under the pointer; on its body: the character. Tick it again
- [ ] **3** With many characters in view (a city), the frame rate is as before

## Tab keeps to what is in sight (2026-12-13)

- [ ] **1** Outdoors with monsters on both sides of a building or a hill: Tab steps only through those you can see from where you stand; walk round the corner and the others join
- [ ] **1** In a mission with monsters in the next room behind a shut door: Tab does not take them; open the door (or step into the doorway) and it does
- [ ] **1** In the open with nothing in the way, Tab, Shift+Tab and the friendly keys step as before (nearest first, then outward, then round)
- [ ] **2** With a target that walked behind a wall, Tab steps on from its distance to the next one in sight (it does not start again at the nearest)
- [ ] **2** `MAO_COMBAT_LOG=1`: the line for the key says "N characters in sight of M"
- [ ] **3** A monster standing just below a ridge or on a ramp whose head you can see is still taken (the line goes from eyes to eyes, 1.6 m up)

## Windows that keep to their cells (2026-12-12)

- [ ] **1** Inventory: drag its edge far out and let go: it comes back to whole slots, never wider or taller than the 30; made short it keeps a scrollbar, made tall enough it has none
- [ ] **1** Inventory with items placed by hand down to the last row: it stays five to a row; after Auto Arrange it can be made wider
- [ ] **1** A bag with items down its sixth or seventh row: three columns by seven rows, a slot under every item, and its edge cannot be dragged wider; move the items up into two rows and it can be made up to ten columns wide
- [ ] **1** A bag left four columns wide by an earlier version: on opening it comes in to three columns and shows all seven rows
- [ ] **1** Bank, a bag and a corpse: the same, each to its own slots (102, 21, the items)
- [ ] **1** NCU in the rollup: two rows with few nanos, a third row as the ninth nano starts, back to two as they run out; the page's lower edge cannot be dragged
- [ ] **1** NCU dragged out of the rollup: only its width changes by the mouse, by whole icons; the rows follow
- [ ] **1** Nano programs: three rows for a school with few programs, more for a school with many, a scrollbar only past the screen's room
- [ ] **1** Wear page in the rollup: all five rows show on every tab
- [ ] **1** A layout kept from before (odd window sizes): each of these windows comes to whole cells on the first frame it is shown

## Looking for team (2026-12-13)

- [ ] **1** Team menu, Find Team (or `/lft`): the side shows "any", the place "Rubi-Ka", the profession "any"; Search lists characters with level, side, profession, playfield and description, or stays empty when nobody is looking
- [ ] **1** Search again at once: nothing happens for three seconds, then it searches again; the log has a "chat: looking for team Search" line for each search and no "chat packet 1501" line (an unread answer)
- [ ] **1** Tick "Looking for team" with a description, search from a second character: the first is in the list with that description; untick, search again: gone
- [ ] **1** Select a row: "Send tell" opens a tell window to that character; "Invite to team" says the request was sent and the other gets the invitation
- [ ] **1** In a team you do not lead: "Invite to team" is greyed
- [ ] **1** Choose a side, a place and a profession, close and reopen the window (and restart): the three choices are kept; a column dragged wider stays wider

## Raid: menu, moving members, raid bars (2026-12-13)

- [ ] **2** Two teams: the leader presses "Convert To Raid", then invites the other team's leader: the raid window shows both teams under their numbers on every client
- [ ] **2** Click a line: it is marked blue; right click as a team's leader: "Kick" on every member's line, "Make ... leader" too on Team 1's lines; as a plain member no menu
- [ ] **2** Drag a member's line a little, let go, then click another team's box: the member moves there on every client and the log has "raid command 4"; watch what the server sends (the lists must stay right, the mover's old team mates stay in their team)
- [ ] **2** The same onto a team of six: the error box, nothing sent
- [ ] **2** Drag a member out of the window and let go over the world: a raid bar there with the profession, the name, the health missing (0 when whole) and the nano; a member out of sight is faint with empty bars
- [ ] **2** Click a bar: the member is the target; drag it: it moves, and stays put with "Lock raid bars" set in the options; right click, Close: gone, and it does not come back with the next raid; a bar left open does
- [ ] **2** "Raid Locks": "No raid locks." or "Raid locks:" and a line per lock; `/raid listlocal`: "Team 0 members:" to "Team 5 members:"

## Organization and towers (2026-12-13)

- [ ] **1** `/org bank`: the bank's line; `/org bank add 1` and `/org bank remove 1` as before; `/org bank ADD 1` says the help
- [ ] **1** `/org leave`: the box says "Are you sure you want to leave the organization? You will be unable to join a new one for 6 hours"
- [ ] **2** A character leaves the organization: its name tag loses the organization's line on the other client
- [ ] **1** `/tower` alone: nothing; `/tower info` without a pet: "You have no service tower" (the game's text)
- [ ] **1** At a tower site with a tower of one's own selected: `/tower terminate` (the log has `server command "tower terminate"`)

## Towers: the leftovers (2026-12-13)

- [ ] **1** Attack a tower whose site has its shield up, one far from one's level, and another player in a no-PvP district: each time the attack stops and the game's own line says why
- [ ] **1** Walk toward a tower field from 500 m: the sites show their stand-in beams from afar; each is gone within 35 m and when the tower itself appears; none is left standing inside a tower
- [ ] **1** Stand where two towers are within 50 m of each other for a minute: now and then a thin blue beam stands between their tops for ten seconds with a short pulse running along it, and a sound; with Tracers off in the effect options, none
- [ ] **1** Plant a tower (or watch one planted): the build effect runs on it once
- [ ] **1** Shift-click a tower: its page has level, danger level, alignment and the tower's type and lists; shift-click a creature: no "Health" line any more
- [ ] **1** Shift-click a player whose organization holds grid destinations or who owns towers: "Masters of" after the rank, "Personal tower modifiers" before the inspect link
- [ ] **1** With a tower selected: the target-of-target button does not select; `/assist` does nothing; a friend-only item says the molecular structure line
- [ ] **1** With an NPC selected that fights a player: the target-of-target button selects that player (it did not before)
- [ ] **1** Use a shield disabler outside a land control district: the War menu's check line for the shield is the game's own text
- [ ] **1** See a tower destroyed: its wreck fades in where it stood, sunk in the ground, stays 20 seconds (a controller's five minutes) after the tower is gone, and fades out; the log has the cast of "Destruction 1" to "4" (programs 202509–202512) on the tower

## Item tips: what is missing (2026-12-14)

- [ ] **1** Rest the pointer on an item in the backpack that you cannot wear yet (armour or an implant above your skills): under the requirements the tip has "Missing to wear:" and a red line for each requirement you do not meet, with your own value as the Skills window shows it and how many points short
- [ ] **1** The same on a weapon, a belt or an NCU memory you cannot wield: "Missing to wield:"; on a nano crystal you cannot upload: "Missing to use:"
- [ ] **1** An item you can wear and use: the tip is as before, no "Missing" lines
- [ ] **1** Try to put on an item the tip calls short: the game refuses it, and for the same skills; one the tip does not call short goes on (a wrong line here means a bonus the client does not count: compare the tip's number with the Skills window's)
- [ ] **2** Raise the skill (or run the buff) until the tip's line goes: the item then goes on
- [ ] **2** An item for another profession, breed or side: the line names it ("Doctor", "Opifex") without numbers
- [ ] **2** The tips of items in a bag, in a corpse, in the bank and on another player (the inspect window) have the lines too, judged of your own character
- [ ] **3** Untick "An item's tip names what you are short of to wear, wield or use it" in the options' Interface part: the lines are gone at once; the setting is kept over a restart
- [ ] **3** Shift-click an item: the info window's page has no "Missing" lines

## Tidying the inventory: By Kind, Join stacks (2026-12-14)

- [ ] **1** With several split stacks of one item in the inventory (ammunition, stims at one quality): the inventory's menu, "Join stacks": the stacks become one within a second or two, one pair after another, and the chat says how many were joined
- [ ] **1** The same in an open backpack of one's own (its menu, after Rename)
- [ ] **1** Stacks of one item at different qualities, and two full stacks that would pass 50000 together: left as they are; with nothing to join the chat says "No stacks to join."
- [ ] **1** After a join the server agrees: zone or relog, and the stacks are still joined with the right counts
- [ ] **2** "Join stacks" with an item in hand: nothing happens until the item is put down, then it runs
- [ ] **2** Inventory menu, Auto arrange, "By Kind": weapons first, then armour, implants, belts and NCU memory and HUD items, nano crystals, bags, the rest; each group by name; "Sort Ascending" turns it round; the choice is kept over a restart
- [ ] **2** "By Kind" in a backpack, the bank and a corpse's window
- [ ] **2** After "By Kind", "Don't Auto Arrange": the items stay where the order had them and can be moved by hand again
- [ ] **3** "Join stacks" while the game is slow to answer (a busy zone): it finishes or says it stopped; it never joins the wrong items

## All bags in one window (2026-12-14)

- [ ] **1** Inventory menu, "All bags" (or `/allbags`): the inventory and every backpack opened before are listed with their items and the right counts of places taken; bags never opened say "not looked into"
- [ ] **1** "Look into my bags": the bags not looked into fill in within a few seconds, their windows staying shut
- [ ] **1** After a zoning the window still shows every bag's items
- [ ] **1** Move an item between the inventory and an open backpack: the window follows within about a second
- [ ] **2** Type part of a name: only matching items stay, groups without any go; a kind button shows that kind alone; both together
- [ ] **2** Hover an item: its tip, with what is missing to wear it; click: its description in the info view
- [ ] **2** Click a bag's heading: its window opens (a bag opened before, one closed by hand, one only looked into by the button, one after a zoning); click "Inventory": the inventory's window
- [ ] **3** With many full bags the window scrolls smoothly and the frame rate does not drop while it is up
- [ ] **3** Move a backpack to another place of the inventory with the window up: its group says "not looked into" until the bag is opened or looked into again

## Confetti after a tower victory (2026-12-14)

Checked offline only, by unit tests of the three lines and of the ten minutes (`victory.rs`). No capture holds a tower
outcome line: the two lines of text.mdb are read as their format strings stand there, the line that names both sides
("... The attackers won!!") as the players' chat programs match it. The first thing to check live is that the lines
come as the reader expects them.

- [ ] **1** `/fxscript victory clan` in Old Athen, West Athens or Tir, outdoors: confetti thickens over a few seconds and falls; in Newland City or Omni-1 at the same time nothing falls; `/fxscript victory off` thins it out
- [ ] **1** `/fxscript victory omni` (Omni-1, Rome) and `/fxscript victory neutral` (Newland City, Borealis) likewise
- [ ] **1** A real tower victory while in the winners' city: the line in "Tower Battle Outcome", then confetti for ten minutes; note the line's exact words if nothing falls
- [ ] **2** A base lost with only the "Notum Wars Update" line: confetti in the cities of the side whose attack line ("All Towers") came before it
- [ ] **2** Zone into a winners' city within the ten minutes: it falls there; it ends ten minutes after the line, not after the arrival
- [ ] **2** Indoors (a shop, the subway) and under water nothing falls; back outside it falls again
- [ ] **2** Confetti parades: Original (`/setoption confetti original`): no victory confetti
- [ ] **3** A player's line with the same words in another channel starts nothing

## A colour filter for colour-blind players (2026-12-14)

Checked offline only: the pass on the graphics card against its matrix (a test), and pictures made without a window
(`AnarchyReimagined/handoff/colour-filter.png`). The window's own frame with the filter on ran for a few seconds without an error, but was not looked at.

- [ ] **1** Options, Interface, "Colour filter": pick "Green-weak (deutan)": the whole picture changes at once, world and windows (reds pinker, greens yellower), a strength slider appears; "Off" puts everything back
- [ ] **1** With a filter on: resize the window, switch windowed / borderless / fullscreen, zone, open and close windows: the picture stays whole (no black frame, no stretched or stale picture)
- [ ] **1** The frame rate with a filter on against off (`/perf`): about the same
- [ ] **2** "Red-weak (protan)" and "Blue-weak (tritan)" (the sky turns violet at 100%); the strength slider from 10% to 100% changes it smoothly
- [ ] **2** "Save settings", leave and come back: the filter and its strength are kept; the launcher's settings (GUI page, "Colours") show and set the same
- [ ] **2** `/setoption colour_filter deutan`, `/setoption colour_strength 60%`, `/setoption colour_filter off`; the search bar finds "Colour filter"
- [ ] **2** Each edge setting (MSAA, TAA, FSR 3) and a drawing scale under 100% with a filter on
- [ ] **3** A web page open in the game (the item store) with a filter on: the page itself is not filtered, the game around it is

## Characters coming into sight (2026-12-16)

- [ ] Walk or zone into a crowded place: no stutter as characters appear; each appears whole, a moment after its name at most
- [ ] Someone in view changes clothes or weapon: they stay in sight while it changes
- [ ] Leave a crowd and come back: everyone is there at once

## Special attacks: names, swings and looks (2026-12-22)

- [ ] **1** Use a weapon's special (Burst, Fling Shot, Aimed Shot, Full Auto, Fast Attack, Sneak Attack, Backstab): its name floats in green over your character as it goes off, once, with the damage number over the target as before; in first person no name over yourself
- [ ] **1** Someone else's special near you: the name floats over them
- [ ] **1** Brawl: the body throws two punches (the weapon stays in the hand), a blunt flash with a ring of dust on the target at each; no muzzle flash and no blade spark with it
- [ ] **1** Dimach: a long wind-up with a light gathering on both hands, then a palm strike and a ring opening level round the target; the light is gone when the blow lands
- [ ] **1** Burst: the animation's rounds each show a flash and a tracer and land close together on the target; Full Auto: a long run of rounds with the flash changing size, the hits spread over the target, a casing for every round
- [ ] **1** Aimed Shot: a glint at the muzzle, one heavy tracer whose line hangs in the air a moment, a larger hit; Fling Shot: a quick short streak and a flick of light at the muzzle
- [ ] **2** The bow's special attack: a heavier arrow with a pale trail and a glow at its head; no name over the archer
- [ ] **2** Fast Attack: two cuts crossing on the target; Sneak Attack and Backstab: a dark cut with a red line that stays a moment, dark drops falling; with a two-handed blade the Sneak Attack's cut still shows (a little after the swing)
- [ ] **2** A melee special that misses: the name and the swing, nothing on the target
- [ ] **2** Effects options: with "Tracers" off no melee blow and no tracer of a special; with "Muzzle flash" off no glint, no flick and no light on Dimach's hands; the names stay
- [ ] **3** A special's cooldown, its line in the Combat tab and its damage number are as before

## Hiding ended by an attack (2026-12-22)

- [ ] **1** Sneak, then launch a special attack on a creature: the character stands up out of the sneak, the tile reads "Sneak" again, and it walks or runs at its usual speed
- [ ] **1** The same with an ordinary attack begun from hiding
- [ ] **2** Sneak again after the Concealment lock has run out: it works as before
- [ ] **2** Another player who attacks from hiding in view: they stand up out of the sneak

## A title-row tab moves its window (2026-12-22)

- [ ] **1** A full bag (three columns wide) with a long name: press on its name in the title row and drag: the window follows the mouse
- [ ] **1** Click a bag's name without dragging: nothing moves
- [ ] **2** A window with several tabs in its title row (chat, inventory with a docked bag): a drag on a tab that is not shown picks it and moves the window; a click only picks it
- [ ] **2** The right button on a tab still carries the tab out to dock it elsewhere
- [ ] **2** The moved window keeps its place after closing and opening it, and after logging in again
- [ ] **3** A tab view inside a window (the option window's pages): its tabs do not move the window

## A character announced with running programs (2026-12-22)

- [ ] **1** A camp's boss on the map (a "dyna" boss): it stands clearly taller than the creatures of its camp, more than twice their height where its program adds 100
- [ ] **1** The same boss carries its shell effect, from the first moment it is seen and for as long as it is in view
- [ ] **2** Its name, its health bar and the mouse's pick of it sit on the larger body
- [ ] **2** Walk away until it is gone and come back: the same size and effect, not added twice
- [ ] **2** Players in a city seen on arriving: their running programs' effects as before, nobody at an odd size
- [ ] **3** A player on a hoverbike or a Yalmaha seen on arriving: flying and at the craft's size as before

## A stun's end frees the character (2026-12-23)

- [ ] **1** Save in a Shadowlands garden: held for about seven seconds, then the character walks and turns again
- [ ] **1** The game log has "own state flags ... held still" at the save and "... free to move" seven seconds later
- [ ] **2** Order a vehicle (the 17 second hold): held, then free, as before
- [ ] **2** Right-click a running program of one's own in the NCU window to cancel it: it leaves the window when the server takes it off
- [ ] **3** A duel's begin and end: held and freed as before

## The game across the monitors of a row (2026-12-24)

Needs two monitors or more side by side.

- [ ] **1** Options (F10, "Client settings"), Display tab, borderless mode: the picture shows the monitors where they stand on the desk, with their numbers and sizes; click two neighbours: the game covers both at once, the world drawn across them, and the line under the picture names them and the window's size
- [ ] **1** Click a third monitor further along: the one between is taken too; click an end one: it is taken off; click the middle one of three: one side stays
- [ ] **1** With monitors of different heights chosen, "The height they share" against "Fill every monitor": the window as tall as the smallest, then as the tallest with the picture's lower edge off the smaller ones
- [ ] **1** F11 from the span: the framed window comes back with its frame at the size and place it had; F11 back to borderless spans again
- [ ] **1** Launcher, SETTINGS, Display: the same picture; choose monitors, OK, PLAY: the login and the game both open over them
- [ ] **1** The other tabs of both windows have what they had: the launcher's Visual the quality, the game's Quality, Interface and Keys their rows; a key waiting to be pressed is given up when the Keys tab is left
- [ ] **2** The interface over the span: the control center, the chat and the windows are where they were left, each can be dragged from one monitor to the next, and the mouse turns the view from every monitor
- [ ] **2** The frame rate over the span against one monitor (/perf)
- [ ] **2** A monitor that touches the row only at a corner: left out of the span
- [ ] **2** Full screen with several monitors chosen: the first of them only, and the line says "full screen covers one monitor"; a click in the picture then chooses the one monitor
- [ ] **2** "Whichever monitor the window is on" ticked: borderless and full screen take the monitor the window stands on; drag the framed window to another monitor and press F11: that one is taken
- [ ] **2** In the window mode with the options' Display tab open, drag the game's window to another monitor: the picture lights that monitor as the window crosses over
- [ ] **2** Unplug a chosen monitor and start the game: it plays on what is left of the choice, or on the window's own monitor; the picture shows what is there
- [ ] **3** An mao.ini of an earlier version with `monitor = 2`: the game still takes the second monitor, and the file is written with `monitors = 2` at the next save
- [ ] **2** The framed window dragged out by its edge over two monitors: it stays that large, and it is not cut back to one monitor at the next size change
- [ ] **3** A span wider than the graphics card draws (over 16384 on most cards): the game covers one monitor and the chat has the line that says why
- [ ] **3** Close the game while spanned and start it in the window mode: the framed window opens where it last was as a framed window, not at the span's corner

## An item from one backpack into another (2026-12-24)

- [ ] **1** Two backpacks open: take an item up in the one and let it go on an empty cell of the other: it leaves the one and stands on that cell of the other
- [ ] **1** The same with the inventory full
- [ ] **2** The other backpack's window lying over the inventory's window: the item goes into the backpack, not the inventory
- [ ] **2** Into a backpack that is full: the item stays where it was (and what the server says)
- [ ] **3** A split in hand (Ctrl+click) let go on another backpack: nothing happens, the stack is whole

## The warning before a nano program ends (2026-12-25)

- [ ] **1** A long buff (five minutes or more) running down: "<name> runs out in 60 seconds." comes once on the screen and in the chat, and "<name> has run out." when it ends
- [ ] **1** Several buffs cast one after the other: one line "Running out soon: A (1:00), B (1:12), ..." for those within half a minute, not one line each
- [ ] **2** Cast the buff again after its warning: the warning comes again a minute before the new end
- [ ] **2** Take a buff off in the NCU window, or cast a stronger one of its line over it: no line
- [ ] **2** Die with buffs running: no lines
- [ ] **2** Zone with buffs running: no lines; log in with a buff under a minute: no warning, its end is told
- [ ] **2** A short program (a proc, a heal over time): no lines
- [ ] **2** F10, Behaviour: "Warn before a nano program on you ends" unticked: no lines; "Warning time" at 120 s: the warning comes at two minutes
- [ ] **3** The setting is still there after a restart (`buff_warning`, `buff_warning_seconds` under `[interface]` in mao.ini)

## The trade with a player (2026-12-25)

Seen in scripted trades between two clients (all declined): the partner's items and backpack in and out, the accepts
in both orders, one's own item out by its slot, the places after a decline. Still to see by hand and eye:

- [ ] **1** The partner puts in an item, a stack and a backpack: each shows in the upper list with its picture and count; the tip names it; Shift+click opens its page; list mode (the window's menu) shows name, count and quality
- [ ] **1** The partner takes an item out: its cell goes; "Offer changed" shows for two seconds and the list flashes
- [ ] **1** Both accept, the partner first and then you first: the last question comes both times, lists both sides and the credits in words; Yes is greyed for two seconds after the partner's last change
- [ ] **1** Put an item in, take it out again (click it in the lower list), put it in again: it works each time, and the item is back in the inventory in between (at the first free place)
- [ ] **1** Decline with two items in: both are back in the inventory at once, at the places they have after the next login too
- [ ] **1** A trade that goes through (two junk items, a few credits): what you gave is gone, what you got stands in the inventory at the first free places, the credits are right, and all of it is the same after the next login
- [ ] **2** The last question with nothing on the partner's side: "Nothing" in yellow under "You get:"
- [ ] **2** A click on the partner's item: nothing happens
- [ ] **2** After one side has accepted, an item dragged in does not show on either side
- [ ] **3** A partner on a client of 0.1.34 or older takes an item out: it stays in your list (it is still in the trade on the server)

## A creature's weapon in its hand (2026-12-31)

Headless only so far (the cyborgs' body with a rifle told, `creature 44f1` with `MAO_CREATURE_WEAPONS`).

- [ ] **1** Cyborgs (any camp): each holds its gun, standing and in the fight; the flash and the tracer start at the muzzle
- [ ] **2** The Shadowlands' minions (Calan-Cur, Corrupted Xan-Cur) hold their Fire Spouters, the Hiisi berserkers their swords
- [ ] **3** The gun sits in the hand the right way round, and at a creature drawn larger or smaller than its template it is of the body's size
- [ ] **4** NPCs of a person's shape (ICC Peacekeepers, guards) hold one weapon in a hand, not two over each other

## Others' organizations, the nano programs scrolled, the column from the top (2027-01-02)

Headless only so far (a captured player update in a test; previews of the nano programs window and the column).

- [ ] **1** In a city, players in an organization show its name under their own, with `IsOrgNameShownOverHead` on
- [ ] **2** The docked nano programs window: the grip makes it taller and shorter, it comes to whole rows when let go, and the wheel or the bar scrolls the rest
- [ ] **3** The free nano programs window can be dragged down to one row and up to all of them, and keeps its size over a restart
- [ ] **4** A character new to this client has its programs in rows that fit the docked window, with no bar under them
- [ ] **5** Mini toolbar off (the control center's menu): the docked windows begin at the screen's top; on again, under the toolbar
- [ ] **6** Switched on and off in the option panel while playing, the mini toolbar stands whole over the column each time, with no sliver in the corner and no empty row
