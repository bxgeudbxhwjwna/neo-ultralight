# 接入 LiquidBounce-Addon-Ultralight 缺口清单

目标链路：

```
LiquidBounce theme (Svelte)
  → LiquidBounce-Addon-Ultralight (UltralightBrowser.kt)
  → ultralight-java-reborn (JNI)
  → neo-ultralight (Rust / QuickJS + litehtml)
```

对比对象：

- `C:\Users\Administrator\Desktop\LiquidBounce-Addon-Ultralight`
- `C:\Users\Administrator\Desktop\ultralight-java-reborn`
- 本仓库 `neo-ultralight`

按"没有它游戏 UI 就直接不工作"到"影响体验"排序。以下各节保留接入前的问题背景；当前实现状态以各节开头的标注为准。

## P0 — 没有就跑不起来

### 1. 浏览器 DOM 全局（致命）

**当前状态：已提供轻量 DOM，不等于完整浏览器 DOM。** `src/browser.rs` 和 `src/browser_bootstrap.js` 在启用 `html + javascript` 后向 QuickJS 注入 `window`/`document`、事件、节点、计时器和宿主 API。节点、文本、属性、样式、基础选择器及 `innerHTML`/`textContent` 修改会写回 litehtml 并使 View 重绘；litehtml 持有原生节点所有权，JS 引用在导航前保持有效。`ulUpdate()` 驱动 `setTimeout`、`setInterval` 和 `requestAnimationFrame`，鼠标与键盘输入会经过 hit-test/焦点后派发 DOM 事件。

当前范围包括 `EventTarget`、捕获/目标/冒泡事件、`Node`/`Element`/`HTMLElement`、`classList`、内联 `style`、`location`/`history`、媒体元素构造器、`console`、`performance.now`、`TextEncoder`/`TextDecoder`、`atob`/`btoa`、`URL`/`URLSearchParams`、`DataTransfer`/`File` 等。它只覆盖常见 UI 所需子集，不保证完整 Svelte 或任意网页兼容；标准布局相关的表单编辑、完整 `innerText` 渲染语义、完整 CSS 选择器和浏览器生命周期仍有限制。CORS 不属于这一轻量 DOM 的限制范围。

接入前的问题是：`src/javascript.rs` 只提供 `JSGlobalContextCreate*` + `JSEvaluateScript`，从未往 globalThis 注入任何 DOM；`src/view.rs` 创建 context 时也是裸 QuickJS。

而 Addon 的 `UltralightBrowser.kt` 在 `onWindowObjectReady` 里立即执行：

- `URL_SCRIPT`：`history.pushState / replaceState`、`location.href`、`addEventListener('hashchange' | 'popstate')`、`console.debug`
- `DRAG_SCRIPT`：`addEventListener('mousedown' | 'mousemove' | 'mouseup', …, true)`、`event.target instanceof Element`、`target.closest('[draggable="true"]')`、`new DragEvent`、`new DataTransfer`、`document.elementFromPoint`、`event.stopImmediatePropagation`
- `MEDIA_ELEMENTS_SCRIPT`：`window['HTMLMediaElement' | 'HTMLAudioElement' | 'HTMLVideoElement'] = class extends HTMLElement {}`
- `DROP_SCRIPT`（`filesDropped`）：`atob`、`Uint8Array`、`new File([bytes], name, …)`、`DataTransfer.items.add`、`DragEvent`、`document.documentElement`

接入前全部缺失（仓库内 grep 均为 0）：

```text
window / document / console / location / history / navigator / screen
addEventListener / removeEventListener / dispatchEvent
Event / CustomEvent / MouseEvent / KeyboardEvent / DragEvent / DataTransfer
Element / HTMLElement / Node / NodeList / DOMTokenList / classList
getElementById / querySelector(All) / elementFromPoint / closest / matches
getComputedStyle / MutationObserver / ResizeObserver / IntersectionObserver
requestAnimationFrame / cancelAnimationFrame
setTimeout / setInterval / clearTimeout / clearInterval
performance.now / atob / btoa
File / Blob / FileReader / FormData
URL / URLSearchParams / TextEncoder / TextDecoder / EventTarget
```

