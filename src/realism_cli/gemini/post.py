"""One HTTPS POST. Never follow redirects, retry billable requests or print errors."""
import http.client
import os
import sys


def post():
    limit = int(sys.argv[1])
    headers = {
        "x-goog-api-key": os.environ.pop("GEMINI_API_KEY"),
        "Content-Type": "application/json",
        "Api-Revision": "2026-05-20",
    }
    payload = sys.stdin.buffer.read()
    conn = http.client.HTTPSConnection("generativelanguage.googleapis.com", timeout=300)
    try:
        conn.request("POST", "/v1beta/interactions", payload, headers)
        reply = conn.getresponse()
        if reply.status in (401, 403):
            return 10
        if reply.status == 429:
            return 11
        if 300 <= reply.status < 400:
            return 14
        if 400 <= reply.status < 500:
            return 13
        if reply.status != 200:
            return 1
        if reply.length is not None and reply.length > limit:
            return 12
        data = reply.read(limit + 1)
        if len(data) > limit:
            return 12
        sys.stdout.buffer.write(data)
        return 0
    finally:
        conn.close()


if __name__ == "__main__":
    try:
        sys.exit(post())
    except Exception:
        sys.exit(1)
