# AuraUI 语言参考

AuraUI（`.aui`）是 Aura 的声明式界面描述语言。它借鉴 Flutter 的组件/约束模型，并针对“网页文档”做了精简：**一个文件 = 一个 `Page` 视图 + 可选的 `script { ... }` TypeLua 代码块**。它没有 CSS、没有选择器、没有 HTML 标签；每个布局与视觉决策都是组件属性。

- 文件扩展名：`.aui`
- HTTP 媒体类型：`application/aui`（必须为 UTF-8，`charset` 可省略或写 `utf-8`）
- 最大文档大小：2 MiB

## 1. 文档结构

```aui
Page(title: "示例") {
  Column(gap: 12) {
    Text("Hello ${name}")
  }
}

script {
  local name: string = "Aura"
}
```

- 顶层**必须**恰好有一个视图根组件 `Page`；`script` 块可有 0 或 1 个，位置可以在视图之前或之后。
- 视图中的空白、换行、`//` 行注释和 `/* ... */` 块注释会被忽略。
- `script { ... }` 内是**原始 Lua/TypeLua 代码**：使用 `--` / `--[[ ]]` 注释；闭合花括号由 Lua 词法感知的扫描器寻找（会跳过字符串、长字符串/长注释），因此脚本中可自由使用表构造器、`function ... end` 等。

## 2. 组件语法

```text
Widget(prop: value, other: value) { children... }
Widget("位置参数", prop: value) { ... }
Widget                     // 等价于 Widget()，无子组件
```

- 参数用 `,` 分隔；也允许省略逗号（按空白/换行分隔）。允许尾随逗号。
- 每个组件有一个可选的“主属性”，可省略属性名（位置参数）：

  | 组件 | 位置参数对应属性 |
  | --- | --- |
  | `Page` | `title` |
  | `Text`, `Code`, `Link`, `Chip`, `Badge` | `text` |
  | `Button` | `label` |
  | `Icon`, `IconButton` | `name` / `icon` |
  | `Image` | `src` |
  | `Checkbox` | `label` |

  其余组件没有位置参数；重复属性会报编译错误。
- 子组件写在 `{ ... }` 中；子组件之间可用换行或逗号/分号分隔。

### 2.1 属性值

| 形式 | 说明 |
| --- | --- |
| `"字符串"` / `'字符串'` | 支持转义：`\n` `\t` `\r` `\\` `\"` `\'` `\$` `\0` `\u{XXXX}`；`${expr}` 插值（见下） |
| `"""原始文本"""` | 原始多行文本：不处理转义，不处理 `${}` 插值（适合 `Code` 示例） |
| `42`, `-3.5`, `1e3` | 有限数值（编译为 Lua number） |
| `true`, `false`, `nil` | 布尔 / 空 |
| `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA` | 颜色字面量；编译为规范化的十六进制字符串（如 `"#2F6F5B"`） |
| `center`, `outline`, `bold` | 裸标识符：编译为字符串常量（用于枚举/关键字） |
| `[v1, v2, ...]` | 列表（编译为 Lua 数组表）；用于 `gradient` 等列表属性 |
| `@(expr)` | 任意 Lua/TypeLua 表达式（要求用括号包裹）；会原样嵌入生成的 TypeLua |
| 裸函数名（仅事件属性） | `onTap: save` 等价于 `onTap: @(save)`；事件属性为 `onTap`、`onChange`、`onSubmit` |

字符串插值示例：

```aui
Text("Count: ${count}, name: ${user.name}")
```

若插值里出现 `}` 或字符串，AUI 扫描器会按照 Lua 词法跳过它们；例如 `${items[1] .. "}"}` 是合法的。`${}` 中为空会报解析错误。插值结果总是用 `tostring` 转换后拼接。

> 在 `@( ... )` 中编写的是 **Lua 语法** 而非 AUI 字面量语法：列表/表用 `{ ... }`，例如 `gradient: @({theme.accentSoft, theme.surface})`。
> 裸标识符 **不会** 被当作变量：`Text(count)` 得到字面字符串 `"count"`；要传变量请写 `Text(@(count))` 或使用插值。

### 2.2 控制流

`If` 与 `ForEach` 不是运行时组件，而是代码生成期的结构：

```aui
If(when: @(#items > 0)) {
  ForEach(items: @(items), as: "item") {
    Card(width: fill) {
      Text(@(item.title), maxLines: 1)
      Button("Open", onTap: @(function() open(item) end))
    }
  }
}
```

