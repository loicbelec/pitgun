"""One-shot loopback fixture for the real Rust MCP participant. No hosted service."""
import json
import os
import secrets
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from grid import CASE, HERE, balance, digest, require


def ask(observation):
    run = observation["metadata"]["execution_id"]
    secret = secrets.token_hex(32)
    identity = dict(provider="mcp-reference", label="Storage reference")
    job = dict(job_id="window-1", run_id=run, controller_identity=identity,
               request_digest=digest(observation), expires_at_ms=time.time_ns() // 1000000 + 10000)
    view = dict(job, schema="pitgun.local-controller-job/v0", observation=observation,
                resolution=None)
    lease = secrets.token_hex(16)

    def call(method, params, execution):
        require(time.time_ns() // 1000000 < job["expires_at_ms"], "Window closed")
        if method == "server/discover":
            return dict(supportedVersions=["2026-07-28"], capabilities={"tools": {}})
        require(method == "tools/call", "Unknown request")
        tool, args = params["name"], params["arguments"]
        if tool == "list_pending_jobs":
            require(execution == "local-runner-discovery", "Invalid discovery scope")
            return dict(structuredContent=dict(jobs=[job]))
        require(execution == run == args["run_id"], "Reassigned execution")
        if tool == "get_resolution":
            return dict(structuredContent=view)
        require(args["job_id"] == job["job_id"] and view["resolution"] is None, "Closed")
        if tool == "claim_observation":
            require("claim" not in view, "Already claimed")
            view["claim"] = dict(lease_id=lease)
        else:
            require(tool == "propose_action" and "claim" in view and args["lease_id"] == lease
                    and args["request_digest"] == job["request_digest"], "Wrong lease or input")
            output = args["output"]
            require(type(output) is dict and set(output) == {"discharge_kw"}, "Invalid proposal")
            balance(CASE["initial_wh"], output["discharge_kw"])
            view["resolution"] = dict(kind="proposal-recorded", record_id="local-1",
                                      request_digest=job["request_digest"], output=output, applied=False)
        return dict(structuredContent=view)

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_POST(self):
            try:
                length = int(self.headers["Content-Length"])
                require(self.path == "/mcp" and 0 < length <= 8192
                        and self.headers["Authorization"] == "Bearer " + secret, "Denied")
                request = json.loads(self.rfile.read(length))
                data = call(request["method"], request["params"], self.headers["x-pitgun-execution"])
                reply = json.dumps(dict(jsonrpc="2.0", id=request["id"],
                                        result=dict(resultType="complete", **data))).encode()
            except (KeyError, ValueError, TypeError):
                self.send_error(403)
                return
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(reply)))
            self.end_headers()
            self.wfile.write(reply)

    with HTTPServer(("127.0.0.1", 0), Handler) as server, tempfile.TemporaryDirectory() as root:
        path = Path(root) / "assignment.json"
        config = dict(schema="pitgun.local-mcp-runner-connection/v1", token=secret,
                      url=f"http://127.0.0.1:{server.server_port}/mcp", identity=identity)
        with os.fdopen(os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "w") as file:
            json.dump(config, file)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            binary = HERE.parents[1] / "target/debug/examples/grid-controller"
            subprocess.run([binary, path], check=True, timeout=12)
        finally:
            server.shutdown()
            thread.join()
    require(view["resolution"] is not None, "No recorded action")
    return view["resolution"]["output"]
