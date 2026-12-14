// Needs the dev database: make test starts it first.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { pool, version } from "../src/db.js";

after(() => pool.end());

test("reaches the database", async () => {
  assert.match(await version(), /^PostgreSQL /);
});
