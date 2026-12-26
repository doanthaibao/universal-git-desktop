#!/usr/bin/env python3
"""A stand-in for GitHub, GitLab and Bitbucket, for scripts/e2e.sh.

Serves one pull request (acme/app#7), one merge request (group/app!2) and
one Bitbucket pull request (team/mobile#3) in full, plus one more of each
for the inbox, and remembers approvals and comments so the app sees its own
changes. GitHub lives under /gh, GitLab under /gl, Bitbucket under /bb.
Usage: mock_forge.py PORT
"""
import json
import os
import sys

# The port this server was started on, so a body can point an image back
# at it.
PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 0
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, unquote, urlparse

SHA = "a" * 40
NOW = "2026-12-01T10:00:00Z"

GH_DIFF = """diff --git a/src/a.rs b/src/a.rs
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,3 +1,4 @@
 fn main() {
+    let found = search("needle");
     run();
 }
"""

GH_COMPARE = """diff --git a/src/a.rs b/src/a.rs
--- a/src/a.rs
+++ b/src/a.rs
@@ -2,2 +2,2 @@
-    let found = search("x");
+    let found = search("needle");
     run();
"""
FIRST = "1" * 40
OLD_HEAD = "d" * 40

# A real local repository the clone steps can clone, as a file:// address.
CLONE_SOURCE = os.environ.get("MOCK_CLONE_SOURCE", "https://example.test/no-source.git")

state = {
    "gh_reviews": [],
    # Each merge the app asked for, as the forge was told it.
    "merges": [],
    "gh_merged": False,
    "gl_merged": False,
    "bb_merged": False,
    # Each request the app asked a forge to close, and whether mine was.
    "closes": [],
    "gl_closed": False,
    "sync_created": False,
    "sync_content": None,   # decoded text of the settings file
    "sync_sha": "sha-0",
    "sync_pushes": 0,
    "gh_issue_comments": [
        {"id": 1, "user": {"login": "ada"}, "body": "Ready for review.", "created_at": NOW}
    ],
    "gh_review_comments": [
        {"id": 100, "user": {"login": "bob"}, "body": "Rename this?", "created_at": NOW,
         "path": "src/a.rs", "line": 2, "original_line": 2, "side": "RIGHT", "in_reply_to_id": None}
    ],
    "gh_resolved": False,
    "gl_approved": True,
    "gl_discussions": [
        {"id": "d1", "individual_note": True, "notes": [
            {"author": {"username": "bob"}, "body": "Please look.", "created_at": NOW, "system": False}]}
    ],
    "bb_approved": False,
    "bb_changes": False,
    "bb_comments": [
        {"id": 60, "content": {"raw": "Please check the palette."}, "user": None,
         "created_on": NOW, "inline": {"path": "src/style.rs", "to": 2}},
        {"id": 61, "content": {"raw": "Looks close."}, "user": None, "created_on": NOW},
    ],
    "next_id": 200,
}


BB_HEAD = "bbbbbbbbbbbb"


def bb_user(nick):
    return {"nickname": nick, "display_name": nick.title(), "uuid": "{u-%s}" % nick}


state["bb_comments"][0]["user"] = bb_user("bob")
state["bb_comments"][1]["user"] = bb_user("ada")


def bb_pr():
    return {"id": 3, "title": "Dark mode", "description": "Adds a **dark** mode.",
            "state": "OPEN", "draft": False, "author": bb_user("ada"),
            "participants": [{"user": bb_user("me"), "role": "REVIEWER",
                              "approved": state["bb_approved"],
                              "state": "changes_requested" if state["bb_changes"] else None}],
            "source": {"branch": {"name": "dark-mode"}, "commit": {"hash": BB_HEAD},
                       "repository": {"full_name": "team/mobile"}},
            "destination": {"branch": {"name": "main", "merge_strategies": ["merge_commit", "squash"],
                                       "default_merge_strategy": "squash"},
                            "commit": {"hash": "cccccccccccc"},
                            "repository": {"full_name": "team/mobile"}},
            "links": {"html": {"href": "https://example.test/team/mobile/pull-requests/3"}},
            "updated_on": NOW}


