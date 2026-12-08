import { test } from "node:test";
import assert from "node:assert/strict";
import { androidVersionCode } from "../scripts/lib/version-code.mjs";

test("Android versionCode grows with every release", () => {
  const order = ["0.1.0-beta.1", "0.1.0-beta.2", "0.1.0-beta.10", "0.1.0", "0.1.1-beta.1", "0.1.1", "0.2.0-beta.1", "1.0.0"];
  const codes = order.map(androidVersionCode);
  for (let i = 1; i < codes.length; i++) assert.ok(codes[i] > codes[i - 1], `${order[i]} must be above ${order[i - 1]}`);
  // Above Tauri's default code for the old 0.1.37 betas (0 * 1e6 + 1 * 1000 + 37).
  assert.ok(codes[0] > 1037);
  assert.ok(androidVersionCode("200.99.99") <= 2_100_000_000);
});

test("refuses versions it can't number", () => {
  for (const v of ["0.1", "0.1.0-rc.1", "0.100.0", "0.1.0-beta.99", "0.1.0-beta.0"]) assert.throws(() => androidVersionCode(v), v);
});
