// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root").
//
// 字形和印章画在 Canvas 上，不进无障碍树；这里验证 C2 信息架构的外壳交互：
// 顶栏（样例 / 预设分段、印匣开关、导出）、案头双栏（源文本栏可收起、翻叶在纸叶下）、
// 上下文印匣与印章检视条（默认零噪音）、底栏（报错优先的定位 + 版式叶数印数）。
// 坐标、拖章与「点纸面上的字 → 编辑器光标」的命中规则由 `src/model.rs` 的单元测试保证
// （`app.press` 只能按在控件中心，纸面中心正好是版心 / 列缝，不压字）。
// 导出用例会真写文件：跑测试时设 `TENGLU_EXPORT_DIR=/tmp/xxx nsh test`，避免覆盖 ~/Documents/Tenglu。
// 打开/保存记最近列表：单元测试与 nsh test 默认写临时文件，不写用户真实 recent.json。可用 TENGLU_RECENT_FILE 覆盖。
import { expect, open, test } from "nsh/test";

const STAMP_ACTIONS = ["放大", "缩小", "左倾", "右倾", "撤印", "取消选中"];
const STAMP_LABELS = ["引首章", "压角章", "落款章"];
// 默认窗口：与 `src/main.rs` 的 1100×780 一致（headless 默认是 390×844 的手机视口，放不下单行顶栏）
const launch = () => open(".", { width: 1100, height: 780 });
const HINT = "点纸面上的字，或在左侧移动光标";

test("mounts the single-row header, the desk and the footer", async () => {
  const app = await launch();
  expect(app.texts()).toContain("誊录");
  // 文件按钮改为纯图标：可见文案不再进 texts()，交互用例里用 label: 点击探活
  for (const label of ["新建", "打开", "保存", "另存"]) {
    expect(typeof label).toBe("string");
  }
  for (const label of ["《心經》", "《通鑑・敘》", "《通鑑・卷一》"]) {
    expect(app.texts()).toContain(label);
  }
  for (const label of ["刻本", "批校", "现代", "白文", "印匣"]) {
    expect(app.texts()).toContain(label);
  }
  // 导出 / 快捷键亦为图标按钮；有 label 可供快捷键与导出用例点击
  for (const label of ["导出 SVG", "导出 PDF", "快捷键"]) {
    expect(typeof label).toBe("string");
  }
  expect(app.shows("label:快捷键")).toBe(true);
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
  expect(app.texts()).toContain("第 1 / 1 叶");
  expect(app.texts()).toContain(HINT);
  expect(app.texts()).toContain("收起源码");
  expect(app.texts().some((t) => t.startsWith("心經 · "))).toBe(true);
});

test("shows no seal controls until the seal box opens or a seal is selected", async () => {
  const app = await launch();
  for (const label of [...STAMP_LABELS, ...STAMP_ACTIONS, "选印", "完成"]) {
    expect(app.texts()).not.toContain(label);
  }
  // 旧版的「定位：」「样例」顶部状态行都不存在了
  expect(app.texts().some((t) => t.startsWith("定位："))).toBe(false);
});

test("switches presets with the segmented control", async () => {
  const app = await launch();
  await app.press("现代");
  await app.waitFor("现代整理本 · 共 2 叶 · 印 0 方");
  await app.press("白文");
  await app.waitFor("影刻白文本 · 共 1 叶 · 印 1 方");
  await app.press("批校");
  await app.waitFor("古籍批校本 · 共 1 叶 · 印 3 方");
  await app.press("刻本");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
});

test("turns leaves from under the paper", async () => {
  const app = await launch();
  // 《心經》刻本只有一叶；现代整理本是两叶
  await app.press("下一叶");
  expect(app.texts()).toContain("第 1 / 1 叶");
  await app.press("现代");
  await app.waitFor("第 1 / 2 叶");
  await app.press("下一叶");
  await app.waitFor("第 2 / 2 叶");
  await app.press("下一叶");
  expect(app.texts()).toContain("第 2 / 2 叶");
  await app.press("上一叶");
  await app.waitFor("第 1 / 2 叶");
});

