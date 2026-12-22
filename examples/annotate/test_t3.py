import base64
import unittest
from unittest.mock import AsyncMock

from aiohttp import web
from aiohttp.test_utils import TestClient, TestServer
from t3 import Bridge


class Handoff(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.thread = {
            "threadId": "one",
            "projectId": "project",
            "title": "Same name",
            "updatedAt": "2026-12-01T00:00:00Z",
        }
        self.sent = []

        async def call(tool, args):
            if tool == "t3_project_list":
                return {"projects": [{"id": "project", "title": "Example"}]}
            if tool == "t3_thread_list":
                if args["cursor"]:
                    return {"threads": [dict(self.thread, threadId="two")]}
                return {
                    "nextCursor": 1,
                    "threads": [
                        self.thread,
                        dict(self.thread, threadId="question", waitingForInput=True),
                        dict(self.thread, threadId="readonly", readOnly=True),
                        dict(
                            self.thread,
                            threadId="child",
                            relationshipToParent="subagent",
                        ),
                        dict(self.thread, threadId="old", archivedAt="yesterday"),
                    ],
                }
            if tool == "t3_attachment_prepare_upload":
                self.assertEqual(args["upload"]["sizeBytes"], 3)
                return {"attachmentId": "image-id", "relativeUrl": "/upload"}
            self.sent.append((tool, args))
            return {}

        self.bridge = Bridge(call, AsyncMock())
        app = web.Application()
        app.router.add_get("/targets", self.bridge.targets)
        app.router.add_post("/capture", self.bridge.capture)
        self.client = TestClient(TestServer(app))
        await self.client.start_server()
        self.addAsyncCleanup(self.client.close)
        self.headers = {"Authorization": "Bearer " + self.bridge.token}
        self.body = {"target": "two", "text": "synthetic", "files": []}

    async def post(self):
        return await self.client.post("/capture", headers=self.headers, json=self.body)

    async def test_auth_and_explicit_selection(self):
        self.assertEqual((await self.client.get("/targets")).status, 401)
        self.assertEqual(
            (await self.client.post("/capture", json=self.body)).status, 401
        )
        self.assertEqual((await self.post()).status, 409)
        response = await self.client.get("/targets", headers=self.headers)
        self.assertEqual([row["id"] for row in await response.json()], ["one", "two"])
        self.assertFalse(self.sent)
        self.body["files"] = [
            {
                "mime": "image/png",
                "name": "sheet.png",
                "uri": "data:image/png;base64," + base64.b64encode(b"png").decode(),
            }
        ]
        self.assertEqual((await self.post()).status, 200)
        self.bridge.upload.assert_awaited_once_with("/upload", b"png", "image/png")
        [(tool, args)] = self.sent
        self.assertEqual(tool, "t3_thread_send_attachments")
        self.assertEqual(args["attachments"][0]["id"], "image-id")
        self.assertEqual(args["threadId"], "two")
        self.assertEqual(args["message"], "synthetic")

    async def test_recheck_and_text_only(self):
        await self.client.get("/targets", headers=self.headers)
        self.thread["waitingForInput"] = True
        self.assertEqual((await self.post()).status, 409)
        self.assertFalse(self.sent)
        self.thread["waitingForInput"] = False
        self.assertEqual((await self.post()).status, 200)
        self.assertEqual(self.sent[0][0], "t3_thread_send")
        self.bridge.upload.assert_not_awaited()
