// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root").
//
// 字形和印章画在 Canvas 上，不进无障碍树；这里验证左文右纸外壳的交互
// （样例切换、刻本预设、预设切换、翻叶、印匣、编辑重排与报错、编辑器光标 → 纸面定位与自动翻叶）。
// 坐标、拖章与「点纸面上的字 → 编辑器光标」的命中规则由 `src/model.rs` 的单元测试保证
// （`app.press` 只能按在控件中心，纸面中心正好是版心 / 列缝，不压字）。
import { expect, open, test } from "nsh/test";

test("mounts the sample as the ink keben edition on one leaf", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("誊录 · Tenglu");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
  expect(app.texts()).toContain("第 1 / 1 叶");
});

test("switches presets with one press", async () => {
  const app = await open(".");
  await app.press("现代整理本");
  await app.waitFor("现代整理本 · 共 2 叶 · 印 0 方");
  await app.press("影刻白文本");
  await app.waitFor("影刻白文本 · 共 1 叶 · 印 1 方");
  await app.press("古籍批校本");
  await app.waitFor("古籍批校本 · 共 1 叶 · 印 3 方");
  await app.press("刻本");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
});

test("turns leaves within the book", async () => {
  const app = await open(".");
  // 《心經》刻本只有一叶；现代整理本是两叶
  await app.press("下一叶");
  expect(app.texts()).toContain("第 1 / 1 叶");
  await app.press("现代整理本");
  await app.waitFor("第 1 / 2 叶");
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
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方 · 点纸面盖「压角章」");
  await app.press("压角章");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
});

test("relayouts as the source is edited and reports bad markup", async () => {
  const app = await open(".");
  await app.type("id:source", "{{");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("源文本有误（右侧保留上一版）")),
  );
});

test("shows the locate hint before the caret moves", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("定位：点纸面上的字，或在左侧移动光标");
});

test("follows the editor caret onto the paper and turns the leaf", async () => {
  const app = await open(".");
  // 现代整理本是两叶：点进编辑器，光标跳到文末，最后一个字在第 2 叶，纸面自动翻过去并定位
  await app.press("现代整理本");
  await app.waitFor("第 1 / 2 叶");
  await app.type("id:source", "");
  await app.keyboard.press("mod+down");
  await app.waitFor("第 2 / 2 叶");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("定位：第 2 叶 · ")),
  );
  // 回到文首：翻回第 1 叶
  await app.keyboard.press("mod+up");
  await app.waitFor("第 1 / 2 叶");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("定位：第 1 叶 · ")),
  );
});

test("pressing blank paper keeps the caret where it was", async () => {
  const app = await open(".");
  await app.press("id:paper");
  expect(app.texts()).toContain("定位：点纸面上的字，或在左侧移动光标");
});

test("switches to the Tongjian samples and opens them as the keben edition", async () => {
  const app = await open(".");
  await app.press("《通鑑・敘》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  expect(app.texts()).toContain("第 1 / 2 叶");
  await app.press("《通鑑・卷一》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  await app.press("《心經》");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
});

test("compares one Tongjian text across all four presets", async () => {
  const app = await open(".");
  await app.press("《通鑑・敘》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  await app.press("影刻白文本");
  await app.waitFor("影刻白文本 · 共 2 叶 · 印 0 方");
  await app.press("古籍批校本");
  await app.waitFor("古籍批校本 · 共 2 叶 · 印 3 方");
  await app.press("现代整理本");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("现代整理本 · 共 ") && t.endsWith("印 0 方")),
  );
  await app.press("刻本");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
});

test("turns Tongjian leaves and arms a seal there", async () => {
  const app = await open(".");
  await app.press("《通鑑・卷一》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  await app.press("下一叶");
  await app.waitFor("第 2 / 2 叶");
  await app.press("落款章");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方 · 点纸面盖「落款章」");
  // 切样例：回到第 1 叶、印匣放下
  await app.press("《通鑑・敘》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  expect(app.texts()).toContain("第 1 / 2 叶");
});

test("loads the new sample into the editor and follows its caret", async () => {
  const app = await open(".");
  await app.press("《通鑑・卷一》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  await app.type("id:source", "");
  await app.keyboard.press("mod+down");
  await app.waitFor("第 2 / 2 叶");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("定位：第 2 叶 · ")),
  );
  await app.keyboard.press("mod+up");
  await app.waitFor("第 1 / 2 叶");
});
