# Rotary

一个**配置驱动的跨平台两级转盘启动器**：把脚本/命令（`run`）、应用（`app`）、网址（`url`）挂到「分类页 → 项目扇区」上，悬停分类时只在该方向旁弹出更大的项目扇形，用悬停、单击、键盘或滚轮选择。

核心不绑定任何窗口管理器或桌面环境。Linux Wayland 用 `wlr-layer-shell` 精确覆盖在光标位置；Linux X11、Windows、macOS 用普通无边框透明窗口并调用平台定位 API。Mango 只是 `examples/mango.toml` 中的一份可选适配配置。

技术栈：Rust + Tauri 2 + 纯静态 HTML/CSS/JS 前端（无打包器）。

![Rotary 转盘](docs/rotary.png)

## 功能

- **完全由 TOML 驱动**：页面、项目、图标、描述、动作、主题全部来自配置，没有写死的菜单。
- **悬停双环 + 方向扇形**：内圈是缩小的 `page` 分类环；悬停某个分类时，只在该分类扇形的方向外侧弹出一个更大的 `item` 项目扇形（角跨度 130°–220°，覆盖当前方向但不会铺满整圈），以相同中心角向外展开；中心圆盘实时显示当前分类/项目的图标、标题与描述。
- **动作类型**：`run`（shell 命令/脚本）、`app`（可执行程序/应用名）、`url`（默认浏览器）。每个条目**必须且只能**有一个动作。
- **交互**：悬停分类自动在该方向展开/切换项目扇形，移入扇形高亮项目，单击执行；右键/Esc 收起扇形或关闭；数字键（页 1–9、项 1–9 直达）、方向键/滚轮旋转、Enter 确认；`timeout_ms` 无操作自动关闭。
- **跨平台定位**：Linux Wayland → layer-shell；Linux X11 → GDK 光标 + 窗口定位；Windows → `GetCursorPos`；macOS → `CGEventGetLocation`。光标位置拿不到时回退到显示器中心，并 clamp 在显示器范围内。
- **常驻/即开**：`rotary --daemon` 预创建隐藏窗口；后续 `rotary open` 通过 `tauri-plugin-single-instance` 转发参数。每次打开重读配置（热更新），解析失败保留缓存并记日志。
- **可选全局快捷键**：默认关闭，Cargo feature `global-shortcut` 启用；Wayland 下更推荐由外部把快捷键绑到 `rotary open`。
- **调试友好**：`rotary check`、`list`、`run <item-id>` 不启动 GUI；`--hold`、`--no-anim`、`--test`、`--no-daemon` 用于调试与验收。

## 依赖与构建

### 本机（CachyOS / Arch，Linux Wayland）需要的系统包

构建 Tauri 2 + layer-shell 需要：

```bash
sudo pacman -S --needed base-devel gtk3 webkit2gtk-4.1 gtk-layer-shell \
  librsvg openssl libsoup3
```

> **本机注意**：当前 CachyOS 上 `gtk-layer-shell` 尚未安装。没有它时无法编译 Linux 的 layer-shell 支持（会由 `pkg-config` 报错）。先执行上面命令安装；安装后无需重启会话。

`gtk-layer-shell` 是 GTK3 版的系统库（Arch 包名就是 `gtk-layer-shell`，提供 `gtk-layer-shell-0.pc`）。Rust 侧使用 `gtk-layer-shell` crate 0.8.2（其上游已标记 unmaintained，但仍是 GTK3/Tauri 2 下可用的 layer-shell 绑定；未来 Tauri 迁移 GTK4 后再换 `gtk4-layer-shell`）。

Rust 需要 **≥ 1.92**（Tauri 2.13 的 MSRV；本机为 1.95）。Node/npm **不是**构建依赖，前端目录不需要打包。

### 其他平台

- **Linux X11**：与上面相同的 GTK/WebKit 依赖；不需要 layer-shell 也能运行（X11 定位路径不依赖 `gtk-layer-shell`，但当前 Cargo 依赖在 Linux 上统一链接它）。
- **Windows**：WebView2 Runtime（Windows 11 自带）、MSVC 工具链、Rust stable。
- **macOS**：Xcode Command Line Tools、Rust stable；使用系统 WKWebView。

### 构建

