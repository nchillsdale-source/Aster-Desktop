"""Run python3 tests/wayland/mcp.py after building the packaged binary.

Only the public aster-mcp launcher is exercised. No desktop, display, MCP SDK
or client configuration is required. Socket tests supply their own
short-lived desktop fixtures inside an empty private runtime.
"""

from contextlib import contextmanager
import json
from pathlib import Path
import select
import socket
import subprocess
import tempfile
import unittest

LAUNCHER = Path(__file__).resolve().parents[2] / "aster-mcp"
READY = {"jsonrpc": "2.0", "method": "notifications/initialized"}
META = {
    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
    "io.modelcontextprotocol/clientCapabilities": {},
}
STATUS = {"name": "aster_status"}
TIMEOUT = 5


def request(identifier, method, **params):
    return {"jsonrpc": "2.0", "id": identifier, "method": method, "params": params}


def initialize(version="2025-11-25"):
    return request(
        0, "initialize", protocolVersion=version,
        clientInfo={"name": "local-smoke", "version": "1"}, capabilities={},
    )


def line(message):
    # Byte input lets negative tests exercise framing before JSON parsing.
    data = message if isinstance(message, bytes) else json.dumps(message).encode()
    return data + b"\n"


class PackagedMcp(unittest.TestCase):
    def setUp(self):
        # Keep Unix socket paths short even from a deeply nested checkout.
        scratch = tempfile.TemporaryDirectory(prefix="aster-mcp-", dir="/tmp")
        self.addCleanup(scratch.cleanup)
        self.cwd = Path(scratch.name)
        self.runtime = self.cwd / "runtime"
        self.runtime.mkdir(mode=0o700)
        # Start from an empty environment. Never pass through a host display,
        # session bus, home directory, runtime, or shell startup file.
        self.env = {
            "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8",
            "HOME": str(self.cwd), "TMPDIR": str(self.cwd),
            "XDG_RUNTIME_DIR": str(self.runtime),
            "XDG_CONFIG_HOME": str(self.cwd / "config"),
            "XDG_DATA_HOME": str(self.cwd / "data"),
            "XDG_CACHE_HOME": str(self.cwd / "cache"),
            "XDG_STATE_HOME": str(self.cwd / "state"),
        }

    def exchange(self, *messages):
        cli = subprocess.run(
            [LAUNCHER], cwd=self.cwd, env=self.env, capture_output=True,
            input=b"".join(map(line, messages)), timeout=TIMEOUT,
        )
        self.assertEqual(cli.returncode, 0, cli.stderr.decode(errors="replace"))
        self.assertEqual(list(self.cwd.rglob("*")), [self.runtime])
        # Parsing every line also catches accidental banners and debug prints.
        self.assertTrue(cli.stdout.endswith(b"\n"))
        replies = [json.loads(row) for row in cli.stdout[:-1].split(b"\n")]
        for reply in replies:
            self.assertEqual(reply["jsonrpc"], "2.0")
            self.assertNotEqual("result" in reply, "error" in reply)
        return replies

    def test_classic_catalog_guide_and_disconnected_desktop(self):
        replies = self.exchange(
            initialize(), READY,
            request(1, "tools/list"),
            request(2, "resources/list"),
            request(3, "resources/templates/list"),
            request(4, "resources/read", uri="aster://guide"),
            request("status", "tools/call", **STATUS),
            request(5, "ping"),
        )
        self.assertEqual([r["id"] for r in replies], [0, 1, 2, 3, 4, "status", 5])
        hello, catalog, resources, templates, guide, status, ping = [r["result"] for r in replies]
        self.assertEqual(hello["protocolVersion"], "2025-11-25")
        self.assertEqual(set(hello["capabilities"]), {"tools", "resources"})
        self.assertEqual(hello["serverInfo"]["name"], "aster-desktop")
        self.assertCountEqual([t["name"] for t in catalog["tools"]], [
            "aster_status", "aster_workspaces", "aster_open",
            "aster_set_panel", "aster_switch_workspace", "aster_prepare_task",
            "aster_open_settings", "aster_open_terminal", "aster_set_wallpaper",
            "aster_add_widget", "aster_set_clock", "aster_set_do_not_disturb",
            "aster_prepare_calendar",
        ])
        for tool in catalog["tools"]:
            self.assertEqual(tool["inputSchema"]["type"], "object")
            self.assertFalse(tool["inputSchema"]["additionalProperties"])
            self.assertFalse(tool["annotations"]["openWorldHint"])
            self.assertEqual(tool["annotations"]["readOnlyHint"],
                             tool["name"] in {"aster_status", "aster_workspaces"})
        schemas = {tool["name"]: tool["inputSchema"] for tool in catalog["tools"]}
        views = schemas["aster_open"]["properties"]["view"]["enum"]
        self.assertTrue({"agents", "agent-activity", "lumen", "lumen-bin", "notifications"} <= set(views))
        settings = schemas["aster_open_settings"]["properties"]["page"]["enum"]
        self.assertTrue({"network", "bluetooth", "language", "audio", "windows",
                         "compatibility", "updates", "agent-activity"} <= set(settings))
        self.assertEqual(schemas["aster_open_terminal"]["properties"],
                         {"tabs": {"type": "integer", "minimum": 1, "maximum": 6}})
        self.assertCountEqual(schemas["aster_prepare_calendar"]["required"], ["title", "kind", "date"])
        self.assertEqual([r["uri"] for r in resources["resources"]], ["aster://guide"])
        self.assertEqual(templates["resourceTemplates"], [])
        content, = guide["contents"]
        self.assertEqual(content["uri"], "aster://guide")
        self.assertEqual(content["text"], hello["instructions"])
        for section in ("Agent Center", "Ctrl+Alt+W", "F12", "aster_status", "aster_prepare_calendar"):
            self.assertIn(section, content["text"])
        self.assertTrue(status["isError"])
        self.assertIn("Local MCP", status["content"][0]["text"])
        self.assertEqual(ping, {})

    def test_invalid_requests_do_not_desynchronize_the_stream(self):
        # The oversized line contains an otherwise valid request at its end.
        # Discard it as one unit, then recover at the following newline.
        oversized = b" " * (1024 * 1024) + line(request(9, "ping")).rstrip()
        replies = self.exchange(
            b"{", oversized, request(1, "tools/call", **STATUS),
            initialize("2099-01-01"), request(2, "tools/call", **STATUS), READY,
            {"jsonrpc": "2.0", "method": "tools/call", "params": STATUS},
            request(3, "tools/call", name="not_a_tool"),
            request(4, "tools/call", arguments=[], **STATUS),
            request(5, "resources/read", uri="file:///no-such-resource"),
            request(6, "ping"),
        )
        self.assertEqual([r["id"] for r in replies], [None, None, 1, 0, 2, 3, 4, 5, 6])
        self.assertEqual(replies[3]["result"]["protocolVersion"], "2025-11-25")
        self.assertEqual([r["error"]["code"] for r in replies if "error" in r],
                         [-32700, -32600, -32600, -32600, -32602, -32602, -32002])
        self.assertEqual(replies[-1]["result"], {})

    def test_modern_discovery_requires_metadata_on_each_request(self):
        probe, tools, rejected = self.exchange(
            request(1, "server/discover", _meta=META),
            request(2, "tools/list", _meta=META),
            request(3, "tools/call", **STATUS),
        )
        self.assertIn("2026-07-28", probe["result"]["supportedVersions"])
        self.assertEqual(tools["result"]["resultType"], "complete")
        self.assertEqual(tools["result"]["cacheScope"], "private")
        self.assertIn("error", rejected)

    @contextmanager
    def private_desktop(self, first_message, *, nested=False):
        """Expose only a throwaway socket and verify the exact request bytes."""
        folder = self.runtime / "aster-desktop"
        folder.mkdir(mode=0o700, exist_ok=True)
        path = folder / ("nested.sock" if nested else "desktop.sock")
        command = [LAUNCHER, "--nested"] if nested else [LAUNCHER]
        with socket.socket(socket.AF_UNIX) as server:
            server.bind(str(path))
            path.chmod(0o600)
            server.listen(1)
            server.settimeout(TIMEOUT)
            with subprocess.Popen(
                command, cwd=self.cwd, env=self.env, bufsize=0,
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            ) as cli:
                try:
                    cli.stdin.write(first_message)
                    peer, _ = server.accept()
                    with peer, peer.makefile("rb") as stream:
                        peer.settimeout(TIMEOUT)
                        length = int.from_bytes(stream.read(4), "big")
                        self.assertTrue(0 < length <= 32768)
                        yield cli, peer, json.loads(stream.read(length))
                finally:
                    if cli.poll() is None:
                        cli.kill()
                    path.unlink()

    def next_reply(self, cli):
        # A real client keeps stdin open between messages. A bridge that
        # flushes only on EOF would stall here.
        self.assertTrue(select.select([cli.stdout], [], [], TIMEOUT)[0], "no MCP reply")
        return json.loads(cli.stdout.readline())

    def test_private_status_routes_and_interactive_flush(self):
        for nested in [False, True]:
            data = line(request("live", "tools/call", _meta=META, **STATUS))
            with self.subTest(nested=nested), self.private_desktop(data, nested=nested) as opened:
                cli, peer, call = opened
                self.assertEqual(call, {**STATUS, "args": {}})
                result = json.dumps({"Ok": "online"}).encode()
                peer.sendall(len(result).to_bytes(4, "big") + result)
                reply = self.next_reply(cli)
                self.assertEqual(reply["id"], "live")
                self.assertFalse(reply["result"]["isError"])
                self.assertEqual(reply["result"]["content"], [{"type": "text", "text": "online"}])
                self.assertEqual(cli.communicate(timeout=TIMEOUT)[0], b"")
                self.assertEqual(cli.returncode, 0)

    def test_calendar_request_stays_local_and_never_echoes_a_proposal(self):
        args = {"kind": "event", "title": "Private trip", "date": "2032-02-01",
                "end_date": "2032-02-28", "time": "08:45", "end_time": "17:30",
                "color": "#51D8DD", "notes": "Cabin"}
        data = line(request("trip", "tools/call", _meta=META,
                            name="aster_prepare_calendar", arguments=args))
        with self.private_desktop(data) as (cli, peer, call):
            self.assertEqual(call, {"name": "aster_prepare_calendar", "args": args})
            result = json.dumps({"Err": "The user declined this request."}).encode()
            peer.sendall(len(result).to_bytes(4, "big") + result)
            reply = self.next_reply(cli)
            self.assertTrue(reply["result"]["isError"])
            self.assertNotIn("Private trip", json.dumps(reply))
            self.assertNotIn("Cabin", json.dumps(reply))
            self.assertEqual(cli.communicate(timeout=TIMEOUT)[0], b"")
            self.assertEqual(cli.returncode, 0)

    def test_nested_one_shot_read_survives_stdin_eof(self):
        # Clients on the nested bus may lack the shell's ASTER_NESTED
        # flag. The private parent directory still identifies this session.
        inner = self.runtime / "aster.12345678"
        inner.mkdir(mode=0o700)
        self.env.update(XDG_RUNTIME_DIR=str(inner), ASTER_HOST_RUNTIME_DIR=str(self.runtime))
        data = line(request(1, "tools/call", _meta=META, **STATUS))
        with self.private_desktop(data, nested=True) as (cli, peer, _):
            cli.stdin.close()
            result = json.dumps({"Ok": "nested"}).encode()
            peer.sendall(len(result).to_bytes(4, "big") + result)
            self.assertEqual(self.next_reply(cli)["result"]["content"][0]["text"], "nested")
            self.assertEqual(cli.wait(timeout=TIMEOUT), 0)

    def test_ping_and_cancel_during_review(self):
        action = request("7", "tools/call", name="aster_open", arguments={"view": "apps"})
        data = line(initialize()) + line(READY) + line(action)
        with self.private_desktop(data) as (cli, peer, call):
            self.assertEqual(call, {"name": "aster_open", "args": {"view": "apps"}})
            self.assertEqual(self.next_reply(cli)["id"], 0)
            # Even a partially received desktop frame must leave stdin responsive.
            peer.sendall(b"\0")
            cancel = {"jsonrpc": "2.0", "method": "notifications/cancelled"}
            malformed = [{"requestId": 7}, {"requestId": "7", "reason": False}]
            for identifier, params in enumerate(malformed, 1):
                cli.stdin.write(line({**cancel, "params": params}) + line(request(identifier, "ping")))
                self.assertEqual(self.next_reply(cli)["id"], identifier)
                self.assertFalse(select.select([peer], [], [], 0)[0])
            cli.stdin.write(line({**cancel, "params": {"requestId": "7"}}) + line(request(3, "ping")))
            self.assertEqual(peer.recv(1), b"")
            self.assertEqual(self.next_reply(cli)["id"], 3)
            self.assertEqual(cli.communicate(timeout=TIMEOUT)[0], b"")
            self.assertEqual(cli.returncode, 0)

    def test_either_closed_pipe_withdraws_pending_review(self):
        data = line(request(1, "tools/call", _meta=META, name="aster_open", arguments={"view": "apps"}))
        for pipe in ["stdin", "stdout"]:
            with self.subTest(pipe=pipe), self.private_desktop(data) as (cli, peer, _):
                getattr(cli, pipe).close()
                self.assertEqual(peer.recv(1), b"")
                self.assertEqual(cli.wait(timeout=TIMEOUT), 0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
