# Multi-boxing: what it was in Anarchy Online, where this client and server stand, and what could stop it

Research of 2026-12-04. The aim, in the user's words: stop multi-boxing (one person driving many characters at once)
**without** stopping dual logging (a player with two characters on the go, each played by hand). No code was changed;
this is the ground for a choice.

Words used below:

- **Multi-boxing**: one person drives several characters at the same moment, by one input going to several windows
  (broadcasting), by characters that follow and assist a leader on their own, or by scripts that play some of them.
- **Dual logging** (or "two-boxing" by hand): two characters online, and the player switches windows to act with the
  one that needs it: a buffer, a trader, a bank, a pet alt. Each action is the player's own key or click in the
  window in front.

The line the options below are drawn on: **one physical input, one action, in one window.** A dual-logger never needs
a keystroke to land in a window that is not in front, nor a character that acts by itself. A multi-boxer does.

---

## 1. Multi-boxing in the original game

Sources are players' posts unless marked; **nothing from Funcom names ISBoxer, keyclone or broadcasting**. The old
official forum archive no longer resolves, the ISBoxer forum's AO thread refused the fetch, and Reddit was not
reached, so the picture is thinner than the game's age suggests.

### 1.1 How it was done

- **Broadcasting tools.** Keyclone on dual-boxing.com in 2008–09: one player ran five accounts (an Enforcer leading
  three Nano-Technicians and a Doctor), later six with a Meta-Physicist buffer, in 640x480 windows at 16-bit colour
  because the old engine choked on several clients
  ([thread 17452](https://dual-boxing.com/threads/17452-Anarchy-Online-Help)); planned teams of a Doctor with four
  Soldiers or Engineers plus a buffer ([thread 5396](https://dual-boxing.com/threads/5396-Anarchy-Online-Brainstorming)).
  A 2012 guide ran three clients on one PC with HotkeyNet: one key made all jump, another made them heal the leader;
  the install folder was copied per client only to keep separate settings
  ([guide](https://backspace00.wordpress.com/2012/12/28/multi-boxing-the-mmorpg-anarchy-online/)). "Boxer" software is
  named in a 2019 Funcom-forum thread
  ([thread](https://forums.funcom.com/t/does-funcom-turns-blind-eye-agianst-third-party-program-multiboxing/95271)).
- **Follow and assist macros did the rest.** Each extra character had hotbar macros for `/follow` and `/assist
  <leader>` (which works only while the leader fights); in 2009 boxers asked Funcom for a named `/follow`. A 2020
  post describes every character's abilities put on one key with the F10 bars plus follow
  ([thread](https://forums.funcom.com/t/thoughts-on-multiboxing-on-ao/129724)).
- **Several clients per machine** were never locked: three in 2012, five or six in 2009, no switch needed. (Under
  CrossOver a second copy of the same bottle will not start, which is Wine's limit, not the game's.)

### 1.2 Where it showed

- PvE raids (Beast, DB3, HI reported as commonly boxed in 2019), Inferno spawns, outdoor event bosses, and **selling
  loot rights** to no-drop raid loot ([2019 thread](https://forums.funcom.com/t/thinking-of-coming-back/53738), the
  2019–20 "blind eye" thread above).
- **Tower wars:** a returning player in 2019 describes tower fights as one person followed by five alts attacking
  together (same 2019 thread). A "no multi-boxing" agreement for Notum Wars is mentioned in a thread title not read.
- One 2020 claim of unattended AXP farming bots in Arid Rift.
- The 2019 fresh server filled at once with people bringing six accounts
  ([Steam](https://steamcommunity.com/app/396280/discussions/0/1835685838077532461)).

### 1.3 What Funcom did

- **Rules:** the AO Rules of Conduct ([PDF](https://cdn.funcom.com/legal/AO_RulesofConduct.pdf)) say nothing of
  several accounts, macros or bots. Players cite a Terms of Service clause against cheats, bots and third-party
  software (text not reached). Hearsay of a GM and of a support ticket: attended boxing with one paid account per
  client is allowed, unattended play is not (neither source could be opened).
- **Enforcement:** by every account read, none; video reports went unanswered (2019), a tower-battle report got no
  action (2021). Players disagree on whether Funcom allowed it or just did not enforce.
- **Game rules that did bite:** patch 18.8.4 (16 Sept 2015) made `/assist` return no target when the target and the
  target's target are both players; 18.8.5 extended it to pets
  ([Athen Paladins forum](https://www.athenpaladins.org/forums/viewtopic.php?p=69099); no reason given, read by
  players as aimed at PvP assist trains). By 2019 `/follow` and `/assist` macros did not work in 5–25% gas (PvP
  areas), and players say PvP boxing became rare there
  ([2019 thread](https://forums.funcom.com/t/thinking-of-coming-back/53738)). The fan server Project Rubi-Ka keeps the
  rule: following players is allowed except in low-suppression gas ([changelog](http://project-rk.com/pages/changelog/)).
  **Neither is in this client** (`net.rs:10376` assists whoever fights; `/follow` checks no gas): both may well be
  server-side in the original. Check before porting.
- Tolerated third-party tools, for scale: chat bots (Budabot, Tyrbot, BeBot) ran for twenty years; the mission
  auto-clicker Clicksaver was accepted in practice.

### 1.4 What players said

- **Against:** one person soloing raid content on six characters; boxers controlling no-drop loot so others buy loot
  rights instead of raiding; pick-up groups dying out; PvP and tower fights decided by one person's six professions;
  spawns and outdoor bosses taken; credits inflation.
- **For:** a low population needs it to do content at all; boxers help others through quests and raids; selling loot
  rights lets others in; "one key, one action per client".
- **Where many drew the line:** accepted in PvE, not in PvP; accepted when each command is the player's own, not
  macro cycles.

### 1.5 Dual logging as players did it

A buffer alt (Meta-Physicist, Trader, or a free-account Agent using False Profession to cast others' buffs:
[Steam 2018](https://steamcommunity.com/app/396280/discussions/0/1733210552691248937)), a second account for team
missions ("multibox-lite"), a second character to solo hard instances with; bank and trader alts are assumed
everywhere but went unsourced. No numbers on how common it was. In every case the second character acts rarely and
by its own click: a buff every so often, a trade, a heal.

### 1.6 How other games drew the line

| Game | Rule | How enforced | How well |
|---|---|---|---|
| EVE Online (from 1 Jan 2015) | Boxing allowed; input broadcasting and multiplexing banned | Server-side watching of game events (method unpublished) | Players still report same-millisecond warps in 2026 ([forum](https://forums.eveonline.com/t/game-breaking-lack-of-enforcement-against-input-broadcasting-multi-input-automation/514029)) |
| WoW (Nov 2020, widened May 2021) | Boxing allowed; broadcasting, then any mirroring or streamlining, banned ([news](https://worldofwarcraft.blizzard.com/en-us/news/23558957/policy-update-for-input-broadcasting-software)) | Unpublished | Mixed |
| Guild Wars 2 | One keystroke may act on one account only | Unpublished | — |
| Shroud of the Avatar | Boxing allowed, not automatic skills | Client + server: skills and auto-attack only engage while the client is in front ([MassivelyOP](https://massivelyop.com/?p=262474)) | Mechanism, not policing |
| Project 1999 (EQ fan server) | One client per person; households apply for an IP exemption ([policy](https://wiki.project1999.com/Play_nice_policy), [exemption](https://wiki.project1999.com/IP_Exemption)) | Per-IP limit + GMs acting on reports | Works for a small server with staff |
| EQ True Box (Daybreak) | One account per computer (not per IP, so families can play) | Client instance check, VM detection ([help](https://help.daybreakgames.com/hc/en-us/articles/230630767)) | Boxers with several PCs still box; some VM users banned |
| OSRS | No macroing; software that makes clicks or keys banned | Server-side detection + banned client features list | — |

The pattern: **rules with no mechanism behind them did not hold** (AO, EVE, WoW by players' accounts); what held
was a game mechanic (AO's assist and gas rules), a hard limit the server or client enforces (True Box, P1999), or
input that only counts in the window in front (Shroud of the Avatar). The common wording: one person may run
several accounts; one input may not drive several clients; no unattended play.

Not verified: the ISBoxer thread, the GM quote and the ticket reply, the ToS text, any Funcom bot policy, the Notum
Wars agreement, a claimed 2011 key-binding change.

---

## 2. Where the new client stands (modern-anarchy-online, `e4da7b03`)

### 2.1 Input: keys reach a window that is not in front

- Keys come in as winit `WindowEvent::KeyboardInput` (`crates/mao-client/src/viewer.rs:2035`) and go through the
  keymap to `App::act`, which sends an `Input` snapshot over the channel to the network thread
  (`live.input.send(self.keys)`, `viewer.rs:2021`, `:2080` `send_moves`). Mouse buttons: `viewer.rs:1950`.
- **Nothing checks that the window is in front.** `self.focused` is kept (`viewer.rs:1871`) but used only for the
  frame limit and the controller. winit 0.30.13 turns any `WM_KEYDOWN`/`WM_KEYUP` that reaches the window procedure
  into a `KeyboardInput` event, focused or not (`platform_impl/windows/keyboard.rs:106`, no foreground check). So the
  oldest and simplest broadcasters, which `PostMessage` key messages to every game window (keyclone, HotkeyNet,
  AutoHotkey's `ControlSend`), work against this client today.
- Raw mouse motion (`device_event`, `viewer.rs:1716`) uses winit's default `DeviceEvents::WhenFocused`, so it only
  comes while focused. The controller is read only while focused (`viewer.rs:1352`: `self.focused && ...`); that is
  already the rule this report proposes for the keyboard.
- Nothing tells real input from injected input. `SendInput` (what most macro tools use) only reaches the window in
  front, so on its own it cannot drive a background window; it matters for bots that play the front window, not for
  broadcasting.

### 2.2 Automation already in the client

- **`MAO_AUTOPLAY`** (`net.rs:9502`, words at `net.rs:10551`..): an environment variable that, on a clock, targets
  the nearest thing by name, **`kill=<name>`** (target, follow, attack), `follow`, `attack`, `corpse` + `loot`,
  `usenear=`, `talk`, `answer=<n>`, `x` (sit). It is a test hook for unattended live tests, compiled into every
  build including releases. With a list of steps it is most of a farming bot, in a public binary.
- **`MAO_CAMERA_SCRIPT`** (`viewer.rs:838`, steps in `ui.rs:831`): timed key presses and clicks, held movement keys,
  `cast@`, `useitem@`, `target@`, `type@` chat lines. Also in every build.
- **Script files** (`scripts.rs`): `/script <file>` or `/<file>` queues chat lines, one a frame, with `/delay <ms>`.
  The original's rules (FUN_100b1517 / FUN_100b1d6c), ported as they were. A script whose last line names itself
  queues itself again (`Runner::add` just extends the queue), so a script can **loop for ever** with a delay between
  rounds. That is as the original allows as far as read; worth checking in GUI.dll before relying on it.
- **Text macros** (`macros.rs`, `/macro`): one press runs one line (which may start a script).
- **`/follow`** (`net.rs:10625`): the client walks its own character after the target, re-aimed every tick, until a
  movement key is pressed. Chains are possible (B follows A, C follows B). As the original.
- **`/assist [name]`** (`net.rs:10375`): selects the named character's opponent **and attacks it** in one command.
  As the original (`N3Msg_AssistFight`). Bound to a key on every boxed character, this is the classic "one press,
  everybody attacks the leader's target" — but only if the key reaches every window (2.1).

### 2.3 Several clients on one machine

- Nothing limits it: no single-instance lock, no mutex, no listener. Two clients at once is a supported test setup
  (memory note on scripted live tests; `docs/CLIENT_UI.md` "Duel"). Each client is its own process with its own
  connection; nothing is shared between them, so the client itself does no broadcasting between its windows.
- The client is MIT and public: **any rule that lives only in the client can be removed** by whoever builds it. A
  client rule only stops people who use the released binary, and it raises the bar for the lazy; it proves nothing to
  a server.

## 3. Where the private server stands (ao-server, `server/build-out` at `44105a1c`, read only)

- **Accounts:** a login is checked against the account's password (`server.rs` `handle_login`), then a ticket is
  issued **per character** (`World::issue_ticket`, `world.rs:193`); the game connection must show it. Players are kept
  by character id (`World::join`, `world.rs:342`).
- **Nothing ties a character online to its account or address.** Two characters of one account can both be in the
  world at once; any number of accounts from one address can too. The peer address is only written to the trace
  (`server.rs:100`). (In the original, by every player account read, one account had one character online at a
  time: boxers paid one account per window, and `/camp` was how one account changed to an alt. Not seen in a Funcom
  text.)
- **Fights are paced by the server**: swings come on the weapon's attack + recharge time (`combat.rs:149`,
  `swing_time`), and movement is the server's own copy of the character run from the movement flags (as the original,
  memory note on movement messages). So a bot cannot attack faster than a hand; the gain of boxing is **numbers**,
  not speed.
- No action rate limit, no per-address or per-account cap, no record of who acted when beyond the trace.

---

## 4. Options

Each option says what it stops, what it costs an honest dual-logger, how it is got round, and where it lives. "Client"
means the public client: it binds only the released binary, and anyone who builds their own can remove it. "Server"
means ao-server, which the client cannot change.

### A. Input only in the window in front (client) — small

Drop key presses, mouse presses and wheel steps that arrive while `self.focused` is false (releases still pass, so
nothing sticks held). Windows activates a window before delivering the click that brought it forward, so a click into
another client still acts.

- **Stops:** every broadcaster that posts key messages to background windows (keyclone, HotkeyNet, AutoHotkey
  `ControlSend`): the way AO was boxed in 1.1. With it, a `/assist` or `/follow` key reaches only the window in front,
  so "one key, everybody attacks" is gone.
- **Costs a dual-logger:** nothing; they switch windows to act anyway. (Someone who types into a background window by
  some tool loses that.)
- **Got round by:** a custom build; tools that inject into the process and fake focus (ISBoxer's kind). Raises the
  bar from a free hotkey tool to a hooking tool.
- **Faithful?** A departure in principle (the original took posted keys, as far as known); a DEVIATIONS entry.
- Same as Shroud of the Avatar's rule, client half.

### B. Reject injected input (client) — medium, not recommended as a hard rule

On Windows, injected keys can be told apart: a low-level hook sees `LLKHF_INJECTED`, or raw input shows no device
handle for `SendInput` events; posted messages bring no raw input at all. macOS event taps can see the posting process;
X11's `XSendEvent` sets a flag but XTest does not; Wayland allows no cross-program injection except through uinput,
which looks like a real device.

- **Stops:** bots that drive the front window by `SendInput` (a farming macro on one character), plus what A stops.
- **Costs:** the on-screen keyboard, speech and accessibility tools, AutoHotkey key remaps used for comfort or
  disability, Steam Input's keyboard emulation, some remote-desktop setups. Those are honest players.
- **Got round by:** a USB device that types (an Arduino as keyboard), an Interception-style driver, uinput, a custom
  build. Cheap for someone determined.
- Different per platform, easy to get wrong, and a test hook would need its own path. Better as a **signal** sent to
  the server (option F) than as a refusal.

### C. A cap on clients per machine (client) — small

A named OS lock (a counted Windows semaphore; a lock file in the run folder elsewhere) refuses a third client.

- **Stops:** six windows on one PC with the released binary.
- **Costs:** nothing at two; someone wanting a third (main, buffer, trader) is refused.
- **Got round by:** a custom build, a second user account or VM, a second PC. Weak alone; cheap; an honest message
  rather than a wall. True Box did this client-side and still needed VM detection.

### D. One character online per account (server) — small

A second login of an account ends the first character's session (or is refused), as the original behaved.

- **Stops:** one account driving all its characters at once (possible today: `world.rs:342` keys players by
  character only).
- **Costs:** dual logging needs two accounts, as in the original.
- **Got round by:** more accounts. On this private server accounts are made in the admin panel (`server.rs`: an
  unknown account is refused), so the admin controls that supply. This is the strongest lever a private server has.

### E. A cap on characters online per address (server) — small

At entry, count characters in the world whose connection comes from the same IP; refuse past N (default 2), with an
admin allow-list and higher N for named households.

- **Stops:** a fleet from one connection, regardless of client.
- **Costs:** households and LAN parties behind one address (the allow-list), carrier-grade NAT for mobile players.
- **Got round by:** a VPN or proxy per client: possible but a nuisance per window, and visible in the admin log.
- Project 1999's rule, which works for a small server with staff.

### F. Lock-step detection (server) — medium

The server sees every message with its time. Record, per character, the "decision" messages (attack, assist's select
+ attack, nano cast, use item, follow start, jump, target changes). When three or more characters — or two, many
times — of one address or account group send the same kind of decision within ~50–100 ms of each other again and
again over minutes, flag them. A hand switching windows needs a few hundred milliseconds per switch and cannot keep
two characters in step for long; a broadcaster does it every time.

- **Stops:** broadcasting by any means (hooking tools, hardware, custom builds), because it judges the result.
- **Costs:** none if it only flags and a person decides; two friends counting down "attack on 3" will not stay within
  50 ms over and over.
- **Got round by:** random delays in the broadcaster (some tools have them). That blunts boxing (the extra
  characters act late) without making it impossible; widen the window and weigh how often, not just how close.
- Lives with the admin: a `.gm` report ("characters acting in step"), a log, no automatic ban at first. Tune it on
  the user's own two-client tests before it acts.

### G. Limits on follow, assist and script loops (client, partly server) — small

- **Port the original's two later rules:** `/assist` gives no target when the target and the target's target are both
  players (18.8.4), and pets too (18.8.5); no following players in 5–25% gas. Faithful to the original's last state,
  cuts PvP assist trains. Check first whether the original did them in Gamecode (client) or on the server; if on
  the server, ao-server is the place.
- **No follow chains:** refuse `/follow` of a character that is itself following. Costs nearly nothing honest.
  Client-only: the server sees movement, not "following".
- **Script loops:** a script that names itself while running is not queued again (or a cap of N lines a minute).
  Departure from the original if it allowed loops; costs nothing to normal scripts.
- **Got round by:** a custom build for the client parts. Small help on its own; with A, the follow/assist keys are
  no longer a broadcast lever anyway.

### H. Take the bot hooks out of release builds (client) — small, do it anyway

`MAO_AUTOPLAY` (`kill=`, `follow`, `attack`, `corpse`, `loot`, ...) and `MAO_CAMERA_SCRIPT` are in every build. Put
them behind a cargo feature (e.g. `test-hooks`) that the live-test runners turn on and release builds leave off.

- **Stops:** a ready-made farming bot in the public binary, set by environment variables.
- **Costs:** nothing to players; the test runners add the feature.
- **Got round by:** a custom build (as anything in the client), but then they write their own bot; it is no longer
  handed out.

### I. Action rate limits (server) — not recommended for this

The server already paces swings by the weapon (`combat.rs` `swing_time`) and runs movement itself, so one character
cannot act faster than a hand. A cap per address summed over characters would hit two dual-loggers in one house as
hard as one boxer. Worth having only as flood protection, not against boxing.

### J. Make extra characters not pay (server) — larger, design decision

Per address (or account group), only the first two characters in one team or fight earn XP and loot rights, or count
toward a tower fight. Nothing is forbidden; a six-box fleet just earns like two.

- **Stops:** the payoff of farming fleets and loot-right selling, and fleets in tower wars.
- **Costs:** a household of three in one team; needs the same allow-list as E.
- **Got round by:** addresses (VPNs), as E.
- Changes game rules the original did not have; only if A–F leave a problem in practice.

### K. Rules and admin tools (server) — small

A written rule ("several characters is fine; one input may not drive several clients; no unattended play"), a
`.gm` listing of characters by address and account, and the reports of F. The rules held nowhere without a mechanism
(1.6), but on a small private server with staff they decide the grey cases.

## 5. Recommended combination

1. **Client, now:** A (input only in the front window), H (bot hooks off in release builds), and the script-loop part
   of G. Small, cost an honest dual-logger nothing, and the released binary stops being a target for hotkey
   broadcasters and stops shipping a bot.
2. **Server, the real line:** D (one character online per account, as the original) and E (two characters per
   address by default, with an admin allow-list). Since accounts come from the admin panel, together they mean a
   person gets as many characters online as the admin lets them have, whatever client they run.
3. **Server, for those who get round 1 and 2:** F (lock-step detection) as a flag to the admin, plus K's `.gm`
   listing. Tune on the user's own two-client runs first.
4. **Faithful extras, after a check of where the original did them:** G's 2015 `/assist` rule and the gas rule for
   follow/assist.
5. **Leave for now:** B as a hard rule (hurts accessibility users, beaten by cheap hardware; maybe later as a signal
   to F), C (the server's E does the job and cannot be removed), I, and J unless fleets still show up.

What this does not do: stop a determined person with several PCs, several admin-granted accounts and a hardware
broadcaster with random delays. Nothing short of staff does; F makes them visible.

## 6. What was done (2026-12-04, the user's choice: "Client parts only")

Uncommitted in the working tree of modern-anarchy-online:

- **A:** `viewer.rs` `window_event` drops key presses, mouse presses, wheel steps and typed text (`Ime` preedit and
  commit) while the live window is not in front (`is_press`); releases and pointer moves pass. Test
  `camera_tests::only_presses_are_kept_from_a_window_behind`.
- **H:** a `test-hooks` cargo feature, on by default; `MAO_AUTOPLAY` (`net.rs`) and `MAO_CAMERA_SCRIPT` (`viewer.rs`)
  are read through `test_hooks::var`, which reads nothing without it. The four packaging scripts build with
  `--no-default-features`. The user's live-test runners and every `cargo build` keep the hooks unchanged.
- **G, script loops:** `scripts::Runner::add_named` keeps the names queued since the queue was last empty; a script of
  one of those names is refused ("Script '…' is running already: not started again.") until the queue runs out. Test
  `scripts::tests::a_script_does_not_queue_itself_again`.
- `CHANGELOG.md` (Unreleased, "Input") and `docs/RELEASING.md` say so. No `docs/DEVIATIONS.md` entries were added
  (A and the script rule depart from the original).
- Not done: G's follow/assist rules (the 2015 `/assist` rule and the gas rule need a check of where the original did
  them), B, C, and every server option.
- Not tried live: with two clients, a key posted to the window behind should do nothing, and a click into it should
  bring it forward and act (on Windows).