```bash
cd ~/Project/rotary
cargo build --release
# 产物：target/release/rotary
```

可选地把二进制放到 PATH：

```bash
install -Dm755 target/release/rotary ~/.local/bin/rotary
```

强制 X11 后端（用于在 Wayland 桌面测试 X11 路径）：

```bash
GDK_BACKEND=x11 ./target/release/rotary open
```

运行测试：

```bash
cargo test
```

## 配置

默认路径：

| 平台 | 配置文件 |
|---|---|
| Linux | `$XDG_CONFIG_HOME/rotary/config.toml`，通常是 `~/.config/rotary/config.toml` |
| Windows | `%APPDATA%\rotary\config.toml` |
| macOS | `~/Library/Application Support/rotary/config.toml` |

`rotary --config <file>`（或子命令后加 `--config`）覆盖路径。`theme_file` 和 `--config` 中的 `~` 会展开；相对路径相对于配置文件所在目录解析。

完整示例见 [`examples/config.toml`](examples/config.toml)。结构：

```toml
[general]
window_size = 640          # 逻辑像素，正方形转盘直径，320..2400
timeout_ms = 3000          # 无操作自动关闭毫秒数；0 关闭超时
position = "cursor"        # cursor | center
# cursor_command = "mmsg get cursorpos"   # 可选，输出 JSON 或 "x,y"
theme = "dark"             # dark | light | auto
# theme_file = "~/.config/rotary/theme.toml"
# shortcut = "Ctrl+Alt+Space"             # 仅 --features global-shortcut 构建生效

[theme]
background = "#100c1bc0"   # #RRGGBB 或 #RRGGBBAA
text = "#ebe1ffff"
accent = "#434078ff"

[[page]]
id = "system"
label = "系统"
icon = "⚡"

  [[page.item]]
  id = "sleep"
  label = "立即熄屏"
  icon = "🌙"
  run = "loginctl lock-session"
  # description = "可选说明"
```

约束与默认值：

- `[[page]]` 至少 1 个，每个 page 至少 1 个 `[[page.item]]`；`id` 必填且全局唯一（项目 id 跨页唯一，供 `rotary run` 使用），只允许 ASCII 字母、数字、`_`、`-`、`.`；`label` 必填；`icon` 可选（缺省 `•`）。
- 每个 item **必须有且只有一个** `run`、`app` 或 `url`。`url` 必须带 scheme（如 `https://`）；不允许多余空白。
- `timeout_ms` 范围 `0..=3600000`；`rotary check` 会逐条报告所有语义错误（重复 id、缺字段、动作互斥、颜色/URL/范围等）。
- TOML 语法错误带 `line N, column M`；`theme_file` 的 TOML 错误会连同文件路径报告。
- 未知字段会被拒绝（`deny_unknown_fields`），避免拼写错误被静默忽略。
- 推荐每页 2–6 个分类、每页 2–8 个 item（更多也可渲染，但扇区和标签会变小）。

### 动作语义

| 动作 | Linux/macOS | Windows |
|---|---|---|
| `run` | `sh -c <command>` | `powershell -NoProfile -Command <command>` |
| `app` | Linux 优先按可执行名/路径直接 spawn；macOS 用 `open -a <app>` | ShellExecute（`open` crate 的 `that_detached`，等价于 `start`） |
| `url` | 系统默认浏览器（`xdg-open` / `open`） | 系统默认浏览器（ShellExecute） |

- 动作在后台启动，**不阻塞 UI**；工作目录为配置文件所在目录；继承环境变量。
- 子进程 stdout/stderr 追加到日志 `~/.cache/rotary/rotary.log`（Linux；其他平台为系统 cache 目录下 `rotary/rotary.log`）；启动失败、cursor 命令失败、配置解析失败等也记入该日志并打印到 stderr。
- 选中 item 后先隐藏转盘，再执行动作；`daemon` 模式只隐藏窗口，独立 `rotary open` 进程在关闭后退出。daemon 中每个动作的子进程由后台 reaper 线程回收，避免僵尸进程。

### 主题与 `theme_file`