注意：QuickJS 自带 `Uint8Array / Promise / Symbol / BigInt / Map / Set / JSON / Math`，但**没有** `setTimeout / console / atob / TextEncoder / performance` 这类宿主 API——这些都要 neo-ultralight 自己用 rquickjs 注入。

### 2. Svelte 运行时依赖（致命）

LiquidBounce 的 theme 是 Svelte（见 `UltralightBrowser.kt` 的 media 注释、`Module.svelte` 的 `contextmenu` listener）。Svelte client runtime 硬依赖：

- `document.createElement / createTextNode / createComment / createDocumentFragment`
- `Element.prototype` 上的 `classList`、`dataset`、`style`、`setAttribute / removeAttribute`、`appendChild / removeChild / insertBefore`、`textContent / innerHTML`
- `requestAnimationFrame`（scheduler 核心）、`queueMicrotask`（QuickJS 有）
- `MutationObserver`（Svelte transition/animation）
- `AbortController / AbortSignal`（Svelte effect teardown）
- `CustomEvent`、`Event`，bubbling + capture 的完整事件流
- `getComputedStyle`（transitions）
- `CSSStyleDeclaration`（`element.style.xxx = ...`、`setProperty`）

neo-ultralight 的 litehtml 是 C++ 的，**DOM 不在 JS 里**——需要把 litehtml 节点树桥接成 JS 对象（write-through 回 litehtml，并触发 invalidate）。这是最大的工作量。

### 3. GPUDriver 后端不匹配（致命）

Addon 的 `UltralightGpuDriver.kt` 期望 Ultralight 2.0 给出**完整的 command list**：

- `UlCommand { DRAW_GEOMETRY, CLEAR_RENDER_BUFFER, FLUSH }`
- `UlGPUState` 800 字节 uniforms + 9 个 clip matrix
- shader 类型（Fill / FillPath / 各类 gradient / Photon data pages 等）
- `renderBufferId` 切换、`renderTarget().uvCoords()`

neo-ultralight 当前路径是 CPU litehtml → BGRA → `gpu.rs` 上传单张纹理，没有 command list、没有 `UlGPUState`、没有 shader 分类。

两条路二选一：

1. neo-ultralight 完整实现 command list ABI（相当于再写一遍 Ultralight 的 GPUDriver 协议）；
2. Addon 增加一个"CPU bitmap → 单纹理"的退化路径。

### 4. 输入事件是空操作（致命）

**当前状态：鼠标和键盘的基础事件已接入。** 鼠标事件使用 litehtml hit-test 定位元素，并派发 `mousedown`/`mouseup`/`mousemove`/`click`；键盘事件派发到当前焦点元素，支持捕获、目标、冒泡和取消。`ulViewFireScrollEvent` 仍只更新滚动位置，没有 DOM `wheel` 事件，焦点模型与 IME 也仍是简化实现。

接入前 `src/view.rs` 中 `ulViewFireKeyEvent / ulViewFireMouseEvent / ulViewFireScrollEvent` 只更新 `mouse_x/y/down`、`scroll_x/y`，**不派发到 DOM，不触发 JS listener**。

接入前的后果：ClickGUI 点击、键盘输入、滚轮都无效，Svelte 模块的 `onclick`、右键 `contextmenu` 全部失效。

### 5. 关闭路径

`UltralightBrowser.close()` 依赖 `ulViewStop` 立即中止加载，再 `loadURL("about:blank")` 重置。当前：

- `ulViewStop` 无法打断阻塞中的网络请求（README 已注明）；
- `about:blank` 没有 special-case 处理。

## P1 — 体验/正确性必需

### 6. WebSocket

LiquidBounce theme 通过 WS 连接客户端本地 server 推送模块状态。`src/network/` 目前只有同步 HTTP/1.1，无 WS。需要：

