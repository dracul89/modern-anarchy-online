# The interface's windows: what is left

Saved on 2026-11-12 for a later review (asked for by the user), beside `SLASH_COMMANDS_STATUS.md`. It is the short
form of the window-by-window table in `GUI_DLL_PARITY.md`, section 2, which has the functions read and the
details of each gap.

**This is not a fresh audit.** The table's cells are as they were last written; only the team and organization
rows were brought up to date on the day this was saved. A few gaps listed here may already be closed.

## No window at all yet

- City terminal.
- Petitions.
- (Reclaim is not a gap: it has been removed from the game, the user said on 2026-12-13. It is left out for good.)
- Notum Wars: tower build menu, laser target, airstrike, battle station, signup terminal, mech select, teleport
  target.
- (Not a gap any more, 2026-11-16: the organization module's boxes for leaving, disbanding, invitations,
  promotions and the two tax questions are in `orgboxes.rs`, none seen live. The "organization name view" and
  the "upkeep views" listed here before are not that module's: they are the city controller's panels, which
  `cityterminal.rs` has had since 2026-11-15.)

## The client's own stand-in, not the original's

- Shortcut bars: the hotbar is this client's design.
- Mission selection (the terminal's window).
- ~~Character creation's screens.~~ Ported 2026-11-16 (`ccscene.rs`).
- The Help and Whom-Pah windows.

## Ported, with these gaps

| Window | Still missing |
|---|---|
| Login | account activation and the limbo screen |
| Control center | the mini toolbar, docking into the rollup area, dragging entries |
| Chat | dragging tabs, the transparency sliders, the log window, the per-window menu in the configuration |
| Friends | the flashing row for unread tells, tell windows listed under Chat Windows, the chat window's own menu |
| Inventory, bags, bank | `labels_on_top` for the wear and inspect windows |
| Info view | shop price, some names on a character's page (the nano radius is not a gap: see below) |
| Skills | the refusal for a "temporarily changed" skill (the suggested distribution was already in: `ipdist.rs`) |
| NCU and nano programs | Auto Arrange, placing by hand, kept column widths and sort (the radius column is not a gap: see below) |
| Special actions | placing by hand; backstab never seen live |
| Mail | kept column widths (Return To Sender and C.O.D. ported 2026-11-16, not tried live) |
| Missions | kept columns and the active mission, Update Team Members, the shadow knowledge reward row |
| Shops and trade | the list configs; the partner's item names in a player trade; the out-of-range check (`ShopBuy` ported 2026-11-16) |
| NPC chat | the Shop button's trade with the NPC |
| Team | invite and kick from the window, the team's side |
| Pets | the icon list of a pet's nanos, Remember Pet Names |
| Planet map | the Build and War buttons and the coordinate row, the planet map's own playfield view |
| Notifications | the saved frame and clickable links |
| Options | the original's key editor ("Key bindings" leads to this client's own); most settings are kept but not yet acted on (the tabs and "Fixed keys" from `HotKeys.xml` since 2026-11-16) |
| Progress dialog | not shown while a character is entered |
| Character viewer, targeting, tradeskill, knowledge, factions, research | small pieces each; see the table |

**The nano radius is nothing in the original (read 2026-11-12).** The info view's "Radius" row and the lists'
radius column come from `N3Msg_GetFormularRadius` (Gamecode 0x1001655a), which returns the word at +0xb8 of the
nano's `NanoItem_t`. That word is set to 0 where the object is made (FUN_10086142) and no write to it was found
in the object's loader (0x10086774), in the set-up after loading (FUN_100a49b1, which fills +0xb0 and +0xbc) or in
the function that finds the object (FUN_100a4b10); the info view leaves the row out when the value is 0
(GUI.dll FUN_1003683d, FUN_10036fbb). So the row is never shown and the column holds nothing, as here. Not proved
over the whole of Gamecode: a write through another path would change this.

## Waiting for a new capture of the original client

- Raid: no raid messages were captured. Everything the original's raid window and raid bars do is ported from
  the code (2026-11-18 the teams and buttons, 2026-12-13 the menu, the move between teams and the bars); a
  capture of a raid would check the wire layouts.
- (Not waiting any more, 2026-12-13: looking for team. Its packets are the chat library's and were read from
  GUI.dll: Search, the list, Invite, Tell and the box all work from the code, none seen live yet.)
- Team invite and kick from the team window, and the partner's items in a player trade.
- City terminal and towers, as above.

## Done, or close to it

Compass, tips, stats, perks, the daily login and rewards page.