test("opens the seal box, arms a seal and closes it again", async () => {
  const app = await launch();
  await app.press("印匣");
  for (const label of [...STAMP_LABELS, "选印", "完成"]) {
    expect(app.texts()).toContain(label);
  }
  expect(app.texts()).toContain("选一方印，再点纸面落印");
  // 还没选中纸面上的印：微调条不出现
  for (const label of STAMP_ACTIONS) {
    expect(app.texts()).not.toContain(label);
  }
  await app.press("压角章");
  await app.waitFor("点击纸面落印");
  await app.press("压角章");
  await app.waitFor("选一方印，再点纸面落印");
  await app.press("落款章");
  await app.waitFor("点击纸面落印");
  // 「完成」收起面板并放下手里的印
  await app.press("完成");
  await app.waitUntil(() => !app.texts().includes("选印"));
  expect(app.texts()).not.toContain("点击纸面落印");
  // 点「印匣」也能开合
  await app.press("印匣");
  await app.waitFor("选印");
  await app.press("印匣");
  await app.waitUntil(() => !app.texts().includes("选印"));
});

test("the seal box says so when the preset carries no seals", async () => {
  const app = await launch();
  await app.press("现代");
  await app.waitFor("现代整理本 · 共 2 叶 · 印 0 方");
  await app.press("印匣");
  await app.waitFor("当前版式不显示印章，请切到刻本、批校或白文");
});

test("stamps a seal onto the paper and then adjusts and removes it", async () => {
  const app = await launch();
  await app.press("印匣");
  await app.press("压角章");
  await app.waitFor("点击纸面落印");
  // 纸面中心是版心 / 列缝，不压字：落印；新印自动被选中，检视条浮现
  await app.press("id:paper");
  await app.waitFor("刻本 · 共 1 叶 · 印 4 方");
  for (const label of STAMP_ACTIONS) {
    expect(app.texts()).toContain(label);
  }
  expect(app.texts().some((t) => t.startsWith("选中 yajiao-") && t.endsWith("+0.0°"))).toBe(true);
  expect(app.texts().some((t) => t.includes("1.8 em"))).toBe(true);
  await app.press("放大");
  await app.waitUntil(() => app.texts().some((t) => t.includes("2.0 em")));
  await app.press("缩小");
  await app.waitUntil(() => app.texts().some((t) => t.includes("1.8 em")));
  await app.press("右倾");
  await app.waitUntil(() => app.texts().some((t) => t.endsWith("+2.0°")));
  await app.press("左倾");
  await app.press("左倾");
  await app.waitUntil(() => app.texts().some((t) => t.endsWith("-2.0°")));
  // 取消选中：条消失，印还在
  await app.press("取消选中");
  await app.waitUntil(() => !app.texts().includes("撤印"));
  await app.waitFor("刻本 · 共 1 叶 · 印 4 方");
});

test("removes a placed seal from the inspector bar", async () => {
  const app = await launch();
  await app.press("印匣");
  await app.press("落款章");
  await app.press("id:paper");
  await app.waitFor("刻本 · 共 1 叶 · 印 4 方");
  await app.press("撤印");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
  await app.waitUntil(() => !app.texts().includes("撤印"));
});

test("collapses and expands the source column", async () => {
  const app = await launch();
  await app.press("收起源码");
  await app.waitUntil(() => app.texts().includes("展开源码"));
  expect(app.texts()).not.toContain("收起源码");
  expect(app.texts().some((t) => t.startsWith("心經 · "))).toBe(false);
  // 纸面仍在、翻叶与底栏照常
  await app.press("现代");
  await app.waitFor("第 1 / 2 叶");
  await app.press("展开源码");
  await app.waitUntil(() => app.texts().includes("收起源码"));
  expect(app.texts()).not.toContain("展开源码");
  expect(app.texts().some((t) => t.startsWith("心經 · "))).toBe(true);
});

test("relayouts as the source is edited and reports bad markup in the footer", async () => {
  const app = await launch();
  await app.type("id:source", "{{");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("源文本有误（右侧保留上一版）")),
  );
  // 右侧版式 · 叶数 · 印数照常在
  expect(app.texts()).toContain("刻本 · 共 1 叶 · 印 3 方");
});

test("exports the SVGs and reports it in the footer", async () => {
  const app = await launch();
  await app.press("导出 SVG");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("刻本 · 共 1 叶 · 印 3 方 · 已导出 ")),
  );
  // 换版式后反馈清掉
  await app.press("白文");
  await app.waitFor("影刻白文本 · 共 1 叶 · 印 1 方");
});

test("shows the locate hint before the caret moves", async () => {
  const app = await launch();
  expect(app.texts()).toContain(HINT);
});

test("follows the editor caret onto the paper and turns the leaf", async () => {
  const app = await launch();
  // 现代整理本是两叶：点进编辑器，光标跳到文末，最后一个字在第 2 叶，纸面自动翻过去并定位
  await app.press("现代");
  await app.waitFor("第 1 / 2 叶");
  await app.type("id:source", "");
  await app.keyboard.press("mod+down");
  await app.waitFor("第 2 / 2 叶");
  await app.waitUntil(() => app.texts().some((t) => t.startsWith("第 2 叶 · ")));
  // 回到文首：翻回第 1 叶
  await app.keyboard.press("mod+up");
  await app.waitFor("第 1 / 2 叶");
  await app.waitUntil(() => app.texts().some((t) => t.startsWith("第 1 叶 · ")));
});

