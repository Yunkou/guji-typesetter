// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root").
//
// 字形和印章画在 Canvas 上，不进无障碍树；这里验证左文右纸外壳的交互
// （预设切换、翻叶、印匣、编辑重排与报错）。坐标与拖章规则由
// `src/model.rs` 的单元测试保证。
import { expect, open, test } from "nsh/test";

test("mounts the sample as the annotated edition", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("誊录 · Tenglu");
  await app.waitFor("古籍批校本 · 共 2 叶 · 印 3 方");
  expect(app.texts()).toContain("第 1 / 2 叶");
});

test("switches presets with one press", async () => {
  const app = await open(".");
  await app.press("现代整理本");
  await app.waitFor("现代整理本 · 共 2 叶 · 印 0 方");
  await app.press("影刻白文本");
  await app.waitFor("影刻白文本 · 共 2 叶 · 印 1 方");
  await app.press("古籍批校本");
  await app.waitFor("古籍批校本 · 共 2 叶 · 印 3 方");
});

test("turns leaves within the book", async () => {
  const app = await open(".");
  await app.press("下一叶");
  await app.waitFor("第 2 / 2 叶");
  await app.press("下一叶");
  expect(app.texts()).toContain("第 2 / 2 叶");
  await app.press("上一叶");
  await app.waitFor("第 1 / 2 叶");
});

test("arms a seal from the stamp box", async () => {
  const app = await open(".");
  await app.press("压角章");
  await app.waitFor("古籍批校本 · 共 2 叶 · 印 3 方 · 点纸面盖「压角章」");
  await app.press("压角章");
  await app.waitFor("古籍批校本 · 共 2 叶 · 印 3 方");
});

test("relayouts as the source is edited and reports bad markup", async () => {
  const app = await open(".");
  await app.type("id:source", "{{");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("源文本有误（右侧保留上一版）")),
  );
});
