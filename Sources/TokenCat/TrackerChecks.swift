import CoreServices
import Foundation
import SQLite3

/// Synthetic metadata-only regressions. No network calls, accounts, or actual transcript text.
func runTrackerChecks() -> [String] {
    var failures: [String] = []
    var checks = 0
    func check(_ valid: @autoclosure () -> Bool, _ description: String) {
        checks += 1
        if !valid() { failures.append(description) }
    }
    func line(_ value: [String: Any]) -> Data {
        var data = (try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys])) ?? Data()
        data.append(10)
        return data
    }
    func feed(_ parser: TokenLogParser, _ value: [String: Any]) {
        parser.consume(line(value))
    }
    func codex(_ type: String, _ timestamp: String, _ extras: [String: Any] = [:]) -> [String: Any] {
        var payload: [String: Any] = ["type": type]
        extras.forEach { payload[$0.key] = $0.value }
        return ["type": "event_msg", "timestamp": timestamp, "payload": payload]
    }
    func usage(_ total: Int, _ last: Int, _ timestamp: String) -> [String: Any] {
        codex("token_count", timestamp, ["info": [
            "total_token_usage": ["output_tokens": total, "input_tokens": 90_000,
                                  "cached_input_tokens": 80_000, "reasoning_output_tokens": total / 2],
            "last_token_usage": ["output_tokens": last, "input_tokens": 90_000]
        ]])
    }
    func assistant(_ id: String, _ count: Int, _ timestamp: String, _ uuid: String) -> [String: Any] {
        ["type": "assistant", "timestamp": timestamp, "uuid": uuid,
         "message": ["id": id, "model": "fixture-model", "usage": ["output_tokens": count,
             "input_tokens": 60_000, "cache_creation_input_tokens": 40_000, "cache_read_input_tokens": 50_000]]]
    }

    let parser = TokenLogParser(source: .codex)
    feed(parser, usage(1_000, 30, "2026-10-04T01:00:00Z"))
    feed(parser, codex("task_started", "2026-10-04T01:00:01Z", ["turn_id": "turn-a"]))
    feed(parser, usage(1_100, 100, "2026-10-04T01:00:02.500Z"))
    feed(parser, usage(1_100, 100, "2026-10-04T01:00:02.600Z"))
    feed(parser, usage(1_150, 50, "2026-10-04T01:00:03Z"))
    feed(parser, codex("task_complete", "2026-10-04T01:00:04Z", ["turn_id": "turn-a", "duration_ms": 3_000]))
    check(parser.completion?.output == 150, "Codex: duplicate cumulative usage or cache/reasoning was counted twice")
    check(parser.completion?.durationSeconds == 3 && parser.lastTurnDuration == 3,
          "Codex: the client-reported turn duration must be kept apart from its output")
    feed(parser, codex("task_started", "2026-10-04T01:00:05Z", ["turn_id": "turn-a"]))
    check(!parser.isActive(at: ISO8601DateFormatter().date(from: "2026-10-04T01:00:05Z")!), "Codex: replayed completed turn reopened")

    let compacted = TokenLogParser(source: .codex)
    feed(compacted, codex("task_started", "2026-10-04T02:00:00Z", ["turn_id": "compact"]))
    feed(compacted, usage(100, 100, "2026-10-04T02:00:01Z"))
    feed(compacted, usage(20, 20, "2026-10-04T02:00:02Z"))
    feed(compacted, usage(60, 40, "2026-10-04T02:00:03Z"))
    feed(compacted, codex("task_complete", "2026-10-04T02:00:04Z", ["turn_id": "compact", "duration_ms": 4_000]))
    check(compacted.completion?.output == 160, "Codex: cumulative reset during compaction")
    let tail = TokenLogParser(source: .codex)
    feed(tail, usage(900, 50, "2026-10-04T02:00:01Z"))
    feed(tail, codex("task_complete", "2026-10-04T02:00:02Z", ["turn_id": "missing", "duration_ms": 2_000]))
    check(tail.completion == nil, "Codex: missing turn start invented a speed")

    let forked = TokenLogParser(source: .codex)
    feed(forked, ["type": "session_meta", "payload": ["id": "child-session", "cwd": "/tmp/ChildProject",
        "timestamp": "2026-10-04T02:00:10Z", "source": ["subagent": ["parent_thread_id": "parent"]],
        "agent_path": "/root/child"]])
    feed(forked, codex("task_started", "2026-10-04T02:00:11Z",
        ["turn_id": "parent-turn", "started_at": "2026-10-04T02:00:00Z"]))
    feed(forked, usage(100, 100, "2026-10-04T02:00:12Z"))
    feed(forked, codex("task_complete", "2026-10-04T02:00:13Z", ["turn_id": "parent-turn", "duration_ms": 13_000]))
    check(forked.completion == nil && forked.lastActivity == nil && forked.latestOutput == nil,
          "Forked Codex session inherited parent turn usage or activity")
    feed(forked, ["type": "turn_context", "payload": ["model": "child-model", "turn_id": "child-turn"]])
    feed(forked, codex("task_started", "2026-10-04T02:00:14Z", ["turn_id": "child-turn"]))
    feed(forked, usage(120, 20, "2026-10-04T02:00:14.500Z"))
    feed(forked, codex("task_complete", "2026-10-04T02:00:15Z", ["turn_id": "child-turn", "duration_ms": 1_000]))
    check(forked.isSubagent && forked.completion?.output == 20 && forked.lastTurnDuration == 1
          && forked.model == "child-model" && forked.completion?.model == "child-model",
          "Forked Codex session failed to measure its own first turn independently")

    let claude = TokenLogParser(source: .claude)
    feed(claude, ["type": "user", "uuid": "human", "timestamp": "2026-10-04T03:00:00Z",
                  "message": ["content": [["type": "text"]]]])
    feed(claude, assistant("msg-a", 100, "2026-10-04T03:00:01.500Z", "a1"))
    feed(claude, assistant("msg-a", 150, "2026-10-04T03:00:02Z", "a2"))
    feed(claude, ["type": "user", "uuid": "tool", "timestamp": "2026-10-04T03:00:03Z",
                  "message": ["content": [["type": "tool_result"]]]])
    feed(claude, assistant("msg-b", 50, "2026-10-04T03:00:04Z", "b"))
    feed(claude, assistant("msg-b", 50, "2026-10-04T03:00:04.500Z", "b2"))
    feed(claude, ["type": "system", "subtype": "turn_duration", "parentUuid": "b2",
                  "timestamp": "2026-10-04T03:00:05Z", "durationMs": 5_000])
    check(claude.completion?.output == 200, "Claude: message ID maximum usage or tool-result boundary")
    check(claude.completion?.durationSeconds == 5 && claude.context?.usedTokens == 150_000
          && claude.context?.windowTokens == nil,
          "Claude: durationMs or the absolute input-side context (input + cache) was not kept")
    feed(claude, ["type": "user", "uuid": "human2", "timestamp": "2026-10-04T03:01:00Z",
                  "message": ["content": [["type": "text"]]]])
    feed(claude, assistant("msg-a", 150, "2026-10-04T03:01:01Z", "old"))
    feed(claude, assistant("msg-c", 30, "2026-10-04T03:01:02Z", "c"))
    feed(claude, ["type": "system", "subtype": "turn_duration", "parentUuid": "c",
                  "timestamp": "2026-10-04T03:01:03Z", "durationMs": 3_000])
    check(claude.completion?.output == 30, "Claude: prior-turn message replay leaked into a new turn")
    let unknown = TokenLogParser(source: .claude)
    feed(unknown, ["type": "user", "uuid": "human", "timestamp": "2026-10-04T03:00:00Z",
                   "message": ["content": [["type": "text"]]]])
    feed(unknown, assistant("msg", 100, "2026-10-04T03:00:02Z", "out"))
    feed(unknown, ["type": "system", "subtype": "turn_duration", "timestamp": "2026-10-04T03:00:03Z"])
    check(unknown.completion?.output == 100 && unknown.completion?.durationSeconds == nil && unknown.lastTurnDuration == nil,
          "Claude: a missing durationMs must stay unknown rather than come from log times")
    check(!unknown.isActive(at: ISO8601DateFormatter().date(from: "2026-10-04T04:00:03Z")!), "Old unfinished turn stayed active")
    let claudeTail = TokenLogParser(source: .claude)
    feed(claudeTail, assistant("tail", 100, "2026-10-04T03:00:02Z", "out"))
    feed(claudeTail, ["type": "system", "subtype": "turn_duration", "timestamp": "2026-10-04T03:00:03Z", "durationMs": 3_000])
    check(claudeTail.completion == nil, "Claude: unknown tail start invented a complete turn")

    let liveCodex = TokenLogParser(source: .codex)
    let liveStart = ISO8601DateFormatter().date(from: "2026-10-04T03:00:00Z")!
    feed(liveCodex, codex("task_started", "2026-10-04T03:00:00Z", ["turn_id": "live-codex"]))
    check(liveCodex.currentTurnStartedAt == liveStart && liveCodex.currentTurnOutputTokens == 0
          && liveCodex.activityState(at: liveStart) == .working && liveCodex.lastOutputDelta == nil,
          "Codex live: a newly observed turn must start at zero with no previous output chunk")
    feed(liveCodex, usage(100, 100, "2026-10-04T03:00:01Z"))
    feed(liveCodex, usage(100, 100, "2026-10-04T03:00:02Z"))
    check(liveCodex.currentTurnOutputTokens == 100 && liveCodex.lastOutputDelta == 100
          && liveCodex.lastOutputAt == liveStart.addingTimeInterval(1),
          "Codex live: duplicate cumulative usage must not refresh or multiply output delta")
    for id in ["tool-a", "tool-b"] {
        feed(liveCodex, ["type": "response_item", "timestamp": "2026-10-04T03:00:03Z",
                         "payload": ["type": "function_call", "call_id": id]])
    }
    feed(liveCodex, ["type": "response_item", "timestamp": "2026-10-04T03:00:04Z",
                     "payload": ["type": "function_call_output", "call_id": "tool-a"]])
    check(liveCodex.activityState(at: liveStart.addingTimeInterval(4)) == .tool,
          "Codex live: one completed tool must not clear another outstanding call")
    feed(liveCodex, ["type": "response_item", "timestamp": "2026-10-04T03:00:05Z",
                     "payload": ["type": "function_call_output", "call_id": "tool-b"]])
    check(liveCodex.activityState(at: liveStart.addingTimeInterval(5)) == .working,
          "Codex live: matching final tool result should return to working state")
    check(liveCodex.activityState(at: liveStart.addingTimeInterval(300)) == .working
          && liveCodex.isActive(at: liveStart.addingTimeInterval(300)),
          "Codex live: a long model wait (no tool pending) must stay running within ten minutes")
    check(liveCodex.activityState(at: liveStart.addingTimeInterval(700)) == .stale
          && liveCodex.currentTurnStartedAt == liveStart && liveCodex.currentTurnOutputTokens == 100,
          "Codex live: stale logs must keep elapsed time without claiming completion")
    check(liveCodex.activityState(at: liveStart.addingTimeInterval(2_000)) == .unfinished
          && !liveCodex.isActive(at: liveStart.addingTimeInterval(2_000)),
          "Codex live: an open turn silent for over 30 minutes must not stay in the waiting state")
    feed(liveCodex, codex("task_complete", "2026-10-04T03:00:06Z", ["turn_id": "live-codex", "duration_ms": 6_000]))
    check(liveCodex.currentTurnStartedAt == nil && liveCodex.currentTurnOutputTokens == nil
          && liveCodex.activityState(at: liveStart.addingTimeInterval(6)) == .complete,
          "Codex live: completed turns must clear current-turn counters")
    feed(liveCodex, codex("task_started", "2026-10-04T03:00:07Z", ["turn_id": "next-codex"]))
    check(liveCodex.currentTurnOutputTokens == 0 && liveCodex.lastOutputAt == nil && liveCodex.lastOutputDelta == nil,
          "Codex live: a new turn leaked the previous turn's output delta")
    feed(liveCodex, codex("turn_aborted", "2026-10-04T03:00:08Z", ["turn_id": "next-codex"]))
    check(liveCodex.activityState(at: liveStart.addingTimeInterval(8)) == .interrupted
          && liveCodex.currentTurnStartedAt == nil && liveCodex.currentTurnOutputTokens == nil,
          "Codex live: interrupted turn state or current counters were not cleared")
    let unknownLiveCount = TokenLogParser(source: .codex)
    feed(unknownLiveCount, codex("task_started", "2026-10-04T03:00:00Z", ["turn_id": "unknown-count"]))
    feed(unknownLiveCount, codex("token_count", "2026-10-04T03:00:01Z",
        ["info": ["total_token_usage": ["output_tokens": "unavailable"]]]))
    check(unknownLiveCount.currentTurnOutputTokens == nil && unknownLiveCount.lastOutputDelta == nil,
          "Codex live: an unrecognized output counter must remain unknown, not fall back to zero")

    func usageRecord(_ response: String, turn: String, output: Int, turnTotal: Int, _ timestamp: String) -> [String: Any] {
        ["type": "token_usage_record", "timestamp": timestamp, "payload": [
            "turn_id": turn, "response_id": response,
            "usage": ["output_tokens": output, "input_tokens": 90_000],
            "turn_token_usage": ["output_tokens": turnTotal, "input_tokens": 900_000],
            "thread_token_usage": ["output_tokens": turnTotal + 10_000]]]
    }
    let recorded = TokenLogParser(source: .codex)
    feed(recorded, usage(10_000, 300, "2026-10-04T05:00:00Z"))
    feed(recorded, codex("task_started", "2026-10-04T05:00:01Z", ["turn_id": "usage-turn"]))
    feed(recorded, usageRecord("resp-1", turn: "usage-turn", output: 120, turnTotal: 120, "2026-10-04T05:00:02Z"))
    feed(recorded, ["type": "response_item", "timestamp": "2026-10-04T05:00:02Z",
                    "payload": ["type": "function_call", "call_id": "long-tool"]])
    let usageStart = ISO8601DateFormatter().date(from: "2026-10-04T05:00:02Z")!
    check(recorded.currentTurnOutputTokens == 120 && recorded.lastOutputDelta == 120
          && recorded.lastOutputAt == usageStart && recorded.recentOutputs.last?.tokens == 120,
          "Codex usage record: a response must count before its tool finishes and token_count arrives")
    feed(recorded, ["type": "response_item", "timestamp": "2026-10-04T05:03:00Z",
                    "payload": ["type": "function_call_output", "call_id": "long-tool"]])
    feed(recorded, usage(10_120, 120, "2026-10-04T05:03:00Z"))
    feed(recorded, usageRecord("resp-1", turn: "usage-turn", output: 120, turnTotal: 120, "2026-10-04T05:03:01Z"))
    check(recorded.currentTurnOutputTokens == 120 && recorded.lastOutputAt == usageStart
          && recorded.recentOutputs.filter { $0.at >= usageStart }.count == 1,
          "Codex usage record: the delayed token_count or a repeated response_id was counted again")
    feed(recorded, usageRecord("resp-compact", turn: "usage-turn", output: 4_000, turnTotal: 4_120, "2026-10-04T05:03:02Z"))
    feed(recorded, usage(10_120, 0, "2026-10-04T05:03:02Z"))
    feed(recorded, usageRecord("resp-other", turn: "foreign-turn", output: 999, turnTotal: 999, "2026-10-04T05:03:03Z"))
    check(recorded.currentTurnOutputTokens == 4_120 && recorded.lastOutputDelta == 4_000,
          "Codex usage record: compaction output was dropped, or another turn's record leaked into the open turn")
    feed(recorded, codex("task_complete", "2026-10-04T05:03:05Z", ["turn_id": "usage-turn", "duration_ms": 184_000]))
    check(recorded.completion?.output == 4_120 && recorded.currentTurnOutputTokens == nil,
          "Codex usage record: completed turn must report the recorded turn total and clear live counters")

    let inheritedUsage = TokenLogParser(source: .codex)
    feed(inheritedUsage, ["type": "session_meta", "payload": ["id": "fork", "timestamp": "2026-10-04T05:10:00Z",
        "source": ["subagent": ["parent_thread_id": "parent"]]]])
    feed(inheritedUsage, codex("task_started", "2026-10-04T05:10:01Z",
        ["turn_id": "parent-turn", "started_at": "2026-10-04T05:00:00Z"]))
    feed(inheritedUsage, usageRecord("parent-resp", turn: "parent-turn", output: 500, turnTotal: 500, "2026-10-04T05:10:01Z"))
    check(inheritedUsage.lastOutputDelta == nil && inheritedUsage.recentOutputs.isEmpty && inheritedUsage.lastActivity == nil,
          "Codex usage record: an inherited parent response was counted in a forked log")

    // Liveness horizons: Codex tools yield quickly; any record keeps a turn alive.
    let toolWait = TokenLogParser(source: .codex)
    feed(toolWait, codex("task_started", "2026-10-04T06:00:00Z", ["turn_id": "tool-wait"]))
    feed(toolWait, ["type": "response_item", "timestamp": "2026-10-04T06:00:01Z",
                    "payload": ["type": "function_call", "call_id": "stuck"]])
    let toolWaitStart = ISO8601DateFormatter().date(from: "2026-10-04T06:00:00Z")!
    check(toolWait.activityState(at: toolWaitStart.addingTimeInterval(150)) == .stale,
          "Codex liveness: a tool silent past its 120 s horizon must become log-waiting")
    feed(toolWait, ["type": "world_state", "timestamp": "2026-10-04T06:08:00Z", "payload": ["full": true]])
    check(toolWait.isActive(at: toolWaitStart.addingTimeInterval(530)) && toolWait.lastActivity == toolWaitStart.addingTimeInterval(1),
          "Codex liveness: any newer record must keep the turn alive without becoming content activity")
    // Codex plan-mode questions block on the person; the async variant returns at once.
    for (name, waits) in [("request_user_input", true), ("request_user_input_async", false)] {
        let question = TokenLogParser(source: .codex)
        feed(question, codex("task_started", "2026-10-04T06:00:00Z", ["turn_id": "question"]))
        feed(question, ["type": "response_item", "timestamp": "2026-10-04T06:00:01Z",
                        "payload": ["type": "function_call", "call_id": "q", "name": name, "arguments": "PRIVATE_INPUT"]])
        let state = question.activityState(at: toolWaitStart.addingTimeInterval(600))
        check(waits ? state == .input && question.isActive(at: toolWaitStart.addingTimeInterval(600)) : state == .stale,
              "Codex input state: \(name) must \(waits ? "wait for the person" : "follow the 120 s tool horizon")")
    }

    func claudeUser(_ uuid: String, _ timestamp: String, content: Any, extra: [String: Any] = [:]) -> [String: Any] {
        var record: [String: Any] = ["type": "user", "uuid": uuid, "timestamp": timestamp, "message": ["content": content]]
        extra.forEach { record[$0.key] = $0.value }
        return record
    }
    func claudeReply(_ id: String, _ count: Int, _ timestamp: String, _ uuid: String,
                     blocks: [[String: Any]], stop: String? = nil, model: String = "fixture-model") -> [String: Any] {
        var message: [String: Any] = ["id": id, "model": model, "usage": ["output_tokens": count], "content": blocks]
        if let stop { message["stop_reason"] = stop }
        return ["type": "assistant", "timestamp": timestamp, "uuid": uuid, "message": message]
    }
    let closeStart = ISO8601DateFormatter().date(from: "2026-10-04T07:00:00Z")!
    let workflowAgent = TokenLogParser(source: .claude, isSubagent: true)
    feed(workflowAgent, claudeUser("w-in", "2026-10-04T07:00:00Z", content: "task", extra: ["isSidechain": true]))
    feed(workflowAgent, claudeReply("w-msg", 80, "2026-10-04T07:00:02Z", "w-out", blocks: [["type": "tool_use", "id": "w-tool"]],
                                    stop: "tool_use"))
    feed(workflowAgent, claudeUser("w-end", "2026-10-04T07:00:03Z", content: [["type": "tool_result", "tool_use_id": "w-tool"]],
                                   extra: ["isSidechain": true, "toolEndsTurn": true]))
    check(workflowAgent.activityState(at: closeStart.addingTimeInterval(4)) == .complete
          && !workflowAgent.isActive(at: closeStart.addingTimeInterval(4)) && workflowAgent.currentTurnStartedAt == nil,
          "Claude close: a workflow agent's turn-ending tool result must complete it")

    let replied = TokenLogParser(source: .claude)
    feed(replied, claudeUser("r-in", "2026-10-04T07:00:00Z", content: "hello", extra: ["origin": ["kind": "human"]]))
    feed(replied, claudeReply("r-msg", 40, "2026-10-04T07:00:02Z", "r-out", blocks: [["type": "text"]], stop: "end_turn"))
    check(replied.activityState(at: closeStart.addingTimeInterval(3)) == .complete && replied.currentTurnOutputTokens == nil,
          "Claude close: a final reply without tool use must close the turn even without a stop marker")
    feed(replied, claudeReply("r-more", 25, "2026-10-04T07:00:05Z", "r-more", blocks: [["type": "text"]]))
    check(replied.isActive(at: closeStart.addingTimeInterval(6)) && replied.currentTurnOutputTokens == 65
          && replied.currentTurnStartedAt == closeStart,
          "Claude close: output after a final reply (blocking Stop hook) must reopen the same turn")
    feed(replied, ["type": "system", "subtype": "stop_hook_summary", "parentUuid": "unseen-attachment",
                   "timestamp": "2026-10-04T07:00:06Z"])
    check(replied.activityState(at: closeStart.addingTimeInterval(7)) == .complete && !replied.isActive(at: closeStart.addingTimeInterval(7)),
          "Claude close: a stop marker whose parent is an attachment must still end the turn")
    feed(replied, claudeUser("r-cmd", "2026-10-04T07:01:00Z", content: "<command-name>/compact</command-name>"))
    check(replied.currentTurnStartedAt == nil && replied.activityState(at: closeStart.addingTimeInterval(61)) == .complete,
          "Claude close: a local slash-command echo must not open a turn")
    feed(replied, claudeUser("r-note", "2026-10-04T07:02:00Z", content: "done",
                             extra: ["origin": ["kind": "task-notification"]]))
    check(replied.currentTurnStartedAt == closeStart.addingTimeInterval(120),
          "Claude close: a task notification prompt must start a turn")
    feed(replied, claudeReply("r-err", 0, "2026-10-04T07:02:01Z", "r-err", blocks: [["type": "text"]],
                              stop: "stop_sequence", model: "<synthetic>"))
    check(replied.activityState(at: closeStart.addingTimeInterval(122)) == .interrupted && replied.model == "fixture-model",
          "Claude close: an API error reply must interrupt the turn without replacing the model")
    feed(replied, claudeUser("r-again", "2026-10-04T07:03:00Z", content: "again", extra: ["origin": ["kind": "human"]]))
    feed(replied, claudeUser("r-stop", "2026-10-04T07:03:01Z", content: [["type": "text", "text": "[Request interrupted by user]"]]))
    check(replied.activityState(at: closeStart.addingTimeInterval(182)) == .interrupted && replied.currentTurnStartedAt == nil,
          "Claude close: an interruption notice must end the turn rather than start a new one")

    let replayed = TokenLogParser(source: .claude)
    feed(replayed, claudeUser("p-in", "2026-10-04T08:00:00Z", content: "first", extra: ["origin": ["kind": "human"]]))
    feed(replayed, claudeReply("p-msg", 30, "2026-10-04T08:00:01Z", "p-a", blocks: [["type": "thinking"]], stop: "tool_use"))
    feed(replayed, claudeReply("p-msg", 30, "2026-10-04T08:00:04Z", "p-b", blocks: [["type": "tool_use", "id": "p-tool"]], stop: "tool_use"))
    let replayStart = ISO8601DateFormatter().date(from: "2026-10-04T08:00:00Z")!
    check(replayed.currentTurnOutputTokens == 30 && replayed.lastOutputAt == replayStart.addingTimeInterval(4)
          && replayed.recentOutputs.count == 1 && replayed.recentOutputs.last?.at == replayStart.addingTimeInterval(4),
          "Claude freshness: later blocks of one message must move its record time without counting again")
    feed(replayed, claudeUser("old-in", "2026-10-04T07:00:00Z", content: "restored", extra: ["origin": ["kind": "human"]]))
    feed(replayed, claudeUser("p-in", "2026-10-04T08:00:00Z", content: "first", extra: ["origin": ["kind": "human"]]))
    check(replayed.currentTurnStartedAt == replayStart && replayed.currentTurnOutputTokens == 30
          && replayed.activityState(at: replayStart.addingTimeInterval(5)) == .tool,
          "Claude replay: re-appended history must not rewind the open turn")
    var oversized = Data("{\"parentUuid\":\"p-b\",\"isSidechain\":false,\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"tool_use_id\":\"p-tool\",\"type\":\"tool_result\",\"content\":\"".utf8)
    oversized.append(Data(repeating: 120, count: 20_000))
    replayed.consumeOversizedPrefix(oversized.prefix(16_384))
    check(replayed.activityState(at: replayStart.addingTimeInterval(6)) == .working,
          "Oversized tool result: the call named in its prefix must stop counting as a running tool")

    let liveClaude = TokenLogParser(source: .claude)
    feed(liveClaude, ["type": "user", "uuid": "live-human", "timestamp": "2026-10-04T03:00:00Z",
                      "message": ["content": [["type": "text"]]]])
    var partialUsage = assistant("partial-msg", 3, "2026-10-04T03:00:01Z", "partial")
    var partialMessage = partialUsage["message"] as! [String: Any]
    partialMessage["content"] = [["type": "thinking"]]
    partialUsage["message"] = partialMessage
    feed(liveClaude, partialUsage)
    var finalUsage = assistant("partial-msg", 264, "2026-10-04T03:00:02Z", "final")
    var finalMessage = finalUsage["message"] as! [String: Any]
    finalMessage["content"] = [["type": "tool_use", "id": "claude-tool"]]
    finalUsage["message"] = finalMessage
    feed(liveClaude, finalUsage)
    feed(liveClaude, finalUsage)
    check(liveClaude.currentTurnOutputTokens == 264 && liveClaude.lastOutputDelta == 261
          && liveClaude.activityState(at: liveStart.addingTimeInterval(2)) == .tool,
          "Claude live: progressive 3→264 usage must add 261 once, not keep the first fragment or double-count final usage")
    feed(liveClaude, ["type": "user", "uuid": "live-result", "timestamp": "2026-10-04T03:00:03Z",
                      "message": ["content": [["type": "tool_result", "tool_use_id": "claude-tool"]]]])
    check(liveClaude.activityState(at: liveStart.addingTimeInterval(3)) == .working
          && liveClaude.currentTurnOutputTokens == 264 && liveClaude.currentTurnStartedAt == liveStart,
          "Claude live: a tool result must preserve the human turn's output and elapsed-time origin")
    feed(liveClaude, ["type": "system", "subtype": "turn_duration", "parentUuid": "final",
                      "timestamp": "2026-10-04T03:00:04Z", "durationMs": 4_000])
    check(liveClaude.activityState(at: liveStart.addingTimeInterval(4)) == .complete
          && liveClaude.currentTurnOutputTokens == nil && liveClaude.currentTurnStartedAt == nil,
          "Claude live: an actual completion must clear current-turn metadata")
    feed(liveClaude, ["type": "user", "uuid": "next-human", "timestamp": "2026-10-04T03:00:05Z",
                      "message": ["content": [["type": "text"]]]])
    check(liveClaude.lastOutputDelta == nil && liveClaude.lastOutputAt == nil && liveClaude.currentTurnOutputTokens == 0,
          "Claude live: new human input must reset the previous output chunk")
    let confirmedBeforeInterruption = liveClaude.completion
    var interruptedCandidate = assistant("interrupted-candidate", 1_000, "2026-10-04T03:00:06Z", "candidate")
    interruptedCandidate["parentUuid"] = "next-human"
    interruptedCandidate["requestId"] = "interrupted-request"
    var candidateMessage = interruptedCandidate["message"] as! [String: Any]
    candidateMessage["stop_reason"] = "tool_use"
    candidateMessage["content"] = [["type": "tool_use", "id": "interrupted-tool"]]
    interruptedCandidate["message"] = candidateMessage
    feed(liveClaude, interruptedCandidate)
    feed(liveClaude, ["type": "system", "subtype": "interrupted", "timestamp": "2026-10-04T03:00:07Z"])
    feed(liveClaude, ["type": "user", "uuid": "after-interruption", "timestamp": "2026-10-04T03:00:08Z",
                      "message": ["content": [["type": "text"]]]])
    let completionAfterNewInput = liveClaude.completion
    feed(liveClaude, assistant("recovered-response", 10, "2026-10-04T03:00:10Z", "recovered"))
    feed(liveClaude, ["type": "system", "subtype": "turn_duration", "parentUuid": "recovered",
                      "timestamp": "2026-10-04T03:00:10Z", "durationMs": 2_000])
    check(completionAfterNewInput?.output == confirmedBeforeInterruption?.output
          && completionAfterNewInput?.finishedAt == confirmedBeforeInterruption?.finishedAt
          && liveClaude.completion?.output == 10 && liveClaude.lastTurnDuration == 2,
          "Claude interruption promoted an unconfirmed response candidate or damaged the next valid turn")

    let estimated = TokenLogParser(source: .claude)
    feed(estimated, ["type": "user", "uuid": "input", "timestamp": "2026-10-04T03:00:00Z",
                     "message": ["content": [["type": "tool_result"]]]])
    feed(estimated, ["type": "attachment", "uuid": "attached", "parentUuid": "input",
                     "timestamp": "2026-10-04T03:00:00.010Z"])
    var thought = assistant("estimated", 200, "2026-10-04T03:00:01Z", "thought")
    thought["parentUuid"] = "attached"
    thought["requestId"] = "request"
    var thoughtMessage = thought["message"] as! [String: Any]
    thoughtMessage["stop_reason"] = "tool_use"
    thoughtMessage["content"] = [["type": "thinking"]]
    thought["message"] = thoughtMessage
    feed(estimated, thought)
    check(estimated.completion == nil, "Claude estimate: full usage on an early thinking fragment exposed a speed")
    var terminal = assistant("estimated", 200, "2026-10-04T03:00:04Z", "terminal")
    terminal["parentUuid"] = "thought"
    terminal["requestId"] = "request"
    var terminalMessage = terminal["message"] as! [String: Any]
    terminalMessage["stop_reason"] = "tool_use"
    terminalMessage["content"] = [["type": "tool_use"]]
    terminal["message"] = terminalMessage
    feed(estimated, terminal)
    check(estimated.completion == nil, "Claude estimate: an unconfirmed streaming fragment exposed a speed")
    feed(estimated, ["type": "user", "uuid": "tool-next", "parentUuid": "terminal",
                     "timestamp": "2026-10-04T03:00:10Z", "message": ["content": [["type": "tool_result"]]]])
    check(estimated.completion == nil && estimated.latestOutput == 200,
          "Claude log timestamps must not invent a generation speed while confirmed tokens remain available")
    feed(estimated, ["type": "system", "subtype": "stop_hook_summary", "parentUuid": "terminal",
                     "timestamp": "2026-10-04T03:00:11Z"])
    check(estimated.completion == nil && estimated.activityState(at: liveStart.addingTimeInterval(11)) == .complete,
          "Claude stop without measured duration must close the turn without inventing a speed")
    let unanchored = TokenLogParser(source: .claude)
    feed(unanchored, terminal)
    feed(unanchored, ["type": "system", "subtype": "stop_hook_summary", "parentUuid": "terminal",
                      "timestamp": "2026-10-04T03:00:05Z"])
    check(unanchored.completion == nil, "Claude estimate: tail without observed input ancestry invented request start")

    // Waiting for the person: a pending question never goes stale, but is capped at 24 hours.
    let asking = TokenLogParser(source: .claude)
    let askStart = ISO8601DateFormatter().date(from: "2026-10-04T09:00:00Z")!
    feed(asking, claudeUser("k-in", "2026-10-04T09:00:00Z", content: "plan", extra: ["origin": ["kind": "human"]]))
    feed(asking, claudeReply("k-msg", 20, "2026-10-04T09:00:01Z", "k-out",
                             blocks: [["type": "tool_use", "id": "k-bash", "name": "Bash", "input": ["command": "PRIVATE_INPUT"]]]))
    check(asking.activityState(at: askStart.addingTimeInterval(2)) == .tool && asking.runningTool?.name == "Bash"
          && TokenLogParser.category("Bash") == .command,
          "Input state: a running command was not named by its tool category")
    feed(asking, claudeReply("k-ask", 10, "2026-10-04T09:00:02Z", "k-ask",
                             blocks: [["type": "tool_use", "id": "k-question", "name": "AskUserQuestion"]]))
    check(asking.activityState(at: askStart.addingTimeInterval(3_600)) == .input
          && asking.isActive(at: askStart.addingTimeInterval(3_600)) && asking.runningTool?.name == "AskUserQuestion",
          "Input state: a pending question must stay waiting-for-input instead of becoming log-waiting")
    check(asking.activityState(at: askStart.addingTimeInterval(86_500)) == .unfinished
          && !asking.isActive(at: askStart.addingTimeInterval(86_500)),
          "Input state: a question with no log for over 24 hours must become unfinished")
    feed(asking, claudeUser("k-answer", "2026-10-04T09:05:00Z",
                            content: [["type": "tool_result", "tool_use_id": "k-question"]]))
    check(asking.activityState(at: askStart.addingTimeInterval(301)) == .tool && asking.runningTool?.name == "Bash",
          "Input state: answering the question must return to the still-running tool")
    let planning = TokenLogParser(source: .claude)
    feed(planning, claudeUser("pl-in", "2026-10-04T09:00:00Z", content: "plan", extra: ["origin": ["kind": "human"]]))
    feed(planning, claudeReply("pl-msg", 5, "2026-10-04T09:00:01Z", "pl-out",
                               blocks: [["type": "tool_use", "id": "pl-exit", "name": "ExitPlanMode"]]))
    check(planning.activityState(at: askStart.addingTimeInterval(1_200)) == .input,
          "Input state: a pending plan approval must wait for the person")
    let mixed = TokenLogParser(source: .claude)
    feed(mixed, claudeUser("mx-in", "2026-10-04T09:00:00Z", content: "go", extra: ["origin": ["kind": "human"]]))
    feed(mixed, claudeReply("mx-msg", 5, "2026-10-04T09:00:01Z", "mx-out",
                            blocks: [["type": "tool_use", "id": "mx-ask", "name": "AskUserQuestion"],
                                     ["type": "tool_use", "id": "mx-bash", "name": "Bash"]]))
    check(mixed.activityState(at: askStart.addingTimeInterval(60)) == .input && mixed.runningTool?.name == "AskUserQuestion",
          "Input state: a question pending beside another tool must name the question, not the other tool")
    let categories: [(String, ToolCategory)] = [("exec", .command), ("js", .command), ("apply_patch", .file),
        ("Read", .file), ("WebFetch", .web), ("Agent", .agent), ("wait_agent", .agent), ("mcp__srv__tool", .mcp),
        ("request_user_input_async", .question), ("Monitor", .other)]
    check(categories.allSatisfy { TokenLogParser.category($0.0) == $0.1 }, "Tool names mapped to the wrong category")

    // Claude API retries keep counts, delay and the network flag; never the error text.
    let retrying = TokenLogParser(source: .claude)
    feed(retrying, claudeUser("rt-in", "2026-10-04T09:10:00Z", content: "go", extra: ["origin": ["kind": "human"]]))
    feed(retrying, ["type": "system", "subtype": "api_error", "uuid": "rt-1", "timestamp": "2026-10-04T09:10:05Z",
                    "retryAttempt": 3, "maxRetries": 10, "retryInMs": 4_000,
                    "error": ["isNetworkDown": true, "message": "PRIVATE_ERROR", "formatted": "PRIVATE_ERROR"]])
    let retryAt = ISO8601DateFormatter().date(from: "2026-10-04T09:10:09Z")!
    check(retrying.retry == TokenRetryState(attempt: 3, maxAttempts: 10, retryAt: retryAt, networkDown: true,
                                            at: retryAt.addingTimeInterval(-4))
          && !String(reflecting: retrying.retry).contains("PRIVATE"),
          "API retry: attempt, limit, retry time or network state was lost, or message text was kept")
    feed(retrying, claudeReply("rt-msg", 12, "2026-10-04T09:10:20Z", "rt-out", blocks: [["type": "thinking"]]))
    check(retrying.retry == nil, "API retry: a successful response must clear the retry state")
    feed(retrying, ["type": "system", "subtype": "api_error", "uuid": "rt-2", "timestamp": "2026-10-04T09:10:30Z",
                    "retryAttempt": 1, "maxRetries": 10, "retryInMs": 500, "error": ["isNetworkDown": false]])
    feed(retrying, ["type": "system", "subtype": "stop_hook_summary", "uuid": "rt-end", "timestamp": "2026-10-04T09:10:40Z"])
    check(retrying.retry == nil, "API retry: turn end must clear the retry state")

    // Codex usage limit and context: newest own record wins; forked replays never count.
    func limited(_ timestamp: String, used: Double, resets: Int, input: Int, limit: String = "codex") -> [String: Any] {
        codex("token_count", timestamp, [
            "info": ["total_token_usage": ["output_tokens": 10], "last_token_usage": ["output_tokens": 10, "input_tokens": input],
                     "model_context_window": 258_400],
            "rate_limits": ["limit_id": limit, "primary": ["used_percent": used, "window_minutes": 10_080, "resets_at": resets],
                            "secondary": NSNull(), "credits": ["balance": "PRIVATE_BALANCE"]]])
    }
    let usageLimits = TokenLogParser(source: .codex)
    feed(usageLimits, ["type": "session_meta", "payload": ["id": "limit-fork", "timestamp": "2026-10-04T10:00:00Z",
        "agent_nickname": "Nick Name", "source": ["subagent": ["thread_spawn": ["agent_role": "explorer", "parent_thread_id": "p"]]]]])
    feed(usageLimits, ["type": "compacted", "timestamp": "2026-10-04T10:00:00Z", "payload": ["window_number": 2]])
    feed(usageLimits, limited("2026-10-04T10:00:00Z", used: 90, resets: 1_791_200_000, input: 200_000))
    feed(usageLimits, codex("task_started", "2026-10-04T10:00:00Z", ["turn_id": "parent", "started_at": "2026-10-04T09:00:00Z"]))
    feed(usageLimits, limited("2026-10-04T10:00:00.500Z", used: 91, resets: 1_791_200_000, input: 210_000))
    feed(usageLimits, codex("task_complete", "2026-10-04T10:00:01Z", ["turn_id": "parent", "duration_ms": 60_000]))
    check(usageLimits.rateLimit == nil && usageLimits.context == nil && usageLimits.lastTurnDuration == nil,
          "Codex snapshots: a forked log's replayed parent limit, context, compaction or duration was kept")
    feed(usageLimits, ["type": "turn_context", "timestamp": "2026-10-04T10:00:02Z", "payload": ["model": "own-model",
        "turn_id": "own", "cwd": "/tmp/Fixture/LimitProject", "collaboration_mode": ["settings": ["reasoning_effort": "xhigh"]]]])
    feed(usageLimits, codex("task_started", "2026-10-04T10:00:02Z", ["turn_id": "own"]))
    feed(usageLimits, limited("2026-10-04T10:00:05Z", used: 28.5, resets: 1_791_300_000, input: 120_000))
    feed(usageLimits, limited("2026-10-04T10:00:04Z", used: 99, resets: 1_791_300_000, input: 999_000))
    feed(usageLimits, limited("2026-10-04T10:00:06Z", used: 1, resets: 1_791_300_000, input: 1, limit: "premium"))
    feed(usageLimits, ["type": "compacted", "timestamp": "2026-10-04T10:00:07Z", "payload": ["window_number": 3]])
    let limitAt = ISO8601DateFormatter().date(from: "2026-10-04T10:00:05Z")!
    check(usageLimits.rateLimit == TokenRateLimit(usedPercent: 28.5, windowMinutes: 10_080,
              resetsAt: Date(timeIntervalSince1970: 1_791_300_000), recordedAt: limitAt),
          "Codex usage limit: the newest own record must win over older, other-limit or replayed records")
    check(usageLimits.context?.usedTokens == 1 && usageLimits.context?.windowTokens == 258_400
          && usageLimits.context?.compactedAt == limitAt.addingTimeInterval(2),
          "Codex context: the newest input count, its window or the own compaction time was lost")
    check(usageLimits.effort == "xhigh" && usageLimits.agentRole == "explorer" && usageLimits.model == "own-model"
          && usageLimits.projectPath == "/tmp/Fixture/LimitProject" && usageLimits.project == "LimitProject",
          "Codex metadata: effort, subagent role or the full project path was not kept")
    let corrupt = TokenLogParser(source: .claude)
    feed(corrupt, ["type": "user", "uuid": "huge-in", "timestamp": "2026-10-04T10:00:00Z", "origin": ["kind": "human"],
                   "message": ["content": "go"]])
    feed(corrupt, ["type": "system", "subtype": "api_error", "timestamp": "2026-10-04T10:00:01Z", "retryAttempt": 1, "retryInMs": 1e25])
    check(corrupt.retry != nil && corrupt.retry?.retryAt == nil, "An out-of-range retry delay was kept")
    feed(corrupt, ["type": "system", "subtype": "turn_duration", "timestamp": "2026-10-04T10:00:02Z", "durationMs": 1e22])
    check(corrupt.lastTurnDuration == nil, "An out-of-range turn duration was kept and could trap integer formatting")
    let twoWindows = TokenLogParser(source: .codex)
    feed(twoWindows, codex("task_started", "2026-10-04T10:00:00Z", ["turn_id": "own"]))
    feed(twoWindows, codex("token_count", "2026-10-04T10:00:01Z", ["rate_limits": ["limit_id": "codex",
        "primary": ["used_percent": 20, "window_minutes": 300, "resets_at": 1_791_100_000],
        "secondary": ["used_percent": 97, "window_minutes": 10_080, "resets_at": 1_791_500_000]]]))
    check(twoWindows.rateLimit?.usedPercent == 97 && twoWindows.rateLimit?.windowMinutes == 10_080,
          "Codex usage limit: a near-full weekly secondary window was hidden behind the 5-hour primary")
    let review = TokenLogParser(source: .codex)
    feed(review, ["type": "session_meta", "payload": ["id": "review", "source": ["subagent": ["other": "guardian"]]]])
    feed(review, ["type": "turn_context", "payload": ["model": "m", "effort": "low"]])
    check(review.agentRole == "guardian" && review.effort == "low",
          "Codex metadata: an automatic review thread or a plain effort field was not labelled")
    let compactedClaude = TokenLogParser(source: .claude)
    feed(compactedClaude, assistant("cc-a", 10, "2026-10-04T11:00:00Z", "cc-a"))
    feed(compactedClaude, ["type": "system", "subtype": "compact_boundary", "uuid": "cc-b", "timestamp": "2026-10-04T11:01:00Z",
                           "compactMetadata": ["trigger": "auto", "preTokens": 900_000, "durationMs": 90_000]])
    check(compactedClaude.context?.compactedAt == ISO8601DateFormatter().date(from: "2026-10-04T11:01:00Z")
          && compactedClaude.context?.usedTokens == 150_000,
          "Claude context: the compaction boundary time was not recorded")

    let root = FileManager.default.temporaryDirectory.appendingPathComponent("TokenCat-check-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: root) }
    do {
        let folder = root.appendingPathComponent(".codex/sessions/2026/10/04")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let a = folder.appendingPathComponent("a.jsonl")
        let b = folder.appendingPathComponent("b.jsonl")
        var fixture = line(["type": "session_meta", "payload": ["id": "session-a", "cwd": "/tmp/ProjectA"]])
        fixture.append(line(["type": "turn_context", "payload": ["model": "model-a"]]))
        fixture.append(line(codex("task_started", "2026-10-04T04:00:00Z", ["turn_id": "a"])))
        fixture.append(line(usage(100, 100, "2026-10-04T04:00:01Z")))
        let ending = line(codex("task_complete", "2026-10-04T04:00:02Z", ["turn_id": "a", "duration_ms": 2_000]))
        fixture.append(ending.prefix(ending.count / 2))
        try fixture.write(to: a)
        var other = line(["type": "session_meta", "payload": ["id": "session-b", "cwd": "/tmp/ProjectB"]])
        other.append(line(["type": "turn_context", "payload": ["model": "model-b"]]))
        other.append(line(codex("task_started", "2026-10-04T04:00:00Z", ["turn_id": "b"])))
        other.append(line(usage(20, 20, "2026-10-04T04:00:01Z")))
        try other.write(to: b)
        let now = ISO8601DateFormatter().date(from: "2026-10-04T04:00:03Z")!
        let tracker = TokenTracker(homeDirectory: root, environment: [:], now: { now }, discoveryInterval: 0)
        let first = tracker.sample()
        check(first.count == 2 && first.allSatisfy { $0.active && $0.lastOutputTokens == nil && $0.lastTurnDurationSeconds == nil },
              "Partial JSONL or simultaneous sessions were combined")
        check(Set(first.map(\.id)).count == 2 && Set(first.compactMap(\.model)) == ["model-a", "model-b"],
              "Concurrent sessions lost their separate stable IDs or models")
        check(Set(first.compactMap(\.project)) == ["ProjectA", "ProjectB"], "Session project metadata was not retained")
        let append = try FileHandle(forWritingTo: a)
        try append.seekToEnd()
        try append.write(contentsOf: ending.suffix(ending.count - ending.count / 2))
        try append.close()
        let second = tracker.sample()
        check(second.first?.sessionID == "session-b" && second.first?.active == true
              && second.first?.lastOutputTokens == nil
              && second.first(where: { $0.sessionID == "session-a" })?.lastTurnDurationSeconds == 2
              && second.first(where: { $0.sessionID == "session-a" })?.lastOutputTokens == 100,
              "Active session inherited another session's completion, or active-first sorting failed")
        check(Set(first.map(\.id)) == Set(second.map(\.id)), "Incremental updates changed session identity")
        let endingB = line(codex("task_complete", "2026-10-04T04:00:03Z", ["turn_id": "b", "duration_ms": 2_000]))
        let appendB = try FileHandle(forWritingTo: b)
        try appendB.seekToEnd()
        try appendB.write(contentsOf: endingB)
        try appendB.close()
        let third = tracker.sample()[0]
        check(third.lastTurnDurationSeconds == 2 && third.lastOutputTokens == 20,
              "Incremental completion selected incorrect simultaneous session")
        let repeatSample = tracker.sample()[0]
        check(repeatSample.lastOutputTokens == 20, "Repeated file sample duplicated output")
        try Data("{}\n".utf8).write(to: b)
        let truncated = tracker.sample()[0]
        check(truncated.lastTurnDurationSeconds == 2 && truncated.lastOutputTokens == 100,
              "Truncated file kept stale usage state")

        let modelUpdate = try FileHandle(forWritingTo: a)
        try modelUpdate.seekToEnd()
        try modelUpdate.write(contentsOf: line(["type": "turn_context", "payload": ["model": "model-a-new"]]))
        try modelUpdate.write(contentsOf: line(codex("task_started", "2026-10-04T04:00:03Z", ["turn_id": "a-next"])))
        try modelUpdate.close()
        let switched = tracker.sample().first(where: { $0.sessionID == "session-a" })
        check(switched?.model == "model-a-new" && switched?.lastOutputTokens == 100,
              "Changing the current model reassigned an earlier measurement to the new model")
        check(TokenTracker(homeDirectory: root.appendingPathComponent("empty"), environment: [:], now: { now }).sample().isEmpty,
              "An empty log directory fabricated provider rows")
        // A client found by its data folder but without a parser is detected and yields no rows; an override env var moves its root.
        let detectedHome = root.appendingPathComponent("detected")
        let geminiHome = root.appendingPathComponent("gemini-home")
        for folder in [detectedHome.appendingPathComponent(".gemini/tmp/repo/chats"), detectedHome.appendingPathComponent(".factory/sessions"),
                       geminiHome.appendingPathComponent(".gemini/tmp")] {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        }
        try line(["type": "gemini", "timestamp": "2026-10-04T04:00:00Z"]).write(to: detectedHome.appendingPathComponent(".gemini/tmp/repo/chats/session-1.jsonl"))
        // Every shipped client has a parser; a registry entry without one (here Gemini, stripped) is still detected but never read.
        let unread = TokenProvider.all.map { $0.source == .gemini ? TokenProvider(source: $0.source, roots: $0.roots, format: nil) : $0 }
        let detecting = TokenTracker(homeDirectory: detectedHome, environment: [:], providers: unread, now: { now })
        let overridden = TokenTracker(homeDirectory: root.appendingPathComponent("empty"), environment: ["GEMINI_CLI_HOME": geminiHome.path], now: { now })
        check(detecting.detectedSources() == [.gemini, .droid] && detecting.sample().isEmpty
              && !detecting.watchedDirectories.contains { $0.path.contains(".gemini") } && overridden.detectedSources() == [.gemini]
              && TokenProvider.all.map(\.source) == TokenSource.allCases && TokenProvider.readSources == TokenSource.allCases
              && TokenSource.listed(detected: [.droid], readings: [TokenReading(source: .amp)]) == [.codex, .claude, .amp, .droid],
              "A client without a parser was not detected by its folder, produced rows, was watched, or the registry is out of order")

        let claudeProject = root.appendingPathComponent(".claude/projects/fixture-project")
        let subagentFolder = claudeProject.appendingPathComponent("shared/subagents")
        try FileManager.default.createDirectory(at: subagentFolder, withIntermediateDirectories: true)
        for isAgent in [false, true] {
            var input: [String: Any] = ["type": "user", "uuid": "input-\(isAgent)",
                "timestamp": "2026-10-04T04:00:00Z", "sessionId": "shared-session",
                "cwd": "/tmp/ClaudeProject", "isSidechain": isAgent,
                "message": ["content": [["type": "text"]]]]
            if isAgent { input["agentId"] = "worker-one" }
            var out = assistant("out-\(isAgent)", isAgent ? 20 : 60, "2026-10-04T04:00:01Z", "uuid-\(isAgent)")
            out["sessionId"] = "shared-session"
            out["isSidechain"] = isAgent
            var message = out["message"] as! [String: Any]
            message["model"] = isAgent ? "claude-worker" : "claude-main"
            out["message"] = message
            if isAgent { out["agentId"] = "worker-one" }
            let duration: [String: Any] = ["type": "system", "subtype": "turn_duration",
                "parentUuid": "uuid-\(isAgent)", "timestamp": "2026-10-04T04:00:02Z",
                "durationMs": 2_000, "isSidechain": isAgent]
            var body = line(input)
            body.append(line(out))
            body.append(line(duration))
            if !isAgent {
                var foreign = assistant("foreign", 999, "2026-10-04T04:00:03Z", "foreign")
                foreign["isSidechain"] = true
                body.append(line(foreign))
            }
            try body.write(to: isAgent ? subagentFolder.appendingPathComponent("agent-worker.jsonl")
                               : claudeProject.appendingPathComponent("shared.jsonl"))
        }
        try line(["agentType": "workflow-subagent", "description": "PRIVATE_TASK", "worktreePath": "/tmp/PRIVATE_PATH",
                  "spawnDepth": 1]).write(to: subagentFolder.appendingPathComponent("agent-worker.meta.json"))
        let claudeSessions = tracker.sample().filter { $0.source == .claude }
        let encodedSessions = String(decoding: (try? JSONEncoder().encode(claudeSessions)) ?? Data(), as: UTF8.self)
        check(claudeSessions.first(where: { $0.isSubagent })?.agentRole == "workflow-subagent"
              && claudeSessions.first(where: { !$0.isSubagent })?.agentRole == nil && !encodedSessions.contains("PRIVATE"),
              "Claude subagent sidecar: agentType was not kept, or another sidecar key leaked")
        check(claudeSessions.allSatisfy { $0.projectPath == "/tmp/ClaudeProject" && $0.project == "ClaudeProject" },
              "Claude project path was not kept alongside the project name")
        check(claudeSessions.count == 2 && Set(claudeSessions.map(\.id)).count == 2,
              "Claude main and subagent with the same sessionId were merged or omitted")
        check(claudeSessions.first(where: { $0.isSubagent })?.lastOutputTokens == 20
              && claudeSessions.first(where: { !$0.isSubagent })?.lastOutputTokens == 60
              && claudeSessions.allSatisfy { $0.lastTurnDurationSeconds == 2 },
              "Claude nested sidechain usage leaked into the main log, or was ignored in the child log")
        check(Set(claudeSessions.compactMap(\.model)) == ["claude-main", "claude-worker"],
              "Claude main/subagent model identity was overwritten by sidechain records")
        let workflowFolder = subagentFolder.appendingPathComponent("workflows/fixture-workflow")
        try FileManager.default.createDirectory(at: workflowFolder, withIntermediateDirectories: true)
        let workerBody = try String(contentsOf: subagentFolder.appendingPathComponent("agent-worker.jsonl"), encoding: .utf8)
            .replacingOccurrences(of: "worker-one", with: "worker-two")
            .replacingOccurrences(of: "claude-worker", with: "claude-workflow")
        try workerBody.write(to: workflowFolder.appendingPathComponent("agent-workflow.jsonl"), atomically: true, encoding: .utf8)
        let workflowSessions = tracker.sample().filter { $0.source == .claude }
        check(workflowSessions.count == 3 && workflowSessions.contains(where: {
            $0.isSubagent && $0.agentID == "worker-two" && $0.model == "claude-workflow" && $0.lastOutputTokens == 20
        }), "Claude workflow-nested subagent was not discovered or lost its sidechain identity")

        // Begin reading within a large line: suffixes and unseen turn starts cannot produce rates.
        var large = Data(repeating: 32, count: 2_048)
        large.append(10)
        large.append(line(usage(800, 100, "2026-10-04T04:00:04Z")))
        large.append(line(codex("task_complete", "2026-10-04T04:00:05Z", ["turn_id": "unseen", "duration_ms": 1_000])))
        try large.write(to: a)
        let bounded = TokenTracker(homeDirectory: root, environment: [:], now: { now }, initialTailBytes: 256)
        check(bounded.sample().filter { $0.source == .codex }.allSatisfy { $0.lastOutputTokens == nil && $0.lastTurnDurationSeconds == nil },
              "Initial bounded tail attributed an unseen turn's output or duration")

        // A bounded tail can still recover identity/project from the metadata-only header.
        let headerHome = root.appendingPathComponent("header")
        let headerFolder = headerHome.appendingPathComponent(".codex/sessions/2026/10/04")
        try FileManager.default.createDirectory(at: headerFolder, withIntermediateDirectories: true)
        var header = line(["type": "session_meta", "payload": ["id": "header-session", "cwd": "/tmp/HeaderProject"]])
        header.append(line(["type": "turn_context", "payload": ["model": "stale-header-model"]]))
        header.append(Data(repeating: 32, count: 2_048))
        header.append(10)
        header.append(line(["type": "turn_context", "payload": ["model": "fresh-tail-model"]]))
        header.append(line(codex("task_started", "2026-10-04T04:00:01Z", ["turn_id": "header-turn"])))
        try header.write(to: headerFolder.appendingPathComponent("header.jsonl"))
        let headerReading = TokenTracker(homeDirectory: headerHome, environment: [:], now: { now }, initialTailBytes: 512).sample().first
        check(headerReading?.sessionID == "header-session" && headerReading?.project == "HeaderProject",
              "Bounded tail lost session/project metadata from the initial header")
        check(headerReading?.model == "fresh-tail-model" && headerReading?.lastOutputTokens == nil,
              "Metadata header replayed an old model or lifecycle/usage")

        let longHome = root.appendingPathComponent("long-open-turn")
        let longFolder = longHome.appendingPathComponent(".codex/sessions/2026/10/04")
        try FileManager.default.createDirectory(at: longFolder, withIntermediateDirectories: true)
        let longFile = longFolder.appendingPathComponent("long.jsonl")
        var longBody = line(["type": "session_meta", "payload": ["id": "long-session", "cwd": "/tmp/LongProject",
            "timestamp": "2026-10-04T04:00:00Z"]])
        longBody.append(line(codex("task_started", "2026-10-04T04:00:01Z", ["turn_id": "long-turn"])))
        longBody.append(line(["type": "turn_context", "timestamp": "2026-10-04T04:00:01Z",
            "payload": ["model": "long-model", "turn_id": "long-turn", "cwd": "/tmp/CurrentProject"]]))
        longBody.append(Data(repeating: 32, count: 4_096))
        longBody.append(10)
        longBody.append(line(usage(50, 50, "2026-10-04T04:00:03Z")))
        try longBody.write(to: longFile)
        let longNow = ISO8601DateFormatter().date(from: "2026-10-04T04:00:08Z")!
        let longTracker = TokenTracker(homeDirectory: longHome, environment: [:], now: { longNow }, initialTailBytes: 512)
        let openLong = longTracker.sample().first
        check(openLong?.model == "long-model" && openLong?.project == "CurrentProject"
              && openLong?.active == true && openLong?.lastOutputTokens == nil,
              "Starting mid-turn lost current model/activity or fabricated a partial turn output")
        check(openLong?.currentTurnStartedAt == ISO8601DateFormatter().date(from: "2026-10-04T04:00:01Z")
              && openLong?.currentTurnOutputTokens == nil && openLong?.activityState == .working
              && openLong?.lastOutputDelta == 50 && openLong?.sampledAt == longNow,
              "Restored live metadata must expose elapsed time and observed delta without inventing a whole-turn output count")
        let longAppend = try FileHandle(forWritingTo: longFile)
        try longAppend.seekToEnd()
        try longAppend.write(contentsOf: line(codex("task_complete", "2026-10-04T04:00:04Z",
            ["turn_id": "long-turn", "duration_ms": 3_000])))
        let closedLong = longTracker.sample().first
        check(closedLong?.active == false && closedLong?.lastOutputTokens == nil && closedLong?.lastTurnDurationSeconds == 3,
              "A metadata-only open turn stayed active, reported a partial output, or lost its own reported duration")
        check(closedLong?.activityState == .complete && closedLong?.currentTurnStartedAt == nil
              && closedLong?.currentTurnOutputTokens == nil,
              "A restored live turn's completion must close state without a partial-rate accumulator")
        // A Codex turn whose start is outside the tail still reports its recorded total.
        for (name, usageInTail) in [("usage-in-tail", true), ("usage-before-tail", false)] {
            let usageHome = root.appendingPathComponent(name)
            let usageFolder = usageHome.appendingPathComponent(".codex/sessions/2026/10/04")
            try FileManager.default.createDirectory(at: usageFolder, withIntermediateDirectories: true)
            var usageBody = line(["type": "session_meta", "payload": ["id": name, "timestamp": "2026-10-04T04:00:00Z"]])
            usageBody.append(line(codex("task_started", "2026-10-04T04:00:01Z", ["turn_id": "restored-turn"])))
            usageBody.append(line(["type": "turn_context", "timestamp": "2026-10-04T04:00:01Z",
                "payload": ["model": "usage-model", "turn_id": "restored-turn"]]))
            let record = line(usageRecord("restored-resp", turn: "restored-turn", output: 300, turnTotal: 5_300,
                                          "2026-10-04T04:00:06Z"))
            if !usageInTail { usageBody.append(record) }
            usageBody.append(Data(repeating: 32, count: 4_096))
            usageBody.append(10)
            if usageInTail { usageBody.append(record) }
            try usageBody.write(to: usageFolder.appendingPathComponent("\(name).jsonl"))
            let restored = TokenTracker(homeDirectory: usageHome, environment: [:], now: { longNow }, initialTailBytes: 512).sample().first
            check(restored?.active == true && restored?.currentTurnOutputTokens == 5_300
                  && restored?.currentTurnStartedAt == ISO8601DateFormatter().date(from: "2026-10-04T04:00:01Z"),
                  "Codex usage record (\(name)): a turn started outside the tail lost its recorded cumulative output")
        }

        // A long Claude turn whose human input precedes the tail is read from that input.
        let claudeLongHome = root.appendingPathComponent("claude-long-turn")
        let claudeLongFolder = claudeLongHome.appendingPathComponent(".claude/projects/long")
        try FileManager.default.createDirectory(at: claudeLongFolder, withIntermediateDirectories: true)
        func compact(_ value: [String: Any]) -> Data {
            var data = (try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys, .withoutEscapingSlashes])) ?? Data()
            data.append(10)
            return data
        }
        var openTurn = compact(["type": "user", "uuid": "long-human", "timestamp": "2026-10-04T04:00:00Z",
                                "sessionId": "long-claude", "message": ["content": [["type": "text"]]]])
        openTurn.append(compact(assistant("long-1", 400, "2026-10-04T04:00:01Z", "long-a")))
        openTurn.append(Data(repeating: 32, count: 4_096))
        openTurn.append(10)
        openTurn.append(compact(assistant("long-2", 50, "2026-10-04T04:00:07Z", "long-b")))
        try openTurn.write(to: claudeLongFolder.appendingPathComponent("open.jsonl"))
        var closedTurn = compact(["type": "user", "uuid": "closed-human", "timestamp": "2026-10-04T03:59:00Z",
                                  "sessionId": "closed-claude", "message": ["content": [["type": "text"]]]])
        closedTurn.append(compact(assistant("closed-1", 100, "2026-10-04T03:59:01Z", "closed-a")))
        closedTurn.append(compact(["type": "system", "subtype": "stop_hook_summary", "parentUuid": "closed-a",
                                   "timestamp": "2026-10-04T03:59:02Z"]))
        closedTurn.append(Data(repeating: 32, count: 4_096))
        closedTurn.append(10)
        try closedTurn.write(to: claudeLongFolder.appendingPathComponent("closed.jsonl"))
        // A prompt with a pasted image is one line well past 64 KB; the backward scan still finds it.
        var imageTurn = compact(["type": "user", "uuid": "image-human", "timestamp": "2026-10-04T04:00:00Z", "sessionId": "image-claude",
                                 "message": ["content": [["type": "text"], ["type": "image", "source": ["data": String(repeating: "A", count: 200_000)]]]]])
        imageTurn.append(compact(assistant("image-1", 300, "2026-10-04T04:00:01Z", "image-a")))
        imageTurn.append(Data(repeating: 32, count: 4_096))
        imageTurn.append(10)
        imageTurn.append(compact(assistant("image-2", 50, "2026-10-04T04:00:07Z", "image-b")))
        try imageTurn.write(to: claudeLongFolder.appendingPathComponent("image.jsonl"))
        let claudeLong = TokenTracker(homeDirectory: claudeLongHome, environment: [:], now: { longNow }, initialTailBytes: 512).sample()
        check(claudeLong.first(where: { $0.sessionID == "image-claude" })?.currentTurnOutputTokens == 350,
              "Claude long turn: a human input line over 64 KB (a pasted image) was skipped, so the turn's output read unknown")
        let openClaude = claudeLong.first(where: { $0.sessionID == "long-claude" })
        check(openClaude?.active == true && openClaude?.currentTurnOutputTokens == 450
              && openClaude?.currentTurnStartedAt == ISO8601DateFormatter().date(from: "2026-10-04T04:00:00Z"),
              "Claude long turn: output before the tail was reported unknown instead of read from the human input")
        check(!claudeLong.contains(where: { $0.sessionID == "closed-claude" }),
              "Claude long turn: a closed turn before the tail was replayed")

        let abortedHome = root.appendingPathComponent("restored-interruption")
        let abortedFolder = abortedHome.appendingPathComponent(".codex/sessions/2026/10/04")
        try FileManager.default.createDirectory(at: abortedFolder, withIntermediateDirectories: true)
        var abortedBody = line(["type": "session_meta", "payload": ["id": "aborted-session",
            "timestamp": "2026-10-04T04:00:00Z"]])
        abortedBody.append(line(codex("task_started", "2026-10-04T04:00:00Z", ["turn_id": "aborted-turn"])))
        abortedBody.append(line(["type": "turn_context", "timestamp": "2026-10-04T04:00:00Z",
            "payload": ["model": "aborted-model", "turn_id": "aborted-turn"]]))
        abortedBody.append(line(codex("turn_aborted", "2026-10-04T04:00:02Z", ["turn_id": "aborted-turn"])))
        abortedBody.append(Data(repeating: 32, count: 4_096))
        abortedBody.append(10)
        try abortedBody.write(to: abortedFolder.appendingPathComponent("aborted.jsonl"))
        let restoredAbort = TokenTracker(homeDirectory: abortedHome, environment: [:], now: { longNow }, initialTailBytes: 512).sample().first
        check(restoredAbort?.activityState == .interrupted && restoredAbort?.active == false
              && restoredAbort?.currentTurnStartedAt == nil && restoredAbort?.currentTurnOutputTokens == nil,
              "A metadata-restored aborted Codex turn was presented as completed")
        try longAppend.write(contentsOf: line(codex("task_started", "2026-10-04T04:00:05Z", ["turn_id": "complete-turn"])))
        try longAppend.write(contentsOf: line(usage(70, 20, "2026-10-04T04:00:06Z")))
        try longAppend.write(contentsOf: line(codex("task_complete", "2026-10-04T04:00:07Z",
            ["turn_id": "complete-turn", "duration_ms": 2_000])))
        try longAppend.close()
        check(longTracker.sample().first.map { $0.lastOutputTokens == 20 && $0.lastTurnDurationSeconds == 2 } == true,
              "The next fully observed turn did not recover its output and duration")

        // Forked logs can put the inherited opener outside the initial tail.
        let inheritedHome = root.appendingPathComponent("long-inherited-turn")
        let inheritedFolder = inheritedHome.appendingPathComponent(".codex/sessions/2026/10/04")
        try FileManager.default.createDirectory(at: inheritedFolder, withIntermediateDirectories: true)
        let inheritedFile = inheritedFolder.appendingPathComponent("child.jsonl")
        var inheritedBody = line(["type": "session_meta", "payload": ["id": "child-session",
            "cwd": "/tmp/ChildProject", "timestamp": "2026-10-04T04:00:10Z",
            "source": ["subagent": ["agent_path": "worker"]]]])
        inheritedBody.append(line(codex("task_started", "2026-10-04T04:00:11Z",
            ["turn_id": "parent-turn", "started_at": "2026-10-04T04:00:00Z"])))
        inheritedBody.append(line(["type": "turn_context", "timestamp": "2026-10-04T04:00:11Z",
            "payload": ["model": "parent-model", "turn_id": "parent-turn", "cwd": "/tmp/ParentProject"]]))
        inheritedBody.append(Data(repeating: 32, count: 4_096))
        inheritedBody.append(10)
        inheritedBody.append(line(usage(100, 100, "2026-10-04T04:00:12Z")))
        inheritedBody.append(line(codex("task_complete", "2026-10-04T04:00:13Z",
            ["turn_id": "parent-turn", "duration_ms": 3_000])))
        try inheritedBody.write(to: inheritedFile)
        let inheritedNow = ISO8601DateFormatter().date(from: "2026-10-04T04:00:18Z")!
        let inheritedTracker = TokenTracker(homeDirectory: inheritedHome, environment: [:], now: { inheritedNow }, initialTailBytes: 512)
        check(inheritedTracker.sample().isEmpty,
              "Bounded metadata recovery restored inherited parent model, activity, or output in the child")
        let inheritedAppend = try FileHandle(forWritingTo: inheritedFile)
        try inheritedAppend.seekToEnd()
        try inheritedAppend.write(contentsOf: line(["type": "turn_context", "timestamp": "2026-10-04T04:00:14Z",
            "payload": ["model": "child-model", "turn_id": "child-turn", "cwd": "/tmp/ChildProject"]]))
        try inheritedAppend.write(contentsOf: line(codex("task_started", "2026-10-04T04:00:14Z", ["turn_id": "child-turn"])))
        try inheritedAppend.write(contentsOf: line(usage(120, 20, "2026-10-04T04:00:14.500Z")))
        try inheritedAppend.write(contentsOf: line(codex("task_complete", "2026-10-04T04:00:15Z",
            ["turn_id": "child-turn", "duration_ms": 1_000])))
        try inheritedAppend.close()
        let recoveredChild = inheritedTracker.sample().first
        check(recoveredChild?.model == "child-model" && recoveredChild?.project == "ChildProject"
              && recoveredChild?.lastTurnDurationSeconds == 1 && recoveredChild?.lastOutputTokens == 20,
              "A child turn after bounded inherited history failed to restore its own model and measurement")
        check(recoveredChild?.lastOutputDelta == 20 && recoveredChild?.activityState == .complete,
              "Inherited parent output delta or activity leaked into a child live row")

        let newSessionHome = root.appendingPathComponent("new-session-discovery")
        let newSessionFolder = newSessionHome.appendingPathComponent(".codex/sessions/2026/10/04")
        try FileManager.default.createDirectory(at: newSessionFolder, withIntermediateDirectories: true)
        var discoveryNow = longNow
        let newSessionTracker = TokenTracker(homeDirectory: newSessionHome, environment: [:], now: { discoveryNow })
        check(newSessionTracker.sample().isEmpty, "An empty home fabricated live placeholder sessions")
        let newlyStartedFile = newSessionFolder.appendingPathComponent("new.jsonl")
        try line(codex("task_started", "2026-10-04T04:00:10Z", ["turn_id": "new-session"])).write(to: newlyStartedFile)
        discoveryNow = longNow.addingTimeInterval(5)
        // The listing is not rewalked every few seconds: the file event lists it at once, the 60 s rescan catches a missed one.
        let unannounced = newSessionTracker.sample().isEmpty
        newSessionTracker.noteChanged(paths: [newlyStartedFile.path])
        let newlyDiscovered = newSessionTracker.sample().first
        try line(codex("task_started", "2026-10-04T04:00:20Z", ["turn_id": "missed"])).write(to: newSessionFolder.appendingPathComponent("missed.jsonl"))
        discoveryNow = longNow.addingTimeInterval(65)
        check(unannounced && newlyDiscovered?.activityState == .working && newlyDiscovered?.currentTurnOutputTokens == 0
              && newlyDiscovered?.sampledAt == longNow.addingTimeInterval(5) && newSessionTracker.sample().count == 2,
              "Discovery rewalked the folders within seconds, or a new session's file event or the 60 s rescan did not list it")

        // Appends wake sampling through file-system events, and stop() ends callbacks.
        let watchRoot = root.appendingPathComponent("watch/.codex/sessions")
        try FileManager.default.createDirectory(at: watchRoot, withIntermediateDirectories: true)
        let woke = DispatchSemaphore(value: 0)
        let watchedFile = watchRoot.appendingPathComponent("live.jsonl")
        let watcher = LogWatcher { paths, _ in
            if paths.contains(where: { $0.hasSuffix("/live.jsonl") }) { woke.signal() }
        }
        check(watcher.start(directories: [watchRoot, root.appendingPathComponent("missing")]),
              "Log watcher could not watch an existing log directory")
        let written = Date()
        try line(codex("task_started", "2026-10-04T04:00:00Z", ["turn_id": "watched"])).write(to: watchedFile)
        let wokeInTime = woke.wait(timeout: .now() + 3) == .success
        check(wokeInTime && Date().timeIntervalSince(written) < 1.5,
              "Log watcher did not report a log write within 1.5 s")
        watcher.stop()
        while woke.wait(timeout: .now() + 0.3) == .success {}
        try line(usage(10, 10, "2026-10-04T04:00:01Z")).write(to: watchedFile)
        check(woke.wait(timeout: .now() + 0.6) == .timedOut, "Log watcher delivered events after stop()")
        check(!LogWatcher { _, _ in }.start(directories: [root.appendingPathComponent("missing")]),
              "Log watcher claimed to watch a missing directory")
        let lostFlags = [kFSEventStreamEventFlagMustScanSubDirs, kFSEventStreamEventFlagUserDropped,
                         kFSEventStreamEventFlagKernelDropped, kFSEventStreamEventFlagRootChanged]
        check(lostFlags.allSatisfy { LogWatcher.requiresRediscovery(FSEventStreamEventFlags($0)) }
              && !LogWatcher.requiresRediscovery(FSEventStreamEventFlags(kFSEventStreamEventFlagItemModified)),
              "Log watcher: dropped, coalesced and root-changed events request rediscovery instead of being filtered as non-log paths")

        // A forked Codex log replays the parent's session_meta and open turn after its own.
        let forkHome = root.appendingPathComponent("fork")
        let forkFolder = forkHome.appendingPathComponent(".codex/sessions/2026/10/04")
        try FileManager.default.createDirectory(at: forkFolder, withIntermediateDirectories: true)
        let childID = "0000c41d-0000-7000-8000-00000000c41d"
        let rootID = "0000a007-0000-7000-8000-00000000a007"
        var forkBody = line(["type": "session_meta", "timestamp": "2026-10-04T06:54:35Z", "payload": [
            "id": childID, "session_id": rootID, "timestamp": "2026-10-04T06:54:35Z", "cwd": "/tmp/ForkProject",
            "agent_path": "/root/worker", "source": ["subagent": ["thread_spawn": ["parent_thread_id": rootID]]]]])
        forkBody.append(line(["type": "session_meta", "timestamp": "2026-10-04T06:54:35Z", "payload": [
            "id": rootID, "session_id": rootID, "timestamp": "2026-10-04T03:43:12Z", "cwd": "/tmp/ParentProject", "source": "vscode"]]))
        forkBody.append(line(codex("task_started", "2026-10-04T06:54:35Z", ["turn_id": "parent-open", "started_at": 1_791_090_000])))
        forkBody.append(line(codex("task_started", "2026-10-04T06:54:36Z", ["turn_id": "child-own"])))
        forkBody.append(line(usageRecord("child-resp", turn: "child-own", output: 161, turnTotal: 161, "2026-10-04T06:54:41Z")))
        try forkBody.write(to: forkFolder.appendingPathComponent("rollout-2026-10-04T06-54-35-\(childID).jsonl"))
        let forkNow = ISO8601DateFormatter().date(from: "2026-10-04T06:54:45Z")!
        let forkReading = TokenTracker(homeDirectory: forkHome, environment: [:], now: { forkNow }).sample().first
        check(forkReading?.sessionID == childID && forkReading?.parentSessionID == rootID && forkReading?.isSubagent == true
              && forkReading?.project == "ForkProject",
              "Forked Codex log: the replayed parent session_meta replaced the child's identity")
        check(forkReading?.currentTurnOutputTokens == 161
              && forkReading?.currentTurnStartedAt == ISO8601DateFormatter().date(from: "2026-10-04T06:54:36Z"),
              "Forked Codex log: the inherited parent turn was treated as the child's own")

        // A quiet main session in a turn survives a burst of newer logs.
        let retainHome = root.appendingPathComponent("retain")
        let retainFolder = retainHome.appendingPathComponent(".claude/projects/busy")
        try FileManager.default.createDirectory(at: retainFolder, withIntermediateDirectories: true)
        let quiet = retainFolder.appendingPathComponent("quiet.jsonl")
        var quietBody = line(claudeUser("q-in", "2026-10-04T04:00:00Z", content: "long job",
                                        extra: ["sessionId": "quiet", "origin": ["kind": "human"]]))
        quietBody.append(line(claudeReply("q-msg", 10, "2026-10-04T04:00:01Z", "q-out", blocks: [["type": "tool_use", "id": "q-tool"]])))
        try quietBody.write(to: quiet)
        try FileManager.default.setAttributes([.modificationDate: now.addingTimeInterval(-600)], ofItemAtPath: quiet.path)
        let retainTracker = TokenTracker(homeDirectory: retainHome, environment: [:], now: { now }, discoveryInterval: 0)
        check(retainTracker.sample().contains(where: { $0.sessionID == "quiet" }), "Retention fixture: quiet session not discovered")
        for index in 0..<33 {
            var busy = line(claudeUser("b\(index)", "2026-10-04T04:00:02Z", content: "x", extra: ["sessionId": "busy-\(index)"]))
            busy.append(line(["type": "system", "subtype": "stop_hook_summary", "timestamp": "2026-10-04T04:00:03Z"]))
            try busy.write(to: retainFolder.appendingPathComponent("busy-\(index).jsonl"))
        }
        check(retainTracker.sample().contains(where: { $0.sessionID == "quiet" && $0.currentTurnOutputTokens == 10 }),
              "Discovery evicted a quiet session that is still in a turn")
        // Retention has its own budget: 288 logs listed across clients (Claude subagent, omp and Gemini caps) do not crowd it out.
        let fill: [(folder: String, count: Int, name: (Int) -> String)] = [
            (".claude/projects/busy/fill/subagents", 64, { "agent-fill-\($0).jsonl" }),
            (".omp/agent/sessions/fill", 32, { "fill-\($0).jsonl" }), (".omp/agent/sessions/fill/2026-10-04T04-00-00-000Z_fill", 64, { "Fill\($0).jsonl" }),
            (".gemini/tmp/fill/chats", 32, { "session-fill-\($0).jsonl" }), (".gemini/tmp/fill/chats/fill-parent", 64, { "fill-\($0).jsonl" }),
        ]
        for (folder, count, name) in fill {
            let url = retainHome.appendingPathComponent(folder)
            try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
            for index in 0..<count { try Data().write(to: url.appendingPathComponent(name(index))) }
        }
        check(retainTracker.sample().contains(where: { $0.sessionID == "quiet" && $0.currentTurnOutputTokens == 10 }),
              "Discovery listing 256+ logs across clients evicted a quiet session that is still in a turn")

        // A record stamped two hours ahead (a briefly wrong clock) must not freeze the session: the next turn still counts.
        let futureFolder = root.appendingPathComponent("future-record/.claude/projects/future")
        try FileManager.default.createDirectory(at: futureFolder, withIntermediateDirectories: true)
        let futureLog = futureFolder.appendingPathComponent("future.jsonl")
        var futureBody = line(claudeUser("f-in", "2026-10-04T04:00:00Z", content: "first", extra: ["origin": ["kind": "human"]]))
        futureBody.append(line(claudeReply("f-1", 50, "2026-10-04T04:00:01Z", "f-a", blocks: [["type": "text"]], stop: "end_turn")))
        futureBody.append(line(claudeReply("f-2", 5, "2026-10-04T06:00:00Z", "f-b", blocks: [["type": "text"]], stop: "end_turn")))
        try futureBody.write(to: futureLog)
        var futureNow = now
        let futureTracker = TokenTracker(homeDirectory: root.appendingPathComponent("future-record"), environment: [:], now: { futureNow })
        _ = futureTracker.sample()
        let futureAppend = try FileHandle(forWritingTo: futureLog)
        try futureAppend.seekToEnd()
        try futureAppend.write(contentsOf: line(claudeUser("f-next", "2026-10-04T04:00:20Z", content: "next", extra: ["origin": ["kind": "human"]])))
        try futureAppend.write(contentsOf: line(claudeReply("f-3", 300, "2026-10-04T04:00:25Z", "f-c", blocks: [["type": "tool_use", "id": "f-tool"]])))
        try futureAppend.close()
        futureNow = now.addingTimeInterval(23)
        _ = futureTracker.sample()
        futureNow = now.addingTimeInterval(24)
        let afterFuture = futureTracker.sample().first
        check(afterFuture?.active == true && afterFuture?.currentTurnOutputTokens == 300 && afterFuture?.activityState == .tool,
              "A future-stamped record froze the session: the next turn was dropped as a replay")

        // A tool result over the 1 MB line limit still completes its call.
        let bigHome = root.appendingPathComponent("oversized")
        let bigFolder = bigHome.appendingPathComponent(".claude/projects/big")
        try FileManager.default.createDirectory(at: bigFolder, withIntermediateDirectories: true)
        var bigBody = line(claudeUser("g-in", "2026-10-04T04:00:00Z", content: "read", extra: ["origin": ["kind": "human"]]))
        bigBody.append(line(claudeReply("g-msg", 10, "2026-10-04T04:00:01Z", "g-out", blocks: [["type": "tool_use", "id": "g-tool"]])))
        bigBody.append(Data("{\"parentUuid\":\"g-out\",\"isSidechain\":false,\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"tool_use_id\":\"g-tool\",\"type\":\"tool_result\",\"content\":\"".utf8))
        bigBody.append(Data(repeating: 120, count: 1_200_000))
        bigBody.append(Data("\"}]},\"uuid\":\"g-result\",\"timestamp\":\"2026-10-04T04:00:02Z\"}\n".utf8))
        try bigBody.write(to: bigFolder.appendingPathComponent("big.jsonl"))
        let bigReading = TokenTracker(homeDirectory: bigHome, environment: [:], now: { now }, initialTailBytes: 4_194_304).sample().first
        check(bigReading?.activityState == .working, "An oversized tool result left its call running")

        // Readings carry the new fields: input state, tool category, usage limit, context and duration.
        let fieldsHome = root.appendingPathComponent("fields")
        let fieldsClaude = fieldsHome.appendingPathComponent(".claude/projects/fields")
        let fieldsCodex = fieldsHome.appendingPathComponent(".codex/sessions/2026/10/04")
        try FileManager.default.createDirectory(at: fieldsClaude, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: fieldsCodex, withIntermediateDirectories: true)
        var askBody = line(claudeUser("f-in", "2026-10-04T04:00:00Z", content: "ask",
                                      extra: ["sessionId": "asking", "origin": ["kind": "human"]]))
        askBody.append(line(claudeReply("f-msg", 9, "2026-10-04T04:00:01Z", "f-out",
                                        blocks: [["type": "tool_use", "id": "f-q", "name": "AskUserQuestion"]])))
        try askBody.write(to: fieldsClaude.appendingPathComponent("ask.jsonl"))
        var codexBody = line(["type": "session_meta", "payload": ["id": "fields-codex", "cwd": "/tmp/Fixture/FieldsProject",
                                                                  "timestamp": "2026-10-04T03:59:00Z"]])
        codexBody.append(line(["type": "turn_context", "payload": ["model": "fields-model", "effort": "high"]]))
        codexBody.append(line(codex("task_started", "2026-10-04T03:59:00Z", ["turn_id": "f-1"])))
        codexBody.append(line(limited("2026-10-04T03:59:01Z", used: 42, resets: 1_791_400_000, input: 64_000)))
        codexBody.append(line(codex("task_complete", "2026-10-04T03:59:02Z", ["turn_id": "f-1", "duration_ms": 2_500])))
        codexBody.append(line(codex("task_started", "2026-10-04T04:00:00Z", ["turn_id": "f-2"])))
        codexBody.append(line(["type": "response_item", "timestamp": "2026-10-04T04:00:01Z",
                               "payload": ["type": "custom_tool_call", "call_id": "f-exec", "name": "exec", "input": "PRIVATE_CMD"]]))
        try codexBody.write(to: fieldsCodex.appendingPathComponent("fields.jsonl"))
        let fieldsNow = ISO8601DateFormatter().date(from: "2026-10-04T06:00:00Z")!
        let fields = TokenTracker(homeDirectory: fieldsHome, environment: [:], now: { fieldsNow }).sample()
        let askReading = fields.first(where: { $0.source == .claude })
        check(askReading?.activityState == .input && askReading?.active == true
              && askReading?.toolCategory == .question && askReading?.toolName == "AskUserQuestion",
              "Tracker: a two-hour-old pending question was not reported as live input")
        let codexFields = fields.first(where: { $0.source == .codex })
        check(codexFields?.toolCategory == .command && codexFields?.toolName == "exec"
              && codexFields?.rateLimit?.usedPercent == 42 && codexFields?.context?.usedTokens == 64_000
              && codexFields?.context?.windowTokens == 258_400 && codexFields?.effort == "high"
              && codexFields?.lastTurnDurationSeconds == 2.5 && codexFields?.lastOutputTokens == 10
              && codexFields?.projectPath == "/tmp/Fixture/FieldsProject" && codexFields?.retry == nil,
              "Tracker: Codex tool category, usage limit, context, effort, duration or project path was not exported")
        let encodedFields = String(decoding: (try? JSONEncoder().encode(fields)) ?? Data(), as: UTF8.self)
        check(!encodedFields.contains("PRIVATE") && !encodedFields.contains("turnAverage") && !encodedFields.contains("quality"),
              "Tracker export: tool input, account balance or a log-derived rate field leaked")

        // Resuming an old Codex conversation updates its file, not its date-directory name.
        let resumedHome = root.appendingPathComponent("resumed")
        let currentDay = resumedHome.appendingPathComponent(".codex/sessions/2026/10/04")
        let originalDay = resumedHome.appendingPathComponent(".codex/sessions/2026/09/01")
        try FileManager.default.createDirectory(at: currentDay, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: originalDay, withIntermediateDirectories: true)
        var olderMeasurement = line(codex("task_started", "2026-10-04T03:00:00Z", ["turn_id": "today"]))
        olderMeasurement.append(line(usage(5, 5, "2026-10-04T03:00:01Z")))
        olderMeasurement.append(line(codex("task_complete", "2026-10-04T03:00:02Z",
            ["turn_id": "today", "duration_ms": 2_000])))
        for index in 0..<32 {
            let url = currentDay.appendingPathComponent("today-\(index).jsonl")
            try olderMeasurement.write(to: url)
            try FileManager.default.setAttributes([.modificationDate: now.addingTimeInterval(-60)], ofItemAtPath: url.path)
        }
        var resumedMeasurement = line(codex("task_started", "2026-10-04T04:00:00Z", ["turn_id": "resumed"]))
        resumedMeasurement.append(line(usage(100, 100, "2026-10-04T04:00:01Z")))
        resumedMeasurement.append(line(codex("task_complete", "2026-10-04T04:00:02Z",
            ["turn_id": "resumed", "duration_ms": 2_000])))
        let resumedFile = originalDay.appendingPathComponent("resumed.jsonl")
        try resumedMeasurement.write(to: resumedFile)
        try FileManager.default.setAttributes([.modificationDate: now], ofItemAtPath: resumedFile.path)
        let resumedReading = TokenTracker(homeDirectory: resumedHome, environment: [:], now: { now }).sample()[0]
        check(resumedReading.lastTurnDurationSeconds == 2 && resumedReading.lastOutputTokens == 100,
              "Codex discovery omitted a resumed old-date file newer than 32 current-day files")

        // A cold start also opens subagent logs past the newest 32 that changed within the hour, up to 64.
        let burstFolder = root.appendingPathComponent("burst/.claude/projects/p/s/subagents")
        try FileManager.default.createDirectory(at: burstFolder, withIntermediateDirectories: true)
        for index in 0..<36 {
            var record = assistant("burst-\(index)", 5, "2026-10-04T04:00:01Z", "burst-\(index)")
            record["agentId"] = "burst-\(index)"
            record["isSidechain"] = true
            let url = burstFolder.appendingPathComponent("agent-burst-\(index).jsonl")
            try line(record).write(to: url)
            let age: TimeInterval = index < 32 ? 60 : index < 35 ? 1_800 : 7_200
            try FileManager.default.setAttributes([.modificationDate: now.addingTimeInterval(-age)], ofItemAtPath: url.path)
        }
        let burst = TokenTracker(homeDirectory: root.appendingPathComponent("burst"), environment: [:], now: { now })
        check(burst.sample().count == 35, "Cold discovery dropped subagent logs from the last hour past the newest 32, or kept older ones")
        // A write to a log the caps left out opens it without rerunning discovery (the silent new log stays unseen);
        // only a log discovery has not seen reruns it.
        let unseen = burstFolder.appendingPathComponent("agent-burst-new.jsonl")
        try line(assistant("burst-new", 5, "2026-10-04T04:00:01Z", "burst-new")).write(to: unseen)
        try FileManager.default.setAttributes([.modificationDate: now.addingTimeInterval(-30)], ofItemAtPath: unseen.path)
        // The path as listed (and as FSEvents names it): /private/var, not the temporary directory's /var.
        let left = try FileManager.default.contentsOfDirectory(at: burstFolder, includingPropertiesForKeys: nil)
            .first { $0.lastPathComponent == "agent-burst-35.jsonl" }?.path
        burst.noteChanged(paths: [left ?? ""])
        let capped = burst.sample().count
        burst.noteChanged(paths: [unseen.path])
        check(left != nil && capped == 36 && burst.sample().count == 37,
              "A write to a log outside the discovery caps reran discovery or was not opened, or a new log did not rerun it")
        let wakes = TokenTracker(homeDirectory: root.appendingPathComponent("burst"), environment: [:])
        let openCodeData = root.appendingPathComponent("burst/.local/share/opencode")
        check(wakes.wakesSampling(left ?? "") && wakes.wakesSampling(openCodeData.appendingPathComponent("opencode.db-wal").path)
              && !wakes.wakesSampling(openCodeData.appendingPathComponent("snapshot/objects/ab").path)
              && !wakes.wakesSampling(openCodeData.appendingPathComponent("log/opencode.log").path)
              && !wakes.wakesSampling(burstFolder.appendingPathComponent("journal.jsonl").path),
              "File events: a non-log file under a watched root woke sampling, or a log or OpenCode WAL write did not")
        check(burst.isLog(unseen.path) && burst.isLog(left ?? "") && !burst.isLog(burstFolder.appendingPathComponent("journal.jsonl").path)
              && !burst.isLog(root.appendingPathComponent("elsewhere/agent-x.jsonl").path),
              "A changed path was matched to a client by its extension alone: a Claude subagent journal or a log outside every root counted")
    } catch {
        checks += 1
        failures.append("Incremental file fixture error: \(error.localizedDescription)")
    }
    // Gemini CLI and Qwen Code chat logs: turn state, output totals, model, project and subagents from fixture files.
    do {
        let home = root.appendingPathComponent("gemini-qwen")
        let start = ISO8601DateFormatter().date(from: "2026-10-04T05:00:00Z")!
        func at(_ seconds: TimeInterval) -> String { ISO8601DateFormatter().string(from: start.addingTimeInterval(seconds)) }
        func append(_ url: URL, _ records: [[String: Any]]) throws {
            let data = records.reduce(into: Data()) { $0.append(line($1)) }
            guard let handle = try? FileHandle(forWritingTo: url) else { return try data.write(to: url) }
            try handle.seekToEnd()
            try handle.write(contentsOf: data)
            try handle.close()
        }
        var now = start
        let tracker = TokenTracker(homeDirectory: home, environment: [:], now: { now }, discoveryInterval: 0)

        let gemini = home.appendingPathComponent(".gemini/tmp/proj")
        try FileManager.default.createDirectory(at: gemini.appendingPathComponent("chats/gem-1"), withIntermediateDirectories: true)
        try Data("/tmp/GeminiProject\n".utf8).write(to: gemini.appendingPathComponent(".project_root"))
        let geminiLog = gemini.appendingPathComponent("chats/session-2026-10-04T05-00-gem1.jsonl")
        let reply: [String: Any] = ["id": "g1", "timestamp": at(2), "type": "gemini", "content": "", "model": "gemini-fixture",
                                    "tokens": ["input": 1_000, "output": 40, "cached": 0, "thoughts": 10, "tool": 0, "total": 1_050]]
        try append(geminiLog, [["sessionId": "gem-1", "projectHash": "h", "startTime": at(0), "lastUpdated": at(0), "kind": "main"],
                               ["id": "u1", "timestamp": at(0), "type": "user", "content": [["text": "fixture"]]], reply])
        now = start.addingTimeInterval(3)
        var geminiRow = tracker.sample().first { $0.source == .gemini }
        check(geminiRow?.active == true && geminiRow?.activityState == .tool && geminiRow?.currentTurnOutputTokens == 50
              && geminiRow?.model == "gemini-fixture" && geminiRow?.project == "GeminiProject"
              && geminiRow?.projectPath == "/tmp/GeminiProject" && geminiRow?.sessionID == "gem-1" && geminiRow?.speedMeasurement == nil,
              "Gemini: a reply asking for tools was not a running tool turn with thoughts counted, model and .project_root project")
        var finishedTools = reply
        finishedTools["toolCalls"] = [["id": "c1", "name": "run_shell_command", "status": "success", "timestamp": at(5)]]
        try append(geminiLog, [finishedTools,
                               ["id": "u2", "timestamp": at(6), "type": "user",
                                "content": [["functionResponse": ["id": "c1", "name": "run_shell_command"]]]]])
        now = start.addingTimeInterval(7)
        geminiRow = tracker.sample().first { $0.source == .gemini }
        check(geminiRow?.active == true && geminiRow?.activityState == .working && geminiRow?.currentTurnOutputTokens == 50
              && geminiRow?.currentTurnStartedAt == start,
              "Gemini: the reply appended again with its tool calls counted twice or the tool result did not resume the turn")
        try append(geminiLog, [["id": "g2", "timestamp": at(10), "type": "gemini", "content": "fixture", "model": "gemini-fixture",
                                "tokens": ["input": 1_100, "output": 30, "cached": 0, "thoughts": 0, "total": 1_130]],
                               ["$set": ["lastUpdated": at(10)]]])
        now = start.addingTimeInterval(11)
        geminiRow = tracker.sample().first { $0.source == .gemini }
        check(geminiRow?.active == false && geminiRow?.activityState == .complete && geminiRow?.lastOutputTokens == 80
              && geminiRow?.currentTurnOutputTokens == nil && geminiRow?.recentOutputs.map(\.tokens).reduce(0, +) == 80
              && geminiRow?.context?.usedTokens == 1_100 && geminiRow?.lastTurnDurationSeconds == nil,
              "Gemini: a text reply did not finish the turn and wait for input, or its totals were wrong")
        try append(geminiLog, [["id": "u3", "timestamp": at(20), "type": "user", "content": [["text": "fixture"]]]])
        now = start.addingTimeInterval(720)
        let staleState = tracker.sample().first { $0.source == .gemini }?.activityState
        now = start.addingTimeInterval(2_100)
        check(staleState == .stale && tracker.sample().first { $0.source == .gemini }?.activityState == .unfinished,
              "Gemini: a silent open turn did not go stale after 600 s and unfinished after 30 min")
        try append(gemini.appendingPathComponent("chats/gem-1/sub-1.jsonl"), [
            ["sessionId": "sub-1", "projectHash": "h", "startTime": at(2_090), "kind": "subagent", "directories": ["/tmp/GeminiProject"]],
            ["id": "s1", "timestamp": at(2_090), "type": "user", "content": [["text": "fixture"]]],
            ["id": "s2", "timestamp": at(2_095), "type": "gemini", "content": "fixture", "model": "gemini-flash-fixture",
             "tokens": ["input": 10, "output": 7, "cached": 0, "total": 17]]])
        // A legacy snapshot is read whole; one already migrated to .jsonl is left out.
        try JSONSerialization.data(withJSONObject: ["sessionId": "gem-old", "projectHash": "h", "messages": [
            ["id": "o1", "timestamp": at(2_000), "type": "user", "content": "fixture"],
            ["id": "o2", "timestamp": at(2_001), "type": "gemini", "content": "fixture", "tokens": ["input": 5, "output": 9, "total": 14]]]])
            .write(to: gemini.appendingPathComponent("chats/session-old.json"))
        try Data("{}".utf8).write(to: gemini.appendingPathComponent("chats/session-migrated.json"))
        try append(gemini.appendingPathComponent("chats/session-migrated.jsonl"), [["sessionId": "gem-mig", "projectHash": "h"],
            ["id": "m1", "timestamp": at(2_000), "type": "user", "content": "fixture"]])
        let geminiRows = tracker.sample().filter { $0.source == .gemini }
        let geminiSub = geminiRows.first { $0.isSubagent }
        check(geminiSub?.parentSessionID == "gem-1" && geminiSub?.agentID == "sub-1" && geminiSub?.lastOutputTokens == 7
              && geminiSub?.model == "gemini-flash-fixture" && geminiSub?.project == "GeminiProject"
              && geminiRows.first { $0.id.hasSuffix("session-old.json") }?.lastOutputTokens == 9
              && geminiRows.count == 4 && !geminiRows.contains { $0.id.hasSuffix("session-migrated.json") },
              "Gemini: subagent identity, legacy JSON snapshot or migrated-snapshot de-duplication")
        check(tracker.isLog(geminiLog.path) && tracker.isLog(gemini.appendingPathComponent("chats/gem-1/sub-1.jsonl").path)
              && !tracker.isLog(gemini.appendingPathComponent(".project_root").path)
              && !tracker.isLog(gemini.appendingPathComponent("chats/notes.jsonl").path),
              "Gemini: a chat log was not recognised, or a side file was")
        // Records the client writes on its own: the session-context turn at start, rollbacks and compression.
        let geminiChats = gemini.appendingPathComponent("chats")
        try append(geminiChats.appendingPathComponent("session-env.jsonl"), [["sessionId": "gem-env", "projectHash": "h", "kind": "main"],
            // deriveStableId(["environment-context"]): sha256 hex, first 32 characters.
            ["id": "d04923d38bb0f6017037e74183378ef4", "timestamp": at(2_100), "type": "user", "content": [["text": "<session_context>"]]]])
        try append(geminiChats.appendingPathComponent("session-rewind.jsonl"), [["sessionId": "gem-rw", "projectHash": "h", "kind": "main"],
            ["id": "r1", "timestamp": at(2_100), "type": "user", "content": [["text": "fixture"]]],
            // 9e18 + 9e18 trapped Swift's Int sum in the thoughts test; out-of-range counts are now dropped like Windows does.
            ["id": "r2", "timestamp": at(2_101), "type": "gemini", "content": "", "tokens": ["input": 9e18, "output": 9e18, "thoughts": 1, "total": 1]],
            ["$rewindTo": "r1"]])
        try append(geminiChats.appendingPathComponent("session-patch.jsonl"), [["sessionId": "gem-pt", "projectHash": "h", "kind": "main"],
            ["id": "p1", "timestamp": at(2_100), "type": "user", "content": [["text": "fixture"]]],
            ["id": "p2", "timestamp": at(2_101), "type": "gemini", "content": ""],
            ["$patch": ["removeIds": ["p1", "p2"]]]])
        let compressed = geminiChats.appendingPathComponent("session-compress.jsonl")
        try append(compressed, [["sessionId": "gem-cp", "projectHash": "h", "kind": "main"],
            ["id": "c1", "timestamp": at(2_090), "type": "user", "content": [["text": "fixture"]]],
            ["id": "c2", "timestamp": at(2_091), "type": "gemini", "content": "", "tokens": ["input": 10, "output": 20, "total": 30]],
            ["id": "c3", "timestamp": at(2_095), "type": "user", "content": [["text": "summary"]]],
            ["id": "c4", "timestamp": at(2_095), "type": "gemini", "content": [["text": "Got it."]]],
            ["$patch": ["removeIds": ["c1", "c2"], "orderIds": ["c3", "c4"]]]])
        // The resumed legacy snapshot is migrated into its .jsonl twin; the retained snapshot reader must step aside.
        try append(geminiChats.appendingPathComponent("session-old.jsonl"), [["sessionId": "gem-old", "projectHash": "h"]])
        now = start.addingTimeInterval(2_102)
        let syncRows = tracker.sample().filter { $0.source == .gemini }
        func syncRow(_ name: String) -> TokenReading? { syncRows.first { $0.id.hasSuffix(name) } }
        check(syncRow("session-env.jsonl").map { !$0.active && $0.activityState == .idle } ?? true,
              "Gemini: the session-context record a start writes opened a phantom working turn")
        check(syncRow("session-rewind.jsonl")?.activityState == .interrupted && syncRow("session-rewind.jsonl")?.active == false
              && syncRow("session-patch.jsonl")?.activityState == .interrupted,
              "Gemini: a cancelled request rolled back with $rewindTo or $patch did not read as interrupted")
        check(syncRow("session-rewind.jsonl")?.recentOutputs.map(\.tokens) == [1],
              "Gemini: token counts past Int32.max were accepted (Swift sums could trap)")
        check(syncRow("session-compress.jsonl")?.active == true && syncRow("session-compress.jsonl")?.currentTurnStartedAt == start.addingTimeInterval(2_090)
              && syncRow("session-compress.jsonl")?.currentTurnOutputTokens == 20,
              "Gemini: mid-turn compression restarted or closed the turn")
        check(syncRow("session-old.json") == nil, "Gemini: a migrated legacy snapshot kept its row beside the .jsonl twin")

        let qwen = home.appendingPathComponent(".qwen/projects/-tmp-QwenProject")
        try FileManager.default.createDirectory(at: qwen.appendingPathComponent("chats"), withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: qwen.appendingPathComponent("subagents/qs-1"), withIntermediateDirectories: true)
        let qwenLog = qwen.appendingPathComponent("chats/qs-1.jsonl")
        func qwenRecord(_ uuid: String, _ type: String, _ seconds: TimeInterval, _ extra: [String: Any]) -> [String: Any] {
            ["uuid": uuid, "sessionId": "qs-1", "timestamp": at(seconds), "type": type, "cwd": "/tmp/QwenProject", "version": "1"]
                .merging(extra) { $1 }
        }
        try append(qwenLog, [
            qwenRecord("q1", "user", 3_000, ["message": ["role": "user", "parts": [["text": "fixture"]]]]),
            qwenRecord("q2", "assistant", 3_002, ["model": "qwen-fixture", "contextWindowSize": 131_072,
                "message": ["role": "model", "parts": [["functionCall": ["id": "call-1", "name": "run_shell_command"]]]],
                // OpenAI-compatible usage: the reasoning is part of the candidates (total = prompt + candidates).
                "usageMetadata": ["promptTokenCount": 2_000, "candidatesTokenCount": 60, "thoughtsTokenCount": 20, "totalTokenCount": 2_060]])])
        now = start.addingTimeInterval(3_003)
        var qwenRow = tracker.sample().first { $0.source == .qwen && !$0.isSubagent }
        check(qwenRow?.active == true && qwenRow?.activityState == .tool && qwenRow?.toolName == "run_shell_command"
              && qwenRow?.toolCategory == .command && qwenRow?.currentTurnOutputTokens == 60 && qwenRow?.model == "qwen-fixture"
              && qwenRow?.project == "QwenProject" && qwenRow?.sessionID == "qs-1" && qwenRow?.context?.windowTokens == 131_072,
              "Qwen: a tool call was not a running tool turn, or reasoning inside the candidates was counted twice")
        try append(qwenLog, [
            qwenRecord("q3", "tool_result", 3_005, ["toolCallResult": ["callId": "call-1"],
                "message": ["role": "user", "parts": [["functionResponse": ["id": "call-1"]]]]]),
            qwenRecord("q4", "assistant", 3_008, ["model": "qwen-fixture", "message": ["role": "model", "parts": [["text": "fixture"]]],
                "usageMetadata": ["promptTokenCount": 2_100, "candidatesTokenCount": 40, "totalTokenCount": 2_140]])])
        now = start.addingTimeInterval(3_009)
        qwenRow = tracker.sample().first { $0.source == .qwen && !$0.isSubagent }
        check(qwenRow?.active == false && qwenRow?.activityState == .complete && qwenRow?.lastOutputTokens == 100
              && qwenRow?.currentTurnOutputTokens == nil && qwenRow?.recentOutputs.map(\.tokens).reduce(0, +) == 100,
              "Qwen: a text reply after the tool result did not finish the turn with the whole turn's output")
        try append(qwenLog, [
            qwenRecord("q5", "user", 3_020, ["message": ["role": "user", "parts": [["text": "fixture"]]]]),
            qwenRecord("q6", "assistant", 3_021, ["message": ["role": "model",
                "parts": [["functionCall": ["id": "call-2", "name": "ask_user_question"]]]]])])
        now = start.addingTimeInterval(4_200)
        qwenRow = tracker.sample().first { $0.source == .qwen && !$0.isSubagent }
        check(qwenRow?.active == true && qwenRow?.activityState == .input && qwenRow?.toolCategory == .question,
              "Qwen: a pending question did not wait for the person")
        let agentLog = qwen.appendingPathComponent("subagents/qs-1/agent-explore1.jsonl")
        try JSONSerialization.data(withJSONObject: ["agentId": "explore1", "agentType": "Explore", "parentSessionId": "qs-1"])
            .write(to: qwen.appendingPathComponent("subagents/qs-1/agent-explore1.meta.json"))
        try append(agentLog, [
            qwenRecord("a1", "user", 4_190, ["isSidechain": true, "message": ["role": "user", "parts": [["text": "fixture"]]]]),
            qwenRecord("a2", "assistant", 4_195, ["isSidechain": true, "message": ["role": "model", "parts": [["text": "fixture"]]],
                "usageMetadata": ["promptTokenCount": 50, "candidatesTokenCount": 12, "totalTokenCount": 62]])])
        let qwenSub = tracker.sample().first { $0.source == .qwen && $0.isSubagent }
        check(qwenSub?.parentSessionID == "qs-1" && qwenSub?.agentID == "explore1" && qwenSub?.agentRole == "Explore"
              && qwenSub?.lastOutputTokens == 12 && qwenSub?.activityState == .complete
              && tracker.isLog(agentLog.path) && tracker.isLog(qwenLog.path)
              && !tracker.isLog(qwen.appendingPathComponent("subagents/qs-1/agent-explore1.meta.json").path),
              "Qwen: subagent identity, sidecar role, output or log matching")
        // Their own telemetry (`api_response`, decoded by the collector) joins the parsed main session by session ID; the
        // subagent logs, which carry the parent's session ID, and an orphan row get nothing.
        func responseBatch(_ service: String, _ event: String, session: String, model: String, output: Int, thoughts: Int, duration: Int) -> Data {
            func attribute(_ key: String, _ value: Any) -> [String: Any] {
                ["key": key, "value": value is String ? ["stringValue": value] : ["intValue": value]]
            }
            let attributes = [attribute("session.id", session), attribute("event.name", event), attribute("model", model),
                              attribute("duration_ms", duration), attribute("input_token_count", 1_000), attribute("output_token_count", output),
                              attribute("thoughts_token_count", thoughts), attribute("total_token_count", 1_000 + output + thoughts)]
            return (try? JSONSerialization.data(withJSONObject: ["resourceLogs": [["resource": ["attributes": [attribute("service.name", service)]],
                "scopeLogs": [["logRecords": [["timeUnixNano": "1791000000000000000", "attributes": attributes]]]]]]])) ?? Data()
        }
        let collector = LocalTelemetryCollector()
        _ = collector.ingest(responseBatch("gemini-cli", "gemini_cli.api_response", session: "gem-1", model: "gemini-fixture",
                                           output: 120, thoughts: 30, duration: 2_000), path: "/v1/logs")
        _ = collector.ingest(responseBatch("qwen-code", "qwen-code.api_response", session: "qs-1", model: "qwen-fixture",
                                           output: 80, thoughts: 0, duration: 1_600), path: "/v1/logs")
        let parsed = tracker.sample().filter { $0.source == .gemini || $0.source == .qwen }
        let joined = TokenSpeed.apply(parsed, measurements: collector.snapshot())
        let geminiMain = joined.first { $0.source == .gemini && $0.sessionID == "gem-1" && !$0.isSubagent }
        let qwenMain = joined.first { $0.source == .qwen && $0.sessionID == "qs-1" && !$0.isSubagent }
        check(joined.count == parsed.count && geminiMain?.speedMeasurement?.tokensPerSecond == 75
              && qwenMain?.speedMeasurement?.tokensPerSecond == 50 && qwenMain?.speedMeasurement?.kind == .requestProcessing
              && joined.filter { $0.isSubagent }.allSatisfy { $0.speedMeasurement == nil }
              && joined.filter { $0.speedMeasurement != nil }.count == 2,
              "Gemini/Qwen telemetry did not attach to the parsed main session only")
    } catch {
        checks += 1
        failures.append("Gemini/Qwen fixture error: \(error.localizedDescription)")
    }
    // OpenCode: a fixture database (Providers/OpenCodeLogChecks.swift).
    runOpenCodeLogChecks(root: root, check: { check($0, $1) })
    // Cline, Roo Code, Cline CLI, omp and Pi: fixture files (Providers/ClineOmpChecks.swift).
    runClineOmpChecks(root: root, check: { check($0, $1) })
    // Hermes Agent: fixture stores and agent.log (Providers/HermesLogChecks.swift).
    runHermesLogChecks(root: root, check: { check($0, $1) })
    // OpenClaw: JSONL and SQLite fixtures (Providers/OpenClawLogChecks.swift).
    runOpenClawLogChecks(root: root, check: { check($0, $1) })
    // Fast timestamp path: bit for bit what the two ISO8601DateFormatters give, and their result for every other shape.
    let fractionalFormatter = ISO8601DateFormatter()
    fractionalFormatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    let plainFormatter = ISO8601DateFormatter()
    var stamps = ["2026-10-04T10:00:00Z", "2026-10-04T10:00:00.1Z", "2026-10-04T10:00:00.12Z", "2026-10-04T10:00:00.123Z",
                  "2026-10-04T10:00:00.1234Z", "2026-10-04T10:00:00.123456789Z", "2026-10-04T10:00:00+09:00",
                  "2026-10-04T10:00:00.5-05:30", "2026-10-04T10:00:00+0900", "2024-02-29T23:59:59.999Z", "2026-02-30T00:00:00Z",
                  "2026-04-31T12:00:00Z", "2100-02-29T00:00:00Z", "2026-10-04T24:00:00Z", "2026-10-04T23:59:60Z",
                  "2026-10-04T10:60:00Z", "2026-13-04T10:00:00Z", "2026-00-04T10:00:00Z", "2026-10-00T10:00:00Z",
                  "1969-12-31T23:59:59.999Z", "1970-01-01T00:00:00Z", "0001-01-01T00:00:00Z", "2026-10-04T10:00:00z",
                  "2026-10-04T10:00:00", "2026-10-04 10:00:00Z", " 2026-10-04T10:00:00Z", "2026-10-04T10:00:00.Z",
                  "2026-1x-04T10:00:00Z", "", "garbage"]
    for index in 0..<600 {
        let n = index &* 7_919
        stamps.append(String(format: "%04ld-%02ld-%02ldT%02ld:%02ld:%02ld", 1970 + n % 131, 1 + n % 12, 1 + n % 31, n % 24, n % 60, n / 7 % 60)
                      + ["", ".\(n % 10)", String(format: ".%02ld", n % 100), String(format: ".%03ld", n % 1_000)][index % 4] + "Z")
    }
    let mismatched = stamps.filter { stamp in
        TokenLogParser.date(stamp)?.timeIntervalSinceReferenceDate
            != (fractionalFormatter.date(from: stamp) ?? plainFormatter.date(from: stamp))?.timeIntervalSinceReferenceDate
    }
    check(mismatched.isEmpty, "Timestamp fast path differs from ISO8601DateFormatter: \(mismatched.prefix(3))")
    copilotAmpDroidChecks { check($0, $1) }
    runLimitAccountChecks(root: root, check: { check($0, $1) })
    runAccountSwitchChecks(root: root, check: { check($0, $1) })
    providerRootChecks { check($0, $1) }
    environmentTrackingChecks { check($0, $1) }
    grokChecks { check($0, $1) }
    cursorChecks { check($0, $1) }
    kimiChecks { check($0, $1) }
    gooseLogChecks { check($0, $1) }
    sessionTitleChecks { check($0, $1) }
    cacheBoundChecks(root: root) { check($0, $1) }
    snapshotFailureChecks(root: root) { check($0, $1) }
    print("Tracker checks: \(checks - failures.count) PASS / \(failures.count) FAIL / 0 SKIP")
    return failures
}