- `theme = "dark" | "light" | "auto"` 选择内置基础色；`[theme]` 中的 `background`、`text`、`accent` 覆盖对应项。
- `theme_file` 可以是 `.toml` 或 `.css`：
  - `.toml`：同名字段 `background/text/accent` 覆盖配色；`[css]` 表的键值作为 CSS 变量注入（`radius = "26px"` → `--rotary-radius: 26px`；键本身以 `--` 开头则原样使用）。
  - `.css`：内容追加到内置样式之后，可自由覆盖选择器或变量。
- 优先级：内置基础色 < `[theme]` < `theme_file` < `.css` 样式规则。自定义 CSS 通过后于调色板样式加载的 `<style>` 生效，所以 `#wheel { --rotary-accent: ... }` 之类覆盖有效。
- 可用变量：`--rotary-bg`、`--rotary-text`、`--rotary-accent`、`--rotary-sector`、`--rotary-sector-active`、`--rotary-active-text`、`--rotary-center-bg`、`--rotary-border`、`--rotary-muted`、`--rotary-radius`、`--rotary-shadow`。
- 中文与 emoji 使用系统字体栈（Noto Sans CJK SC / Noto Color Emoji / Segoe UI Emoji / Apple Color Emoji 等）。

## CLI

```text
rotary [--config FILE] open [--page ID] [--hold] [--no-anim] [--test] [--no-daemon]
rotary [--config FILE] --daemon
rotary [--config FILE] check
rotary [--config FILE] list
rotary [--config FILE] run <item-id>
```

- `rotary open`：显示转盘。若已有实例在运行（daemon 或上一个尚未关闭的独立窗口），参数通过 single-instance 插件瞬时转发；否则启动新实例。独立实例在选中/取消后退出，不常驻。
- `rotary --daemon`：只启动隐藏窗口并常驻，等待 `rotary open`；`--daemon` 必须单独使用，不支持其他子命令。
- `rotary check`：解析并校验配置，成功输出 `OK <path>: N page(s), M item(s)`；失败逐条打印错误并返回非零。
- `rotary list`：以 tab 分隔输出 `page<TAB>id<TAB>label<TAB>icon` 和 `item<TAB>id<TAB>label<TAB>icon<TAB>动作`。
- `rotary run <item-id>`：不显示 UI，直接按配置文件执行该条目的动作（同样是后台启动）；找不到条目返回非零并说明原因。适合脚本和自动化测试。
- `rotary open --page <id>`：直接进入指定页的 item 环；id 不存在时在日志警告并从分类环开始。
- `rotary open --no-daemon`：强制启动**独立实例**，跳过 single-instance 转发（即使已有 daemon 也会另开窗口；调试用）。

### 调试参数

- `--hold`：本次显示禁用 `timeout_ms` 自动关闭；Esc/右键/选择仍可关闭。用于 `rotary open --hold` 后截图验收。
- `--no-anim`：关闭打开缩放动画和切页淡入淡出。
- `--test`：dry-run，选中只写日志（`[test] dry-run: would execute ...`），不实际执行动作。
- `--no-daemon`：见上。
- `ROTARY_DEBUG=1`：额外输出 `DEBUG` 日志（层面、焦点、位置等）。
- Linux 上程序在未设置 `WEBKIT_DISABLE_DMABUF_RENDERER` 时默认设为 `1`。本机（WebKitGTK 2.54.5）在 DMA-BUF 渲染路径下，透明的 layer-shell/WebKit 表面会透出陈旧的桌面画面（看起来像壁纸矩形）；切到 SHM 路径后透明恢复正常、背景残影消失。显式设置该变量（例如 `WEBKIT_DISABLE_DMABUF_RENDERER=0`）可保留 DMA-BUF，程序不会覆盖已有值；若仍出现残影，删除该覆盖即可回到默认修复路径。

## 交互说明

打开后先显示内圈的**一级分类环**（page），此时一级环较小、二级菜单隐藏。把指针移到某个分类扇区上，无需点击，**二级项目扇形**（当前分类的 item）就会从该分类方向的外侧弹出（缩放 + 淡入，约 300ms），同时一级环对应扇区高亮。二级扇形以一个比一级分类扇区更大的扇形（角跨度 130°–220°，按分类数和项目数自适应）覆盖悬停分类所在的方向，而不是铺满整圈；切换分类时，扇形会移动到新分类方向并做缩放淡入过渡。

