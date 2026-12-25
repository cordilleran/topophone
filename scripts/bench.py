"""The bench: serves the workbench page and relays a live link between
the page and an agent's MCP process. It holds one shared take: a base document and an ordered
log of entries (op, undo, stop). It does not read or check a take; each side applies the entries
in order through the same Session code, so both hold the same take, and a refused entry is
refused on both sides alike. A plain file server otherwise (python3 -m http.server's handler).

Loopback and tailnet only: it binds the addresses given, never 0.0.0.0. A POST must carry
`X-SG-Link: 1` and JSON, and an Origin header (if sent) must match the Host, so a page on
another site cannot post into the link. A contract between our own surfaces, not a security
boundary (as the command policy says of the caller).

  python3 -I scripts/bench.py --dir web --port 8841 --bind 127.0.0.1 --bind <tailnet ip>
The epoch names one share: random at the start, so a restarted bench is not taken for the old
one, and up one on each share or end. An op or undo carries the epoch it was made for, and is
refused with another or none. A stop needs none. A base may carry a token of the page's own, so
the page can end a share whose answer it never got.
Endpoints: GET /link/state, POST /link/base, POST /link/end, POST /link/append, GET /link/log?after=N&wait=S[&epoch=E]."""
import argparse, collections, ipaddress, json, secrets, threading, time
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

SCHEMA = "sg-link/1"
MAX_BODY = 512 * 1024
MAX_ENTRIES = 10_000
KINDS = {"op", "undo", "stop"}
BY = {"person", "agent"}


class Link:
    def __init__(self):
        self.cv = threading.Condition()
        self.base = None
        self.entries = []
        self.token = None
        self.dropped = collections.deque(maxlen=64)  # tokens of shares ended, in case the base is late
        self.epoch = secrets.randbelow(2**48)  # moves on a new base or an end, so a side knows

    def state(self):
        with self.cv:
            return {"schema": SCHEMA, "epoch": self.epoch, "base": self.base, "n": len(self.entries)}

    def set_base(self, b):
        """Shares a take, unless its page has already ended it by its token."""
        if not isinstance(b.get("take"), str) or not isinstance(b.get("plan"), dict):
            raise ValueError("base needs take (a name) and plan (the take document)")
        with self.cv:
            if b.get("token") in self.dropped:
                raise ValueError("this share was ended before it arrived")
            self.token = b.get("token")
            self.epoch += 1
            self.base = {"take": b["take"], "plan": b["plan"], "entry": b.get("entry"),
                         "by": b.get("by", "person"), "at": time.strftime("%Y-%m-%dT%H:%M:%S")}
            self.entries = []
            self.cv.notify_all()
            return {"epoch": self.epoch}

    def end(self, b):
        """Forgets the shared take, if the caller's epoch or token is still the current one."""
        with self.cv:
            token = b.get("token")
            if isinstance(token, str):
                self.dropped.append(token)
            ended = self.base is not None and (b.get("epoch") == self.epoch or (isinstance(token, str) and token == self.token))
            if ended:
                self.base = None
                self.entries = []
                self.epoch += 1
                self.cv.notify_all()
            return {"ended": ended, "epoch": self.epoch}

    def append(self, e):
        if e.get("kind") not in KINDS or e.get("by") not in BY:
            raise ValueError("an entry has kind op, undo or stop, and by person or agent")
        with self.cv:
            if self.base is None:
                raise ValueError("no take is shared now, so nothing here can be edited or stopped")
            if e["kind"] != "stop" and e.get("epoch") != self.epoch:
                raise ValueError("this edit was made for a share that has ended or been replaced: it is not applied")
            if len(self.entries) >= MAX_ENTRIES:
                raise ValueError("the link is full; share the take again")
            if e["kind"] != "stop" and e.get("take") != self.base["take"]:
                raise ValueError(f"the shared take is {self.base['take']}")
            keep = {k: e[k] for k in ("kind", "by", "take", "rev", "ops") if k in e}
            keep["seq"] = len(self.entries) + 1
            keep["at"] = time.strftime("%Y-%m-%dT%H:%M:%S")
            self.entries.append(keep)
            self.cv.notify_all()
            return {"seq": keep["seq"], "epoch": self.epoch}

    def log(self, after, wait, epoch=None):
        """Waits for an entry past `after`, or for the epoch to leave the caller's."""
        end = time.monotonic() + max(0.0, min(wait, 25.0))
        with self.cv:
            asked = self.epoch if epoch is None else epoch
            while self.epoch == asked and len(self.entries) <= after and time.monotonic() < end:
                self.cv.wait(end - time.monotonic())
            return {"epoch": self.epoch, "entries": self.entries[after:] if self.epoch == asked else []}