BB_DIFF = """diff --git a/src/style.rs b/src/style.rs
--- a/src/style.rs
+++ b/src/style.rs
@@ -1,3 +1,4 @@
 fn theme() {
+    let dark = true;
     paint();
 }
"""

BB_COMPARE = """diff --git a/src/style.rs b/src/style.rs
--- a/src/style.rs
+++ b/src/style.rs
@@ -2,2 +2,2 @@
-    let dark = false;
+    let dark = true;
     paint();
"""

BB_FIRST = "dddddddddddd"


def bitbucket(method, path, query, body):
    pr = "/repositories/team/mobile/pullrequests/3"
    if path == "/user":
        return bb_user("me")
    if path == "/workspaces":
        return {"values": [{"slug": "team"}]}
    if path == "/workspaces/team/pullrequests/{u-me}":
        return {"values": []}
    if path == "/repositories/team":
        return {"values": [
            {"slug": "mobile", "full_name": "team/mobile", "description": "The phone app.",
             "is_private": True, "updated_on": NOW,
             "links": {"html": {"href": "https://example.test/team/mobile"},
                       "clone": [{"name": "ssh", "href": "git@example.test:team/mobile.git"},
                                 {"name": "https", "href": CLONE_SOURCE}]}}]}
    if path == "/repositories/team/mobile/pullrequests":
        return {"values": [] if state["bb_merged"] else [bb_pr()]}
    if path == pr + "/merge" and method == "POST":
        state["bb_merged"] = True
        state["merges"].append({"forge": "bitbucket", "strategy": body.get("merge_strategy")})
        return {**bb_pr(), "state": "MERGED"}
    if path == pr:
        return bb_pr()
    if path == pr + "/commits":
        return {"values": [
            {"hash": BB_HEAD, "message": "Add dark mode", "date": NOW,
             "author": {"raw": "Ada <a@x>", "user": bb_user("ada")}},
            {"hash": BB_FIRST, "message": "Start", "date": NOW, "author": None}]}
    if path == pr + "/statuses":
        return {"values": [{"state": "SUCCESSFUL"}, {"state": "INPROGRESS"}]}
    if path == pr + "/diff":
        return BB_DIFF
    if path == f"/repositories/team/mobile/diff/{BB_FIRST}..{BB_HEAD}":
        return BB_COMPARE
    if path == pr + "/comments":
        if method == "POST":
            comment = {"id": next_id(), "content": {"raw": body["content"]["raw"]},
                       "user": bb_user("me"), "created_on": NOW}
            if "inline" in body:
                comment["inline"] = body["inline"]
            if "parent" in body:
                comment["parent"] = body["parent"]
            state["bb_comments"].append(comment)
            return {}
        return {"values": state["bb_comments"]}
    if path == pr + "/approve":
        state["bb_approved"] = method == "POST"
        return {}
    if path == pr + "/request-changes" and method == "POST":
        state["bb_changes"] = True
        return {}
    if method in ("POST", "DELETE") and path.startswith(pr + "/comments/") and path.endswith("/resolve"):
        wanted = int(path.split("/")[-2])
        comment = next(c for c in state["bb_comments"] if c["id"] == wanted)
        if method == "POST":
            comment["resolution"] = {"type": "comment_resolution"}
        else:
            comment.pop("resolution", None)
        return {}
    return None


def next_id():
    state["next_id"] += 1
    return state["next_id"]


def gh_item(number, user, title, draft=False):
    return {"number": number, "title": title, "draft": draft, "user": {"login": user},
            "repository_url": "http://mock/repos/acme/app",
            "html_url": f"https://example.test/acme/app/pull/{number}", "updated_at": NOW}


def gh_reviewed():
    return any(r["user"]["login"] == "me" for r in state["gh_reviews"])


def gl_mr(iid, author, title):
    return {"iid": iid, "title": title, "draft": False, "author": {"username": author},
            "updated_at": NOW, "web_url": f"https://example.test/group/app/-/merge_requests/{iid}",
            "references": {"full": f"group/app!{iid}"}, "description": "Fixes the log line.",
            "source_branch": "fix-log", "target_branch": "main",
            "diff_refs": {"base_sha": "b" * 40, "head_sha": SHA, "start_sha": "c" * 40},
            "head_pipeline": {"status": "success"},
            # This project wants an approval before a merge.
            "detailed_merge_status": "mergeable" if state["gl_approved"] else "not_approved",
            "squash": False, "user": {"can_merge": True}}