/// Memory held for ids and logs stays bounded, and what it forgets is the oldest or the unasked, never what is in use.
private func cacheBoundChecks(root: URL, check: (Bool, String) -> Void) {
    var recent = RecentKeys<Int>(limit: 4_096)
    for index in 0...4_096 { recent.set("m\(index)", index) }
    recent.set("m1", 1)
    check(recent.count == 4_096 && recent["m0"] == nil && recent["m1"] == 1 && recent["m4096"] == 4_096,
          "Dedupe history: past its cap the oldest id was not the one forgotten, or everything was")

    // Codex thread names: 3,000 names in the index, none asked for yet.
    let codexHome = root.appendingPathComponent("thread-names")
    let rollout = codexHome.appendingPathComponent("sessions/2026/10/04/rollout-x.jsonl")
    var index = Data()
    for number in 0..<3_000 { index.append(Data(#"{"id":"t\#(number)","thread_name":"Name \#(number)","updated_at":"2026-10-04T00:00:00Z"}"#.utf8) + [10]) }
    do {
        try FileManager.default.createDirectory(at: codexHome, withIntermediateDirectories: true)
        try index.write(to: codexHome.appendingPathComponent("session_index.jsonl"))
        let names = CodexThreadNames.index(forRollout: rollout)
        names.refresh()
        let held = names.heldNames
        let newest = names.name(for: "t2999"), oldest = names.name(for: "T0")
        names.sweep()
        names.sweep()
        check(held <= CodexThreadNames.unaskedLimit && newest == "Name 2999" && oldest == "Name 0"
              && names.heldNames <= CodexThreadNames.unaskedLimit,
              "Codex thread names: names no reader asked for were not bounded, or an older thread's name was not found again")
    } catch {
        check(false, "Codex thread names fixture error: \(error.localizedDescription)")
    }

    // The omp pin scans of earlier checks' logs: kept while asked for, dropped after a sweep window without a reader.
    let held = OmpPinStore.shared.count
    OmpPinStore.shared.sweep()
    OmpPinStore.shared.sweep()
    check(held > 0 && OmpPinStore.shared.count == 0, "omp credential pins: the scan state of logs no reader asks for was kept")
}

/// Synthetic credentials only; the metadata reader must work even when access/refresh values cannot be decoded as strings.
func writeLimitCredentialFixture(_ url: URL, rows: [(String, [String: Any], Bool)]) throws -> Bool {
    try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
    var database: OpaquePointer?
    guard sqlite3_open(url.path, &database) == SQLITE_OK else { sqlite3_close(database); return false }
    defer { sqlite3_close(database) }
    guard sqlite3_exec(database, "CREATE TABLE auth_credentials(id INTEGER PRIMARY KEY, provider TEXT, credential_type TEXT, data TEXT, disabled_cause TEXT)", nil, nil, nil) == SQLITE_OK else { return false }
    var statement: OpaquePointer?
    guard sqlite3_prepare_v2(database, "INSERT INTO auth_credentials (provider, credential_type, data, disabled_cause) VALUES (?, 'oauth', ?, ?)", -1, &statement, nil) == SQLITE_OK else { return false }
    defer { sqlite3_finalize(statement) }
    let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
    for (provider, metadata, disabled) in rows {
        sqlite3_reset(statement)
        sqlite3_clear_bindings(statement)
        sqlite3_bind_text(statement, 1, provider, -1, transient)
        let data = String(decoding: try JSONSerialization.data(withJSONObject: metadata), as: UTF8.self)
        sqlite3_bind_text(statement, 2, data, -1, transient)
        if disabled { sqlite3_bind_text(statement, 3, "fixture disabled", -1, transient) }
        if sqlite3_step(statement) != SQLITE_DONE { return false }
    }
    return true
}

private func runLimitAccountChecks(root: URL, check: (Bool, String) -> Void) {
    let member = LimitAccount(id: " WORKSPACE ", email: " Member@Example.com ", organizationName: "Org")
    let same = LimitAccount(id: "workspace", email: "member@example.com", organizationName: "Renamed")
    let other = LimitAccount(id: "workspace", email: "other@example.com")
    let unidentified = LimitAccount(id: "workspace")
    check(member == same && member.key == "workspace|member@example.com" && member.storageKey == same.storageKey,
          "Limit accounts: normalized identity or organization-independent equality/hash changed")
    check(Set([member, same, other, unidentified]).count == 3
          && Set([LimitSlot(provider: .codex, account: member), LimitSlot(provider: .codex, account: other),
                  LimitSlot(provider: .codex, account: unidentified)]).count == 3,
          "Limit accounts: workspace members or an unknown-email identity were merged")
    check(LimitAccount.sha256("abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
          && member.storageKey.count == 16 && unidentified.label.hasSuffix("…pace"),
          "Limit accounts: storage hashing or anonymous account label changed")
    do {
        let home = root.appendingPathComponent("limit-accounts")
        let config = home.appendingPathComponent("claude-config")
        let codexHome = home.appendingPathComponent("codex-config")
        let legacy = home.appendingPathComponent(".config/claude/projects")
        let codexLogs = codexHome.appendingPathComponent("sessions/2026/10/04")
        for directory in [config.appendingPathComponent("projects"), codexLogs, legacy] {
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        }
        func json(_ value: Any, to url: URL) throws { try JSONSerialization.data(withJSONObject: value).write(to: url) }
        try json(["oauthAccount": ["accountUuid": " DEFAULT ", "emailAddress": "Default@Example.com", "organizationUuid": "default-org"]],
                 to: home.appendingPathComponent(".claude.json"))
        try json(["oauthAccount": ["accountUuid": " CONFIG ", "emailAddress": "Config@Example.com", "organizationName": "Config org",
                                  "organizationUuid": "config-org"], "unrelated": ["access": "PRIVATE_CLAUDE_TOKEN"]],
                 to: config.appendingPathComponent(".claude.json"))
        try json(["tokens": ["account_id": " SINGLE ", "id_token": ["invalid": true], "access_token": ["invalid": true],
                             "refresh_token": ["invalid": true]]], to: codexHome.appendingPathComponent("auth.json"))
        let credentials = home.appendingPathComponent(".omp/agent/agent.db")
        let metadata: [String: Any] = ["accountId": " SINGLE ", "email": "Single@Example.com", "orgId": " RAW_ORG ",
                                       "projectId": "RawProject", "orgName": "Workspace", "access": ["invalid": true], "refresh": ["invalid": true]]
        let workspace: [String: Any] = ["accountId": "workspace", "email": "member@example.com", "access": ["invalid": true]]
        check(try writeLimitCredentialFixture(credentials, rows: [("openai-codex", metadata, true),
                                                                 ("openai-codex", workspace, false),
                                                                 ("openai-codex", ["accountId": "workspace", "email": "other@example.com"], false),
                                                                 ("anthropic", ["accountId": "UPDATED", "email": "new@example.com"], false)]),
              "Limit accounts fixture: metadata credentials database could not be created")
        let environment = ["CLAUDE_CONFIG_DIR": config.path, "CODEX_HOME": codexHome.path]
        let reader = LimitAccountReader(home: home, environment: environment)
        reader.refresh()
        check(reader.defaultAccount(.claude)?.id == "config" && reader.defaultClaudeOrganizationID == "config-org"
              && reader.defaultAccount(.codex)?.email == "single@example.com",
              "Limit accounts: environment defaults or unique credential email resolution failed")
        let legacyReader = LimitAccountReader(home: home, environment: ["CLAUDE_CONFIG_DIR": legacy.deletingLastPathComponent().path])
        legacyReader.refresh()
        check(legacyReader.defaultAccount(.claude)?.id == "default" && legacyReader.defaultClaudeOrganizationID == "default-org",
              "Limit accounts: default legacy Claude account and organization did not use the same config fallback")
        check(reader.resolve(provider: .codex, id: " WORKSPACE ", email: nil) == unidentified
              && reader.resolve(provider: .codex, id: "workspace", email: "MEMBER@EXAMPLE.COM") == member
              && reader.resolve(provider: .codex, id: nil, email: "member@example.com") == nil,
              "Limit accounts: missing email selected an ambiguous workspace member or missing id was invented")
        let pin = LimitAccount.credentialPinHash(provider: "openai-codex", accountID: " SINGLE ", email: "Single@Example.com",
                                                 organizationID: " RAW_ORG ", projectID: "RawProject")
        let session = home.appendingPathComponent(".omp/agent/sessions/project/main.jsonl").path
        check(reader.pinnedAccount(provider: .codex, hash: pin, path: session)?.email == "single@example.com"
              && pin != LimitAccount.credentialPinHash(provider: "openai-codex", accountID: "single", email: "single@example.com",
                                                       organizationID: "raw_org", projectID: "rawproject"),
              "Limit accounts: disabled credential metadata was filtered or pin strings were normalized")
        let linked = home.appendingPathComponent("linked-claude")
        try FileManager.default.createSymbolicLink(at: linked, withDestinationURL: config)
        // Foundation resolves symlinks only for existing paths; a discovered log always exists in production.
        let linkedLog = config.appendingPathComponent("projects/a/log.jsonl")
        try FileManager.default.createDirectory(at: linkedLog.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data().write(to: linkedLog)
        check(reader.account(source: .claude, path: linked.appendingPathComponent("projects/a/log.jsonl").path)?.id == "config"
              && reader.account(source: .claude, path: legacy.appendingPathComponent("a/log.jsonl").path)?.id == "default"
              && reader.account(source: .claude, path: home.appendingPathComponent(".openclaude/projects/a/log.jsonl").path) == nil
              && reader.account(source: .codex, path: home.appendingPathComponent(".trae/cli/sessions/a.jsonl").path) == nil,
              "Limit accounts: real-path roots, legacy Claude fallback or clone isolation failed")
        let log = codexLogs.appendingPathComponent("account.jsonl")
        var body = Data()
        let records: [[String: Any]] = [
            ["type": "session_meta", "payload": ["id": "account-session"]],
            ["type": "turn_context", "payload": ["model": "gpt-fixture"]],
            ["type": "event_msg", "timestamp": "2026-10-04T05:00:00Z", "payload": ["type": "task_started", "turn_id": "account-turn"]],
            ["type": "event_msg", "timestamp": "2026-10-04T05:00:01Z", "payload": ["type": "token_count",
                "rate_limits": ["limit_id": "codex", "primary": ["used_percent": 20, "window_minutes": 300]]]]
        ]
        for record in records { body.append(try JSONSerialization.data(withJSONObject: record)); body.append(10) }
        try body.write(to: log)
        let now = ISO8601DateFormatter().date(from: "2026-10-04T05:00:02Z")!
        let rows = TokenTracker(homeDirectory: home, environment: environment, now: { now }).sample()
        check(rows.first?.limitAccount == reader.defaultAccount(.codex) && rows.first?.rateLimit?.account == rows.first?.limitAccount
              && rows.first?.rateLimit != nil,
              "Limit accounts: Codex log limits did not inherit the reading account")
        var reading = TokenReading(source: .omp, model: "claude-fixture")
        reading.limitAccount = member
        reading.credentialPins = [.codex: pin]
        reading.rateLimit = TokenRateLimit(usedPercent: 20, windowMinutes: 300, resetsAt: nil, recordedAt: now, account: member)
        let encoded = try JSONEncoder().encode(reading)
        let decoded = try JSONDecoder().decode(TokenReading.self, from: encoded)
        let text = String(decoding: encoded, as: UTF8.self)
        check(!text.contains("example.com") && !text.contains("workspace") && !text.contains(pin) && !text.contains("limitAccount")
              && !text.contains("credentialPins") && decoded.limitAccount == nil && decoded.rateLimit?.account == nil
              && decoded.credentialPins.isEmpty && decoded.limitProvider == .claude,
              "Limit accounts privacy: encoded readings or rate limits retained account identity or credential pins")
        try json(["oauthAccount": ["accountUuid": "UPDATED"]],
                 to: config.appendingPathComponent(".claude.json"))
        reader.refresh()
        check(reader.defaultAccount(.claude)?.id == "updated" && reader.defaultAccount(.claude)?.email == "new@example.com"
              && reader.account(source: .claude, path: config.appendingPathComponent("projects/a/log.jsonl").path)?.email == "new@example.com"
              && reader.knownAccounts(.claude).filter { $0.id == "updated" }.count == 1 && reader.defaultClaudeOrganizationID == nil,
              "Limit accounts: changed config metadata did not invalidate its cache")
        try Data(repeating: 32, count: LimitAccountReader.maximumConfigBytes + 1).write(to: config.appendingPathComponent(".claude.json"))
        reader.refresh()
        check(reader.defaultAccount(.claude) == nil, "Limit accounts: oversized config retained stale identity")
        try json(["tokens": ["id_token": "PRIVATE_ID_TOKEN"], "account_id": "not-a-token-account"], to: codexHome.appendingPathComponent("auth.json"))
        reader.refresh()
        check(reader.defaultAccount(.codex) == nil, "Limit accounts privacy: Codex identity was taken from a token or non-metadata field")
    } catch {
        check(false, "Limit accounts fixture error: \(error.localizedDescription)")
    }
}

private func runAccountSwitchChecks(root: URL, check: (Bool, String) -> Void) {
    do {
        let home = root.appendingPathComponent("account-switches")
        let codexHome = home.appendingPathComponent("codex-home")
        let claudeConfig = home.appendingPathComponent("claude-config")
        let codexLogs = codexHome.appendingPathComponent("sessions/2026/10/04")
        let claudeLogs = claudeConfig.appendingPathComponent("projects/project")
        for folder in [codexLogs, claudeLogs] {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        }
        func config(_ account: String) throws {
            try JSONSerialization.data(withJSONObject: ["tokens": ["account_id": account]])
                .write(to: codexHome.appendingPathComponent("auth.json"))
            try JSONSerialization.data(withJSONObject: ["oauthAccount": ["accountUuid": account, "emailAddress": account + "@example.test"]])
                .write(to: claudeConfig.appendingPathComponent(".claude.json"))
        }
        let start = Date(timeIntervalSince1970: 1_791_100_000)
        var now = start
        func stamp(_ date: Date) -> String { ISO8601DateFormatter().string(from: date) }
        func write(_ records: [[String: Any]], to url: URL) throws {
            var body = Data()
            for record in records {
                body.append(try JSONSerialization.data(withJSONObject: record))
                body.append(10)
            }
            try body.write(to: url)
        }
        func codexRecords(_ session: String, at: Date, used: Double, reset: Date) -> [[String: Any]] {
            [
                ["type": "session_meta", "payload": ["id": session]],
                ["type": "turn_context", "payload": ["model": "gpt-switch"]],
                ["type": "event_msg", "timestamp": stamp(at.addingTimeInterval(-1)),
                 "payload": ["type": "task_started", "turn_id": session]],
                ["type": "event_msg", "timestamp": stamp(at), "payload": [
                    "type": "token_count",
                    "info": ["total_token_usage": ["output_tokens": 1], "last_token_usage": ["output_tokens": 1]],
                    "rate_limits": ["limit_id": "codex", "primary": ["used_percent": used, "window_minutes": 300,
                                                                   "resets_at": reset.timeIntervalSince1970]]]]
            ]
        }
        func claudeRecords(_ session: String, at: Date) -> [[String: Any]] {
            [["type": "assistant", "sessionId": session, "timestamp": stamp(at), "uuid": session,
              "message": ["id": session, "role": "assistant", "model": "claude-switch", "usage": ["output_tokens": 1]]]]
        }
        try config("account-a")
        let oldCodex = codexLogs.appendingPathComponent("pinned-a.jsonl")
        let oldClaude = claudeLogs.appendingPathComponent("pinned-a.jsonl")
        try write(codexRecords("codex-a", at: start.addingTimeInterval(-10), used: 93, reset: start.addingTimeInterval(10_000)), to: oldCodex)
        try write(claudeRecords("claude-a", at: start.addingTimeInterval(-10)), to: oldClaude)
        let tracker = TokenTracker(homeDirectory: home, environment: ["CODEX_HOME": codexHome.path, "CLAUDE_CONFIG_DIR": claudeConfig.path],
                                   now: { now }, discoveryInterval: 0)
        let initial = tracker.sample()
        check(initial.first { $0.sessionID == "codex-a" }?.limitAccount?.id == "account-a"
              && initial.first { $0.sessionID == "claude-a" }?.limitAccount?.id == "account-a"
              && tracker.accountReader.observedAccount(source: .codex, path: oldCodex.path)?.switchedAt == nil
              && tracker.accountReader.observedAccount(source: .claude, path: oldClaude.path)?.switchedAt == nil,
              "Account switches: initial Claude and Codex root observations or session attribution failed")
        now = start.addingTimeInterval(60)
        try config("account-b")
        let switchedAt = now.addingTimeInterval(-4)
        for url in [codexHome.appendingPathComponent("auth.json"), claudeConfig.appendingPathComponent(".claude.json")] {
            try FileManager.default.setAttributes([.modificationDate: switchedAt], ofItemAtPath: url.path)
        }
        try write(codexRecords("codex-between", at: now.addingTimeInterval(-2), used: 8, reset: start.addingTimeInterval(2_000)),
                  to: codexLogs.appendingPathComponent("between.jsonl"))
        try write(claudeRecords("claude-between", at: now.addingTimeInterval(-2)), to: claudeLogs.appendingPathComponent("between.jsonl"))
        let switched = tracker.sample()
        check(switched.first { $0.sessionID == "codex-a" }?.limitAccount?.id == "account-a"
              && switched.first { $0.sessionID == "codex-a" }?.rateLimit?.account?.id == "account-a"
              && switched.first { $0.sessionID == "claude-a" }?.limitAccount?.id == "account-a"
              && tracker.accountReader.observedAccount(source: .codex, path: oldCodex.path)?.switchedAt == switchedAt
              && tracker.accountReader.observedAccount(source: .claude, path: oldClaude.path)?.switchedAt == switchedAt,
              "Account switches: pinned Claude and Codex sessions or limits changed account after a root login switch")
        check(switched.first { $0.sessionID == "codex-between" }?.limitAccount?.id == "account-b"
              && switched.first { $0.sessionID == "codex-between" }?.rateLimit?.account?.id == "account-b"
              && switched.first { $0.sessionID == "claude-between" }?.limitAccount?.id == "account-b",
              "Account switches: a session written after the config mtime but before the next sample missed the new account")
        try write(codexRecords("codex-unknown", at: start, used: 99, reset: start.addingTimeInterval(20_000)),
                  to: codexLogs.appendingPathComponent("historical.jsonl"))
        try write(claudeRecords("claude-unknown", at: start), to: claudeLogs.appendingPathComponent("historical.jsonl"))
        now = now.addingTimeInterval(2)
        try write(codexRecords("codex-b", at: now, used: 7, reset: start.addingTimeInterval(2_000)),
                  to: codexLogs.appendingPathComponent("fresh-b.jsonl"))
        try write(claudeRecords("claude-b", at: now), to: claudeLogs.appendingPathComponent("fresh-b.jsonl"))
        var hybrid = codexRecords("codex-hybrid", at: start, used: 98, reset: start.addingTimeInterval(30_000))
        hybrid.append(["type": "event_msg", "timestamp": stamp(now), "payload": ["type": "task_started", "turn_id": "new-turn"]])
        try write(hybrid, to: codexLogs.appendingPathComponent("hybrid.jsonl"))
        let current = tracker.sample()
        check(current.first { $0.sessionID == "codex-unknown" }?.limitAccount == nil
              && current.first { $0.sessionID == "codex-unknown" }?.rateLimit?.account == nil
              && current.first { $0.sessionID == "claude-unknown" }?.limitAccount == nil
              && current.contains { $0.sessionID == "codex-unknown" } && current.contains { $0.sessionID == "claude-unknown" },
              "Account switches: unpinned pre-switch Claude or Codex logs were attributed to the new login")
        check(current.first { $0.sessionID == "codex-b" }?.limitAccount?.id == "account-b"
              && current.first { $0.sessionID == "codex-b" }?.rateLimit?.account?.id == "account-b"
              && current.first { $0.sessionID == "claude-b" }?.limitAccount?.id == "account-b"
              && current.first { $0.sessionID == "codex-hybrid" }?.limitAccount?.id == "account-b"
              && current.first { $0.sessionID == "codex-hybrid" }?.rateLimit?.account == nil,
              "Account switches: post-switch sessions or their cached pre-switch Codex limits were misattributed")
        let repeated = tracker.sample()
        check(repeated.first { $0.sessionID == "codex-hybrid" }?.rateLimit?.account == nil
              && repeated.first { $0.sessionID == "codex-a" }?.rateLimit?.account?.id == "account-a"
              && tracker.accountReader.observedAccount(source: .codex, path: oldCodex.path)?.switchedAt == switchedAt,
              "Account switches: resampling promoted an unattributed cached limit or reset the observed switch time")
        let accountB = LimitAccount(id: "account-b")
        let liveB = TokenRateLimit(usedPercent: 7, windowMinutes: 300, resetsAt: start.addingTimeInterval(2_000),
                                   recordedAt: now, live: true, account: accountB)
        let rows = SessionPresentation.usageLimits(tokens: repeated, codexReads: [liveB], claudeLimits: [:],
                                                  defaults: [.codex: accountB], known: [:], now: now)
        check(rows.first { $0.account == accountB }?.usedPercent == 7
              && rows.filter { $0.source == .codex }.allSatisfy { $0.account != nil },
              "Account switches: account B displayed account A or unattributed Codex numbers with a later reset")
        if var unknown = repeated.first(where: { $0.sessionID == "codex-unknown" }) {
            unknown.active = false
            unknown.activityState = .complete
            let defaultRows = SessionPresentation.usageLimits(tokens: [unknown], codexReads: [liveB], claudeLimits: [:],
                                                             defaults: [.codex: accountB], known: [:], now: now)
            let legacyRows = SessionPresentation.usageLimits(tokens: [unknown], codexReads: [], claudeLimits: [:],
                                                            defaults: [:], known: [:], now: now)
            check(defaultRows.first?.account == accountB && defaultRows.first?.usedPercent == 7
                  && legacyRows.first?.account == nil && legacyRows.first?.usedPercent == 99,
                  "Account switches: unattributed Codex limits appeared before the final legacy fallback")
        } else { check(false, "Account switches: historical Codex fixture was not discovered") }
        // An evicted log's pin goes with it: back after the switch, its pre-switch records are no longer the old login's.
        try FileManager.default.removeItem(at: oldCodex)
        try FileManager.default.removeItem(at: oldClaude)
        let evicted = tracker.sample()
        try write(codexRecords("codex-a", at: start.addingTimeInterval(-10), used: 93, reset: start.addingTimeInterval(10_000)), to: oldCodex)
        try write(claudeRecords("claude-a", at: start.addingTimeInterval(-10)), to: oldClaude)
        let returned = tracker.sample()
        check(!evicted.contains { $0.sessionID == "codex-a" || $0.sessionID == "claude-a" }
              && returned.first { $0.sessionID == "codex-a" }.map { $0.limitAccount == nil } == true
              && returned.first { $0.sessionID == "claude-a" }.map { $0.limitAccount == nil } == true,
              "Account switches: an evicted log kept its account pin, or came back attributed to the new login")
    } catch {
        check(false, "Account switches fixture error: \(error.localizedDescription)")
    }
}

/// Same-stamp repairs are deliberately invisible: they prove a content failure is not parsed a second time.
private func snapshotFailureChecks(root: URL, check: (Bool, String) -> Void) {
    let failure = "a permanently broken snapshot file is not re-parsed every sample, but a file caught mid-write is read again once it changes"
    do {
        let folder = root.appendingPathComponent("snapshot-failures")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let now = Date(timeIntervalSince1970: 1_791_100_000)
        func rewrite(_ data: Data, to url: URL, modified: Date) throws {
            if !FileManager.default.fileExists(atPath: url.path) { try Data().write(to: url) }
            let file = try FileHandle(forWritingTo: url)
            defer { try? file.close() }
            try file.truncate(atOffset: 0)
            try file.write(contentsOf: data)
            try FileManager.default.setAttributes([.modificationDate: modified], ofItemAtPath: url.path)
        }
        let valid = try JSONSerialization.data(withJSONObject: [
            "id": "T-repaired", "title": "Recovered snapshot",
            "messages": [["role": "user", "content": [["type": "text"]], "meta": ["sentAt": now.timeIntervalSince1970 * 1_000]]]
        ])
        var broken = valid
        broken[broken.count - 1] = 32
        let url = folder.appendingPathComponent("T-broken.json")
        try rewrite(broken, to: url, modified: now)
        let reader = AmpLogReader(url: url)
        for _ in 0..<3 { reader.read(tailLimit: 1_024, now: now) }
        let initiallyEmpty = reader.readings(id: "amp:broken", now: now).isEmpty
        try rewrite(valid, to: url, modified: now)
        reader.read(tailLimit: 1_024, now: now)
        let sameStampEmpty = reader.readings(id: "amp:broken", now: now).isEmpty
        try FileManager.default.setAttributes([.modificationDate: now.addingTimeInterval(1)], ofItemAtPath: url.path)
        reader.read(tailLimit: 1_024, now: now)
        let recovered = reader.readings(id: "amp:broken", now: now).first?.title == "Recovered snapshot"

        // chmod does not change this reader's stamp. An unreadable file must recover after access is restored.
        let blocked = folder.appendingPathComponent("T-blocked.json")
        try rewrite(valid, to: blocked, modified: now)
        let blockedReader = AmpLogReader(url: blocked)
        try FileManager.default.setAttributes([.posixPermissions: 0], ofItemAtPath: blocked.path)
        defer { try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: blocked.path) }
        let unreadable = (try? Data(contentsOf: blocked)) == nil
        blockedReader.read(tailLimit: 1_024, now: now)
        let refusedEmpty = blockedReader.readings(id: "amp:blocked", now: now).isEmpty
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: blocked.path)
        blockedReader.read(tailLimit: 1_024, now: now)
        check(initiallyEmpty && sameStampEmpty && recovered && unreadable && refusedEmpty
              && blockedReader.readings(id: "amp:blocked", now: now).first?.title == "Recovered snapshot", failure)

        // An unchanged broken or oversized CLI manifest must not reparse the unchanged messages.
        for oversized in [false, true] {
            let session = folder.appendingPathComponent(oversized ? "oversized" : "broken")
            try FileManager.default.createDirectory(at: session, withIntermediateDirectories: true)
            let messages = session.appendingPathComponent("\(session.lastPathComponent).messages.json")
            let manifest = session.appendingPathComponent("\(session.lastPathComponent).json")
            func message(_ model: String) throws -> Data {
                try JSONSerialization.data(withJSONObject: [["role": "user", "ts": now.timeIntervalSince1970 * 1_000,
                                                            "content": "fixture", "modelInfo": ["id": model]]])
            }
            try rewrite(message("first-model"), to: messages, modified: now)
            try rewrite(oversized ? Data(repeating: 32, count: 1_048_577) : Data("{".utf8), to: manifest, modified: now)
            let cli = TokenLogFormat.cline.open(messages)
            cli.read(tailLimit: 1_024, now: now)
            try rewrite(message("other-model"), to: messages, modified: now)
            for _ in 0..<3 { cli.read(tailLimit: 1_024, now: now) }
            let unchanged = cli.readings(id: "cline:fixture", now: now).first?.model == "first-model"
            try rewrite(Data("{\"status\":\"running\"}".utf8), to: manifest, modified: now.addingTimeInterval(1))
            cli.read(tailLimit: 1_024, now: now)
            check(unchanged && cli.readings(id: "cline:fixture", now: now).first?.model == "other-model",
                  "Cline CLI: a broken or oversized manifest reparses unchanged messages, or a changed manifest is not retried")
        }
        let dump = folder.appendingPathComponent("sample-dump.json")
        SampleBench.dump((tokens: [], sessions: .empty, limits: []), to: dump.path)
        let initialPermissions = (try FileManager.default.attributesOfItem(atPath: dump.path))[.posixPermissions] as? NSNumber
        try FileManager.default.setAttributes([.posixPermissions: 0o644], ofItemAtPath: dump.path)
        SampleBench.dump((tokens: [], sessions: .empty, limits: []), to: dump.path)
        let replacedPermissions = (try FileManager.default.attributesOfItem(atPath: dump.path))[.posixPermissions] as? NSNumber
        check(initialPermissions?.intValue == 0o600 && replacedPermissions?.intValue == 0o600,
              "benchmark dumps restrict private session metadata to owner-only access for new and existing files")
    } catch { check(false, "\(failure): \(error.localizedDescription)") }
}