二级扇形展开后，把指针移入扇形即可高亮项目，中心显示项目图标、标题、描述；点击项目立即执行并关闭。指针移回一级环会切换分类并重置项目高亮；移回中心或停在外侧空白处会保留当前高亮。中心在一级环选中时显示分类信息，在项目选中时显示项目信息。

| 操作 | 一级分类环（内圈） | 二级项目扇形（对应方向） |
|---|---|---|
| 指针悬停扇区 | 高亮该分类，自动在该方向展开/切换项目扇形 | 高亮对应项目 |
| 左键单击 | 无动作（已由悬停展开） | 执行该项目并关闭 |
| 左键单击中心 | 展开当前分类；若扇形已展开则聚焦第 1 个项目 | 执行当前项目并关闭 |
| 数字键 1–9 | 选择对应分类并展开扇形（聚焦第 1 个项目） | 直接执行对应项目并关闭 |
| 方向键 ←↑ / →↓ | 旋转分类，扇形跟随移动切换 | 旋转项目高亮 |
| 滚轮 | 旋转分类，扇形跟随移动切换 | 旋转项目高亮 |
| Enter | 展开当前分类；若扇形已展开则聚焦第 1 个项目 | 执行当前项目并关闭 |
| 右键 / Esc | 若扇形已展开则收起扇形（保留分类高亮），否则关闭转盘 | 收起扇形回到分类环 |
| 超过 `timeout_ms` 无指针移动/按键/滚轮 | 关闭转盘 | 关闭转盘 |

说明：任何指针移动（包括未按键的悬停）都算“活动”并重置超时，也与“悬停自动展开二级扇形”的交互一致。只有在本窗口内发生左键按下后的松开才会触发点击执行，因此“打开前已经按住的鼠标”不会误选。`--hold` 关闭超时。圆环不再使用 `drop-shadow` 滤镜，避免出现多层奇怪阴影。

**重复 `rotary open` 的行为**：若转盘已显示，不叠新窗口；重新读取配置、重新定位到当前光标（或中心）、重置到配置的初始页/分类环并重播打开动画；不会把“再次打开”当成关闭开关。若想隐藏请按 Esc/右键或等待超时。若要收紧为 toggle 行为，可修改 `frontend/app.js` 的 `__rotaryShow`。

## 常驻、启动与快捷键

### 行为定义

- `rotary --daemon`：常驻隐藏窗口；`rotary open` 转发后显示；取消后隐藏；daemon 进程不退出。关闭窗口请求也被拦截为隐藏。
- `rotary open`（无已有实例）：独立进程，显示后关闭/选中即退出。
- `rotary open --no-daemon`：即使有 daemon 也启动独立进程；不受 single-instance 插件约束（用于调试/对比）。
- 转发参数中的 `--config`：运行中的实例固定使用自己启动时的配置路径；转发来的不同 `--config` 会被忽略并记录警告。需要另一份配置时用 `rotary open --no-daemon --config <file>` 另开独立实例。
- 每次打开（包括 daemon 转发）都会重读配置；解析失败用缓存并写日志。`window_size` 热更新会调整窗口大小；全局快捷键在启动时注册，之后修改 `shortcut` 需重启实例。

### 登录自启动

Linux（systemd user service，路径按实际二进制位置修改）：

```ini
# ~/.config/systemd/user/rotary.service
[Unit]
Description=Rotary radial launcher daemon
PartOf=graphical-session.target
After=graphical-session.target

[Service]
Type=simple
ExecStart=%h/.local/bin/rotary --daemon
Restart=on-failure

[Install]
WantedBy=graphical-session.target
```

```bash
systemctl --user daemon-reload
systemctl --user enable --now rotary.service
```

也可以由合成器/窗口管理器在启动时执行 `rotary --daemon &`。Windows：把带 `--daemon` 的快捷方式放入 `shell:startup` 或建登录计划任务；macOS：建 `~/Library/LaunchAgents/*.plist` 调用 `rotary --daemon`。三者都只是启动常驻实例，不强制本仓库附带安装脚本。

### 外部快捷键（推荐，尤其 Wayland）

在合成器/桌面设置里把任意键位绑定到 `rotary open` 即可，例如 `exec rotary open`。这样不依赖 X11 全局热键协议，Wayland 下也稳定。

### 可选：`tauri-plugin-global-shortcut`

默认不启用。启用构建：

