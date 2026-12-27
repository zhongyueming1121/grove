# Worktree labels

[English README](../README.md) · [中文说明](#中文说明)

Labels let Grove group related work across repositories. They are optional. Work from the checkout you want to describe and run the following command.

```sh
git rev-parse --absolute-git-dir
```

Create a UTF-8 file named `worktree-label.json` **inside the returned directory**. For a linked worktree, the `.git` entry in the checkout can be a file. The shared Git directory would give the label the wrong scope.

## Example

```json
{
  "version": 1,
  "name": "Export API",
  "purpose": "Stream selected orders as a CSV file.",
  "features": ["orders", "CSV"],
  "ref": "refs/heads/feature/order-export",
  "taskId": "order-export",
  "taskName": "Export orders"
}
```

Use your actual full branch ref from `git symbolic-ref -q HEAD`. For a detached checkout use the full commit ID from `git rev-parse HEAD`. A mismatched ref can make a label stale.

- Required fields are numeric `version` set to 1, a name, a one-sentence purpose, a nonempty list of feature strings and the current `ref`.
- If a task is known, reuse its `taskId` and `taskName` across repositories. The worktree name describes that checkout's responsibility.
- Add `iteration` as a string only when the task explicitly specifies it. Otherwise omit it. A display fallback from a branch prefix does not supply a confirmed value.
- Preserve valid fields, resolve conflicts and reread the file. Keep timestamps, credentials and launch commands out of labels. Refresh Grove to see the result.

## 中文说明

在目标工作树运行 `git rev-parse --absolute-git-dir`，在返回的目录中写入 UTF-8 编码的 `worktree-label.json`。附加工作树根目录的 `.git` 可能是文件。使用命令返回的专属目录，避免多棵树共用一份标签。该文件位于 Git 管理目录内，正常提交不会包含它。

请将[示例](#example)中的 `ref` 换成 `git symbolic-ref -q HEAD` 返回的完整分支引用。分离 HEAD 时改用 `git rev-parse HEAD` 返回的完整提交号。

`version` 固定为数字 1，`name` 写当前工作树的职责，`purpose` 用一句话说明用途，`features` 为非空功能词数组。已知任务时，各仓库沿用同一 `taskId` 和 `taskName`。仅在任务明确指定迭代时原样填写字符串 `iteration`，未知时省略。界面从分支前缀解析出的值只用于展示。

保留已有的有效字段，遇到冲突先核实。不要记录时间、凭据或启动命令。保存后回读文件，在 Grove 中刷新并核对分组。