def github(method, path, query, body, accept):
    pull = "/repos/acme/app/pulls/7"
    if path == "/user":
        return {"login": "me"}
    if path == "/user/repos" and method == "GET":
        return [
            {"full_name": "me/app", "description": "The app.", "clone_url": CLONE_SOURCE,
             "html_url": "https://example.test/me/app", "updated_at": NOW, "private": True},
            {"full_name": "me/blog", "description": "Writing.", "clone_url": CLONE_SOURCE + ".blog",
             "html_url": "https://example.test/me/blog", "updated_at": NOW, "private": False},
        ]
    if path == "/search/issues":
        q = query.get("q", [""])[0]
        seven = [] if state["gh_merged"] else [gh_item(7, "ada", "Add search")]
        if "reviewed-by" in q:
            return {"items": seven if gh_reviewed() else []}
        if "review-requested" in q:
            asked = list(seven)
            # The end-to-end check creates this file to make a new request arrive.
            if os.path.exists(os.environ.get("MOCK_TRIGGER", "")):
                asked.append(gh_item(11, "cy", "Needs your eyes"))
            return {"items": asked}
        return {"items": seven + [gh_item(8, "me", "My draft", True)]}
    repo = "/repos/me/universal-git-desktop-settings"
    if path == repo and method == "GET":
        if state["sync_created"]:
            return {"full_name": "me/universal-git-desktop-settings", "private": True}
        return None
    if path == "/user/repos" and method == "POST":
        state["sync_created"] = True
        return (201, {"full_name": "me/universal-git-desktop-settings", "private": True})
    if path == repo + "/contents/settings.json":
        if method == "GET":
            if state["sync_content"] is None:
                return None
            import base64 as b64
            return {"content": b64.b64encode(state["sync_content"].encode()).decode(),
                    "sha": state["sync_sha"]}
        if method == "PUT":
            import base64 as b64
            state["sync_content"] = b64.b64decode(body["content"]).decode()
            state["sync_pushes"] += 1
            state["sync_sha"] = "sha-" + str(state["sync_pushes"])
            return (201, {"content": {"sha": state["sync_sha"]}})
    if path == "/repos/acme/app" and method == "GET":
        return {"full_name": "acme/app", "allow_merge_commit": True, "allow_squash_merge": True,
                "allow_rebase_merge": True, "permissions": {"push": True}}
    if path == pull + "/merge" and method == "PUT":
        if body.get("sha") != SHA:
            return (409, {"message": "Head branch was modified. Review and try the merge again."})
        # This repository's rules, for the check of a refusal.
        if body.get("merge_method") == "rebase":
            return (405, {"message": "Rebase merges are not allowed on this repository."})
        state["gh_merged"] = True
        state["merges"].append({"forge": "github", "method": body.get("merge_method"), "sha": body.get("sha")})
        return {"merged": True, "message": "Pull Request successfully merged"}
    if path == pull and method == "GET":
        if "diff" in accept:
            return GH_DIFF
        return {**gh_item(7, "ada", "Add search"), "body": f"Adds a **search** helper.\n\n- [docs](https://example.test/docs)\n- ![shot](http://127.0.0.1:{PORT}/img.png)\n- <img src=x onerror=\"document.title='pwned'\">\n- [bad](javascript:document.title='pwned')",
                "head": {"ref": "search", "sha": SHA}, "base": {"ref": "main", "sha": "b" * 40},
                "mergeable": True, "mergeable_state": "clean"}
    if path == pull + "/commits":
        return [{"sha": FIRST, "commit": {"message": "Start search", "author": {"name": "Ada", "date": NOW}},
                 "author": {"login": "ada"}},
                {"sha": SHA, "commit": {"message": "Add search", "author": {"name": "Ada", "date": NOW}},
                 "author": {"login": "ada"}}]
    if path == f"/repos/acme/app/compare/{FIRST}...{SHA}":
        return GH_COMPARE
    if path == "/graphql" and method == "POST":
        if "unresolveReviewThread" in body["query"]:
            state["gh_resolved"] = False
        elif "resolveReviewThread" in body["query"]:
            state["gh_resolved"] = True
        return {"data": {"repository": {"pullRequest": {"reviewThreads": {"nodes": [
            {"id": "T_100", "isResolved": state["gh_resolved"],
             "comments": {"nodes": [{"databaseId": 100}]}}]}}}}}
    if path == pull + "/reviews":
        if method == "POST":
            asked = body.get("event") == "REQUEST_CHANGES"
            state["gh_reviews"].append({"id": next_id(), "user": {"login": "me"},
                                        "state": "CHANGES_REQUESTED" if asked else "APPROVED",
                                        "body": body.get("body", ""), "submitted_at": NOW})
            return {}
        return state["gh_reviews"]
    if method == "PUT" and path.startswith(pull + "/reviews/") and path.endswith("/dismissals"):
        review = int(path.split("/")[-2])
        for entry in state["gh_reviews"]:
            if entry["id"] == review:
                entry["state"] = "DISMISSED"
        return {}
    if path == f"/repos/acme/app/commits/{SHA}/check-runs":
        return {"check_runs": [{"status": "completed", "conclusion": "success"},
                               {"status": "completed", "conclusion": "failure"}]}
    if path == f"/repos/acme/app/commits/{SHA}/status":
        return {"statuses": []}
    if path == "/repos/acme/app/issues/7/comments":
        if method == "POST" and body["body"] == "refuse this":
            # The shape GitHub sends for a refused action: a bare status
            # phrase, with the reason in a separate list.
            return (422, {"message": "Unprocessable Entity", "errors": ["body is too long"]})
        if method == "POST":
            state["gh_issue_comments"].append({"id": next_id(), "user": {"login": "me"},
                                               "body": body["body"], "created_at": NOW})
            return {}
        return state["gh_issue_comments"]
    if path == pull + "/comments":
        if method == "POST":
            state["gh_review_comments"].append(
                {"id": next_id(), "user": {"login": "me"}, "body": body["body"], "created_at": NOW,
                 "path": body["path"], "line": body["line"], "original_line": body["line"],
                 "side": body["side"], "in_reply_to_id": None})
            return {}
        return state["gh_review_comments"]
    if method == "POST" and path.startswith(pull + "/comments/") and path.endswith("/replies"):
        root = int(path.split("/")[-2])
        first = next(c for c in state["gh_review_comments"] if c["id"] == root)
        state["gh_review_comments"].append({**first, "id": next_id(), "user": {"login": "me"},
                                            "body": body["body"], "in_reply_to_id": root})
        return {}
    return None