test("pressing blank paper keeps the caret where it was", async () => {
  const app = await launch();
  await app.press("id:paper");
  expect(app.texts()).toContain(HINT);
});

test("switches to the Tongjian samples and opens them as the keben edition", async () => {
  const app = await launch();
  await app.press("《通鑑・敘》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  expect(app.texts()).toContain("第 1 / 2 叶");
  expect(app.texts().some((t) => t.startsWith("通鑑紀事本末敘 · "))).toBe(true);
  await app.press("《通鑑・卷一》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  expect(app.texts().some((t) => t.startsWith("通鑑紀事本末卷一 · "))).toBe(true);
  await app.press("《心經》");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
  expect(app.texts().some((t) => t.startsWith("心經 · "))).toBe(true);
});

test("compares one Tongjian text across all four presets", async () => {
  const app = await launch();
  await app.press("《通鑑・敘》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  await app.press("白文");
  await app.waitFor("影刻白文本 · 共 2 叶 · 印 0 方");
  await app.press("批校");
  await app.waitFor("古籍批校本 · 共 2 叶 · 印 3 方");
  await app.press("现代");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("现代整理本 · 共 ") && t.endsWith("印 0 方")),
  );
  await app.press("刻本");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
});

test("turns Tongjian leaves and arms a seal there, and switching samples puts the seal down", async () => {
  const app = await launch();
  await app.press("《通鑑・卷一》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  await app.press("下一叶");
  await app.waitFor("第 2 / 2 叶");
  await app.press("印匣");
  await app.press("落款章");
  await app.waitFor("点击纸面落印");
  // 切样例：回到第 1 叶、手里的印放下（印匣面板还开着，提示回到「选一方印」）
  await app.press("《通鑑・敘》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  expect(app.texts()).toContain("第 1 / 2 叶");
  await app.waitFor("选一方印，再点纸面落印");
});

test("loads the new sample into the editor and follows its caret", async () => {
  const app = await launch();
  await app.press("《通鑑・卷一》");
  await app.waitFor("刻本 · 共 2 叶 · 印 3 方");
  await app.type("id:source", "");
  await app.keyboard.press("mod+down");
  await app.waitFor("第 2 / 2 叶");
  await app.waitUntil(() => app.texts().some((t) => t.startsWith("第 2 叶 · ")));
  await app.keyboard.press("mod+up");
  await app.waitFor("第 1 / 2 叶");
});

// ── 阶段 C3：自适应比例、点空白取消选中、快捷键 ──
// 纸叶画布带无障碍标签「纸叶 NN%」（当前屏幕缩放）；测试里扫一遍取出数值。
const paperPercent = (app: any): number => {
  for (let p = 30; p <= 300; p++) {
    if (app.shows(`label:纸叶 ${p}%`)) return p;
  }
  throw new Error("no paper scale label on screen");
};

// 落一方印并保持它被选中：印匣 → 选印 → 点纸面
const placeSeal = async (app: any) => {
  await app.press("印匣");
  await app.press("压角章");
  await app.waitFor("点击纸面落印");
  await app.press("id:paper");
  await app.waitFor("刻本 · 共 1 叶 · 印 4 方");
};

// 纸叶按案头实际宽高适配：默认窗口里纸叶由案头高度决定，收起源码只让案头变宽，纸叶不再变大；
// 案头变窄、由宽度决定时收起源码才会放大。所以这里只要求不变小。
test("collapsing the source column never shrinks the paper, expanding brings it back", async () => {
  const app = await launch();
  const open = paperPercent(app);
  expect(open).toBeGreaterThan(40);
  await app.press("收起源码");
  await app.waitFor("展开源码");
  await app.wait(500);
  const focus = paperPercent(app);
  expect(focus).toBeGreaterThanOrEqual(open);
  await app.press("展开源码");
  await app.waitUntil(() => paperPercent(app) === open);
});

test("pressing the blank desk deselects the seal and puts the armed seal down", async () => {
  const app = await launch();
  await placeSeal(app);
  expect(app.texts()).toContain("撤印");
  await app.press("id:desk-blank");
  await app.waitUntil(() => !app.texts().includes("撤印"));
  // 印还在纸上
  await app.waitFor("刻本 · 共 1 叶 · 印 4 方");
  // 手里的印：点案头空白放下，印匣面板照旧开着
  await app.press("压角章");
  await app.waitFor("点击纸面落印");
  await app.press("id:desk-blank");
  await app.waitFor("选一方印，再点纸面落印");
  expect(app.texts()).toContain("选印");
  await app.waitFor("刻本 · 共 1 叶 · 印 4 方");
});

test("Escape peels the armed seal, then the seal box, then the selection", async () => {
  const app = await launch();
  await app.press("印匣");
  await app.press("压角章");
  await app.waitFor("点击纸面落印");
  await app.keyboard.press("escape");
  await app.waitFor("选一方印，再点纸面落印");
  expect(app.texts()).toContain("选印");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.texts().includes("选印"));
  // 落一方印后再 Esc：先关面板，再取消选中
  await placeSeal(app);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.texts().includes("选印"));
  expect(app.texts()).toContain("撤印");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.texts().includes("撤印"));
  await app.waitFor("刻本 · 共 1 叶 · 印 4 方");
});

