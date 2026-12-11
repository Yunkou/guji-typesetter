// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root").
//
// 字形画在 Canvas 上，不进无障碍树，所以这里只验证挂载。竖排坐标由
// `crates/engine` 的单元测试保证。
import { expect, open, test } from "nsh/test";

test("mounts the page", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("誊录 · Tenglu");
});