def gitlab(method, path, query, body):
    mr = "/projects/group%2Fapp/merge_requests/2"
    if path == "/user":
        return {"username": "me"}
    if path == "/projects":
        return [
            {"path_with_namespace": "group/app", "description": "The app.",
             "http_url_to_repo": CLONE_SOURCE, "web_url": "https://example.test/group/app",
             "last_activity_at": NOW, "visibility": "private"},
        ]
    if path == "/merge_requests":
        if int(query.get("page", ["1"])[0]) > 1:
            return []
        if "author_username" in query:
            return [] if state["gl_closed"] else [gl_mr(3, "me", "My change")]
        two = [] if state["gl_merged"] else [gl_mr(2, "bob", "Fix the log line")]
        if "reviewer_username" in query:
            return two
        if "approved_by_usernames[]" in query:
            return two if state["gl_approved"] else []
        return []
    if path == "/projects/group%2Fapp":
        # The signed-in user owns this project.
        return {"path_with_namespace": "group/app",
                "permissions": {"project_access": {"access_level": 50}, "group_access": None}}
    # The signed-in user's own merge request: enough of it to open, and to close.
    mine = "/projects/group%2Fapp/merge_requests/3"
    if path == mine and method == "DELETE":
        state["gl_closed"] = True
        state["closes"].append({"forge": "gitlab", "request": "group/app!3", "deleted": True})
        return {}
    if path == mine and method == "PUT":
        if body.get("state_event") != "close":
            return (400, {"message": "state_event is invalid"})
        state["gl_closed"] = True
        state["closes"].append({"forge": "gitlab", "request": "group/app!3"})
        return gl_mr(3, "me", "My change")
    if path == mine:
        return gl_mr(3, "me", "My change")
    if path == mine + "/approvals":
        return {"user_has_approved": False, "approved_by": []}
    if path == mine + "/commits":
        return [{"id": SHA, "title": "My change", "author_name": "Me"}]
    if path == mine + "/diffs":
        return [{"old_path": "main.go", "new_path": "main.go",
                 "diff": "@@ -1,2 +1,2 @@\n package main\n-// mine, before\n+// mine, after\n",
                 "new_file": False, "renamed_file": False, "deleted_file": False}]
    if path in (mine + "/versions", mine + "/discussions"):
        return []
    if path == mr:
        return gl_mr(2, "bob", "Fix the log line")
    if path == mr + "/approvals":
        people = [{"user": {"username": "me"}}] if state["gl_approved"] else []
        return {"user_has_approved": state["gl_approved"], "approved_by": people}
    if path == mr + "/merge" and method == "PUT":
        if body.get("sha") != SHA:
            return (409, {"message": "SHA does not match HEAD of source branch"})
        if not state["gl_approved"]:
            return (405, {"message": "405 Method Not Allowed"})
        state["gl_merged"] = True
        state["merges"].append({"forge": "gitlab", "squash": body.get("squash"), "sha": body.get("sha")})
        return gl_mr(2, "bob", "Fix the log line")
    if path == mr + "/approve":
        state["gl_approved"] = True
        return {}
    if path == mr + "/unapprove":
        state["gl_approved"] = False
        return {}
    if path == mr + "/versions":
        return [{"id": 2, "head_commit_sha": SHA, "created_at": NOW},
                {"id": 1, "head_commit_sha": OLD_HEAD, "created_at": NOW}]
    if path == "/projects/group%2Fapp/repository/compare":
        if query.get("from") == [OLD_HEAD] and query.get("to") == [SHA] and query.get("straight") == ["true"]:
            return {"diffs": [{"old_path": "main.go", "new_path": "main.go",
                               "diff": "@@ -2 +2 @@\n-// newer log\n+// new log\n",
                               "new_file": False, "renamed_file": False, "deleted_file": False}]}
        return None
    if path == mr + "/commits":
        return [{"id": SHA, "title": "Fix the log line", "author_name": "Bob"}]
    if path == mr + "/diffs":
        return [{"old_path": "main.go", "new_path": "main.go",
                 "diff": "@@ -1,3 +1,3 @@\n package main\n-// old log\n+// new log\n func main() {}\n",
                 "new_file": False, "renamed_file": False, "deleted_file": False}]
    if path == mr + "/notes" and method == "POST":
        state["gl_discussions"].append({"id": f"d{next_id()}", "individual_note": True, "notes": [
            {"author": {"username": "me"}, "body": body["body"], "created_at": NOW, "system": False}]})
        return {}
    if path == mr + "/discussions":
        if method == "POST":
            state["gl_discussions"].append({"id": f"d{next_id()}", "individual_note": False, "notes": [
                {"author": {"username": "me"}, "body": body["body"], "created_at": NOW,
                 "system": False, "position": body["position"],
                 "resolvable": True, "resolved": False}]})
            return {}
        return state["gl_discussions"]
    if method == "PUT" and path.startswith(mr + "/discussions/"):
        wanted = path.split("/")[-1]
        thread = next(d for d in state["gl_discussions"] if d["id"] == wanted)
        for note in thread["notes"]:
            note["resolved"] = body["resolved"]
        return {}
    if method == "POST" and path.startswith(mr + "/discussions/") and path.endswith("/notes"):
        wanted = path.split("/")[-2]
        thread = next(d for d in state["gl_discussions"] if d["id"] == wanted)
        thread["notes"].append({"author": {"username": "me"}, "body": body["body"],
                                "created_at": NOW, "system": False})
        return {}
    return None