```bash
cargo build --release --features global-shortcut
```

然后在配置写 `[general] shortcut = "Ctrl+Alt+Space"`（或插件接受的快捷键字符串）。不启用该 feature 时即使配置了 `shortcut` 也只记录警告，不会注册。**Wayland 下全局快捷键协议支持不稳定**（尤其在 wlroots 合成器上），所以主推外部快捷键；`X11/Windows/macOS` 上是可用的可选功能。该 feature 在 daemon 隐藏窗口启动时注册快捷键，按下后内部调用与 `rotary open` 相同的队列逻辑。

## 平台实现

文件：`src-tauri/src/platform.rs`。

- **Linux Wayland**：仅在 `GdkWaylandDisplay` 上、窗口第一次显示前调用 `gtk_layer_shell`：
  `init_layer_shell` → `Layer::Overlay` → 锚点 Top+Left → `exclusive_zone = -1` → `KeyboardMode::Exclusive` → namespace `rotary`。窗口不占全屏，只占 `window_size × window_size` 的区域，窗口外点击落到桌面。
  位置通过 `set_monitor` + `set_margin(Left/Top)` 设置；margin 为窗口左上角相对所选显示器原点的位置（已 clamp）。每次打开按光标 command 的 `monitor` 字段、光标坐标落点、或主/第一个显示器选择显示器。
  由于 Wayland 不允许客户端查询全局指针，`position="cursor"` 需要 `general.cursor_command`（例如本机 `mmsg get cursorpos`）；拿不到时回退显示器中心。
  为满足“init 必须在 realize 之前”，窗口用 Tauri `WebviewWindowBuilder::visible(false)` 创建，`init_window` 在 `build()` 后、首次 `show()` 前执行（与 Tauri/tao 上游结论一致：`visible(false)` 足以阻止 `build()` 期间 map）。
  另外在 layer-shell 定位时对 GTK 窗口显式调用 `set_size_request(window_size, window_size)`。这是 gtk-layer-shell/WebKitGTK 已知问题（gtk-layer-shell #114）：没有 size request 时 GTK frame clock 会冻结，窗口能 map 但 WebKit 只挂载空 buffer、画面完全透明。修复后 Wayland trace 中可见 WebKit 提交 1280×1280（scale 2）的 ARGB buffer。
  透明背景：Linux 启动时默认注入 `WEBKIT_DISABLE_DMABUF_RENDERER=1`（见“调试参数”）；本机 WebKitGTK 2.54.5 在 DMA-BUF 路径下会透出陈旧桌面内容。
  如果合成器不支持 layer-shell 或初始化失败：记录错误并降级为普通无边框窗口（Wayland 普通窗口无法自定位，位置由合成器决定）。
- **Linux X11**：按 `GdkX11Display` 检测；使用 GDK 默认 seat 的指针位置与显示器几何（逻辑像素），`Window::set_position(LogicalPosition)` 定位，窗口为普通无边框透明置顶窗口。
- **Windows**：`GetCursorPos` 取物理坐标；Tauri 显示器位置/尺寸按各自 `scale_factor` 换算成逻辑坐标后 clamp，再 `set_position(LogicalPosition)`。`run` 用 PowerShell，`app`/`url` 用 ShellExecute。
- **macOS**：`CGEventSource`+`CGEvent::new` 的 `location()`（CGEventGetLocation）取逻辑坐标；Tauri 显示器换算逻辑坐标后 clamp，再 `set_position(LogicalPosition)`；`app` 用 `open -a`。
- **多显示器**：优先按名称匹配光标所在显示器，否则按坐标落点；所有显示器边界都用 clamp。混合 DPI 的多屏（特别是 Windows 不同缩放）把全局坐标除以单屏缩放因子的近似可能在非主屏上产生偏移——当前单屏验证，混合 DPI 多屏属于已知限制，可按平台 API 进一步换算。

## 验证与验收

以下为本机（CachyOS, Wayland/mangowm 0.19.19, 2048×1280 逻辑分辨率, WebKitGTK 2.54.5）2026-12-30/31 实测结果：

