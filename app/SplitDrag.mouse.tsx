// 分栏拖拽的真鼠标用例：headless 的 `drag` 是手指（触摸）而不是鼠标，不会触发
// `onMouseMove`，所以这个文件不叫 `*.test.tsx`（`nsh test` 默认不跑它）。
// 要在 macOS 开发宿主上用系统合成的真鼠标事件跑：
//   cd app && cp SplitDrag.mouse.tsx SplitDrag.test.tsx \
//     && nsh test SplitDrag.test.tsx --target macos; rm -f SplitDrag.test.tsx
// 宿主的合成拖拽每次只送出约 20pt 的位移（两帧的鼠标移动），所以这里用多次小拖拽累加。
import { expect, open, test } from "nsh/test";

const paperPercent = (app: any): number => {
  for (let p = 30; p <= 300; p++) {
    if (app.shows(`label:纸叶 ${p}%`)) return p;
  }
  throw new Error("no paper scale label on screen");
};

test("dragging the split handle with the mouse resizes the desk and the paper follows", async () => {
  const app = await open(".", { width: 1100, height: 780 });
  // 窄窗口：纸叶由案头宽度决定，分栏一动纸叶比例就跟着变
  await app.setViewport(900, 1200);
  await app.waitFor("id:split-handle");
  await app.wait(500);
  const base = paperPercent(app);
  // 向右拖：源码栏变宽，案头变窄，纸叶变小
  for (let i = 0; i < 5; i++) await app.drag("id:split-handle", { x: 40, y: 0 });
  await app.waitUntil(() => paperPercent(app) < base);
  const narrow = paperPercent(app);
  // 拖到头也不会把任何一侧挤没：纸叶还在、分隔条还在
  for (let i = 0; i < 12; i++) await app.drag("id:split-handle", { x: 40, y: 0 });
  expect(app.shows("id:split-handle")).toBe(true);
  expect(paperPercent(app)).toBeGreaterThanOrEqual(30);
  // 向左拖回去：案头变宽，纸叶变大
  for (let i = 0; i < 25; i++) await app.drag("id:split-handle", { x: -40, y: 0 });
  await app.waitUntil(() => paperPercent(app) > narrow);
});