- `If(when: value) { ... }`：只接受一个命名参数 `when`；条件为真时子组件会被追加到父容器。
- `ForEach(items: value, as: "name") { ... }`：`items` 必须是一个列表/表（为 `nil` 时视为空）；`as` 必须是合法的非保留 Lua 标识符（且不能以 `__aui` 开头）；默认 `"item"`。每一项都是一个新的局部变量，循环体内创建的闭包会正确捕获当前项。
- 两者只允许出现在组件的子块内（包括嵌套在另一个 `If`/`ForEach` 中）。

编译示意：

```lua
-- If(when: cond) { X }
if cond then table.insert(children, node_X) end

-- ForEach(items: xs, as: "x") { X }
do
  local items = xs
  if items ~= nil then
    for i = 1, #items do
      local x = items[i]
      table.insert(children, node_X)
    end
  end
end
```

## 3. 布局模型

AuraUI 使用与 Flutter 相近的**约束布局**：

- 父组件向子组件传递 `Constraints`（最小/最大宽高），子组件在约束内确定自身尺寸并摆放自己的子组件。
- 根 `Page` 获得视口大小（紧约束）。
- `width` / `height` 属性与 `fill` / `auto`：
  - 省略或 `auto`：由内容决定（仍会被父约束限制）。
  - 数字：固定像素（受父约束夹取；若父约束是紧约束则服从父约束）。
  - `"fill"`：若父约束最大尺寸有限则填满；否则退化为内容尺寸。
- `Column` / `Row` / `Card` / `Wrap` / `Stack` / `Scroll` 等的 `width: fill` 常用于在 `Page` 中让卡片占满内容宽度。
- `Expanded { ... }` 与 `Spacer()` 在 `Row` / `Column` 中按 `flex`（默认 1）分配**主轴**剩余空间。仅当容器的主轴尺寸已确定（紧约束、显式 `width`/`height`、`fill`）时才生效；在高度不受限的滚动容器里会被忽略（`Spacer` 高度为 0，`Expanded` 透传其子组件）。
- 主轴对齐 `justify`：`start` `center` `end` `spaceBetween` `spaceAround` `spaceEvenly`。当容器主轴尺寸大于内容时（固定尺寸 / `fill` / 最小约束），剩余空间按此分配；否则不起作用。
- 交叉轴对齐 `align`（Column 为水平方向、Row 为垂直方向）：`start` `center` `end` `stretch`。`stretch` 会让 Column/Row 在有界可用的交叉轴上填满（Column 填满宽度），并给子组件紧交叉轴约束。
- 文本在“最大宽度”内自动换行（`Text` 的 `align` 决定多行文本内部左/中/右对齐）。`maxLines` 超出时用省略号截断（`…`）。
- `Page` 布局：内容宽度 = `min(视口宽度, maxWidth)`，水平居中；再留出 `padding`；`maxWidth` 约 240–3000（默认 960），`padding` 默认 36，子组件间距 `gap` 默认 24。`scroll: true`（默认）时整页可纵向滚动，滚动内容高度 = 内容高度 + 上下 padding；`align: center` 让内部列水平居中排列子项。
- `Scroll`：在受限高度内滚动；总是尽量填满可用宽度（有界时），高度由 `height` 或父约束决定；无界时高度收缩为内容高度。带细滚动条并支持滚轮/键盘。
- `Stack`：默认尺寸由非 `Positioned` 子项的最大尺寸决定，也可用显式尺寸/`fill`；`Positioned` 子项不影响 `Stack` 自身尺寸（常用显式高度或 `fill`）。`align` 取值：`topStart`（默认）`topCenter` `topEnd` `centerStart` `center` `centerEnd` `bottomStart` `bottomCenter` `bottomEnd`。
- `Wrap`：在可用宽度内贪心换行；子项间水平间距 `gap`，行间距 `runGap`；`align` 控制每行水平对齐。
- `Card` 默认 `padding: 20`，其子项按纵向列布局（额外 `gap`，对齐方式由 `align` 控制）。
- 溢出：除 `Scroll` / `Page`（滚动区域裁剪）与 `Stack(clip: true)` / `Card(clip: true)` 外，容器不会自动裁剪溢出内容；请用 `Text.maxLines`、`width: fill`、`Expanded` 等约束内容。

## 4. 组件与属性

所有组件都额外接受 `key: "..."`（≤128 字节），用于在动态结构中保持稳定节点身份（滚动位置、输入焦点等以节点 id 为键）。

