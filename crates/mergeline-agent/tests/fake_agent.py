#!/usr/bin/env python3
"""A pretend ACP agent for tests: newline-delimited JSON-RPC over stdio.

Answers initialize and session/new with the smallest honest response, and
session/prompt by streaming three chunks as session/update notifications
before the final response. Anything in the prompt after "ECHO:" comes back
inside the answer, so tests can prove the prompt reached the agent.
"""
import json
import sys


def send(message):
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()


def main():
    session_counter = 0
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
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
            session_id = message["params"]["sessionId"]
            blocks = message["params"]["prompt"]
            text = "".join(b.get("text", "") for b in blocks if isinstance(b, dict))
            echo = ""
            marker = "ECHO:"
            if marker in text:
                echo = text.split(marker, 1)[1].split("\n", 1)[0].strip()
            chunks = ["Fake answer", " part two", " part three" + (" " + echo if echo else "")]
            for chunk in chunks:
                send({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "agent_message_chunk",
                            "content": {"type": "text", "text": chunk},
                        },
                    },
                })
            send({
                "jsonrpc": "2.0",
                "id": message["id"],
                "result": {"stopReason": "end_turn"},
            })
        elif "id" in message:
            send({
                "jsonrpc": "2.0",
                "id": message["id"],
                "error": {"code": -32601, "message": "unknown method"},
            })


if __name__ == "__main__":
    main()
