-- Runs after the plugin (see prelude.luau): the play guard (feature "playGuard"). In a copy that
-- plays, a push and a world job are refused before their first op, every op answered
-- `playing`, and nothing is written; once the play stops they run again.

do
	IS_COPY, COPY_ID, session, running, generation = true, "a", "s", true, 1
	local WS = game:GetService("Workspace")
	make("Model", "Foo", WS)
	local recordings = 0
	local history = game:GetService("ChangeHistoryService")
	local wasBegin = history._extra.TryBeginRecording
	history._extra.TryBeginRecording = function(...)
		recordings += 1
		return wasBegin(...)
	end
	local before = SERIALIZE_TEXT({ WS })

	PLAYING = true
	table.insert(OUTBOX, json({ job = 7, ops = { { op = "mkdir", path = { "Workspace", "New" } }, { op = "mkdir", path = { "Workspace", "Other" } } } }))
	local job, results, now = takePush("s", 1)
	check(job == 7 and now == true, "push: answered at once")
	check(results ~= nil and #results == 2 and results[1].ok == false and results[1].reason == PLAY_REFUSAL and results[2].reason == PLAY_REFUSAL, "push: every op refused playing")
	local rs = runWorld("s", 8, { kind = "pull", units = { { id = "u1" }, { id = "u2" } } })
	check(#rs == 2 and rs[1].error == PLAY_REFUSAL and rs[2].unit == "u2" and rs[2].error == PLAY_REFUSAL, "world: every unit refused playing")
	local ts = runWorld("s", 9, { kind = "apply", units = {}, terrain = { boxes = { { id = "0_0_0" } }, slots = {} } })
	check(#ts == 2 and ts[1].unit == "0_0_0" and ts[1].error == PLAY_REFUSAL and ts[2].error == PLAY_REFUSAL, "terrain: every box and the slots refused playing")
	check(SERIALIZE_TEXT({ WS }) == before and recordings == 0, "nothing written, no recording")

	-- reclaim's world check (feature playRead) reads all the same during Play or a test, which run in
	-- DataModels of their own (EditModeActive false, RunService not running here)
	local sts = game:GetService("StudioTestService")
	game:GetService("CollectionService")._extra.GetTagged = function()
		return {}
	end
	PLAYING = false
	sts._extra.EditModeActive = false
	check(playingNow() == true, "a play elsewhere reads as playing")
	local isRead = { { id = "foo", path = "Workspace.Foo" } }
	local cr = runWorld("s", 20, { kind = "read", check = true, playRead = true, units = isRead })
	check(#cr == 1 and cr[1].error == nil and cr[1].found == true and type(cr[1].fp) == "string", "playRead: the check read is answered " .. encodeJson(cr[1]))
	local tr = runWorld("s", 21, { kind = "read", playRead = true, units = {}, terrain = { boxes = { { id = "0_0_0", corner = { 0, 0, 0 }, have = true } }, slots = true } })
	check(#tr == 2 and tr[1].error == nil and tr[2].error == nil, "playRead: terrain too " .. encodeJson(tr))
	check(runWorld("s", 22, { kind = "read", check = true, units = isRead })[1].error == PLAY_REFUSAL, "a read that doesn't say playRead is refused")
	check(runWorld("s", 23, { kind = "apply", playRead = true, units = isRead })[1].error == PLAY_REFUSAL, "playRead lets nothing write")
	check(SERIALIZE_TEXT({ WS }) == before and recordings == 0, "playRead: nothing written, no recording")
	-- Run simulates in this DataModel: what it holds isn't what was edited
	PLAYING = true
	check(runWorld("s", 24, { kind = "read", check = true, playRead = true, units = isRead })[1].error == PLAY_REFUSAL, "playRead: refused while Run simulates here")
	sts._extra.EditModeActive = nil

	PLAYING = false
	UPLOADS = {}
	table.insert(OUTBOX, json({ job = 10, ops = { { op = "nonsense" } } }))
	local _, after = takePush("s", 1)
	check(after ~= nil and after[1] ~= nil and after[1].reason ~= PLAY_REFUSAL, "push after the play: the ops run again (" .. tostring(after and after[1] and after[1].reason) .. ")")
	local rr = runWorld("s", 11, { kind = "read", copyRead = true, units = { { id = "view", path = "Workspace.Foo" } } })
	check(#rr >= 1 and rr[1].error ~= PLAY_REFUSAL, "world after the play: runs again (" .. tostring(rr[1] and rr[1].error) .. ")")
	history._extra.TryBeginRecording = wasBegin
end

if FAILS > 0 then
	error(FAILS .. " plugin check(s) failed")
end
print("all plugin checks passed")