### 4.1 布局组件

| 组件 | 属性（默认值） |
| --- | --- |
| `Page` | `title: string`; `background: color`; `gradient: color[]`（2–4 色）; `padding: 0..400 = 36`; `gap: 0..200 = 24`; `maxWidth: 240..3000 = 960`; `scroll: bool = true`; `align: start|center = start` |
| `Column` | `gap: 0..400 = 0`; `padding: 0..400 = 0`; `width`, `height`: length; `align: start|center|end|stretch = start`; `justify: start|center|end|spaceBetween|spaceAround|spaceEvenly = start` |
| `Row` | 同 `Column`（`align` 作用于交叉轴/垂直方向，`justify` 作用于主轴/水平方向） |
| `Card` | `padding = 20`; `gap = 0`; `width`, `height`; `background: color`; `gradient: color[]`; `border: color`; `borderWidth = 1`; `radius = 16`（0–400）; `shadow: soft|strong|none = soft`（也接受 `true`/`false`）; `align`; `justify`; `clip: bool = false` |
| `Stack` | `width`, `height`; `padding = 0`; `align: topStart|...|bottomEnd = topStart`; `clip: bool = false` |
| `Positioned` | 仅可作为 `Stack` 的直接子组件；`left`, `top`, `right`, `bottom`（数字，可为负）; `width`, `height`（`auto`/`fill`/数字）; 最多 1 个子组件。同时指定 `left` 与 `right`（且 `width: auto`）会拉伸到两者之间；`fill` 同理；否则按 `auto` 尺寸并用 `Stack.align` 决定未锚定轴的位置 |
| `Scroll` | `gap = 0`; `padding = 0`; `width`, `height` |
| `Wrap` | `gap = 8`; `runGap = 8`; `width`, `height`; `align: start|center|end = start` |
| `Center` | `width`, `height`; 最多 1 个子组件；在有界方向上填满可用空间并居中子组件 |
| `SizedBox` | `width`, `height`; 最多 1 个子组件；无子组件时作为固定占位 |
| `Expanded` | `flex: 0..1000 = 1`; 恰好 1 个子组件；仅可用于 `Row` / `Column` 直接子级 |
| `Spacer` | `flex: 0..1000 = 1`; 仅可用于 `Row` / `Column` 直接子级 |
| `Divider` | `color`; `thickness: 0.5..8 = 1`；在 Column 中默认撑满可用宽度 |

**length**：非负数字（≤1,000,000）或 `"fill"` / `"auto"`。  
**color**：十六进制字符串（`#RGB`/`#RGBA`/`#RRGGBB`/`#RRGGBBAA`，不区分大小写），通常来自 `theme` 或字面量。  
**gradient**：2–4 个颜色组成的数组，沿水平方向线性渐变（Card / Page）。

### 4.2 内容组件

| 组件 | 属性（默认值） |
| --- | --- |
| `Text` | `text`（必填，≤500,000 字节）; `size: 4..400 = 16`; `weight: 100..900 或 regular/medium/semibold/bold/extrabold = 400`; `color`; `align: start|center|end = start`; `lineHeight: 0.8..3.0 = 1.35`（行高倍数）; `maxLines: 1..500`; `italic: bool = false`; `family: sans|serif|mono = sans`; `letterSpacing: -5..40 = 0` |
| `Code` | `text`（必填）; `size: 8..48 = 13`; `background`（默认深色代码底色）; `color`（默认浅色等宽文字）; `radius = 12`; `padding = 16` |
| `Icon` | `name`（必填，见下方图标清单）; `size: 8..400 = 20`; `color`（默认 `theme.text`） |
| `Image` | `src`（必填，≤4096 字节；相对于页面 URL 或绝对 http/https 地址）; `width`, `height`; `fit: cover|contain|fill = cover`; `radius: 0..400 = 0`; `alt`（加载失败时显示占位图标与替代文本） |
| `Badge` | `text`（必填）; `background`（默认 `theme.accentSoft`）; `color`（默认 `theme.accentInk`）; `size: 9..28 = 12` |
| `Spinner` | `size: 8..120 = 22`; `color` |
| `ProgressBar` | `value: 0..1 = 0`; `color`; `height: 2..32 = 6`; `width`（默认 `fill`/120） |