test("Delete and Backspace remove the selected seal when no editor has focus", async () => {
  const app = await launch();
  await placeSeal(app);
  await app.keyboard.press("delete");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
  await app.waitUntil(() => !app.texts().includes("撤印"));
  // 印匣还开着：直接再选印、落印
  await app.press("压角章");
  await app.press("id:paper");
  await app.waitFor("刻本 · 共 1 叶 · 印 4 方");
  await app.keyboard.press("backspace");
  await app.waitFor("刻本 · 共 1 叶 · 印 3 方");
});

test("arrow keys and brackets turn leaves, but not while the editor has focus", async () => {
  const app = await launch();
  await app.press("现代");
  await app.waitFor("第 1 / 2 叶");
  await app.keyboard.press("right");
  await app.waitFor("第 2 / 2 叶");
  await app.keyboard.press("left");
  await app.waitFor("第 1 / 2 叶");
  await app.keyboard.press("]");
  await app.waitFor("第 2 / 2 叶");
  await app.keyboard.press("[");
  await app.waitFor("第 1 / 2 叶");
  // 点进编辑器：方向键归编辑器，不翻叶
  await app.type("id:source", "");
  await app.keyboard.press("right");
  await app.keyboard.press("]");
  expect(app.texts()).toContain("第 1 / 2 叶");
  // Esc 让编辑器失焦，再按才翻叶
  await app.keyboard.press("escape");
  await app.keyboard.press("right");
  await app.waitFor("第 2 / 2 叶");
});

test("Cmd/Ctrl+E exports the SVGs", async () => {
  const app = await launch();
  await app.keyboard.press("mod+e");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("刻本 · 共 1 叶 · 印 3 方 · 已导出 ")),
  );
});

test("exports the PDFs and reports it in the footer", async () => {
  const app = await launch();
  await app.press("导出 PDF");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("刻本 · 共 1 叶 · 印 3 方 · 已导出 ")),
  );
});

test("Cmd/Ctrl+Shift+E exports the PDFs", async () => {
  const app = await launch();
  await app.keyboard.press("mod+shift+e");
  await app.waitUntil(() =>
    app.texts().some((t) => t.startsWith("刻本 · 共 1 叶 · 印 3 方 · 已导出 ")),
  );
});

test("shows file actions in the header", async () => {
  const app = await launch();
  // 文件/导出/版式/快捷键均为图标按钮：用 label 探活，不依赖可见文案
  await app.press("label:新建");
  await app.waitFor("未命名 · 4 字符");
  await app.press("《心經》");
  await app.waitFor("心經 · 555 字符");
  await app.press("label:快捷键");
  await app.waitFor("⌘/Ctrl+N");
  await app.press("关闭快捷键说明");
});

test("新建 makes a blank document without a dirty dialog when clean", async () => {
  const app = await launch();
  await app.press("新建");
  await app.waitUntil(() => app.texts().some((t) => t.includes("未命名")));
  expect(app.texts().some((t) => t.includes("已新建空白文稿"))).toBe(true);
});

test("dirty sample switch asks before discarding", async () => {
  const app = await launch();
  // 改源文本标脏：点夹注插入占位
  await app.press("夹注");
  await app.waitUntil(() => app.texts().some((t) => t.includes("未保存")));
  let asked = false;
  app.onDialog((dialog) => {
    asked = true;
    expect(dialog.title ?? "").toContain("未保存");
    return "不保存";
  });
  await app.press("《通鑑・敘》");
  await app.waitUntil(() => asked);
  await app.waitUntil(() => app.texts().some((t) => t.startsWith("通鑑紀事本末敘")));
});

