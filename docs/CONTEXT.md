# Kite 领域词汇

仅记录业务概念，不写实现细节。

| 术语 | 含义 |
|------|------|
| **AppItem** | 索引中的一条可启动应用（有稳定 id / target） |
| **Query** | 用户在搜索框输入的原始字符串；经 Normalizer 后参与匹配 |
| **MatchScore** | 本次 Query 与某 AppItem 的文本匹配质量（Exact/Prefix/…） |
| **Alias** | 缩写到应用的映射；Phase 2 为内置，用户自定义属后续 |
| **Usage / Frequency** | 某 AppItem 被 Kite 启动的次数 |
| **Recency** | 某 AppItem 最近一次被启动的相对时间 |
| **Query History** | 「某 Query 最终选了哪个 AppItem」的配对记忆 |
| **选择置信度 Confidence** | 某 Query 下某个 AppItem 的选择次数占该 Query 总选择次数的比例 |
| **Learned Relation** | 同一 Query 下反复稳定选中同一 AppItem（次数与占比均过阈值）所形成的习得关系 |
| **配对新鲜度 Freshness** | Query→App 关系按最近使用时间衰减的程度；陈旧关系不再长期霸榜 |
| **FinalScore** | MatchScore + 各类加分后的最终排序分 |
| **明确匹配保护** | 高质量 Match（如 Name Exact）不得被历史分压到低质量匹配之下 |
| **Pin（置顶）** | 用户明确指定优先展示的结果，沿用已有 pinned 记录。非空 Query：已命中的置顶项排在普通命中之前，各组内保留原有排序，文件、应用及合并入口统一生效；状态提示与明确路径直达保留其专用位置。空 Query：检索 API 优先返回置顶项；UI 仪表盘按最近使用区与已置顶区展示。 |
| **文件模式** | 用户显式开启的文件搜索态；文件命中优先于应用等其余命中。内置文件搜索未启用时，列表提供启用入口（见 ADR 0003） |
| **内置文件搜索** | 默认关闭的文件名搜索能力；插件页提供开关和管理入口，独立设置页管理索引与排除目录。启用后建立索引并同步文件变化。 |
| **排除文件夹** | 从文件搜索结果中隐藏指定目录及其子树，按每条路径生效，保留范围外的硬链接名称。排除不改变底层名字采集范围。 |
| **Demote（降权）** | 用户对某入口的可撤销负偏好；非保护层扣分后移，不删除索引项、不改启动目标 |
| **匹配位置证据** | 命中在原名称上的 start/span/gaps/edit_cost；不可映射记未知，不当作最优起点 |
| **搜索代际** | Query 代际 + 索引代际；过期结果不得合并进当前列表 |
| **评分诊断** | 命中字段→验证方式→分/偏好标签→归并入口的调试明细，不改变排序 |
| **SourceLayer / Tier** | 索引来源的产品分层，用于空 Query 可见性与弱匹配降噪，**不是**用户 Demote/Alias。**Tier A Formal（白名单）**：Start Menu/Desktop/UWP/apps-folder/用户 Portable。**Tier B System**：Kite curated 系统入口（`system_entries`），不扫 System32。**Tier C Discovery/Command**：App Paths/Uninstall/Scoop/WinGet/WindowsApps/Chocolatey/PATH 非系统命令目录/Codex Desktop CLI——可作 alias/元数据/精确命令或兜底，**默认不当正式应用刷屏**。未知 source 默认 Supplemental（不当正式应用） |
| **ResultSource** | 单条 **Result** 的展示/行为来源：App / File / Web / Builtin / Plugin。与 SourceLayer（索引分层）、AppItem.source（扫描来源字符串）不是同一概念；插件结果用 Plugin { plugin_id, provider_id } |
| **文件类型筛选** | 文件搜索模式下由用户选定的文件类别，只约束文件结果；类别按文件扩展名或目录身份判定，不代表文件内容类型。 |
| **ResultAction** | Result 携带的行为：Result 管展示，Action 管行为（LaunchApp / OpenFile / OpenLocalPath / RevealPath / OpenUrl / CopyText / Plugin）。路径直达只从已确认存在的用户绝对路径生成，执行时复核。启动入口逐步改为执行该字段，而不是在 UI 里硬编码 AppItem |
| **Plugin** | 外部能力包（manifest + runtime）；能力可插拔，体验留在 Kite |
| **Provider / Trigger** | 插件查询能力与触发条件（prefix/keyword） |
| **Provider Mode** | Trigger 命中后的独占查询态；搜索框保留，不与 Core 混排 |
| **Panel Schema** | 声明式面板块（text/value/key_value/notice/divider），无 HTML/WebView |
| **NativeAction / PluginAction** | Kite 直接执行 vs 回调 plugin/execute；V1 NativeAction 仅 copy_text / open_url / open_path |
| **Host API** | 插件→宿主极少量能力：`host/clipboard.write` / `host/open_url` / `host/open_path` / `host/hide_kite`；能用 NativeAction 就不要走 Host API |
| **Plugin Runtime State** | Dormant/Starting/Ready/Faulted/Disabled/Incompatible |