文本字重映射到 Plus Jakarta Sans 的 5 个静态字重（400/500/600/700/800）：≥750 → 800，≥650 → 700，≥550 → 600，≥450 → 500，其余 400。`sans` 的 `italic` 目前不单独渲染（没有捆绑斜体无衬线字体）；`serif` 支持 `italic`（Vintage 使用 Cormorant Garamond，Material/Glass 使用 Instrument Serif 或 British 的 Liberation Serif）。Vintage 的 `Button` / `Badge` / `Chip` 自动使用 Cinzel 大写体并带轻微字距。

**内置图标（46 个）**：`arrow-left`, `arrow-right`, `arrow-up-right`, `reload`, `x`, `plus`, `minus`, `search`, `home`, `star`, `star-filled`, `bookmark`, `clock`, `settings`, `sidebar`, `globe`, `lock`, `info`, `alert`, `check`, `chevron-left`, `chevron-right`, `chevron-down`, `chevron-up`, `book`, `leaf`, `sparkles`, `sun`, `moon`, `trash`, `copy`, `external`, `folder`, `compass`, `layers`, `edit`, `more`, `shield`, `code`, `terminal`, `image`, `play`, `pause`, `rotate`, `eye-off`, `keyboard`。它们是用 24×24 网格手绘的矢量笔画，不依赖图标字体或网络资源。

### 4.3 交互组件

| 组件 | 属性（默认值） |
| --- | --- |
| `Button` | `label: string`（≤300 字节，可为空但通常与 `icon` 二选一或并用）; `icon`; `variant: primary|secondary|outline|ghost|soft|danger = primary`; `size: sm|md|lg = md`（高度 34/42/50）; `width`; `disabled: bool = false`; `onTap: function()` |
| `IconButton` | `icon`（必填）; `variant = ghost`; `size: sm|md|lg = md`（32/38/46）; `tooltip: string`; `disabled`; `selected: bool = false`; `onTap` |
| `Link` | `text`（必填）; `href`（必填，相对/绝对 http(s) 或内部 `aura://`（仅内置页））; `target: self|new = self`; `size: 10..60 = 16`; `weight = 500`; `color`（默认 `theme.accent`） |
| `TextField` | `value: string = ""`; `placeholder`; `onChange(v: string)`（每次编辑）; `onSubmit(v: string)`（按 Enter）; `width`（`auto` 在有界时填满可用宽度）; `icon`; `secure: bool = false`; `disabled`; `size: 11..36 = 15`; `autofocus: bool = false` |
| `Checkbox` | `checked: bool = false`; `label`; `onChange(v: boolean)`; `disabled` |
| `Switch` | `checked: bool = false`; `label`; `onChange(v: boolean)`; `disabled` |
| `Chip` | `text`（必填）; `icon`; `active: bool = false`; `disabled: bool = false`（禁用时不触发 `onTap`，呈现柔和禁用态）; `onTap`（可选；没有则纯展示） |

交互细节：

- 点击 `Button` / `IconButton` / `Chip` 触发 `onTap()`（无参数）；`Checkbox` / `Switch` 点击任意位置触发 `onChange(!checked)`；`Link` 点击通过引擎解析 URL 并导航（`target: new` 打开新标签页）。
- `TextField` 在按 Enter 且存在 `onSubmit` 时会保持焦点以方便连续输入；`value` 由页面状态驱动（输入 → `onChange` → 页面状态更新 → 重新渲染）。
- 任何回调执行后，引擎都会让页面重新渲染（即使回调没有改变状态）。

## 5. 编译流程与诊断

```text
.aui ──parse──▶ Document AST ──codegen──▶ TypeLua chunk ──TypeLua(Lua 5.4)──▶ Lua 源码 ──▶ 沙箱 VM
```

生成的 TypeLua 结构（示意）：

```lua
local __aui_node, __aui_insert, __aui_tostring = __aui_node, table.insert, tostring
-- ↑ 先捕获宿主辅助函数与标准库，再执行用户 script（用户脚本原样嵌入以保持行号）

function __aui_render()
  local __aui_p_1 = {["title"] = "示例"}
  local __aui_c_2 = {}
  -- 控制流 + 子组件依次插入 __aui_c_2
  return __aui_node("Page", __aui_p_1, __aui_c_2)
end
```

- 编译期错误来源：
  1. AuraUI 解析/校验错误（`code: "AUI"`）：语法、未知组件、位置参数使用不当、重复属性、根不是 `Page`、`Positioned`/`Expanded` 位置不对、叶子组件带子组件等。
  2. TypeLua 诊断（`TLxxxx`）：按生成行 → 原始 `.aui` 行映射后展示。