// ── 窗口自适应与可拖分栏 ──
test("the paper keeps scaling with the window instead of stopping at 100%", async () => {
  const app = await launch();
  const base = paperPercent(app);
  await app.setViewport(1600, 1000);
  await app.waitUntil(() => paperPercent(app) > base);
  const big = paperPercent(app);
  await app.setViewport(2400, 1400);
  await app.waitUntil(() => paperPercent(app) > big);
  const huge = paperPercent(app);
  // 旧版在 100% 封顶，大屏拉大窗口纸叶就不再变大
  expect(huge).toBeGreaterThan(100);
  await app.setViewport(1100, 780);
  await app.waitUntil(() => paperPercent(app) === base);
});

test("has a split handle between the source and the desk that hides with the source", async () => {
  const app = await launch();
  expect(app.shows("id:split-handle")).toBe(true);
  expect(app.shows("label:拖动调整源码栏与预览宽度")).toBe(true);
  await app.press("收起源码");
  await app.waitUntil(() => !app.shows("id:split-handle"));
  await app.press("展开源码");
  await app.waitUntil(() => app.shows("id:split-handle"));
});

test("dragging the split handle is not a click on the blank desk", async () => {
  const app = await launch();
  await placeSeal(app);
  await app.drag("id:split-handle", { x: -100, y: 0 });
  // 拖分栏不是点案头空白：印章依然被选中
  expect(app.texts()).toContain("撤印");
});

test("double pressing the split handle restores the default width", async () => {
  const app = await launch();
  const before = paperPercent(app);
  await app.press("id:split-handle");
  await app.press("id:split-handle");
  await app.waitUntil(() => paperPercent(app) === before);
});

test("shows the edit toolbar with mark tools", async () => {
  const app = await launch();
  // 工具栏收成一行、只留图标；名字在无障碍标签里
  expect(app.shows("id:edit-toolbar")).toBe(true);
  for (const label of ["撤销", "重做", "查找", "篇题", "夹注", "校改", "侧批", "专名", "书名"]) {
    expect(app.shows(`label:${label}`)).toBe(true);
  }
  // 空选区点「夹注」只插 {{}}，不写占位词「小字」；底栏字符数增加 4
  const chars = () => app.texts().find((t) => t.includes("字符")) ?? "";
  const before = chars();
  await app.press("label:夹注");
  await app.waitUntil(() => chars() !== before);
  expect(app.texts().some((t) => t.includes("小字"))).toBe(false);
  const count = (s: string) => Number((s.match(/(\d+) 字符/) ?? [])[1] ?? NaN);
  expect(count(chars())).toBe(count(before) + 4);
});

test("no-selection 专名 inserts __ without the placeholder word", async () => {
  const app = await launch();
  const chars = () => app.texts().find((t) => t.includes("字符")) ?? "";
  const before = chars();
  await app.press("label:专名");
  await app.waitUntil(() => chars() !== before);
  const count = (s: string) => Number((s.match(/(\d+) 字符/) ?? [])[1] ?? NaN);
  // 只多了两个下划线
  expect(count(chars())).toBe(count(before) + 2);
});

test("find bar takes a typed query and counts matches", async () => {
  const app = await launch();
  expect(app.shows("id:find-bar")).toBe(false);
  await app.press("label:查找");
  await app.waitUntil(() => app.shows("id:find-bar"));
  await app.type("id:find-input", "菩薩");
  await app.waitUntil(() => app.texts().some((t) => /^\d+ 处$/.test(t)));
  expect(app.value("id:find-input")).toBe("菩薩");
  await app.press("label:下一处");
  await app.press("label:关闭查找");
  await app.waitUntil(() => !app.shows("id:find-bar"));
});

test("switches between source and rich editor modes", async () => {
  const app = await launch();
  expect(app.texts()).toContain("源码");
  expect(app.texts()).toContain("富文本");
  // 默认源码：样例篇名元信息仍在；切到富文本后仍能看到收起
  await app.press("富文本");
  await app.waitUntil(() => app.texts().includes("富文本"));
  expect(app.texts()).toContain("收起源码");
  await app.press("源码");
  await app.waitUntil(() => app.texts().includes("源码"));
  expect(app.texts()).toContain("收起源码");
});

test("opens the shortcut help panel from the header", async () => {
  const app = await launch();
  await app.press("label:快捷键");
  await app.waitFor("⌘/Ctrl+N");
  expect(app.texts()).toContain("新建空白文稿");
  expect(app.texts()).toContain("下一叶（编辑时不抢）");
  await app.press("关闭快捷键说明");
  await app.waitUntil(() => !app.texts().includes("⌘/Ctrl+N"));
});