<!-- VERIFICATION_RESULTS -->
| 项 | 结果 |
|---|---|
| `cargo test` | **25 passed / 0 failed**（config 解析、动作互斥、错误行号、theme_file、光标输出、CLI check/list/run、动作后台执行与 cursor 命令超时） |
| `rotary check` | 默认配置 `OK …: 4 page(s), 12 item(s)`；`examples/mango.toml` `3 page(s), 18 item(s)`；坏 TOML 报 `line 3, column 8`，exit 1 |
| `rotary list` | 逐行输出 page/item 的 id、label、icon、动作 |
| `rotary run touch-test` | 后台 `touch /tmp/rotary-test` 成功，文件已创建；未知 id 报 `was not found`，exit 1 |
| layer-shell 最小验证 | `rotary open --hold` → `grim -o eDP-1`：透明 layer surface 正常渲染（截图 `docs/rotary.png`），中文/emoji 正常；`mmsg get all-layers` 可见 namespace `rotary` |
| 交互验证（方向扇形界面） | 已验证：初始小分类环、仅当前分类方向弹出的项目扇形（布局 5 项截图）、数字键展开二级扇形、Esc 收起/再次 Esc 关闭、`--page` 直达、`--test` dry-run、热更新后超时自动关闭；圆环阴影已移除。**鼠标悬停自动弹出/切换方向扇形、右键收起、滚轮旋转** 属于实现完成但尚待用户手测的交互 |
| 动作执行 | `run`：touch 创建文件 ✓；`app`：`splayer-next` 后台启动 ✓（未安装的应用报错并记日志，转盘正常关闭）；`url`：`https://duckduckgo.com` 默认浏览器打开 ✓ |
| 连续 open | daemon 下 3 次连续 `rotary open` 往返 **71/91/89ms**，后端 show 流水 **5–7ms**，单窗口不叠加；`mmsg get all-layers` 始终只有一个 `rotary` surface |
| 热更新 | 运行中的 daemon 把 `timeout_ms` 从 3000 改为 1500 后，下一次 `open` 即按新值超时关闭（日志 `dismiss requested: timeout`），无需重启 |
| 转发 `--config` | daemon 已用默认配置时，转发带不同 `--config` 的 open：警告 `is ignored` 并继续，与文档一致 |

复现命令：

```bash
# 1. 配置与单元测试
cargo test

# 2. 配置校验 / 列表 / 直接动作（不需要 GUI）
./target/release/rotary check
./target/release/rotary list
./target/release/rotary run touch-test
test -f /tmp/rotary-test && echo run-ok

# 3. 最小覆盖层验证（先打开，再截图）
./target/release/rotary open --hold &
sleep 1
grim -o eDP-1 /tmp/rotary.png
```

## Mango 集成（可选，不属于核心）

`examples/mango.toml` 把 `~/.config/mango/menu.conf` 中的条目组织成三个分类页（布局与窗口、系统、工具），每个动作调用 `~/.config/mango/scripts/menu.sh route '<code>'`。仓库本身不直接修改用户的 Mango 配置，接入通过 chezmoi 完成：

1. 构建并把 `rotary` 安装到 PATH，例如 `sudo pacman -S --needed gtk-layer-shell && cargo build --release && install -Dm755 target/release/rotary ~/.local/bin/rotary`。
2. 把 `examples/mango.toml` 放进 chezmoi 源 `dot_config/rotary/mango.toml`（目标 `~/.config/rotary/mango.toml`）。
3. 在 chezmoi 源 `dot_config/mango/scripts/executable_menu.sh` 中把原 `case "$code" in ... esac` 抽成 `route()` 函数。`route` 分支前要保留 `MANGO_INSTANCE_SIGNATURE` 的自动探测（`mmsg` 需要），并在 fuzzel 选择后调用 `route "$code"`：

```bash
# 在 route() 定义前保留：
[ -n "${MANGO_INSTANCE_SIGNATURE:-}" ] || export MANGO_INSTANCE_SIGNATURE="$(ls -t /run/user/$(id -u)/mango-*.sock | head -1)"

route() {
    local code="${1:-}"
    case "$code" in
        # 原来的 case 分支原样放入，例如：
        sub:monitor) exec bash ~/.config/mango/scripts/monitor-picker.sh ;;
        sub:scenes)  exec bash ~/.config/mango/scripts/session-scenes.sh menu ;;
        # ... 其余 sub: 与 act: 分支 ...
        *) notify-send -a "mango" "总控台" "未知路由: $code" -t 2000 2>/dev/null ;;
    esac
}

# 供 Rotary 调用：
if [ "${1:-}" = "route" ]; then
    [ $# -ge 2 ] || { echo "usage: menu.sh route <code>" >&2; exit 2; }
    route "$2"
    exit 0
fi

# 原 fuzzel 选择逻辑不变；原来末尾的 `case "$code" in` 改为：
route "$code"
```

