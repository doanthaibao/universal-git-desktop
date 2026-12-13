#!/usr/bin/env python3
"""A pretend ACP agent for tests: newline-delimited JSON-RPC over stdio.

Answers initialize and session/new with the smallest honest response, and
session/prompt by streaming chunks as session/update notifications before
the final response. Anything in the prompt after "ECHO:" comes back inside
the answer. A prompt holding "PERMISSION_TEST" first reports a tool call,
then asks permission and waits for the answer before finishing, so tests
can drive the whole mediation loop. Each later prompt numbers its answer,
so multi-turn order is observable.
"""
import json
import os
import sys


def send(message):
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()


def read_message():
    line = sys.stdin.readline()
    if not line:
        return None
    try:
        return json.loads(line.strip())
    except json.JSONDecodeError:
        return {}


def chunk(session_id, text):
    send({
        "jsonrpc": "2.0",
        "method": "session/update",
        "params": {
            "sessionId": session_id,
            "update": {
                "sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": text},
            },
        },
    })


def main():
    session_counter = 0
    turn = 0
    while True:
        message = read_message()
        if message is None:
            return
        method = message.get("method")
        if method == "initialize":
            send({
                "jsonrpc": "2.0",
                "id": message["id"],
                "result": {
                    "protocolVersion": 1,
                    "agentCapabilities": {"loadSession": False},
                    "agentInfo": {"name": "fake-agent", "version": "1.0"},
                },
            })
        elif method == "session/new":
            session_counter += 1
            send({
                "jsonrpc": "2.0",
                "id": message["id"],
                "result": {"sessionId": "fake-%d" % session_counter},
            })
        elif method == "session/prompt":
            turn += 1
            session_id = message["params"]["sessionId"]
            request_id = message["id"]
            blocks = message["params"]["prompt"]
            text = "".join(b.get("text", "") for b in blocks if isinstance(b, dict))
            echo = ""
            marker = "ECHO:"
            if marker in text:
                echo = text.split(marker, 1)[1].split("\n", 1)[0].strip()

            if "PERMISSION_TEST" in text:
                send({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "tool_call",
                            "toolCallId": "tc-1",
                            "title": "Run a make-believe command",
                            "kind": "execute",
                            "status": "pending",
                        },
                    },
                })
                send({
                    "jsonrpc": "2.0",
                    "id": "perm-1",
                    "method": "session/request_permission",
                    "params": {
                        "sessionId": session_id,
                        "toolCall": {
                            "toolCallId": "tc-1",
                            "title": "Run a make-believe command",
                            "status": "pending",
                        },
                        "options": [
                            {"optionId": "allow-once", "name": "Allow once", "kind": "allow_once"},
                            {"optionId": "deny", "name": "Refuse", "kind": "reject_once"},
                        ],
                    },
                })
                # Wait for the answer, whatever else arrives meanwhile.
                outcome = "cancelled"
                while True:
                    answer = read_message()
                    if answer is None:
                        return
                    if answer.get("id") == "perm-1" and "result" in answer:
                        inner = answer["result"].get("outcome", {})
                        outcome = str(inner.get("outcome", inner) if isinstance(inner, dict) else inner)
                        break
                send({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": "tc-1",
                            "status": "completed",
                        },
                    },
                })
                chunk(session_id, "permission was " + str(outcome))
            else:
                staged = os.environ.get("FAKE_ANSWER")
                if staged:
                    piece = staged
                    while piece:
                        chunk(session_id, piece[:200])
                        piece = piece[200:]
                else:
                    for piece in ["Fake answer", " part two", " part three"]:
                        chunk(session_id, piece)
                    if echo:
                        chunk(session_id, " " + echo)
                    chunk(session_id, " turn%d" % turn)
            send({
                "jsonrpc": "2.0",
                "id": request_id,
                "result": {"stopReason": "end_turn"},
            })
        elif "id" in message and isinstance(message.get("id"), int):
            send({
                "jsonrpc": "2.0",
                "id": message["id"],
                "error": {"code": -32601, "message": "unknown method"},
            })


if __name__ == "__main__":
    main()
