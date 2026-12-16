"""Local contract tests. All HTTP clients are mocks."""
import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "examples" / "agents"))
import benchmark_worker as worker  # noqa: E402


class AdapterTest(unittest.TestCase):
    def setUp(self):
        self.reply = {"summary": "mock", "answers": {"wire": {"awg": 19}}}
        self.text = json.dumps(self.reply)
        self.completion = {"choices": [{"message": {"content": self.text}}]}
        self.request = {"input": {"kind": "benchmark", "model": "alias", "challenges": {
            "task": "Run the benchmark", "cases": [{"id": "wire"}],
        }}, "inspection": {"name": "private"}}
        self.routes = {
            "openai": ("api.openai.com", "Authorization", self.completion),
            "anthropic": ("api.anthropic.com", "x-api-key", {
                "content": [{"type": "text", "text": self.text}],
            }),
            "gemini": ("generativelanguage.googleapis.com", "x-goog-api-key", {
                "candidates": [{"content": {"parts": [{"text": self.text}]}}],
            }),
        }

    def settings(self, provider):
        return patch.dict(os.environ, {
            "OPENAI_API_KEY": "fake-openai",
            "ANTHROPIC_API_KEY": "fake-anthropic",
            "GEMINI_API_KEY": "fake-gemini",
            "FETA_AGENT_MODELS": json.dumps({
                "alias": {"provider": provider, "model": "test", "port": 12121},
            }),
        }, clear=True)

    def test_hosts_and_credentials_are_fixed_by_provider(self):
        for provider, (host, header, response) in self.routes.items():
            with self.subTest(provider=provider), self.settings(provider), \
                    patch.object(worker.http.client, "HTTPSConnection") as client:
                request = client.return_value
                request.getresponse.return_value.status = 200
                request.getresponse.return_value.read.return_value = json.dumps(response).encode()
                self.assertEqual(worker.respond(self.request), self.reply)
                client.assert_called_once_with(host, timeout=48)
                method, _, body, headers = request.request.call_args.args
                self.assertEqual(method, "POST")
                self.assertNotIn(b"private", body)
                self.assertIn("fake-" + provider, headers[header])
                request.close.assert_called_once()

    def test_local_never_receives_cloud_keys_or_wildcard_aliases(self):
        with self.settings("local"), patch.object(worker.http.client, "HTTPConnection") as client:
            self.request["input"]["model"] = "unlisted"
            with self.assertRaises(KeyError):
                worker.respond(self.request)
            client.assert_not_called()
            self.request["input"]["model"] = "alias"
            request = client.return_value
            request.getresponse.return_value.status = 200
            request.getresponse.return_value.read.return_value = json.dumps(self.completion).encode()
            self.assertEqual(worker.respond(self.request), self.reply)
            client.assert_called_once_with("127.0.0.1", 12121, timeout=48)
            self.assertEqual(request.request.call_args.args[-1], {"Content-Type": "application/json"})

    def test_non_success_and_duplicate_outputs_fail_closed(self):
        with self.settings("local"), patch.object(worker.http.client, "HTTPConnection") as client:
            response = client.return_value.getresponse.return_value
            response.status = 302
            with self.assertRaises(ValueError):
                worker.respond(self.request)
            response.status = 200
            response.read.return_value = b'{"choices":[],"choices":[]}'
            with self.assertRaises(ValueError):
                worker.respond(self.request)

    def test_team_routes_ignore_worker_commands(self):
        request = {"input": {"kind": "engineering_review"}, "task": "review", "inspection": {}}
        with self.settings("local"), patch.dict(os.environ, {"FETA_REVIEW_MODEL": "alias"}), \
                patch.object(worker, "complete", return_value=json.dumps({
                    "decision": "revise", "summary": "wire", "command": "ignored",
                })):
            self.assertEqual(worker.respond(request), {"decision": "revise", "summary": "wire"})


if __name__ == "__main__":
    unittest.main()
