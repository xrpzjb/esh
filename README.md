# esh — Elasticsearch 桌面管理工具

Rust (Tauri 2) + Vue 3 + TypeScript 实现的轻量 ES 桌面客户端。

## 功能

- **设置 / 连接管理**：多集群、NONE / HTTP Basic / API Key、多节点轮询 + 熔断（3 连败跳过 30s）、自签证书跳过 TLS 校验、凭证 AES-256-GCM 加密落盘（`~/.esh/clusters.json`，主密钥 `~/.esh/key`）、测试连接、审计日志（`~/.esh/logs/audit.log`）
- **概览**：集群健康状态大卡 + 11 项指标，30s 自动刷新
- **节点 / 分片**：`_cat/nodes`、`_cat/shards` 列表、过滤、右侧可收起可折叠 JSON 详情
- **索引**：名称/别名双过滤、新建索引、映射/设置/别名三个 JSON 视图、更多菜单（刷新/复制名称/打开关闭/删除）、双击进入数据浏览
- **数据浏览**：每索引子标签页、10 种筛选操作符（`=`、`!=`、`contains`、`starts with`、`>`、`<`、`>=`、`<=`、`exists`、`not exists`）、排序、分页、动态映射列、文档查看/编辑/删除、导出（勾选字段，Excel / CSV / JSONL）、复制条件、在搜索中打开
- **搜索 DSL 控制台**：任意 method + 任意 path + JSON body，响应折叠树、状态码/耗时
- **主题**：默认 / 暗色 / 海洋蓝 / 森林绿 / 优雅紫
- **JSON 折叠树**：所有 JSON 展示均支持节点展开/收起

## 构建

环境要求：Rust (GNU 工具链需要 gcc + dlltool，如 MSYS2 MinGW64)、Node 20+。

```bat
set PATH=C:\msys64\mingw64\bin;%PATH%
npm install
npm run build
cd src-tauri
cargo build --release --features custom-protocol
```

产物：`src-tauri/target/release/esh.exe`（内嵌前端入口，单文件运行）。

开发模式：

```bat
npm run tauri dev
```

## 测试

```bat
:: 前端 DSL 构造断言
npm run test:dsl

:: Rust 单元测试 + 只读集成测试（ES_URL 默认 http://192.168.1.45:9200）
set PATH=C:\msys64\mingw64\bin;%PATH%
cd src-tauri
cargo test
```

集成测试仅执行只读操作（health、cat、search、get doc、导出本地文件），不会修改/删除集群数据。