4. 在 `dot_config/mango/bind.conf` 中把原总控台键位改成：

```text
bindn=SUPER,Grave,spawn_shell,$HOME/.local/bin/rotary open --config $HOME/.config/rotary/mango.toml
```

5. 在 `dot_config/mango/executable_autostart.sh` 中启动常驻 daemon。daemon 必须与键位使用同一份 `--config`，否则转发来的不同配置会被忽略（见“常驻与速度”）：

```bash
$HOME/.local/bin/rotary --daemon --config $HOME/.config/rotary/mango.toml >/dev/null 2>&1 &
```

6. 应用并验证：

```bash
chezmoi apply --force
mango -p
mmsg dispatch reload_config
rotary check --config ~/.config/rotary/mango.toml
rotary open --config ~/.config/rotary/mango.toml
```

按上述方式接入后，`SUPER+Grave` 的绑定命令会通过 daemon 唤起 Mango 的三个分类页；`menu.sh route 'act:dnd'` 等动作会复用原路由表。`menu.conf` 保持不变，仍可作为数据源和回退菜单；`menu.sh` 不带 `route` 参数时仍走原 fuzzel 界面。Rotary 核心不依赖 Mango。

主题联动提示：Mango 当前主题颜色在 `~/.cache/mango/fz-primary.ini` 的 `[colors]` 中（如 `background`、`text`、`selection`、`selection-text`）；可写一个小脚本把对应颜色抄进 `theme.toml`，或直接配置 `general.cursor_command = "mmsg get cursorpos"` 与 `theme`。核心代码不读取该文件。

## 已知限制

- **Linux Wayland（本机实际验证环境）** 运行时验证通过；X11/Windows/macOS 代码按平台 API 实现并保持可编译结构，但本次没有在这些平台的真实会话中运行验证。
- Wayland 的 `position="cursor"` 依赖外部 `cursor_command`；没有它只能居中。
- 全局快捷键在 Wayland 不可靠（见上）；推荐外部快捷键绑定。
- 窗口是 640×640 方形 layer surface，圆环外的四个透明角落与中心透明区域仍属于窗口输入区域；窗口外点击正常落到桌面。要实现窗口内逐像素穿透需额外设置 Wayland input region，不在当前范围内。
- `theme="auto"` 使用 WebKit 的 `prefers-color-scheme` 检测；不同桌面主题实现可能始终返回 dark。
- daemon 运行期间固定使用启动时的 `--config`；转发来的不同 `--config` 被忽略（见上）。
- 多显示器混合 DPI 的坐标换算为近似实现；单显示器/相同缩放多屏正常。
- layer-shell 窗口 `gtk-layer-shell` 对 GTK 窗口的 monitor 切换在已映射时可能触发 remap（库行为）；隐藏状态下重新定位不受影响。重复 open 若已显示，会重新设置 monitor/margin 并重播 UI 状态。

## 目录结构

```text
rotary/
├── Cargo.toml                 # workspace
├── frontend/                  # 纯静态 HTML/CSS/JS
│   ├── index.html
│   ├── style.css
│   └── app.js
├── src-tauri/
│   ├── Cargo.toml
│   ├── build.rs
│   ├── tauri.conf.json
│   ├── capabilities/default.json
│   └── src/
│       ├── main.rs
│       ├── lib.rs             # CLI 分发、check/list/run 逻辑
│       ├── cli.rs
│       ├── config.rs          # TOML 解析、校验、主题、光标输出解析
│       ├── action.rs          # 动作与 cursor_command 执行
│       ├── platform.rs        # 平台窗口/光标/layer-shell
│       ├── app.rs             # Tauri 状态机、热更新、IPC
│       └── logger.rs
├── examples/
│   ├── config.toml
│   ├── theme.toml
│   └── mango.toml
└── docs/rotary.png
```

## License

MIT