- 运行时错误（Widget 属性校验等，见下）会在页面加载/重新渲染时以错误页或 toast 显示。

## 6. Widget 树校验（运行时）

Lua 侧 `__aui_render()` 返回的树由 Rust 逐节点校验并转换为 `WidgetNode`，**任何非法内容都不会进入布局/绘制阶段**：

- 节点总数 ≤ **5000**；嵌套深度 ≤ **48**；单个节点子项 ≤ **2000**；所有字符串属性累计 ≤ **700,000** 字节（`Text`/`Code` 单值上限 500,000 字节）。
- 未知组件、未知属性、错误类型、越界数值、非法颜色、未知图标名、非法枚举值都会产生带路径的错误，例如：
  `Page > Column > Text.size: expected a number between 4 and 400, got 900`。
- 属性类型必须匹配：字符串/数字/布尔/颜色/长度/回调/枚举/渐变。例如 `size: "big"` 会报错而不是被静默忽略。
- 参与布局/绘制的函数属性会被注册为回调；每次成功渲染会原子替换上一轮回调，失败时保留上一轮快照并清理已注册的新回调。
- 稳定节点 id 由父路径、兄弟索引、组件名和 `key` 哈希得到。

## 7. 主题令牌

每个页面渲染前，Lua 全局 `theme` 会设为当前主题表；内置页在主题切换后会自动重新渲染，外部页面的运行时也会更新 `theme` 并重新渲染。

默认设计语言是 **Vintage 1999**（复古未来档案馆）：下表为它的亮/暗色令牌。Material 3 与 Liquid Glass 会按所选地域调色板（和風 / Classic / 新中式 / British）生成对应令牌；`ui_style` 为 `"vintage"` 时始终使用此档案调色板。字体方面，Vintage 的 `serif` 使用 Cormorant Garamond（已切换为等高数字），按钮、Badge、Chip 标签使用 Cinzel 大写体。

| 键 | 亮色 | 暗色 | 用途 |
| --- | --- | --- | --- |
| `bg` | `#EFE4CC` | `#111917` | 页面/羊皮纸底色 |
| `surface` | `#F7EFDC` | `#172320` | 卡片表面、墨绿面板 |
| `surface2` | `#E4D5B7` | `#1E2D28` | 次级表面、图标底 |
| `text` | `#20261F` | `#EFE4CC` | 正文（墨色/羊皮纸色） |
| `muted` | `#6E6049` | `#AC9D80` | 次要文字 |
| `border` | `#B9A37D` | `#3B473E` | 边框/分隔 |
| `accent` | `#A43A28` | `#D15E43` | 朱砂/朱红印章色 |
| `accentSoft` | `#EBD2BF` | `#36241F` | 柔和高亮底 |
| `accentInk` | `#6B1F16` | `#F2C6A6` | 高亮底上的文字/图标 |
| `warm` | `#AD8647` | `#CBA35E` | 古铜/黄铜点缀 |
| `danger` | `#A62C21` | `#E06A4F` | 危险操作 |
| `onAccent` | `#FBF4E4` | `#1B0E0A` | 主色按钮上的文字 |
| `sky` | `#C7D6CE` | `#25413C` | 铜绿冷色辅助底 |

内置示例页（`aura://guide`、`aura://newtab` 等）展示了所有组件的组合用法，其源码位于 browser 仓库的 `crates/aura-browser/src/pages/*.aui`；umbrella 仓库中的 `site/*.aui` 是远程页面示例。

## 8. 一个完整示例

```aui
Page(title: "Greeting", padding: 40, gap: 16, maxWidth: 680) {
  Text("Hello, ${name}!", family: serif, size: 46)
  TextField(value: @(name), placeholder: "Your name", icon: "edit",
            onChange: rename, onSubmit: @(function(_v) save() end))
  If(when: @(saved)) {
    Row(gap: 8, align: center) {
      Icon(name: "check", size: 16, color: @(theme.accent))
      Text("Saved locally", size: 13, color: @(theme.accentInk))
    }
  }
}

script {
  local name: string = "friend"
  local saved: boolean = false

  function onLoad(): void
    local stored: any = browser.storage.get("greeting.name")
    if stored ~= nil then name = tostring(stored) end
  end

  function rename(v: string): void
    name = v
    saved = false
  end

  function save(): void
    browser.storage.set("greeting.name", name)
    saved = true
  end
}
```
