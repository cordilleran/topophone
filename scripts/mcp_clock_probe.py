"""Can an external clock drive RustGIS's map through its MCP at bar rate? Sends time.goTo /
time.step calls one at a time over stdio and times each round trip. Usage: mcp_clock_probe.py [n] [project.rgis]"""
import json, os, subprocess, sys, time
n = int(sys.argv[1]) if len(sys.argv) > 1 else 77
PROJ = sys.argv[2] if len(sys.argv) > 2 else None
p = subprocess.Popen(["rustgis-cli", "mcp", "--no-plugins"] + (["--project", PROJ] if PROJ else ["--sample"]), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1)
def rpc(i, method, params=None):
    p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params or {}}) + "\n"); p.stdin.flush()
    while True:
        m = json.loads(p.stdout.readline())
        if m.get("id") == i: return m
rpc(0, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "probe", "version": "0"}})
p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n"); p.stdin.flush()
times, errs = [], 0
for k in range(n):
    t = time.perf_counter()
    m = rpc(k + 1, "tools/call", {"name": "run_command", "arguments": {"command": "time.step", "parameters": {"by": 1, "wrap": True}}})
    times.append((time.perf_counter() - t) * 1000); errs += bool(m["result"].get("isError"))
t = time.perf_counter(); v = rpc(n + 2, "tools/call", {"name": "view_map", "arguments": {}}); view_ms = (time.perf_counter() - t) * 1000
p.terminate()
times.sort()
print(json.dumps({"calls": n, "errors": errs, "median_ms": round(times[n // 2], 2), "p95_ms": round(times[int(n * 0.95)], 2), "max_ms": round(times[-1], 2), "view_map_ms": round(view_ms, 1), "last": json.loads(m["result"]["content"][0]["text"]).get("date") if not m["result"].get("isError") else m["result"]["content"][0]["text"][:160]}))
