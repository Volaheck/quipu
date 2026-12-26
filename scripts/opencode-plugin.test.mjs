// What the OpenCode plugin sends to the hook. Run: node --test scripts/opencode-plugin.test.mjs
// The events have the shapes OpenCode 2.6.4 sends.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

const HERE = "/Users/me/acme";
const source = (await readFile(new URL("../src/data/opencode-plugin.js", import.meta.url), "utf8"))
  .replace(/^import .*$/gm, "")
  .replace("export default Plugin.define(", "return (")
  .replace("__QUIPU_BIN__", '"quipu"')
  .replace("__QUIPU_SPACE__", '"personal"');

/** The payloads the hook gets for these events. */
async function sent(events, get) {
  const payloads = [];
  const spawn = () => ({
    on() {},
    unref() {},
    stdin: { on() {}, end: (text) => payloads.push(JSON.parse(text)) },
  });
  let finished;
  const done = new Promise((resolve) => { finished = resolve; });
  async function* stream() {
    yield* events;
    finished();
  }
  const plugin = new Function("spawn", source)(spawn);
  const stop = await plugin.setup({ event: { subscribe: stream }, session: { get } });
  await done;
  stop();
  return payloads.map(({ hook_event_name, cwd }) => [hook_event_name, cwd]);
}

const noAnswer = async () => { throw new Error("no such session"); };
const event = (type, data = {}, directory) => ({
  type,
  data: { sessionID: "ses_1", ...data },
  ...(directory && { location: { directory } }),
});
const prompt = (directory) =>
  event("session.inbox.enqueued", { item: { type: "user", payload: { text: "hello" } } }, directory);
const end = event("session.execution.succeeded");

test("a new session keeps the folder it was made in", async () => {
  const created = event("session.created", { location: { directory: HERE } });
  assert.deepEqual(await sent([created, end], noAnswer), [["Stop", HERE]]);
});

test("a session that goes on after a restart takes the folder from its prompt", async () => {
  const payloads = await sent([prompt(HERE), end, end], noAnswer);
  assert.deepEqual(payloads, [["UserPromptSubmit", HERE], ["Stop", HERE], ["Stop", HERE]]);
});

test("a turn that only ends takes the folder from OpenCode", async () => {
  const asked = [];
  const get = async (query) => {
    asked.push(query);
    return { id: query.sessionID, location: { directory: HERE } };
  };
  const failed = event("session.execution.failed");
  assert.deepEqual(await sent([failed, end], get), [["Stop", HERE], ["Stop", HERE]]);
  assert.deepEqual(asked, [{ sessionID: "ses_1" }], "asked once");
});

test("a session that moved is told by its new folder", async () => {
  const payloads = await sent([prompt(HERE), prompt("/Users/me/other"), end], noAnswer);
  assert.deepEqual(payloads.at(-1), ["Stop", "/Users/me/other"]);
});

test("an unknown folder is sent as unknown, so the hook refuses it", async () => {
  assert.deepEqual(await sent([end], noAnswer), [["Stop", ""]]);
  assert.deepEqual(await sent([end], undefined), [["Stop", ""]]);
  assert.deepEqual(await sent([end], () => new Promise(() => {})), [["Stop", ""]], "no answer in time");
});
