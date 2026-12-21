# Wincy

Windows 上轻量好用的剪贴板历史工具，交互参考 macOS 的 Maccy。仓库里同时保留两套实现，界面与功能一致：

MIT 开源，仅支持 Windows（Electron / Tauri 两套实现都用到了 Win32 API）。

| | Electron 版（根目录） | Tauri 版（`tauri/`） |
| --- | --- | --- |
| 渲染 | 内置 Chromium | 系统 WebView2 |
| 主语言 | Node.js | Rust |
| 安装包体积 | 89.7 MB | **3.4 MB** |
| 免安装主程序 | 201 MB | 15.4 MB |
| 依赖 | npm install 即用 | 需要 Rust 工具链 + MSVC |

两个版本数据目录相互独立（Electron 在 `%APPDATA%\\wincy`，Tauri 在 `%APPDATA%\\com.wincy.app`），可以同时装着对比。

## 功能

- 后台常驻托盘，轮询监听系统剪贴板，自动记录文本与图片
- 全局快捷键呼出历史面板（默认 Ctrl + Shift + V），面板跟随鼠标位置弹出
- 输入即过滤，支持 ↑ ↓ 选择、Enter 粘贴、Alt + 1~9 快速粘贴、Esc 关闭
- 固定 / 取消固定常用条目，固定项永远置顶且不会被自动清理
- 右侧预览面板：图片缩略预览或文本全文预览
- 面板可以拖动：按住底部状态栏（或搜索图标）拖走，位置会被记住，下次还在原地
- 选中后自动模拟 Ctrl + V 粘贴回原来的窗口；Alt + Enter 只写回剪贴板不粘贴
- 历史持久化在 %APPDATA%/wincy/history，图片单独存文件，重启不丢
- 开机自启动、历史条数上限等设置面板

## 运行

```bash
npm install
npm start          # 开发模式运行
npm run smoke      # 冒烟测试：自动弹出面板并检查渲染结果
npm run test:pin   # 固定项排序回归测试
npm run dist       # 打包为 NSIS 安装包 + 便携版 exe
```

Tauri 版（先装 Rust：https://rustup.rs ，选择 MSVC 工具链）：

```bash
cd tauri
npm install
npm run build:ui   # 打包前端脚本（改了 api-entry.js 后要重跑）
npm run build      # 产出 src-tauri/target/release/bundle/nsis/Wincy_x.x.x_x64-setup.exe
```

Rust 版单元测试：

```bash
cd tauri/src-tauri
cargo test --release
```

## 目录结构

```
src/main        主进程：窗口、托盘、快捷键、剪贴板监听、持久化、粘贴
src/renderer    面板界面与设置界面
scripts         图标生成脚本、冒烟测试脚本
assets          托盘与应用图标
```

## 实现要点

- 剪贴板监听：Windows 没有剪贴板变更事件，用 350ms 轮询 + 内容哈希去重；程序自己写入剪贴板时会同步指纹，避免产生重复条目。
- 粘贴回原窗口：用一个常驻的 PowerShell 助手进程（src/main/helper.ps1）调用 Win32 API 取前台窗口句柄、恢复焦点并发送 Ctrl + V。相比每次调用冷启动 PowerShell，只付一次启动成本。
- 数据存储：JSON 索引 + 独立 PNG 文件，避免引入原生数据库依赖，装好依赖即可运行。
- 面板尺寸：渲染层算好内容高度后通过 IPC 让主进程调整窗口高度，窗口随条目数自适应。

## 快捷键

| 操作 | 按键 |
| --- | --- |
| 呼出 / 收起面板 | Ctrl + Shift + V |
| 上下选择 | ↑ ↓ |
| 粘贴选中项 | Enter 或鼠标单击 |
| 仅复制不粘贴 | Alt + Enter |
| 快速粘贴第 N 项 | Alt + 1 ~ Alt + 9 |
| 删除选中项 | Delete（搜索框为空时） |
| 关闭面板 | Esc（有搜索词时先清空搜索词） |
| 拖动面板 | 按住底部状态栏拖动 |

## 隐私与安全

剪贴板历史（含文本和图片）只保存在本机用户数据目录，不联网、不上传。程序会读取前台窗口句柄，仅用于把焦点还给原窗口后模拟 `Ctrl + V`；注册表只在开启「开机自启动」时由系统 API 写入。因此从密码管理器、银行页面复制的内容也会进入历史，介意的话可定期在设置里清除记录。

## 开源协议

[MIT](LICENSE)
