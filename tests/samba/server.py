"""Serveur HTTP protégé par NTLM (`/ntlm`) ou Negotiate (`/negotiate`).

Il ne vérifie rien lui-même : `ntlm_auth`, de Samba, parle au domaine. Les deux
schémas authentifient une connexion, donc un `ntlm_auth` par connexion.
"""

import base64
import json
import pathlib
import subprocess
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SCHEMES = {
    "/ntlm": ("NTLM", "squid-2.5-ntlmssp"),
    "/negotiate": ("Negotiate", "gss-spnego"),
}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    helper = None

    def handle_request(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path not in SCHEMES:
            return self.reply(404, {})
        scheme, protocol = SCHEMES[self.path]
        name, _, token = self.headers.get("Authorization", "").partition(" ")
        if name != scheme or not token:
            return self.reply(401, {}, scheme)
        verb = "KK" if self.helper else "YR"
        if not self.helper:
            self.helper = subprocess.Popen(
                ["ntlm_auth", f"--helper-protocol={protocol}"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                text=True,
            )
        self.helper.stdin.write(f"{verb} {token}\n")
        self.helper.stdin.flush()
        answer = self.helper.stdout.readline().split()
        self.log_message("%s %s -> %s", scheme, verb, answer)
        if answer[0] == "TT":
            return self.reply(401, {}, f"{scheme} {answer[1]}")
        self.finish_helper()
        if answer[0] != "AF":
            return self.reply(401, {"error": answer[1:]}, scheme)
        # Negotiate porte soit un ticket Kerberos, soit NTLM.
        ntlm = b"NTLMSSP" in base64.b64decode(token)
        # Preuve du serveur (Kerberos), à rendre avec la réponse acceptée.
        proof = answer[1] if len(answer) == 3 and answer[1] != "*" else None
        self.reply(
            200,
            {
                "user": answer[-1],
                "mechanism": "ntlm" if ntlm else "kerberos",
                "body": body.decode(),
            },
            proof and f"{scheme} {proof}",
        )

    do_GET = do_POST = handle_request

    def reply(self, status, value, authenticate=None):
        data = json.dumps(value).encode()
        self.send_response(status)
        if authenticate:
            self.send_header("WWW-Authenticate", authenticate)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def finish_helper(self):
        if self.helper:
            self.helper.stdin.close()
            self.helper.wait()
            self.helper = None

    def finish(self):
        self.finish_helper()
        super().finish()


server = ThreadingHTTPServer(("", 8080), Handler)
pathlib.Path("/run/ready").touch()
server.serve_forever()
