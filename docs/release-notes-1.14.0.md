## Games written in Blood

With [Roblox Transfusion](https://hortonsoftware.github.io/roblox-transfusion/) ([source](https://github.com/HortonSoftware/roblox-transfusion)) you write a Roblox game in [Blood](https://github.com/anomalyco/blood), and its compiler turns the game into Luau. Gate now knows such a game by its files and builds it by itself: `gate land` runs `blood run -- build <game>` at the top of the repo. The project file needs no line for that. A `gate.land.build` that is already there still decides.

- A push of a game that isn't built yet says which command builds it, and in which folder.
- Without `blood` on the PATH, a land that picks this build itself stops before it, pushes nothing and says what to install.

[Starting a new game with gate](https://github.com/StephenSHorton/gate/blob/v1.14.0/docs/new-game.md) now has a part on Blood: how to begin a game (`blood run -- begin ../harbour`), its project file, and the daily loop. Roblox Transfusion is young and runs on Windows only so far. Its README says what else a computer needs.

Nothing changes for other projects.

## The place as text: `gate world tree`

`gate world tree` prints what stands in the place:

```
-- what stands in the place, written by gate world tree
StarterPlayer Credits=500
Workspace :Gravity=60
  Dock Model #Dock @-20,3,-10 Reach=90
    Ferry Model #Ferry @0,3,-20 :Orientation=0,90,0 Captain="Ada"
      Bell ProximityPrompt :ActionText="Ring" :HoldDuration=0.5
    -- 96 more
```

It reads the world units in your worktree and what the project file says itself. It needs no Studio, no serve and no copy. An instance has a line when it has a tag or an attribute, does something (a prompt, a seat, a light, a text), marks a spot, or holds one that does. The rest is counted, like the 96 above.

- `gate world tree dock` shows only the unit `dock`.
- `gate world tree --all` gives every instance a line.
- `gate world tree --out place.txt` writes it to a file, and only when the text changed. Keep that file in Git, and its diff says what a change did to the place.
- `gate world tree --json` has the same text with its counts.

Tests and scripts outside Studio can read it too, because its form is fixed: see "The place as text" in [agents.md](https://github.com/StephenSHorton/gate/blob/v1.14.0/docs/agents.md).

What neither the units nor the project file hold isn't in it, such as something you built in a copy and didn't pull yet. Colours, materials and other looks are left out, and terrain is only a number of boxes. The project needs a world folder (`"gate": {"world": "world"}` in the project file).

## `gate test` runs a project's own tests

Until now `gate test` ran Jest specs. If your tests run outside Studio in another way, name the command in the project file that `gate test` reads (`test.project.json`, or `default.project.json` when there is none):

```json
"gate": {"test": {"command": "lune run tests"}}
```

`gate test` then runs it in that file's folder. It needs no Studio, no serve and no copy.

- `gate test door` puts `"door"` at the end of the command, which decides what to do with it.
- Exit code 0 means that the tests passed, 1 that they couldn't run, and 2 that something in the command failed: a test, or a build in front of the tests.
- There is no time limit unless you give one with `--timeout`.
- A command that writes a small report gives `gate test --json` each test by name: see "A test command of the project's own" in [agents.md](https://github.com/StephenSHorton/gate/blob/v1.14.0/docs/agents.md).

A game written in Blood needs no such line: `gate test` plays its tests with `blood run -- test <game>`. The first run on a computer builds the compiler, which takes about a quarter of an hour.

Projects with Jest specs are tested as before. In a project that has both, `gate test --tier studio` runs the specs in Studio.

## A push and a land name the scripts edited in Studio

When somebody edited a script in Studio and the project's version hasn't changed since, Gate keeps the edit. Until now it only counted such a script as unchanged, so nobody learned that Studio holds something Git doesn't. Now `gate push` and `gate land` name it:

```
  kept as edited in Studio (the project's version hasn't changed): ServerScriptService.TS.Prices, line 12 of out/server/Prices.luau (from src/server/Prices.ts)
```

Below that they say what to do about it: bring the edit into the source, or, in the shared place, have it changed back in Studio.

- For a game written in Blood they name the line of Blood to change, such as `games/gym/mech.blood:41`. So does a refusal, when Studio and the project changed the same lines.
- For roblox-ts they name the `.ts` file, without a line in it, because roblox-ts doesn't record any.
- With `--json` the list is `studioEdits`, with both texts where they differ.

Nothing else changes for such a script: Gate writes, merges, keeps and refuses as before, with the same exit codes. The line comes with each push and land until the project builds exactly what Studio has, or the edit is gone from Studio. Only scripts are named, not edited properties, models or tables. A land that finds the code of `main` already in the place compares no scripts, so it names none: `gate land --dry-run --again` does.

`gate push --force` overwrites all of these scripts too, not only the ones a push refuses. It always did, and its help now says so.

## References and welds in a land

`gate land` could go wrong with a unit that points at something which the same land changes or brings. Four cases are fixed:

- **A land no longer clashes with itself.** `main` pointed a reference at something new, and the same land deleted, moved, renamed or replaced what it named before. Gate took that for somebody's edit, and later lands refused until `--take-ours`. What a person points elsewhere or clears is still theirs.
- **A weld goes over in one land** when `main` points it at another part and replaces the old part. Before, that took two.
- **A model gets the `PrimaryPart` that `main` names** when the old one was replaced with something that can't be one. Before, it ended up without it.
- **What a unit still lacks is no longer forgotten.** When it points at something in another unit, and that one didn't go in, or only after it, the reference or weld used to stay missing for good. Now the land says that the unit is `unfinished` and what it lacks, and ends with exit code 2. The next land after the other unit is in finishes it. What people change in the unit until then stays.

With `--json`, a unit can now also have the state `unfinished`, with what it lacks under `left`, or `deleted`: somebody deleted an unfinished unit in the shared place, so nothing is left to finish. `deleted` alone is no error.

## Upgrade

The protocol is the same as in 1.13.3, but the plugin has changed. The first three of the fixes for references and welds are in it. A Studio with the 1.13.3 plugin goes on working without those three, and everything else here needs no new plugin.

The names of edited scripts come from `gate serve`. A serve that still runs from before goes on without them until it is started again.

Update every computer that lands into the place. An older Gate drops the note of what an unfinished unit still lacks, and then that stays missing.

On each computer:

1. Stop an idle serve with `gate serve stop --handover`.
2. Replace gate and gate-view, and Gate Viewer.app on macOS. On macOS, move the new files into place rather than copying over the old ones.
3. Start the serve again with the arguments it had. On macOS, do that within 10 minutes: copies that wait longer are closed.
4. Run `gate plugin install`, save your work and restart Studio. Copies load the new plugin the next time they start.
5. Refresh the agent instructions with `gate skill install` for Claude Code or `gate skill install --codex` for Codex, then start fresh sessions.

Coming from a version before 1.13.3, read the [1.13.3 notes](https://github.com/StephenSHorton/gate/releases/tag/v1.13.3) too.

## How it was checked

- **By hand, on Windows.** With the real `blood`, `gate test` played the tests of a new game and of the framework's own example, the gym: 3 and 62 tests, all passed. `gate world tree` wrote a place of 1,077 parts, in which the position and rotation of each part agree with what `gate world textconv` prints from the unit files. It read ten other places without an error.
- **Automated tests** use a stand-in for Studio, and one for `blood`. The full suite ran on Windows.

**Not checked:**

- A land of a game written in Blood into a real place, built with the real `blood`.
- The names of edited scripts, and the fixes for references and welds, in a real Studio.
- Games written in Blood, `gate world tree` and a project's own test command on a Mac.
- A project's own test command while a `gate serve` runs on the same computer.
