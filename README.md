# Kite

**轻量，但搜索足够聪明。**

Kite 是面向 Windows 的原生应用启动器：按下快捷键，输入你记得的那一点信息——完整名称、中文、拼音、首字母、别名，甚至只是模糊印象——把正确的程序排到最前面并直接启动。

它不追求成为功能最多的桌面工具箱，而是优先解决一件事：

> 用户知道自己大概想找什么，但不一定能准确输入完整名称时，Kite 依然能够快速、稳定地把正确结果排在最前面。

<p align="center">
  <img src="docs/Kite-Github.png" alt="Kite" width="440">
</p>

## 为什么是 Kite

| | 常见重启动器 | 常见轻启动器 | **Kite** |
|---|---|---|---|
| 搜索体验 | 好，但常驻偏重 | 轻，中文/简称常不理想 | **中文 · 拼音 · 别名 · 模糊** 一起做对 |
| 资源占用 | 偏高 | 低 | **原生界面与低内存索引**，无 WebView2 / Node |
| 可扩展性 | 插件很重 | 生态成熟但结果仍可能发散 | **能力外置**：插件独立进程，可卸载，体验留在 Kite |
| 产品重心 | 大而全 | 功能清单 | **搜索准确度 → 响应速度 → 唤起速度** |

技术底座：**Rust + Iced 0.14 + tiny-skia**，不是 Tauri / Electron / WebView2 套壳。

## 界面预览

<p align="center">
  <img src="docs/Kite-界面截图.png" alt="Kite 搜索窗口" width="638">
</p>

全局快捷键呼出搜索窗口；左侧应用图标与名称，右侧快捷序号。输入过程中持续筛选与重排，已置顶的命中优先显示，其余结果按匹配和历史使用排序。

## 核心能力

**启动器本体（始终可用）**

- 全局热键唤起 / 隐藏；系统托盘；多显示器 DPI 下的窗口定位
- 扫描开始菜单、桌面、Scoop、App Paths、UWP / packaged apps 等来源
- Exact / Prefix / Substring / Fuzzy 多路召回，统一评分排序
- 中文、拼音全拼、首字母、用户别名；启动历史、最近使用、置顶与降权
- 右键或 Shift+F10 打开结果操作面板，直接设置 Alias、隐藏入口或忘记当前查询的学习记录
- 已删除程序的残留应用结果可右键“清除记录”，清理使用历史、置顶、Alias 和手动登记；清理后屏蔽残留快捷方式带回的相同入口，可在设置的“已隐藏入口”中恢复
- 在设置中恢复隐藏入口，或登记、改名和移除单个 exe / lnk；快捷方式保留原参数与工作目录
- 内置文件搜索插件，默认关闭；支持类型筛选、重建索引与排除文件夹
- 本地绝对路径直达：打开文件 / 打开所在文件夹
- 网页搜索槽位、常用 Windows 系统入口（回收站、控制面板等）

**官方插件（能力外置，体验内联）**

- 计算器：搜索 `=1+1` 等表达式，Enter 复制结果
- 窗口切换：`win` 列出并切换当前打开的窗口
- 开发者工具：UUID、SHA-256、时间戳、JSON / Base64 独立工具窗

插件是**独立进程**，崩溃或卡顿不拖垮 Kite；删除插件目录后仍是完整启动器。协议不限制语言，详见 [`docs/PLUGIN-DEVELOPMENT.md`](docs/PLUGIN-DEVELOPMENT.md)。

**工程取向**

- 数据留在本机：设置、历史与搜索索引在 `%APPDATA%\com.kite.launcher`；文件读取组件的隔离暂存放在 `%ProgramData%\Kite\FileIndex`
- 启动只执行索引中已验证的 target，不把用户输入拼进 shell
- 性能以代码级基线为主（不依赖反复唤起 UI）测量热路径与故障恢复，见 [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md)

## 系统要求

- Windows 10 / 11 x64
- 无需安装 WebView2 或 Node.js
- 文件搜索可选：面向本机 NTFS 磁盘，首次启用需管理员授权安装按需读取组件

点击主界面“文件”，从列表启用；建库会显示进度。在“设置 → 文件搜索”管理索引和排除文件夹，也可从插件页点击“管理”进入，详见[内置文件搜索](docs/FILE-SEARCH.md)。

## 下载与安装

从 GitHub Releases 下载 `kite-setup.exe` 并运行。安装器会部署程序与运行资源、创建开始菜单 / 桌面快捷方式，并注册卸载入口。

