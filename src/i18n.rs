//! Grove has one UI language per process. Only translate application text,
//! never paths, labels, user-defined names or persisted identifiers.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default, Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en")]
    English,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

impl Language {
    pub fn activate(self) {
        ENGLISH.store(self == Self::English, Ordering::Relaxed);
    }
    pub fn locale(self) -> &'static str {
        match self {
            Self::Chinese => "zh-CN",
            Self::English => "en",
        }
    }
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

// Keep both templates checked by the Rust compiler. Arguments are evaluated once.
#[macro_export]
macro_rules! tr_format {
    ($zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() {
            format!($en $(, $arg)*)
        } else {
            format!($zh $(, $arg)*)
        }
    };
}

pub fn tr(source: &str) -> &str {
    if !english() {
        return source;
    }
    match source {
        "未提交" => "Uncommitted",
        "已提交" => "Committed",
        "工作区干净" => "Clean",
        "工作区状态未知" => "Working tree unknown",
        "待开始" => "Not started",
        "进行中" => "In progress",
        "等待中" => "Waiting",
        "已完成" => "Done",
        "待验收" => "Awaiting review",
        "按任务分组" => "Group by task",
        "平铺列表" => "Flat list",
        "按仓库分组" => "Group by repo",
        "按迭代分组" => "By iteration",
        "迭代" => "Iteration",
        "名称" => "Name",
        "仓库" => "Repository",
        "分支 / 提交" => "Branch / Commit",
        "类型" => "Type",
        "最近提交" => "Last commit",
        "创建时间" => "Created",
        "最近进行" => "Recent activity",
        "任务名称" => "Task name",
        "文档" => "Docs",
        "目录" => "Folder",
        "跟随系统" => "System",
        "目录已添加" => "Folder already added",
        "请选择要排除的子目录" => "Choose a subfolder to exclude",
        "不能排除扫描根目录或其上级，请暂停对应目录" => {
            "Pause the scan root instead of excluding it or a parent folder"
        }
        "请选择目录" => "Choose a folder",
        "此目录已排除，请先取消排除" => "Remove this folder from exclusions first",
        "需要用户目录" => "Home directory required",
        "设置文件无法读取" => "Cannot read settings",
        "找不到命令行工具" => "Command-line tool not found",
        "请求失败，请检查网络与登录" => {
            "Request failed. Check your connection and sign-in."
        }
        "请求超时" => "Request timed out",
        "读取失败" => "Read failed",
        "返回内容过大" => "Response too large",
        "目标分支无效" => "Invalid target branch",
        "未配置 origin" => "No origin configured",
        "不支持该 origin 地址" => "Unsupported origin URL",
        "当前工作树没有提交" => "No commits in this worktree",
        "当前分支没有提交" => "No commits on this branch",
        "提交已变化，请刷新" => "Commit changed. Refresh to continue.",
        "本地冲突" => "Local conflict",
        "工作区未知" => "Working tree unknown",
        "分离 HEAD · 无来源分支" => "Detached HEAD · No source branch",
        "远端无该分支" => "Branch missing on remote",
        "推送未知" => "Push status unknown",
        "已推送" => "Pushed",
        "跟踪引用一致" => "Tracking ref matches",
        "待推送" => "Not pushed",
        "远端领先" => "Remote ahead",
        "分支分叉" => "Diverged",
        "当前为目标分支" => "Already on target",
        "已合入" => "Merged",
        "本地目标含此提交" => "Local target contains this commit",
        "目标不含此提交" => "Target lacks this commit",
        "远端无目标分支" => "Target missing on remote",
        "合入未知" => "Merge unknown",
        "检查期间分支发生变化，请刷新" => {
            "Branch changed during checks. Refresh to continue."
        }
        "标签" => "Label",
        "任务分支" => "Task branch",
        "目录规则" => "Folder rule",
        "未知来源" => "Unknown source",
        "事件无效" => "Invalid event",
        "配置不是 JSON 对象" => "Configuration must be a JSON object",
        "hooks 格式不兼容" => "Incompatible hooks format",
        "SessionStart 格式不兼容" => "Incompatible SessionStart format",
        "请先将 Grove 安装到应用程序" => "Install Grove in Applications first",
        "程序路径无效" => "Invalid app path",
        "安装目录含有无法安全转义的字符" => {
            "The installation path contains characters that cannot be escaped safely"
        }
        "不修改符号链接" => "Symbolic links cannot be edited",
        "配置文件不兼容" => "Incompatible configuration file",
        "目录无效" => "Invalid folder",
        "配置已被其他程序更改，请重试" => {
            "Another app changed the configuration. Try again."
        }
        "请核对两份工具的 Hook 配置" => "Review the hook settings in both tools",
        "文档已移动，请重新选择任务" => "Document moved. Select the task again.",
        "工作树标签对象" => "Worktree label object",
        "标签存在重复字段，请先核对" => {
            "Duplicate fields in label. Check the file first."
        }
        "迭代必须为单行文本" => "Use a single line for the iteration",
        "请输入迭代，或选择「清除指定」" => {
            "Enter an iteration or choose Clear override"
        }
        "迭代最多 128 个字符" => "Use at most 128 characters for the iteration",
        "工作树尚未核实，请重新扫描" => "Worktree not verified. Rescan first.",
        "Git 目录为符号链接，无法写入" => {
            "Cannot write through a symlink to the Git directory"
        }
        "标签引用与当前检出不符，请先核对" => {
            "Label ref differs from checkout. Check it first."
        }
        "标签已变化，请刷新后重试" => "Label changed. Refresh and try again.",
        "标签已移除，请刷新后重试" => "Label removed. Refresh and try again.",
        "修改后的标签超过 1 MiB" => "Updated label exceeds 1 MiB",
        "编辑期间标签已变化，未覆盖，请重新载入" => {
            "Label changed while editing. Reload to avoid overwriting it."
        }
        "无法校验新标签" => "Cannot validate the new label",
        "其他窗口正在编辑，请稍后重试" => {
            "Another window is editing. Try again later."
        }
        "无法取得标签写入锁，请检查权限或稍后重试" => {
            "Cannot lock label. Check permissions or retry."
        }
        "无法在 Git 私有目录创建临时文件" => {
            "Cannot create a temporary file in the private Git directory"
        }
        "标签只读或不是普通文件" => "Label is read-only or not a regular file",
        "无法新建标签，文件可能已存在" => {
            "Cannot create label. The file may already exist."
        }
        "替换标签失败" => "Cannot replace label",
        "写入后标签已变化，请重新核对" => {
            "Label changed after saving. Check it again."
        }
        "写入后工作树已变化，请重新扫描" => {
            "Worktree changed after saving. Rescan first."
        }
        "未检测到此应用，请在设置中选择 .exe 文件" => {
            "App not found. Select an .exe in Settings."
        }
        "应用已移动，请重新选择 .exe 文件" => "App moved. Select its .exe again.",
        "缺少 Windows 系统目录" => "Windows system directory missing",
        "无法启动文件资源管理器" => "Cannot start File Explorer",
        "打开目标无效" => "Invalid open target",
        "不支持的打开目标" => "Unsupported open target",
        "无法打开，请检查默认应用或协议关联" => {
            "Cannot open. Check the default app or protocol handler."
        }
        "文件资源管理器" => "File Explorer",
        "访达" => "Finder",
        "在文件资源管理器中显示" => "Show in File Explorer",
        "在访达中显示" => "Show in Finder",
        "启动程序不存在，请重新选择" => "Launcher missing. Choose another one.",
        "请指定 .exe 可执行文件" => "Choose an .exe file",
        "工作树已移走或不在扫描范围内" => "Worktree moved or outside scan scope",
        "工作树失效，请重新扫描" => "Worktree unavailable. Rescan first.",
        "工作树或代码版本已变化，请重新扫描" => {
            "Worktree or revision changed. Rescan first."
        }
        "请先选择应用" => "Select an app first",
        "未找到应用，请改选" => "App not found. Choose another one.",
        "需刷新工作树身份" => "Refresh worktree identity",
        "部分文件不可读" => "Some files are unreadable",
        "包含子仓库，处理后请重新检查" => {
            "Contains nested repositories. Resolve them and recheck."
        }
        "主工作树或独立克隆" => "Main worktree or independent clone",
        "工作树已锁定" => "Worktree locked",
        "包含扫描根目录" => "Contains a scan root",
        "工作树登记异常" => "Invalid worktree registration",
        "Git 登记指向其他位置" => "Git registration points elsewhere",
        "仓库有未完成的操作" => "Unfinished operation in this repository",
        "当前提交有变化" => "Current commit changed",
        "包含子模块" => "Contains submodules",
        "索引含跳过检查的文件" => "Index contains files skipped by Git",
        "有忽略文件" => "Ignored files",
        "有未跟踪文件" => "Untracked files",
        "有未提交修改" => "Uncommitted changes",
        "本地文件" => "Local files",
        "无法核对工作树标签" => "Cannot verify worktree label",
        "工作树标签已变化，请刷新" => "Worktree label changed. Refresh first.",
        "未通过清理检查" => "Cleanup check failed",
        "工作树信息失效" => "Stale worktree information",
        "文件或标签已变化，请重新检查" => "Files or label changed. Recheck first.",
        "工作树标签已变化" => "Worktree label changed",
        "Git 未移除工作树，请刷新检查" => {
            "Git did not remove the worktree. Refresh to check."
        }
        "清理范围发生变化，请重新检查" => "Cleanup scope changed. Recheck first.",
        "已停止后续清理" => "Remaining cleanup stopped",
        crate::model::AI_RULE => {
            "When you create a worktree, first take it over or add a missing label, run git rev-parse --absolute-git-dir inside it. Write worktree-label.json as UTF-8 in the returned directory. Use one JSON object per worktree. Include version (number 1), name (this worktree’s role), purpose (one sentence), features (nonempty array of feature keywords) and ref (full branch ref or full commit ID for detached HEAD). If a task ID exists, set taskId consistently across repositories. If you know the user’s goal, describe it briefly in taskName and use the same title across repositories. Do not invent task IDs.\n\nOnly copy iteration verbatim when the user or task record explicitly specifies it. Never infer it from a branch, folder, task ID or commit. Omit it until confirmed. Preserve valid fields and verify conflicts first. Do not include timestamps, sensitive information or launch commands. Read the file back and report the directory and cause of any failure."
        }
        "未标注" => "Unlabeled",
        "待补标" => "Incomplete",
        "格式错误" => "Malformed",
        "版本不支持" => "Unsupported version",
        "无法读取" => "Unreadable",
        "待复核" => "Needs review",
        "已标注" => "Labeled",
        "标签 · iteration" => "Label · iteration",
        "分支前缀" => "Branch prefix",
        "未标明" => "Unspecified",
        "有改动" => "Changed",
        "请填写日期，如 2026-12-25 18:30" => "Enter a date, e.g. 2026-12-25 18:30",
        "本地时间无效" => "Invalid local time",
        "开始时间必须早于结束时间" => "Start must be before end",
        "全部时间" => "All time",
        "1 周内" => "Past week",
        "1 个月内" => "Past month",
        "自定义" => "Custom",
        "时间未知" => "Unknown time",
        "全部工作树" => "All worktrees",
        "待标注" => "Unlabeled",
        "分离 HEAD" => "Detached HEAD",
        "未关联任务" => "No task",
        "我的任务" => "My tasks",
        "收藏的任务" => "Favorites",
        "历史任务" => "Task history",
        "多迭代" => "Multiple",
        "未指定迭代" => "No iteration",
        "交付标记：待验收" => "Delivery - Awaiting review",
        "下一步" => "Next step",
        "备注" => "Notes",
        "等待原因" => "Waiting for",
        "未提交及已提交" => "Uncommitted and committed",
        "未检测到改动" => "No changes detected",
        "改动待核对" => "Changes unknown",
        "只支持 HTTPS" => "HTTPS only",
        "未找到任务记录" => "Task record not found",
        "工作树根目录无效" => "Invalid worktree root",
        "路径不是有效的 Unicode 文本" => "Path is not valid Unicode",
        "缺少 HEAD" => "Missing HEAD",
        "无效的工作树登记" => "Invalid worktree registration",
        "工作树已退出扫描范围" => "Worktree outside scan scope",
        "关联目录已变化" => "Linked folder changed",
        "原扫描位置已变化" => "Original scan location changed",
        "工作树登记已失效" => "Stale worktree registration",
        "登记指向不同位置" => "Registration points elsewhere",
        "仓库或登记不匹配" => "Repository or registration mismatch",
        "独立任务" => "Standalone task",
        "请填写完整会话 ID" => "Enter a full session ID",
        "索引目录为符号链接" => "Index folder is a symlink",
        "请输入 Codex 会话链接或完整会话 ID" => {
            "Enter a Codex session URL or full session ID"
        }
        "会话名称限 100 字且不能换行" => "Use one line and at most 100 characters",
        "无法识别 Codex 会话索引" => "Unrecognized Codex session index",
        "路径无效" => "Invalid path",
        "标签页已关闭或已切换目录，请重新查找" => {
            "Tab closed or directory changed. Search again."
        }
        "终端操作失败，请检查「隐私与安全性 → 自动化」授权及终端版本" => {
            "Terminal action failed. Check Privacy & Security → Automation and your terminal version."
        }
        "终端启动失败" => "Cannot start terminal",
        "未安装 Ghostty，请在「AI 与终端」选择系统终端" => {
            "Ghostty is not installed. Select the system terminal in AI & Terminal."
        }
        "未获取 Ghostty 终端 ID" => "No Ghostty terminal ID returned",
        "Windows 终端请在工作树目录重新打开" => {
            "Reopen Windows Terminal in the worktree folder"
        }
        "未找到 Windows PowerShell" => "Windows PowerShell not found",
        "无法打开终端，请检查安装和工作目录" => {
            "Cannot open terminal. Check the installation and working folder."
        }
        "会话 ID 无效" => "Invalid session ID",
        "无法恢复 Claude Desktop 会话，请检查登录或改用终端" => {
            "Cannot resume the Claude Desktop session. Check sign-in or use the terminal."
        }
        "工作树未找到，请重新扫描或指定项目" => {
            "Worktree not found. Rescan or choose a project."
        }
        "工作树已变化，请重新扫描" => "Worktree changed. Rescan first.",
        "侧栏" => "Sidebar",
        "列表背景" => "List background",
        "正文" => "Text",
        "辅助文字" => "Secondary text",
        "分隔线" => "Divider",
        "强调色" => "Accent",
        "链接" => "Link",
        "选中行" => "Selected row",
        "选中文字" => "Selected text",
        "迭代一" => "Iteration 1",
        "迭代二" => "Iteration 2",
        "迭代三" => "Iteration 3",
        "瓷白" => "Porcelain",
        "雾蓝" => "Mist",
        "暖砂" => "Sand",
        "石墨" => "Graphite",
        "松林" => "Pine",
        "暮紫" => "Dusk",
        "需要普通文件" => "Expected a regular file",
        "超过 64 KB" => "Over 64 KB",
        "主题版本或名称无效" => "Invalid theme version or name",
        "颜色字段无效" => "Invalid color field",
        "已复制分支或提交" => "Copied branch or commit",
        "读取中…" => "Reading…",
        "\n… 文件过长，仅显示前 16,384 个字符" => {
            "\n… Showing the first 16,384 characters"
        }
        "当前工作树没有标签。" => "This worktree has no label.",
        "无法读取标签，请检查权限、文件类型与大小。" => {
            "Cannot read label. Check permissions, file type and size."
        }
        "目标已不在筛选范围内，请重新选择" => {
            "Target outside current filter. Select again."
        }
        "已复制任务上下文" => "Task context copied",
        "已复制补标指令" => "Label instructions copied",
        "已复制路径" => "Path copied",
        "已复制版本号" => "Version copied",
        "已复制 AI 提示词" => "AI prompt copied",
        "正在核实工作树，请稍后选择" => "Verifying worktrees. Select again shortly.",
        "仍有工作树尚未核实，扫描完成后可用推荐删除" => {
            "Some worktrees are unverified. Suggestions will be available after scanning."
        }
        "当前列表没有符合推荐条件的项目" => {
            "No items meet the suggested cleanup criteria"
        }
        "任务" => "Tasks",
        "工作树" => "Worktrees",
        "迭代未知，不自动勾选" => "Unknown iteration. No automatic selection.",
        "按工作区排除各自最新迭代" => "Excludes each workspace’s latest iteration",
        "取消全选" => "Deselect all",
        "全选" => "Select all",
        "任务 / 工作树数" => "Task / Count",
        "工作树 / 分支" => "Worktree / Branch",
        "建议" => "Suggestion",
        "当前筛选没有匹配项" => "No matches for these filters",
        "取消" => "Cancel",
        "正在核实…" => "Verifying…",
        "检查所选…" => "Check selected…",
        "已选" => "Selected",
        "受保护" => "Protected",
        "未选" => "Not selected",
        "推荐" => "Suggested",
        "保留" => "Keep",
        "本地引用" => "Local ref",
        "已复制交付清单" => "Delivery checklist copied",
        "远端核对" => "Remote check",
        "本地跟踪引用" => "Tracking refs",
        "请重新检查" => "Check again",
        "合入目标 · 整个任务" => "Merge target · Entire task",
        "留空按各项目迭代/dev、origin 默认分支、main 依次选择。核对只读远端引用，不拉取代码。" => {
            "Leave blank to try each project’s iteration/dev, the default branch on origin, then main. Only remote refs are read. No code is fetched."
        }
        "本地" => "Local",
        "核对远端" => "Check remote",
        "复制交付清单" => "Copy checklist",
        "接下来要做什么？" => "What’s next?",
        "补充说明" => "Add a note",
        "等待谁或什么条件？" => "Who or what are you waiting for?",
        "自动选择目标分支" => "Auto-select target branch",
        "任务详情" => "Task details",
        "取消收藏" => "Unfavorite",
        "收藏" => "Favorite",
        "清理…" => "Clean up…",
        "概览" => "Overview",
        "交付检查" => "Delivery",
        "维护" => "Maintenance",
        "正在检查改动…" => "Checking changes…",
        "待重新扫描" => "Rescan required",
        "任务资料" => "Resources",
        "任务记录" => "Task record",
        "复制上下文" => "Copy context",
        "改动检查中" => "Checking…",
        "返回任务概览后继续开发" => "Return to Overview to resume",
        "改动检查中，请稍后再试" => "Still checking changes. Try again shortly.",
        "未检测到有改动的项目" => "No projects with changes",
        "请先在任务设置中选择恢复内容" => {
            "Choose what to resume in task settings first"
        }
        "检查中…" => "Checking…",
        "未指定" => "Unset",
        "分支" => "Branch",
        "创建" => "Created",
        "文件夹" => "Folder",
        "不可用" => "Unavailable",
        "提交" => "Commit",
        "改动" => "Changes",
        "未提交包括暂存、未暂存和未跟踪文件。已提交依据本工作树当前检出的本地 Git 记录判断。刷新后更新。" => {
            "Uncommitted includes staged, unstaged and untracked files. Commits are detected from this checkout’s local Git history. Refresh to update."
        }
        "来源" => "Source",
        "路径" => "Path",
        "主工作树" => "Main worktree",
        "附加工作树" => "Linked worktree",
        "复制补标指令" => "Copy label instructions",
        "未选择工作树" => "No worktree selected",
        "‹ 返回原列表" => "‹ Back to list",
        "工作树详情" => "Worktree details",
        "更多操作" => "More actions",
        "任务名冲突，请核对同一任务的标签。" => {
            "Conflicting task titles. Review the labels for this task."
        }
        "同一任务" => "Same task",
        "只看此任务" => "Only this task",
        "未发现其他关联工作树" => "No other linked worktrees found",
        "快速打开" => "Quick open",
        "仅本次使用其他应用" => "Use another app once",
        "复制路径" => "Copy path",
        "工作树正在核对，完成后再编辑" => {
            "Wait for worktree verification before editing"
        }
        "标签归属已变化，请关闭并刷新" => {
            "Label ownership changed. Close and refresh."
        }
        "请核对重新载入的值，再保存。" => "Review the reloaded values before saving.",
        "修改为" => "Change to",
        "已有迭代" => "Existing iterations",
        "移除 iteration 字段，恢复自动识别" => {
            "Remove the iteration field and resume automatic detection"
        }
        "取消清除" => "Undo clear",
        "清除指定" => "Clear override",
        "当前工作树" => "Current worktree",
        "元数据" => "Metadata",
        "无标签" => "No label",
        "分支前缀 · 无标签" => "Branch prefix · No label",
        "无标签时只记录版本、当前 Git 引用和迭代，任务描述待补标。" => {
            "A new label contains only the version, current Git ref and iteration. Add the task description later."
        }
        "清除后可回退到分支前缀。只修改本地标签，不改 Git 分支。" => {
            "Clearing may restore the branch prefix. Only local labels change. Git branches stay intact."
        }
        "只修改本地标签，不改 Git 分支。自动交付目标随迭代更新。" => {
            "Only local labels change. Git branches stay intact. Automatic delivery targets follow the iteration."
        }
        "正在核对标签…" => "Checking labels…",
        "正在保存…" => "Saving…",
        "输入或选择迭代" => "Enter or select an iteration",
        "没有需要修改的工作树" => "No worktrees to update",
        "重新核对" => "Recheck",
        "完成" => "Done",
        "保存修改" => "Save changes",
        "任务成员已变化，请关闭后重新编辑" => {
            "Task members changed. Close and edit again."
        }
        "扫描完成后可检查工作树" => "Worktrees can be checked after scanning",
        "批量删除工作树" => "Bulk delete worktrees",
        "正在统计…" => "Calculating…",
        "按文件大小估算，排除 Git 管理目录与嵌套仓库。清理前会只读核对 origin。" => {
            "Estimates exclude Git metadata and nested repos. Grove checks origin without modifying it before cleanup."
        }
        "重新统计" => "Recalculate",
        "清理工作树…" => "Clean up worktrees…",
        "未移除" => "Kept",
        "已清理" => "Removed",
        " · 包含所选任务中筛选隐藏的项目" => {
            " · Includes hidden projects in selected tasks"
        }
        "全选可清理项" => "Select all eligible",
        "重新检查" => "Recheck",
        "将删除列出的目录和各自的 worktree-label.json，无法从 Grove 恢复。保留本地分支、主仓、远端和任务记录。复查未通过的工作树将跳过。" => {
            "Grove will delete these directories and their worktree-label.json files. This cannot be undone in Grove. Local branches, main repositories, remotes and task records will stay. Worktrees that fail the final check will be skipped."
        }
        "分离 HEAD · 已核实提交" => "Detached HEAD · Commit verified",
        "本次未提交代码" => "No new commits",
        "只读核对 origin，目标分支可在「交付检查」中调整。预计释放量按文件大小估算。" => {
            "Checks origin without modifying it. Set targets in Delivery. Savings are estimated from file sizes."
        }
        "本地分支和任务记录已保留" => "Local branches and task records retained",
        "移除所选…" => "Remove selected…",
        "返回修改" => "Go back",
        "当前项完成后停止" => "Stop after current",
        "停止后续清理" => "Stop cleanup",
        "正在清理，请稍候…" => "Cleaning up. Please wait…",
        "本次扫描未找到任务工作树。以下是历史记录，无法恢复文件。重新识别到同一任务后将自动沿用备注和状态。" => {
            "No worktrees found for this task. This record cannot restore files. Notes and status will be reused if the task is detected again."
        }
        "上次检出的项目" => "Last checked-out projects",
        "搜索工作树  Ctrl+F" => "Search worktrees  Ctrl+F",
        "搜索工作树" => "Search worktrees",
        "搜索任务名、迭代、分支或模块   ⌘F" => {
            "Tasks, iterations, branches, modules   ⌘F"
        }
        "搜索任务名、迭代、分支或模块" => {
            "Search tasks, iterations, branches, modules"
        }
        "关于 Grove" => "About Grove",
        "设置…" => "Settings…",
        "退出 Grove" => "Quit Grove",
        "快速打开…" => "Quick open…",
        "刷新" => "Refresh",
        "帮助" => "Help",
        "Grove 帮助" => "Grove Help",
        "通用" => "General",
        "外观" => "Appearance",
        "工作区与扫描" => "Workspaces",
        "打开方式" => "Open with",
        "AI 标签" => "AI labels",
        "键盘快捷键" => "Shortcuts",
        "AI 与终端" => "AI & Terminal",
        "筛选侧栏" => "Filter sidebar",
        "搜索项目" => "Search projects",
        "就绪" => "Ready",
        "保存失败，仅在当前窗口生效" => {
            "Save failed. Changes apply only to this window."
        }
        "设置不可写，仅在当前窗口生效" => {
            "Settings are read-only. Changes apply only to this window."
        }
        "正在核对其余目录…" => "Checking remaining folders…",
        "尚未添加目录" => "No folders added",
        "正在扫描…" => "Scanning…",
        "扫描 · " => "Scan · ",
        "结果不完整 · 重试" => "Incomplete · Retry",
        "增量更新完成" => "Changes refreshed",
        "工作树已刷新，请重新选择目标" => {
            "Worktrees refreshed. Select the target again."
        }
        "打开工作树" => "Open worktree",
        "仅本次使用…" => "Open once with…",
        "复制分支或提交" => "Copy branch or commit",
        "返回原列表" => "Back to list",
        "查看标签文件" => "View label file",
        "⌄  任务识别规则" => "⌄  Task matching rules",
        "›  任务识别规则" => "›  Task matching rules",
        "标签优先 · 分支与目录补充" => "Labels first, then branches and folders",
        "先读有效标签，再看 task/ 分支，其余按下列顺序匹配。{task} 取一段目录名，** 匹配任意层级。" => {
            "Grove checks labels, then task/ branches, then these rules in order. {task} captures one folder name. ** matches any depth."
        }
        "已停用" => "Disabled",
        "核对中…" => "Checking…",
        "0 棵匹配" => "No matches",
        "上移" => "Up",
        "下移" => "Down",
        "编辑" => "Edit",
        "移除" => "Remove",
        "＋ 添加规则" => "＋ Add rule",
        "智能扫描会核对 Git 登记，寻找同一本地仓库在其他位置的工作树。独立克隆可用额外目录补充。指定目录模式仅扫描已添加的位置。" => {
            "Smart scan uses Git registrations to find linked worktrees elsewhere. Add extra folders for independent clones. Selected folders mode searches only the folders you add."
        }
        "按语言" => "By language",
        "按项目" => "By project",
        "界面缩放" => "Interface scale",
        "列表密度" => "Row height",
        "紧凑 · 23 px" => "Compact · 23 px",
        "标准 · 27 px" => "Standard · 27 px",
        "宽松 · 31 px" => "Roomy · 31 px",
        "主视图" => "Main view",
        "工作树分组" => "Worktree layout",
        "侧栏页签" => "Sidebar tab",
        "任务分组" => "Task layout",
        "平铺任务" => "Flat tasks",
        "时间依据" => "Time basis",
        "记住视图、分组、侧栏和时间依据。重启清空搜索和筛选。" => {
            "Grove remembers the view, groups, sidebar and time basis. Search and filters reset at launch."
        }
        "布局" => "Layout",
        "左右分栏" => "Side panes",
        "还原栏宽" => "Reset panes",
        "工作树列宽" => "Worktree columns",
        "还原列宽" => "Reset widths",
        "从分支名前缀解析迭代" => "Read iteration from the branch prefix",
        "优先使用标签中的 iteration，缺失时才读取分支开头的四段数字。" => {
            "The iteration label takes priority. If missing, use a four-part numeric branch prefix."
        }
        "继续开发" => "Resume task",
        "默认打开上次使用的项目。首次优先选择有未提交改动的项目。同一路径只打开一次。" => {
            "Reopen the last project. On first use, prefer a project with uncommitted changes. Each path opens once."
        }
        "打开上次使用的项目" => "Open last project",
        "打开所有有改动的项目" => "Open all changed projects",
        "打开任务记录" => "Open task record",
        "打开任务工作区目录" => "Open task workspace folder",
        "在任务工作区打开终端" => "Open a terminal in the task workspace",
        "打开任务记录中的 HTTPS 链接（最多 8 个）" => {
            "Open HTTPS links in the task record (up to 8)"
        }
        "按项目类型指定默认应用。已单独设置的项目保留自己的打开方式。" => {
            "Set default apps by project type. Project overrides take priority."
        }
        "添加语言或项目类型" => "Add a language or project type",
        "＋ 添加识别规则" => "＋ Add detection rule",
        "＋ 命令行应用" => "＋ CLI app",
        "移除规则" => "Remove rule",
        "预览试开" => "Test launch",
        "同一远端的克隆共用打开方式。点击数量查看各工作树的位置。" => {
            "Clones of the same remote share an app. Click the count to see worktree paths."
        }
        "项目名称" => "Project name",
        "克隆 / 工作树" => "Clones / Trees",
        "尚未发现项目" => "No projects found yet",
        "没有匹配的项目" => "No matching projects",
        "待确认" => "Review",
        "待确认 · 展开查看原值" => "Review · Expand for original values",
        "taskName 写任务目标，name 写当前工作树的职责。任务目标未知时省略 taskName。AI 只填写明确的迭代。" => {
            "Use taskName for the task goal and name for this worktree’s role. Omit taskName if unknown. Only use explicitly assigned iterations."
        }
        "复制 AI 提示词" => "Copy AI prompt",
        "已开启" => "On",
        "已关闭" => "Off",
        "启用应用快捷键" => "Enable app shortcuts",
        "仅在 Grove 窗口处于前台时生效。" => {
            "Only active when Grove is in the foreground."
        }
        "⌘F  或  /" => "⌘F  or  /",
        "快速打开项目" => "Quick open project",
        "收藏或取消收藏任务" => "Toggle task favorite",
        "空格" => "Space",
        "切换侧栏 / 详情栏" => "Toggle sidebar / details",
        "后退 / 前进" => "Back / Forward",
        "设置" => "Settings",
        "始终可用" => "Always available",
        "方向键移动，回车确认，Esc 返回。文本编辑和系统窗口操作不受影响。" => {
            "Move with arrows, confirm with Enter and go back with Esc. Text editing and system window commands are unaffected."
        }
        "会话 ID 或 Codex 链接" => "Session ID or Codex URL",
        "显示名称（可选）" => "Display name (optional)",
        "仅在 Grove 中显示" => "Only shown in Grove",
        "开始日期或时间　YYYY-MM-DD HH:MM" => "Start date or time   YYYY-MM-DD HH:MM",
        "结束日期或时间　包含最后一分钟" => {
            "End date or time   Includes the last minute"
        }
        "颜色值　#RRGGBB" => "Color   #RRGGBB",
        "文件夹绝对路径，支持 ~/" => "Absolute folder path or ~/",
        "排除目录的绝对路径，支持 ~/" => "Absolute path to exclude or ~/",
        "目录别名" => "Folder alias",
        "任务目录规则，例如 **/runs/{task}/**" => {
            "Task folder rule, e.g. **/runs/{task}/**"
        }
        "完整文件名或扩展名，如 .py" => "Full file name or extension, e.g. .py",
        "语言或项目类型" => "Language or project type",
        "应用名称" => "App name",
        "可执行文件绝对路径" => "Absolute executable path",
        "参数 JSON 数组　{path} 为项目路径" => {
            "JSON argument array. {path} is the project path"
        }
        "确认使用以下程序与参数实际打开项目？" => {
            "Launch the project with this program and arguments?"
        }
        "选择可执行文件…" => "Select executable…",
        "请重新选择任务" => "Select the task again",
        "请输入会话显示名称" => "Enter a session display name",
        "请输入 #RRGGBB 颜色值" => "Enter a #RRGGBB color",
        "请输入绝对路径" => "Enter an absolute path",
        "已存在相同规则" => "Rule already exists",
        "请填写有效的文件名与语言" => "Enter a valid file name and language",
        "请填写应用名称" => "Enter an app name",
        "请填写参数字符串数组" => "Enter a JSON array of strings",
        "请选择一个项目" => "Choose a project",
        "已发起试开" => "Test launch requested",
        "选择" => "Choose",
        "已加载主题" => "Theme loaded",
        "已导出主题" => "Theme exported",
        "请先选择一个具体项目" => "Select a project first",
        "自动发现 AI 会话" => "Discover AI sessions",
        "按工作树根目录匹配，保留手动选择" => {
            "Match by worktree root and preserve manual links"
        }
        "已检测到命令行" => "CLI found",
        "未检测到命令行" => "CLI not found",
        "Codex 桌面端" => "Codex Desktop",
        "终端" => "Terminal",
        "终端 · 手动关联" => "Terminal · Manual",
        "在工作树根目录打开 PowerShell。恢复命令行会话时，使用独立的终端窗口。" => {
            "Open PowerShell at the worktree root. CLI sessions resume in separate terminal windows."
        }
        "默认终端" => "Default terminal",
        "系统终端" => "System terminal",
        "新标签页" => "New tab",
        "新窗口" => "New window",
        "优先复用关联终端" => "Reuse linked terminal first",
        "用任务名作为终端标题" => "Use task name as terminal title",
        "系统终端使用新窗口。如需标签页复用和自动命名，请选择 Ghostty。" => {
            "The system terminal opens a new window. Choose Ghostty to reuse tabs or set titles automatically."
        }
        "会话自动登记 · SessionStart Hook" => "Register sessions · SessionStart hook",
        "保存时在对应工具的用户 settings.json 中安装或移除 Grove 的 Hook。仅为已扫描的工作树登记会话 ID、目录和时间，需启用自动发现和对应来源。" => {
            "Saving installs or removes the Grove hook in each tool’s user settings.json. Enable discovery and the source to record only session IDs, folders and times for scanned worktrees."
        }
        "本地设置不可写" => "Local settings are read-only",
        "AI 工具" => "AI tool",
        "自动匹配工作树" => "Match worktree automatically",
        "工作目录" => "Working folder",
        "请粘贴 Codex 会话链接，或填写完整会话 ID。" => {
            "Paste a Codex session URL or full session ID."
        }
        "在 Codex 中按 ⌘⌥L 复制链接，或填写完整会话 ID。" => {
            "Press ⌘⌥L in Codex to copy a link or enter the full session ID."
        }
        "请输入完整会话 UUID。多项目任务请确认恢复会话的工作目录。" => {
            "Enter the full session UUID. For multi-project tasks, check the working folder before resuming."
        }
        "工作树已变化，请重新选择" => "Worktree changed. Select it again.",
        "请选择工作目录" => "Choose a working folder",
        "请重新关联会话，指定当前任务的工作树" => {
            "Relink the session to a worktree in this task"
        }
        "未找到当前工作树的 Ghostty 终端" => {
            "No Ghostty terminal found for this worktree"
        }
        "查找现有终端" => "Find terminal",
        "定位 ↗" => "Focus ↗",
        "打开终端" => "Open terminal",
        "查找仅匹配当前任务的工作目录。选择「定位」只切换焦点，已关闭的关联终端可重新打开。" => {
            "Search matches folders in this task. Focus switches to an existing terminal. Closed terminals can be reopened."
        }
        "本地配置不可写" => "Local configuration is read-only",
        "保存会话关联失败，请重试" => "Cannot save session link. Try again.",
        "会话链接已失效，请重新关联" => "Session link expired. Link it again.",
        "继续开发   ↵" => "Resume   ↵",
        "返回会话" => "Resume session",
        "AI 会话" => "AI sessions",
        "＋ 关联" => "＋ Link",
        "管理" => "Manage",
        "＋ 打开" => "＋ Open",
        "＋ 手动关联…" => "＋ Link manually…",
        "已关联 · 点击名称返回会话" => "Linked · Click a name to resume",
        "自动" => "Auto",
        "固定" => "Pinned",
        "主要" => "Primary",
        "设为主要" => "Set primary",
        "改名" => "Rename",
        "解除" => "Unlink",
        "匹配当前工作树的会话" => "Sessions matching this worktree",
        "重新关联" => "Relink",
        "关联" => "Link",
        "正在查找本地会话…" => "Finding local sessions…",
        "自动发现已关闭，仍可手动关联。" => {
            "Discovery is off. You can still link manually."
        }
        "未匹配到本地会话，可手动关联会话 ID。" => {
            "No local match. Link a session ID manually."
        }
        "按工作树根目录匹配。解除只影响 Grove，保留原始会话。" => {
            "Matched by worktree root. Unlinking in Grove preserves the original session."
        }
        "内置主题" => "Built-in themes",
        "自定义颜色" => "Custom colors",
        "还原配色" => "Reset colors",
        "导出主题" => "Export theme",
        "主题目录" => "Theme folder",
        "导入文件…" => "Import file…",
        "选择目录…" => "Choose folder…",
        "重新加载" => "Reload",
        "点击路径打开目录。将 *.theme.json 放入该目录，重新加载后即可选用。" => {
            "Click the path to open the folder. Add *.theme.json files there and reload to use them."
        }
        "扫描详情" => "Scan details",
        "关闭" => "Close",
        "恢复本页默认值" => "Reset this page",
        "保存" => "Save",
        "自定义时间段…" => "Custom range…",
        "只显示有改动的项目" => "Only changed projects",
        "展开全部" => "Expand all",
        "折叠全部" => "Collapse all",
        "全部语言" => "All languages",
        "全部迭代" => "All iterations",
        "浏览本地应用…" => "Browse apps…",
        "恢复默认关联" => "Restore defaults",
        "专用面板" => "Custom panel",
        "标签文件" => "Label file",
        "编辑迭代" => "Edit iteration",
        "清理工作树" => "Clean up worktrees",
        "任务终端" => "Task terminals",
        "关联 AI 会话" => "Link AI session",
        "会话显示名称" => "Session name",
        "选择应用" => "Choose an app",
        "扫描与本地数据" => "Scan and local data",
        "旧标签 · 待复核" => "Old label · Review",
        "工作树路径" => "Worktree path",
        "时间依据与范围" => "Time and range",
        "展示方式" => "Layout",
        "语言" => "Language",
        "排序方式" => "Sort by",
        "导航层级" => "Navigation",
        "键盘操作" => "Keyboard controls",
        "⌘F 搜索　 ⌘R 刷新　 ↑ ↓ 移动　 回车打开" => {
            "⌘F Search   ⌘R Refresh   ↑ ↓ Move   Enter Open"
        }
        "空格收藏任务　 Esc 返回　 ⌘[ 后退　 ⌘] 前进" => {
            "Space Favorite   Esc Return   ⌘[ Back   ⌘] Forward"
        }
        "↑ ↓ 移动　 回车打开　 Esc 返回" => "↑ ↓ Move   Enter Open   Esc Return",
        "应用快捷键已关闭，可在「设置 → 键盘快捷键」中开启。" => {
            "App shortcuts are off. Enable them in Settings → Shortcuts."
        }
        "点标题查看任务详情，在顶部收藏或取消收藏。点箭头展开项目。选中任务按回车继续开发。可在任务设置中选择打开内容。" => {
            "Click a title to see task details and toggle its favorite. Use the arrow to expand projects. Press Enter to resume. Choose what opens in task settings."
        }
        "点详情中的迭代或铅笔。任务默认选中全部可编辑成员，工作树默认只改当前项。保存只更新本地标签，清除指定后可回退到分支前缀。" => {
            "Click the iteration or pencil in Details. Tasks select all editable members by default. Worktrees select only the current one. Saving updates local labels only. Clearing restores branch prefix detection if enabled."
        }
        "交付检查与维护" => "Delivery and maintenance",
        "在任务详情点「清理…」可查看整组工作树并只读核对 origin。勾选后确认移除，保留分支和任务记录。扫描不到的任务可在「历史任务」中查找。" => {
            "Choose Clean up in task details to review worktrees and check origin without writing to it. Confirm removal to keep branches and records. Find missing tasks in Task history."
        }
        "本次改动" => "Changes",
        "搜索「有改动」「未提交」或「已提交」，可用空格加上任务名。仅拉取或检出的仓库不计入。提交记录来自本机，切换分支或清理记录后可能不完整。" => {
            "Search for “changed”, “uncommitted” or “committed”. Add a task name after a space. Pulling or checking out alone does not count. Local history may be incomplete after switching branches or clearing logs."
        }
        "在设置中添加工作区。智能扫描可找到 Git 登记的目录外工作树。其他工具单独克隆的项目可添加到额外扫描目录。进入扫描详情核对来源。" => {
            "Add a workspace in Settings. Smart scan finds worktrees registered outside the folder. Add extra folders for independent clones. Open Scan details to review sources."
        }
        "关联多个 AI 工具" => "Link AI tools",
        "将额外目录归入同一工作区，为同一任务写入相同的 taskId 和 taskName。在 AI 标签设置中复制通用提示词。Grove 不读取会话内容。" => {
            "Group extra folders under the same workspace. Use the same taskId and taskName for related worktrees. Copy the prompt in AI labels. Grove does not read conversation content."
        }
        "正在检查工作树改动…" => "Checking worktree changes…",
        "没有匹配的工作树" => "No matching worktrees",
        "重新扫描" => "Rescan",
        "定位当前行" => "Reveal current row",
        "确定" => "OK",
        "任务 / 项目" => "Task / Project",
        "未检出" => "Not checked out",
        "折叠任务" => "Collapse task",
        "展开任务" => "Expand task",
        "切换侧栏" => "Toggle sidebar",
        "后退" => "Back",
        "前进" => "Forward",
        "停止扫描" => "Stop scan",
        "只看改动 ×" => "Changed ×",
        "只看改动" => "Changed",
        "全部状态" => "Status",
        "展开或折叠任务" => "Expand or collapse task",
        "按任务" => "By task",
        "平铺" => "Flat",
        "按仓库" => "By repo",
        "按迭代" => "By iteration",
        "排序" => "Sort",
        "批量删除" => "Bulk delete",
        "检查完成后会自动显示匹配结果。" => {
            "Matching items will appear when checks finish."
        }
        "添加你的第一个工作目录" => "Add your first workspace",
        "正在查找工作树…" => "Finding worktrees…",
        "未找到工作树" => "No worktrees found",
        "暂无匹配的收藏任务" => "No matching favorites",
        "没有匹配的任务" => "No matching tasks",
        "选择包含 Git 仓库的目录，Grove 会自动查找子目录。" => {
            "Choose a folder containing Git repositories. Grove will search its subfolders."
        }
        "点任务标题，在任务详情顶部选择「收藏」。" => {
            "Select a task, then click Favorite in its details."
        }
        "切换到工作树视图，可查找未关联的项目。" => {
            "Switch to Worktrees to find projects without a task."
        }
        "可调整扫描范围或清除筛选。" => "Adjust the scan scope or clear filters.",
        "＋  添加目录" => "＋  Add folder",
        "查看我的任务" => "My tasks",
        "查看工作树" => "View worktrees",
        "清除筛选" => "Clear filters",
        "⌘K  快速打开" => "⌘K  Quick open",
        "部分目录无法监听，定期核对" => "Some folders require periodic checks",
        "监听 · " => "Watch · ",
        "额外扫描目录" => "Extra scan folders",
        "工作区目录" => "Workspace folders",
        "输入路径…" => "Enter path…",
        "＋ 添加" => "＋ Add",
        "已暂停" => "Paused",
        "目录操作" => "Folder actions",
        "修改名称" => "Rename",
        "恢复扫描" => "Resume scan",
        "暂停扫描" => "Pause scan",
        "暂停或移除只影响扫描范围，不会删除磁盘上的文件。" => {
            "Pausing or removing a folder only changes the scan scope. Files stay on disk."
        }
        "独立识别" => "Separate workspace",
        "相同任务号归入" => "Group matching task IDs with",
        "补充 Git 未登记的独立克隆。" => {
            "Include independent clones not registered with Git."
        }
        "收起建议" => "Hide suggestions",
        "发现 AI 工作目录…" => "Find AI workspaces…",
        "常用位置没有其他可添加的工作目录。可手动输入路径。" => {
            "No more folders found in common locations. Enter a path manually."
        }
        "添加" => "Add",
        "选择存放项目的上层目录，重叠路径自动去重。" => {
            "Choose a parent folder. Overlapping paths are deduplicated."
        }
        "扫描方式" => "Scan mode",
        "智能扫描" => "Smart scan",
        "指定目录" => "Selected folders",
        "跟随 Git 登记，检查关联工作树及其嵌套仓库。" => {
            "Follow Git registrations and check linked worktrees for nested repositories."
        }
        "跟随 Git 登记，发现目录外的关联工作树。" => {
            "Follow Git registrations to find external worktrees."
        }
        "仅扫描上方已启用的目录，不向外查找。" => {
            "Scan only enabled folders listed above."
        }
        "自动检测工作树变化" => "Watch for worktree changes",
        "⌄  高级设置" => "⌄  Advanced",
        "›  高级设置" => "›  Advanced",
        "检查关联工作树里的嵌套仓库" => {
            "Check linked worktrees for nested repositories"
        }
        "向下检查深度" => "Search depth",
        "2 层" => "2 levels",
        "4 层（默认）" => "4 (default)",
        "8 层" => "8 levels",
        "12 层" => "12 levels",
        "从已登记的关联工作树向下查找，不跟随嵌套仓库的其他工作树。" => {
            "Search within linked worktrees without following other worktrees of nested repositories."
        }
        "排除目录" => "Excluded folders",
        "取消排除" => "Include",
        "正在核对扫描范围…" => "Checking scan scope…",
        "扫描详情  ›" => "Scan details  ›",
        "目录内" => "Inside",
        "目录外" => "Outside",
        "未关联" => "Unlinked",
        "异常" => "Issues",
        "‹  返回" => "‹  Back",
        "同一路径只显示一次" => "Each path appears once",
        "全部" => "All",
        "上一页" => "Previous",
        "下一页" => "Next",
        "嵌套仓库" => "Nested repo",
        "Git 登记" => "Git registry",
        "目录扫描" => "Folder scan",
        "待核对" => "Unverified",
        "无任务号" => "No task ID",
        _ => source,
    }
}

pub fn project_type(value: &str) -> &str {
    match value {
        "目录" | "文档" => tr(value),
        _ => value,
    }
}

pub fn app_name(value: &str) -> String {
    if value == crate::launcher::FILE_MANAGER {
        tr(value).to_owned()
    } else {
        crate::model::name(std::path::Path::new(value))
    }
}
