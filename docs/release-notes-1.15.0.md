## Gate closes Studios nobody is using

A hidden Studio takes 4 to 9 GB of memory for as long as it is open. Until now Gate closed an idle one only when somebody else waited for the room. Now `gate serve` also closes it when nobody waits:

- **A copy** after 10 minutes without use.
- **A play nobody works in** after 15 minutes. Starting a play counts as use.
- **An hour instead**, for both, when Gate has seen no Studio MCP calls from the session that last used the copy. Gate can't see those calls by itself, so the copy may be in use. The hook under `gate touch --hook` in [agents.md](https://github.com/HortonSoftware/gate/blob/v1.15.0/docs/agents.md) lets it see them.

The copy's file stays. `gate studio up <copy> --wait` opens it again, the first push brings your code back, and `gate world push` your world.

**What stays open:**

- A copy whose world units or terrain boxes hold edits you haven't pulled, or where Gate can't tell. It goes on playing if it was. Gate looks again after 5 minutes, then at growing gaps of up to an hour.
- A copy that runs a job, a test or a multiplayer test, or signs in.
- Every Studio you opened yourself. Gate closes only copies it started.

**What can be lost:** Gate sees only edits in world units and terrain boxes. Anything else you change by hand in a copy, such as a part outside every unit, is gone when its Studio closes. That was always so, but a copy left alone now closes sooner. Put such a change in a unit (`gate world add`) or in code first.

`gate copy list` shows when a copy will be closed, why one was closed, and why an unused one is still open.

To change the time, set `idleCloseSecs` in `~/.gate/budget.json`: seconds, at least 180, or 0 to turn it off. Gate 1.14.0 and older refuse to start with that line in the file, so take it out before you go back.

The agent instructions have a new rule too: agents close their own copy when their next step doesn't need it, and never somebody else's.

## Two fixes on Windows

- **Starting a copy** no longer fails at once when Windows briefly refuses to put Gate's own Studio folder in place. Gate tries again for up to 5 seconds.
- **The auto-recovery files of a closed copy** are moved to Gate's own folder even while other Studios are starting. Before, they could stay behind.

## Gate has a new address

The repo is now [HortonSoftware/gate](https://github.com/HortonSoftware/gate). The old address forwards to it: links, downloads and Git went on working through it when we tried them. A `rokit.toml` that names `StephenSHorton/gate` still installs. When you change it to `HortonSoftware/gate`, rokit asks once to trust the new name (`rokit trust HortonSoftware/gate`).

## Upgrade

The protocol is the same as in 1.14.0, but the plugin has changed. With the 1.14.0 plugin, Gate mostly can't check a copy for unpulled edits while it plays, so an abandoned play in a project with a world folder usually stays open. Everything else here works without the new plugin.

On each computer:

1. Stop an idle serve with `gate serve stop --handover`.
2. Replace gate and gate-view, and Gate Viewer.app on macOS. On macOS, move the new files into place rather than copying over the old ones.
3. Start the serve again with the arguments it had. On macOS, do that within 10 minutes: copies that wait longer are closed.
4. Run `gate plugin install`, save your work and restart Studio. Copies load the new plugin the next time they start.
5. Refresh the agent instructions with `gate skill install` for Claude Code or `gate skill install --codex` for Codex, then start fresh sessions.

Coming from a version before 1.14.0, read the [1.14.0 notes](https://github.com/HortonSoftware/gate/releases/tag/v1.14.0) too.

## How it was checked

- **In a real Studio, on Windows.** A copy of a real place was read before and during a play: three map units gave the same bytes both times, and the count of its terrain was the same. The check for unpulled edits rests on that.
- **Automated tests** use a stand-in for Studio. The full suite ran on Windows.

**Not checked:**

- This version closing an abandoned play in a real Studio by itself.
- Anything on a Mac.
