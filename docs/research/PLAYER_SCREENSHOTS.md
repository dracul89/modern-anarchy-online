# What players' screenshots of Anarchy Online show, and what it means for this client

Research of 2026-12-04: screenshots players post on the web of the original client (classic and "new" engine), the
skins and layouts they run, the mods and tools they add, and what they complain about, set against what this client
does today (`docs/CLIENT_UI.md`, `docs/DEVIATIONS.md`, `CHANGELOG.md` and the code under `crates/`).

## How it was done, and its limits

- **Seen with my own eyes** (marked **[seen]**): the Steam community screenshots of Anarchy Online (app 396280, about 28
  shots, all of them viewed), the eight layout shots of the Funcom forum thread "General UI layouts", and the ndGUI
  theme previews. Everything else is from the pages' text, captions and file names (marked **[text]**).
- **Not reached:** Reddit (refused by every tool), the old Anarchy Online forum archive (its host is gone), YouTube
  (titles only). r/Anarchy_Online is therefore missing, and that is where many recent screenshot posts live.
- No image was saved on purpose. (One researcher's web fetch of a single forum image was stored by the tool itself in
  the session's own tool-results folder; nothing went into the repository.)
- "Mapping" says what the client does: **done**, **different** (it does it, otherwise), **missing**, or **check** (the
  docs or code leave it unclear; worth a look before acting).
- Words like "faithful" mean the original (or how players actually run the original) does it; "modern" means an
  addition the original does not have.

One piece of context first: on 2026-11-15 the rogue-server project **Project Rubi-Ka** opened the beta of its own
64-bit client, *Spiritech* ([MassivelyOP](https://massivelyop.com/2026/11/15/anarchy-online-rogue-server-project-rubi-ka-begins-open-beta-version-of-its-own-client-and-engine/),
[project-rk.com changelog](https://project-rk.com/pages/changelog/)). Its feature list is a good summary of what
players want from a modern client, and it is used below as a yardstick.

---

## 1. Interface layouts and skins players favour

| # | Source | What it shows (own words) | Mapping |
|---|---|---|---|
| L1 | [Funcom forum, "General UI layouts" #1](https://forums.funcom.com/t/general-ui-layouts/17193) (2018) **[seen]** | A Shadowlands end-game layout at 1920x1080: three rows of hotbars top centre, Inventory, Wear, PF map, Actions, Team and Stats docked in the right-hand column, the NCU as a list with a "Remain" column bottom left, chat split into Default, Combat and Team windows along the bottom, the team-search window open. | **done**: the rollup column, NCU list with its time columns (`ncu.rs`), several chat windows, docking; the player's own layout comes over with the prefs import (0.1.17 and Unreleased). |
| L2 | same thread #2 (2018, "my setup for 4k") **[seen]** | A 3840x2160 shot with the ndGUI skin: nearly see-through windows clustered round the bottom centre, two NCU lists side by side (one's own and the **Nano Target NCU**, both with Time/Remain), vertical red and blue bars beside the character, a floating target health bar, chat with `[12:36]` timestamps, an FPS overlay from a GPU tool in the corner. | **done**: target NCU windows (`ncu::TargetNcu`, `/setoption ShowFightTargetNCU`, as the original), chat times (`ShowTimestamps`), window fading. The bars beside the character are the skin's (see L7). |
| L3 | same thread #3, two shots (2018) **[seen]** | A doctor's layout keeping team health, both target NCUs and the map close together; one shot in a raid tunnel lit by bright green neon lines, the other in a city with a player holding a sign. | **done** (windows exist and dock). |
| L4 | same thread #7 and #8, #11 (2018) **[seen]** | Three more: a dark skin with a big round compass dial at the bottom; a 2560x1440 end-game shot in a sunny forest with a pet window (health bars, Attack/Follow/Wait), a text "weapon info" window drawn with ASCII bars, fire rings round a pet; a layout with **vertical** numbered hotbars and chat text floating over the world without a window. | **done**: pet window (`pets.rs`), vertical shortcut bars (`shortcutbar.rs`), chat "behind"/"no input"/"fade" options. |
| L5 | same thread, #9 and #10 (text) | Players note that hotbars along the top is the default for new characters and that most keep it, because the bottom is for chat tabs. | **done**: defaults are the original's. |
| L6 | [Notum Dovvetech / ndGUI site](https://rubi-ka.net/ndgui/) and [forum thread](https://forums.funcom.com/t/notum-dovvetech-gui-4-34/6549) (2005-2019) **[seen: previews]** | The longest-lived custom skin: seven themes (dovvetech, dark, edge, darktech, mini, mini HUD, glass), dark navy panels with "Notum blue" outlines, a slim menubar that can sit on any edge, fade or hide, a compact raid window and small raid bars, static numbers on the hotbars, toggles to flip bars between horizontal and vertical, a quick-options menu. It is the skin behind most "serious" layout shots. | **check**: the skin is a folder of XML views and a `Graphics.uvga/.uvgi` atlas, which `skin.rs` stacks (`gui_dir`); it has never been tried. Not bundled; its licence is unknown (AOU's GPL was the user's call). |
| L7 | ndGUI thread #10-#12 (2018) **[text]**; [AOU Mod 1.2.5 fixes](https://forums.funcom.com/t/aou-mod-1-2-5-fixes/150105) (2020) **[text, one image seen by a researcher]** | Both skins draw **curved health and nano gauges** either side of the screen centre; AOU's are praised over Dovvetech's. The AOU shot also shows five stacked hotbars, four chat windows in a row (Org, Default, OOC, Combat) each with its own input line, a text menubar (View/Team/Maps/Options/Skills/Perks/AOU) and a big floating Nano Target NCU. | **check**: the client draws the AOU skins' bars as `CharBarWindow_c` horizontal bars (`vitals.rs`); whether the skins' arc gauges come out as arcs was not found in the docs. |
| L8 | [GoXYZ GUI](https://forums.funcom.com/t/goxyz-gui-a-new-gui-based-on-dovvetech/218126) (2023) **[text]** | A blue theme built on Dovvetech with redone target marks and a new mail icon. AO-Universe's download page lists only three skins today: AOU Mod, GoXYZ and Notum Dovvetech ([skins page](https://www.ao-universe.com/multimedia/downloads/skins-guis)). | **check** as L6. |
| L9 | [AO-Universe, Basic GUI Guide](https://www.ao-universe.com/guides/classic-ao/gameplay-guides-6/basic-gui-guide) **[text]** | The default control centre: left wing (buttons, friendly target bar, NCU and credits), right wing (hostile target bar, AGG/DEF), the target bar's side half-circles turning red in range, a **target's-target** bar, the attack and nano bars in the upper left. | **done** for wings, strips, target frame, AGG/DEF. The target's target is **done** (drawn under each target bar, `ui::target_frame`; corrected 2026-12-05, and since then a click selects it as the original's button does). |
| L10 | [AO-Universe, raid interface](https://www.ao-universe.com/guides/classic-ao/gameplay-guides-6/raid-interface) **[text]** | Floating raid-member health and nano bars that fade when the member is out of range. | **done** (`raid.rs`, `RaidBar.xml`). |
| L11 | [Athen Paladins forum](https://www.athenpaladins.org/forums/viewtopic.php?p=15416) (2007, 2011) **[text]** | Three-state layouts ("minimal", "labels", "all open"); borderless chat everywhere, a click-through tells window, twenty numpad-bound hotbar slots in the screen centre; one reply calls the default right-hand column cluttered. | **done** in parts (chat options, key binding); a **click-through** chat window is **check**. |
| L12 | [Steam screenshots](https://steamcommunity.com/app/396280/screenshots/) **[seen]** | Default skin at 1920x1080 (Arete): hotbar top left, compass top centre, PF map and Stats top right, a yellow "!" mission marker on the right edge, target bracket and name over an NPC, chat at the bottom. A "full screen of windows" shot opens Skills, Planet Map, Tradeskill kit, Actions, Missions, Friends, Preferences, Help, Wear and Stats at once. | **done** (these are the windows the client has rebuilt). |
| L13 | Steam screenshot "AO on Steam Deck using ProtonTricks" **[seen]** | The default interface at 1280x800 on a Steam Deck; usable but cramped, no controller layout. | **done**: Linux build and controller support (`gamepad.rs`, never tried with a real pad). |

**Patterns.** Nearly every custom setup is one of two skin families (Dovvetech/ndGUI or AOU), mostly their dark, slim
or glass variants; three to five chat windows; the right-hand docked column; hotbars stacked into a block; target NCU
windows next to the fixed attack bars; fading or hidden menubars.

## 2. Visual features: what players capture, and what the client lacks or draws otherwise

| # | Source | What it shows | Mapping |
|---|---|---|---|
| V1 | [Kotaku 2012](https://kotaku.com/anarchy-online-puts-on-a-fresh-face-after-11-years-5896809), [Engadget 2012](https://www.engadget.com/2012/03/27/anarchy-onlines-fia-tjernberg-talks-graphics-engine-update-and/), [JeuxOnline 2012](https://www.jeuxonline.info/article/10580/fia-tjernberg-interview-anarchy-online-graphical-update-english-version) **[text]** | The new engine's (Dreamworld, not Unity) preview in Wartorn Valley: **dynamic grass, shadows, improved water, god-rays**, heads raised from ~200 to ~2,000 polygons. | Shadows **done** (the client's own sun shadow map). Water **different**: the original's polygons with refraction and fog, **no reflection** (`liquid.wgsl` has none). God-rays **missing**. Grass carpets **missing** (plants sway, but no generated grass). Heads: original meshes (the Meshy work is separate). |
| V2 | Steam discussions [2017](https://steamcommunity.com/app/396280/discussions/0/133258593385608404/), [2017](https://steamcommunity.com/app/396280/discussions/0/133258092239244090), [2022](https://steamcommunity.com/app/396280/discussions/0/3271311587256572635), [Funcom 2020](https://forums.funcom.com/t/new-engine-is-it-worth-getting/149055) **[text]** | Players who stay on the new engine do it for its lighting, shadows and textures; geometry is unchanged. Crashes at Whom-Pahs, Tir, the clan city and ICC are its main fault. | Lighting: **different** (the original's, from the effect scripts, plus hemisphere light and shadows). Stability: native client, see C1. |
| V3 | [Funcom, "What client should I download"](https://forums.funcom.com/t/what-client-should-i-download/28459) (2018) **[text]** | A player prefers the old engine's moodier lighting for Omni areas. | **done**: the sky and haze come from the playfields' own scripts; keep it the default. |
| V4 | Steam screenshot (4K, 3840x2160) **[seen]** | An ICC/Arete street at 4K: sharp, but the chat text and windows are tiny strips at the screen's edges. | **done**: Interface size 60-200% (`ui_scale`); **not tried live** (CLIENT_UI). |
| V5 | Steam screenshots **[seen]** | Glowing scenes players pick: an arena sign and a "Wonga Meal" stall in neon, blue glowing mushrooms under trees at dusk, a glowing blue waterfall, steam vents either side of a dark hall, a starfield with a planet and a spaceship, the floating destination plates in a dark grid-like room. | Neon/glow **done** (texture alpha as light). Steam vents: the **water/steam/smoke session's** area. Others are original effects: **check** individually against the captures. |
| V6 | [Funcom "Screenshots from events"](https://forums.funcom.com/t/screenshots-from-events/4297) (2018), [screenshots thread](https://forums.funcom.com/t/screenshots-thread/24001) **[text]** | Halloween in Old Athens (fog, storm, lightning, giant skeletons), an alien dropship with a cargo beam, players swimming at Borealis at sunset; Elysium, Inferno, Pandemonium, Temple of the Three Winds. One collector says old shots were very dark and had to be brightened. | Weather, lightning, fog, day/night **done** (`precipitation.rs`, `lightning.rs`, `gametime.rs`). A **brightness/gamma** setting: **check** (none found in the options). |
| V7 | [RPGFan Shadowlands tour](https://classic.rpgfan.com/features/shadowlands-tour/commentary2.html) (2003) **[text]** | Reviewers praise Shadowlands skies, breath steam in Penumbra's cold, butterflies, bubbles under water. | Skies **done** (vortex, sky sheets). Breath, butterflies, bubbles: **check** (data-driven effects; "butterfly" appears nowhere in the code or docs). |
| V8 | [Funcom, new engine low texture QL](https://forums.funcom.com/t/new-engine-with-low-texture-ql/55894) (2019) **[text]** | New engine stuck on low textures on dual-GPU laptops; the old engine shows them sharp. | **done**: wgpu picks the high-performance adapter; textures at full size with mips and 16x anisotropic. |

## 3. Modern touches players add with mods and tools

| # | Source | What it adds | Mapping |
|---|---|---|---|
| M1 | [dgVoodoo2 guide 2025](https://forums.funcom.com/t/dgvoodoo2-guide-2025-optional-aopp-the-best-the-old-engine-can-be-how-to-run-dgvoodoo2-properly/220065), [Quick way to improve graphics](https://forums.funcom.com/t/quick-way-to-improve-graphics-steam-old-engine/14843) **[text, before/after shots exist]** | The old engine run through dgVoodoo2 on DX12 with forced anisotropic filtering and anti-aliasing (supersampling; other AA modes break the hotbar and map), **ReShade**, Windows **AutoHDR**, and AOPP (uncapped FPS, large-address-aware, longer view distance and detail). ICC goes from 30-50 to 80-100 fps. | AA/AF, uncapped FPS, view distance **done** (MSAA/TAA, 16x AF, frame limiter, `/viewdist` up to 4000). Level-of-detail distance as a setting: **check** (only `MAO_NO_LOD`). **HDR output** and a colour/sharpening post-process (beyond FSR's sharpen): **missing**. |
| M2 | [Item Assistant Plus](https://forums.funcom.com/t/anarchy-online-item-assistant-plus/4250), [Steam 2024](https://steamcommunity.com/app/396280/discussions/0/592883708946592195) **[text]** | The most-used tool: a searchable database of every item on every character, auto-naming of unnamed backpacks, syncing preferences between installs, and a "high resolution" fix (3440x1440, 5K). | **done**: item finder across characters (`itemindex.rs`), Find in inventory and bank, the original's backpack Rename, settings folder/cloud sync and backups (0.1.17), any resolution. |
| M3 | [3440x1440 tip](https://forums.funcom.com/t/tip-for-getting-3440x1440-resolution-to-work/178805), [AOIA resolution thread](https://forums.funcom.com/t/suggestion-a-great-little-upgrade-on-old-engine-resolution-options-solved-with-aoia/58511) **[text]** | Ultrawide and triple-monitor spans (2560+3440+2560) through wrappers; the ndGUI bottom bar texture (2048 px) does not reach across an ultrawide screen. | Resolution **done**. A skin strip that does not span the width: **check** at 5120x1440 with each skin. |
| M4 | [Saavick's map](https://forums.funcom.com/t/saavicks-map-of-rubi-ka-update-v3-3/75503), Atlas of Rubi-Ka, CSPMap **[text, shots exist]** | Replacement planet maps with deeper zoom, camps, dyna bosses, a larger Whom-Pah map; players say the default icons have no legend. | **done**: the client brings Saavick, SLmap and the Atlas. A **legend** for the map's icons: **check**. |
| M5 | [Clicksaver guide](https://www.ao-universe.com/guides/13), Mish Buddy **[text]** | Mission rollers that re-request until a wanted reward appears; they need windowed mode and the mission window parked top left. | **done**: mission helper "Keep asking until one fits" (NPC-039). |
| M6 | [TinkerTools](https://forums.funcom.com/t/tinkertools-ao-helpers/219445), AO Ladderer, Nano Nanny **[text]** | Web implant and twink planners. | **done**: `/implants` designer with laddering. |
| M7 | [AODamageMeter](https://www.github.com/nicgalehouse/AODamageMeter) **[text]** | A damage meter reading the chat log; pets grouped under owners, damage types, nano interrupts. | **done**: damage meter window (CMB-037). Pets under owners: **check**. |
| M8 | [Nadybot](https://forums.funcom.com/t/nadybot-releases/148343), Budabot, BeBot **[text]** | Chat bots that run raid points, bidding and loot lists for orgs. | **missing**, and mostly server/bot work; out of scope for the client except perhaps a loot-roll list. |
| M9 | [Hide-UI script](https://forums.funcom.com/t/anarchy-online-hide-ui-script-for-screenshots/92438) (2019) **[text]**; most Steam shots **[seen]** | A chat script that closes the chat tabs and a dozen windows for a clean screenshot, then reopens them; the mail icon still cannot be hidden. Most of the Steam gallery's shots have no interface. | **missing**: no hide-interface key was found in `keybindings.rs` or the docs. |
| M10 | Project Rubi-Ka's Spiritech ([changelog](https://project-rk.com/pages/changelog/)) **[text]** | Scalable UI, **hide-UI key**, **window snapping**, zoomable local map, **chat channel colour picker**, chat font and size, search in inventory, bank **and shops**, FPS cap and counter, settings synced, renamable backpacks, account-wide bank, a mission-reward chooser. | done: UI scale, map zoom, chat font size (`ChatFontSize`), inventory/bank find, frame limit and performance overlay, settings sync, rename, mission helper. **missing**: hide-UI key, window snapping (nothing in `chrome.rs`/`layout.rs`), a per-channel colour picker (colours come from `TextColors.xml` and the group's kind), search inside shops (the search bar covers windows, nanos, items carried, settings, commands, friends, places). Account-wide bank is the server's. |

## 4. What players complain about in the original that the client could fix

| # | Source | Complaint | Mapping |
|---|---|---|---|
| C1 | Alt-tab threads ([1](https://forums.funcom.com/t/crashing-when-i-alt-tab/8809), [2](https://forums.funcom.com/t/alt-tab-causing-hard-lock-up/129787)), [D3DIM700 crashes](https://forums.funcom.com/t/i-cant-play-anarchy-online/111067), [memory leak](https://forums.funcom.com/t/memory-leak-unstable-client/158373), Steam reviews | Crashes on zoning, at ICC and Whom-Pahs, after alt-tab or a long AFK; a 2 GB memory cap; freezes that grow over a session. | **done by construction** (64-bit wgpu client, windowed/borderless/fullscreen with F11 and Alt+Enter). Keep a long ICC soak in the live test list. |
| C2 | [Steam, UI tiny at 3840](https://steamcommunity.com/app/396280/discussions/0/5229256689873540640/), [AO tips](https://forums.funcom.com/t/guide-ao-tips/58671) | Only fonts scale; Windows scaling blurs the game; players drop to 1080p. | **done** (Interface size) but **not tried live**; also check the skin's pictures stay sharp at 150-200%. |
| C3 | ndGUI thread #10-#12; [Basic GUI Guide](https://www.ao-universe.com/guides/classic-ao/gameplay-guides-6/basic-gui-guide) | The attack, cast and use bars in the upper left are hard-coded and cannot be moved, far from where one watches health and nano; the Wear window cannot be resized. | **check** whether the client's bars can be dragged; making them movable is a small modern addition. |
| C4 | [ndGUI thread](https://forums.funcom.com/t/notum-dovvetech-gui-4-34/6549) #6, GoXYZ thread | In dark skins the inventory, backpack and bank slots are so dark that black items vanish. | **missing**: a lighter slot background under dark themes (the client already special-cases dark themes in `chrome::code1`). |
| C5 | Steam screenshots **[seen]** | Newbie OOC is full of credit-seller lines in three of the shots. | **check** what `/filter` (`chatfilter.rs`) offers; a one-click "hide seller spam" pattern would be a modern addition. |
| C6 | [AO tips](https://forums.funcom.com/t/guide-ao-tips/58671) | UI layout lost on a crash or Alt+F4; the cure is copying prefs by hand. | **done** in large part: automatic backups at each start when something changed (0.1.17). **check** that the layout is written as it changes, not only on a clean exit. |
| C7 | [Dreams of Anarchy](https://www.ao-universe.com/main/articles/general-articles/dreams-of-anarchy---new-player-experience) (2011) | Missed tells while away are lost; online/offline only as a dot; quest markers hard to see in very dark or bright places. | Missed-tells list: **missing** (modern). Friends status text and marker contrast: **check**. |
| C8 | [Basic GUI Guide](https://www.ao-universe.com/guides/classic-ao/gameplay-guides-6/basic-gui-guide) | No buff timers or cooldowns besides the attack bar. | **done**: NCU time left, smart hotbars' cooldown sweeps; the original's shortcut bars showing recharge: **check**. |
| C9 | [Wine bugs](https://bugs.winehq.org/show_bug.cgi?id=23403), [dual-boxing](https://dual-boxing.com/threads/17452-Anarchy-Online-Help) | Cursor flicker, a second monitor crashes, multiboxing awkward. | **done** for Linux/macOS builds and the monitor choice; multiboxing aids out of scope. |
| C10 | Steam reviews, Kotaku 2017, GamesRadar | "Clunky, non-intuitive interface", steep learning curve; reviewers send new players to outside sites. | **done** in good part: help assistant, search bar, tradeskill guide, item finder. |

---

## For the sessions working now

- **Water, steam and smoke session:** players' shots and the new engine's pitch lean on water (V1: improved water;
  Borealis lake at sunset, V6) and on steam vents in dark halls (Steam gallery, V5). Reflections are the obvious gap
  (refraction exists, reflection does not). Penumbra's breath steam (V7) may also be theirs.
- **GUI themes session:** the skins players actually run are ndGUI (seven themes, the dark/glass ones most) and AOU
  (bundled), with GoXYZ as a newer one (L6-L8). Two repeated complaints about dark themes: slots that hide dark items
  (C4) and a bottom strip too short for ultrawide screens (M3).

---

## Ranked shortlist

1. **A hide-interface key for screenshots** (modern). Most player screenshots are taken without the interface, and
   the original needs a chat script that still leaves the mail icon; Spiritech has one. Small: one key that skips the
   egui pass and the name plates, with the screenshot key still working.
2. **Prove Interface size at 4K and on ultrawide, with each skin** (modern, already built). Tiny UI at high
   resolutions is the second most common complaint, and the setting is marked "not tried live". Include the skin
   strips that do not span 5120 px (M3).
3. **Load ndGUI through the skin folder and fix what breaks** (faithful to how players run the original). It is the
   skin behind most serious layouts; the loader exists but has never met it. Bundle it only if its licence allows.
4. **Movable attack, cast and use bars** (modern). A named complaint the original cannot fix because they are
   hard-coded; a drag handle and a `layout.ini` place, like the client's health and nano bars.
5. **Lighter item-slot backgrounds under dark themes** (modern). Repeated in three skin threads; a small change in
   the slot drawing.
6. **Chat: a per-channel colour picker and a seller-spam filter** (modern). Spiritech has the first; the second shows
   in every newbie screenshot on Steam.
7. **Window snapping to screen edges and to each other** (modern). Players spend effort lining windows up; Spiritech
   has it; the layout already keeps windows by their nearest edge.
8. **The new engine's promised look: water reflections, god-rays, generated grass** (modern; the original's own new
   engine promised all three). Reflections belong to the water session; grass and god-rays are separate pieces of
   renderer work.
9. ~~The target's-target bar~~: wrong, it was drawn all along; only its click was missing (done 2026-12-05).
10. **Brightness/gamma and an HDR output option** (modern). Old screenshots are remembered as too dark, and players
    bolt on AutoHDR and ReShade.
11. **Search inside shops** (modern), extending the search bar or the shop window; Spiritech lists it.
12. **A list of tells that arrived while away** (modern, small): `/afk` already exists; keep the tells it answered in a
    short list shown on return.

Already done and worth saying so: buff timers and target NCUs, chat timestamps, vertical bars, pets and raid bars,
item search across characters, backpack renaming, settings sync and backups, AA/AF/uncapped frames, view distance,
the mission helper, implant designer and damage meter. The client already covers most of what players install
third-party tools for.