- `ws://` + `wss://`（rustls 已有）
- JS `WebSocket` 全局，事件 `open / message / error / close`
- 非阻塞 IO（当前 client 是 blocking，会卡渲染线程）

### 7. fetch / XMLHttpRequest

Svelte theme 拉模块列表、设置项基本用 `fetch`。QuickJS 没内置，需要注入并桥到 `network::client`，且必须异步，否则卡 UI。

### 8. localStorage / sessionStorage / Cookie

README 明确写"未实现"。Svelte theme 用 `localStorage` 存偏好。Session 已声明 `is_persistent` 字段但没接存储后端，`incognito` 隔离无从谈起。

### 9. 网络栈异步化

当前 `ulViewLoadURL` 同步阻塞调用线程；Addon 在游戏渲染线程跑 `update()`。任何 HTTP 都会 freeze 游戏帧。需要 worker thread + 在 `ulUpdate` 里 pump 完成事件。

### 10. CORS / 重定向跨源

README 标注"未实现 CORS"。可以选择"全允许"，但要明示行为差异。

## P2 — 视觉/交互完善

### 11. CSS 动画 / transition / `@keyframes`

litehtml 不做动画，Svelte 的 `transition:fade` 直接消失。

### 12. 字体

Addon 调 `usePlatformFontLoader()`，neo-ultralight 的 litehtml 用自己的字体回退；emoji、CJK 字宽都对不齐。

### 13. 焦点 / IME

`UltralightBrowser.keyPressed / charTyped` 假设会派发到焦点元素并触发 `keydown/keypress/keyup` + `input` 事件。当前没有焦点模型。

### 14. 光标（`onChangeCursor`）

Addon 在 `onChangeCursor` 里调 `mc.window.selectCursor(...)`。litehtml 不报告 `:hover` 下的 `cursor:` 计算值。

### 15. RenderTarget 有效性

`UltralightBrowser.texture` 直接读 `view.renderTarget().uvCoords()` 与 `isEmpty`。`UlRenderTarget` 已声明，但要确认 GPU 路径下确实返回有效 `textureId` 与 UV。

### 16. JS 异常格式

`view.evaluateScript` 把错误字符串写入 `exception` 参数，Java Reborn 包成 `JniJavaScriptValueException`。需要确认 `eval_string` 错误格式与 JSC 兼容（堆栈、行列号），否则 `DROP_SCRIPT` 失败时排查困难。

### 17. ES Module / `async` / `defer`

README 标注未实现。Svelte 编译产物有时是 ESM（`<script type="module">`）。

## 建议的接入顺序

1. **JS DOM 桥**：在 `javascript.rs` 注入最小 `window / document / Element / Event / EventTarget / console / location / history`，让 `URL_SCRIPT` 和 `MEDIA_ELEMENTS_SCRIPT` 能跑过。
2. **宿主 API**：补 `setTimeout / requestAnimationFrame / queueMicrotask / performance.now`——Svelte 启动就调。
3. **DOM 写回**：实现 `setAttribute / classList / style / appendChild / removeChild / textContent` 的 litehtml 写回 + invalidate——没这个 Svelte 只是静态 HTML。
4. **网络异步化**，然后实现 `fetch` + `WebSocket`。
5. **Web 存储**：`localStorage`。
6. **GPUDriver 二选一**：伪造 command list 喂给 `UltralightGpuDriver.kt`（简单，仍是 CPU 光栅再上传），或 Addon 加 bitmap 路径。
7. **事件派发**：把 `fireMouseEvent` 转成 hit-test + JS 事件冒泡/capture。

## 一句话总结

neo-ultralight 现已具备轻量 DOM 桥、节点写回和基础鼠标/键盘事件派发；要驱动 LiquidBounce 的完整 Svelte theme，**仍需实际主题兼容性验证，以及异步网络栈（含 fetch/WebSocket）、Web 存储和与 Ultralight 2.0 GPUDriver command-list 协议兼容的渲染后端**。不要把 DOM 子集支持等同于完整浏览器兼容。
