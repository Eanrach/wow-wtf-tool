# D · 账号级 SavedVariables 与链接同步

- 生成时间：2026-12-19 20:48:39
- 账号级目录：WTF/Account/<子账号>/SavedVariables。链接判断读取目录重解析点（junction/symlink）；同步判断比较目录内文件集合、大小和 SHA-256 指纹。
- 创建链接前会备份所有涉及账号。可把所选目标账号原有活动 .lua 设置写回共享目录，再以目录联接同步。

## 子账号账号级 SavedVariables

| 子账号 | 类型 | 链接目标/实际解析路径 | 文件数 | 总字节 | 内容指纹前16 | 同步状态 |
| --- | --- | --- | --- | --- | --- | --- |
| 209509946#1 | 普通目录 | \\?\C:\Program Files (x86)\World of Warcraft\_retail_\WTF\Account\209509946#1\SavedVariables | 415 | 198488966 | 160fe9b6ebc89d4a | 共享链接源：209509946#7、305294020#1 已链接到此目录 |
| 209509946#7 | 符号链接/联接 | \\?\C:\Program Files (x86)\World of Warcraft\_retail_\WTF\Account\209509946#1\SavedVariables | 415 | 198488966 | 160fe9b6ebc89d4a | 已链接同步：同一物理目录还对应 209509946#1、305294020#1 |
| 305294020#1 | 符号链接/联接 | \\?\C:\Program Files (x86)\World of Warcraft\_retail_\WTF\Account\209509946#1\SavedVariables | 415 | 198488966 | 160fe9b6ebc89d4a | 已链接同步：同一物理目录还对应 209509946#1、209509946#7 |

## 口径与限制

账号级 SavedVariables 指 WTF/Account/<子账号>/SavedVariables，不包含各角色自己的 SavedVariables，也不包含 WTF/SavedVariables 全局目录。