class Handler(BaseHTTPRequestHandler):
    def answer(self):
        parsed = urlparse(self.path)
        query = {unquote(k): v for k, v in parse_qs(parsed.query).items()}
        length = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(length) if length else b""
        body = json.loads(raw) if raw else {}
        if parsed.path == "/img.png":
            # An image a request's description points at, for the
            # click-to-load check. Served before the sign-in check: the
            # app asks for it anonymously, the way it would for any
            # address outside the forge's own host.
            data = bytes.fromhex(
                "89504e470d0a1a0a0000000d494844520000000100000001080600000"
                "01f15c4890000000d49444154789c626001000000ffff030000060005"
                "57bfabd40000000049454e44ae426082")
            self.send_response(200)
            self.send_header("Content-Type", "image/png")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        if parsed.path == "/update.dmg" and os.environ.get("MOCK_UPDATE_DMG"):
            # The self-update download: a real disk image, made by the harness.
            with open(os.environ["MOCK_UPDATE_DMG"], "rb") as held:
                data = held.read()
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        if parsed.path == "/update.zip" and os.environ.get("MOCK_UPDATE_ZIP"):
            # The Windows self-update download: a real zip, made by the harness.
            with open(os.environ["MOCK_UPDATE_ZIP"], "rb") as held:
                data = held.read()
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        if parsed.path == "/gh/repos/doanthaibao/universal-git-desktop/releases/latest":
            # The update check signs in to nothing.
            port = self.server.server_port
            result, status = {
                "tag_name": "v99.0.0", "body": "- A newer version, for the test.",
                "html_url": "https://example.test/releases/v99.0.0",
                "assets": [{"name": "notes.txt", "browser_download_url": "https://example.test/notes.txt"},
                           {"name": "Universal-Git-Desktop-99.0.0-universal.dmg",
                            "browser_download_url": f"http://127.0.0.1:{port}/update.dmg"},
                           {"name": "Universal-Git-Desktop-99.0.0-setup.exe",
                            "browser_download_url": f"http://127.0.0.1:{port}/update.zip"},
                           {"name": "Universal-Git-Desktop-99.0.0-windows.zip",
                            "browser_download_url": f"http://127.0.0.1:{port}/update.zip"}],
            }, 200
        elif parsed.path == "/backdoor/closes":
            # The test harness: which requests the forges were asked to close
            # or delete. A POST opens the closed one again, as its author
            # might on the forge.
            if self.command == "POST":
                state["gl_closed"] = False
            result, status = state["closes"], 200
        elif parsed.path == "/backdoor/merges":
            # The test harness: what merges the forges were asked for.
            result, status = state["merges"], 200
        elif parsed.path == "/backdoor/sync":
            # The test harness: read what the app pushed, or seed the remote
            # as though another machine wrote it.
            if self.command == "GET":
                result = {"created": state["sync_created"],
                          "content": state["sync_content"],
                          "pushes": state["sync_pushes"]}
                status = 200
            else:
                state["sync_created"] = True
                seed = body
                state["sync_content"] = seed.get("content", "")
                state["sync_sha"] = "sha-seed"
                result = {"ok": True}
                status = 200
        elif self.headers.get("Authorization") not in (
            "Bearer mock-token",
            "Basic bWU6bW9jay10b2tlbg==",  # me:mock-token
        ):
            result, status = {"message": "Bad credentials"}, 401
        elif parsed.path.startswith("/bb/"):
            result = bitbucket(self.command, unquote(parsed.path[3:]), query, body)
            status = 200
        elif parsed.path.startswith("/gh/"):
            result = github(self.command, parsed.path[3:], query, body, self.headers.get("Accept", ""))
            status = 200
        elif parsed.path.startswith("/gl/"):
            result, status = gitlab(self.command, parsed.path[3:], query, body), 200
        else:
            result, status = None, 200
        if result is None:
            result, status = {"message": "Not Found"}, 404
        elif isinstance(result, tuple):
            status, result = result
        data = (result if isinstance(result, str) else json.dumps(result)).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_GET = do_POST = do_PUT = do_DELETE = answer

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    # Threaded: the app asks Bitbucket's repositories for review requests a
    # few at a time, and one connection at a time would starve the rest.
    ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