class Handler(SimpleHTTPRequestHandler):
    link: Link = None
    names: frozenset = frozenset()

    def send_head(self):
        self.file = True
        return super().send_head()

    def end_headers(self):
        # A browser asks again for every file, so it never mixes old code with new.
        if getattr(self, "file", False):
            self.send_header("Cache-Control", "no-cache")
        super().end_headers()

    def _json(self, code, obj):
        b = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def _served(self):
        """A rebinding page sends a Host of its own (and an Origin that matches it), so every
        request names a host the bench serves: an address it could bind, or a name given."""
        try:
            name = (urlparse("//" + self.headers.get("Host", "")).hostname or "").lower().rstrip(".")
        except ValueError:
            return False
        return known_host(name) or name.endswith(".ts.net") or name in self.names

    def do_HEAD(self):
        return super().do_HEAD() if self._served() else self.send_error(403, "this host is not one the bench serves")

    def do_GET(self):
        if not self._served():
            return self._json(403, {"error": "this host is not one the bench serves; --name adds a host name"})
        u = urlparse(self.path)
        if u.path == "/link/state":
            return self._json(200, self.link.state())
        if u.path == "/link/log":
            q = parse_qs(u.query)
            try:
                after = max(0, int(q.get("after", ["0"])[0]))
                wait = float(q.get("wait", ["0"])[0])
                epoch = int(q["epoch"][0]) if "epoch" in q else None
            except ValueError:
                return self._json(400, {"error": "after and epoch are whole numbers, wait seconds"})
            return self._json(200, self.link.log(after, wait, epoch))
        if u.path.startswith("/link/"):
            return self._json(404, {"error": "no such link endpoint"})
        return super().do_GET()

    def do_POST(self):
        if not self._served():
            return self._json(403, {"error": "this host is not one the bench serves; --name adds a host name"})
        u = urlparse(self.path)
        origin = self.headers.get("Origin")
        host = self.headers.get("Host", "")
        if self.headers.get("X-SG-Link") != "1" or "json" not in self.headers.get("Content-Type", ""):
            return self._json(403, {"error": "a link post carries X-SG-Link: 1 and JSON"})
        if origin and urlparse(origin).netloc != host:
            return self._json(403, {"error": "cross-origin posts are refused"})
        n = int(self.headers.get("Content-Length") or 0)
        if n <= 0 or n > MAX_BODY:
            return self._json(413, {"error": f"a body is 1 to {MAX_BODY} bytes"})
        try:
            body = json.loads(self.rfile.read(n))
            if not isinstance(body, dict):
                raise ValueError("a JSON object")
            if u.path == "/link/base":
                return self._json(200, self.link.set_base(body))
            if u.path == "/link/end":
                return self._json(200, self.link.end(body))
            if u.path == "/link/append":
                return self._json(200, self.link.append(body))
        except ValueError as e:
            return self._json(400, {"error": str(e)})
        return self._json(404, {"error": "no such link endpoint"})

    def log_message(self, fmt, *args):
        if "/link/log" not in (str(args[0]) if args else ""):
            super().log_message(fmt, *args)


NETS = [ipaddress.ip_network(n) for n in ("127.0.0.0/8", "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "100.64.0.0/10")]


def bindable(b):
    """Loopback, a private range or the tailnet's, as an IPv4 address written in full, or
    localhost: a short form (`0`), a wildcard or a public address is refused."""
    try:
        return any(ipaddress.IPv4Address(b) in n for n in NETS)
    except ValueError:
        return b == "localhost"


def known_host(name):
    """A host a page may be opened by: what can be bound, or IPv6 loopback or private."""
    try:
        ip = ipaddress.IPv6Address(name)
        return ip.ipv4_mapped is None and (ip.is_loopback or ip in ipaddress.ip_network("fd00::/8"))
    except ValueError:
        return bindable(name)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dir", default="web")
    ap.add_argument("--port", type=int, default=8841)
    ap.add_argument("--bind", action="append", required=True, help="an address to listen on (repeat)")
    ap.add_argument("--name", action="append", default=[], help="a host name the page is opened by (repeat)")
    a = ap.parse_args()
    if not all(bindable(b) for b in a.bind):
        raise SystemExit("bench: bind loopback or a private or tailnet address, written in full, never every interface")
    Handler.link = Link()
    Handler.names = frozenset(n.lower().rstrip(".") for n in a.name)
    servers = [ThreadingHTTPServer((b, a.port), partial(Handler, directory=a.dir)) for b in a.bind]
    for s in servers[1:]:
        threading.Thread(target=s.serve_forever, daemon=True).start()
    print(f"bench: {a.dir} and the live link on {', '.join(a.bind)} port {a.port}", flush=True)
    servers[0].serve_forever()


if __name__ == "__main__":
    main()