当前**只发布安装版**，完整部署音效、官方插件与卸载信息。安装包尚未代码签名，Windows 可能提示「未知发布者」；请从本仓库 [Releases](https://github.com/NGLSL/Kite/releases) 下载，并核对发布页上的 SHA-256。

覆盖安装会就地更新；设置、历史、置顶项、别名与用户插件一般无需迁移。

## 从源码构建

本机开发环境：Rust stable、MSVC 工具链、Visual Studio Build Tools（Desktop development with C++）。按改动范围做必要检查：

```powershell
cargo check --locked --offline
git diff --check
```

需要运行界面定位问题时可用 `cargo run --locked`；依赖未缓存时先正常获取依赖，再使用离线检查。完整检查、官方插件构建、Release 编译和 NSIS 打包由 GitHub Actions 完成，本机无需安装 NSIS。

需要安装包时，在 Actions 中手动运行 **Build Windows application**。工作流会在独立 Windows runner 上验证安装、同版本覆盖与卸载，再提供安装器、SHA-256 和验收报告。正式发布使用已通过 CI 的 `main` 提交上的注释 tag，完整流程见[发布规范](docs/RELEASING.md)。

## 项目结构

```text
src/app/             应用扫描、UWP、启动
src/search/          规范化、拼音、召回与排序
src/file_search/     内置文件搜索控制器与后台生命周期
crates/             低内存文件索引内核与按需元数据服务
src/storage/         SQLite 设置、置顶项、历史
src/system/          热键、托盘、图标、音效、窗口定位
src/plugin/          插件 Host / 协议 / 安装
src/ui/              Iced 窗口与交互
official-plugins/    官方插件 Rust workspace（独立进程）
icons/ resources/    图标与运行资源
installer/ scripts/  NSIS 与构建脚本
docs/                需求、性能、插件与开发规范
```

更细的模块职责与修改规则见 [`AGENTS.md`](AGENTS.md) 与 [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md)。

## 性能

Kite 为原生桌面程序；启用文件搜索时，按需元数据服务单独运行，关闭插件或退出后停止读取。默认性能基线覆盖应用搜索热路径、插件故障、系统恢复与存储升级；真窗口唤起延迟保留脚本抽检。

代码基线入口与历史数据见 [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md)，百万级文件索引的查询延迟、就绪时间与常驻内存见[文件搜索验证摘要](docs/FILE-SEARCH-VALIDATION.md)。数字随硬件与索引规模变化，请以文档内测量条件为准。

## 插件与扩展

- 用户：设置 → 插件，控制内置文件搜索开关，以及外部插件的启停、导入和官方包；文件索引和排除目录集中在“设置 → 文件搜索”
- 作者：阅读 [`docs/PLUGIN-DEVELOPMENT.md`](docs/PLUGIN-DEVELOPMENT.md)（Plugin API v1，stdio JSON-RPC）

适合做插件的：删除后 Kite 仍是启动器的能力（计算、窗口切换、编码 / 哈希、翻译、AI 等）。应留在 Core 的：应用索引与启动、URL / 网页搜索、文件搜索集成、历史排序、热键托盘。

## 贡献

提交前请阅读 [`AGENTS.md`](AGENTS.md) 与 [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md)，执行与改动相关的必要检查，默认使用：

```powershell
cargo check --locked --offline
git diff --check
```

Issue / PR 请说明变更内容、验证方式，以及适用的 Windows 环境。完整检查与安装验收交给 Actions；涉及窗口、热键、托盘、扫描或启动时，另行注明已执行的运行验证及仍需人工验证的部分。

## 开源参考

产品定位与工程实践参考了以下项目：

- [ZeroLaunch-rs](https://github.com/ghost-him/ZeroLaunch-rs/)
- [LaunchyQt](https://github.com/samsonwang/LaunchyQt)
- [Flow Launcher](https://github.com/Flow-Launcher/Flow.Launcher)
- [ZTools](https://github.com/ZToolsCenter/ZTools)

感谢 [LINUX DO](https://linux.do/) 社区对开源项目的支持。

## 隐私

应用索引、设置、启动历史与诊断日志均保存在本机，**无遥测、无统计上报**。

- 「检查更新」会请求 GitHub API；确认下载时从 GitHub Releases 获取安装包
- 网页搜索会把查询发送到用户本机配置的搜索引擎
- 内置文件搜索仅在启用后读取本机名字元数据；后台组件按用户隔离，不读取文件内容

Kite 不会把本地索引、启动历史或日志发给维护者。用户主动打开的外部网站与应用遵循各自策略。

## 许可证

[Apache License 2.0](LICENSE)
