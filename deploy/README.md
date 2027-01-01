# 部署 Argus 团队服务 7.0.0

## 适用范围

独立服务器需要 Docker Engine、Compose v2、Python 3.11+ 和组织批准的 OIDC 身份提供方。以下命令从仓库或团队部署包根目录执行，使用 Bash。个人版不运行这些服务。数据库不发布端口，应用连接同一主机的内部 Docker 网络，数据库链路不提供跨主机 TLS。对外只开放批准的 HTTPS 入口。先在隔离环境演练。

## 装载或构建镜像

部署归档中包含 Linux amd64 的 Argus 服务镜像。先将 SHA-256 与独立保存的交付清单核对，再用以下两条命令导入并确认镜像 ID 与清单一致。保留已有同名镜像的 ID 和回退标签。若目标主机已有同名版本，先在独立环境验证。

~~~bash
docker image load --input argus-team-7.0.0-linux-amd64.tar.gz
docker image inspect argus-team:7.0.0 --format '{{.Id}} {{.Os}}/{{.Architecture}} {{.Config.User}}'
~~~

从源码构建时使用完整仓库根目录和 BuildKit。只有构建网络需要自有信任链时才添加临时证书包。可使用 docker build --secret id=proxy_ca,src=组织批准的证书包路径 -f deploy/Dockerfile -t argus-team:7.0.0 . 代替下面的 build api。该证书包只供构建阶段的 Cargo 使用，不会成为服务运行时的信任根。运行用户为 10001，第三方声明位于 /usr/share/doc/argus/。服务镜像不包含证书私钥、数据库、反向代理、身份提供方或真实配置。

## 配置和首次启动

1. 注册公开原生客户端。启用授权码、S256 PKCE 和 openid，支持 RFC 8252 回环重定向 `http://127.0.0.1:<动态端口>/callback` 及 RS256 签名的 ID 令牌。取准确的 issuer、authorization、token、JWKS 地址、client ID 和首位管理员的稳定 sub。不能把邮箱、显示名或组名当作已核验的 sub。无需向应用提供客户端密钥。
2. 创建专用私有目录，把占位 URL 换成真实 HTTPS 地址。示例域名只能用于不登录的隔离启动测试。数据库初始化时会绑定 issuer 和 client ID，此后若改变会拒绝启动。数据库密码只从文件读取。脚本拒绝覆盖已有目录。
3. 如使用内置反向代理，把组织签发的证书链与私钥的专用副本放在 private/team 下，分别取名 tls.crt 与 tls.key。将 ARGUS_PUBLIC_NAME 设为证书内的 DNS 名，按需设置 ARGUS_TLS_BIND、ARGUS_TLS_PORT 及防火墙。秘密目录必须由部署账户独占并保持 0700。Compose 把文件单独只读挂载给容器内不同 UID，确保这些 UID 有读取权限。可用 ACL 或只在此隔离目录内将挂载副本设为 0444。不要更改原始私钥的权限。使用现有受管代理时跳过 tls 配置和 --profile tls，仅转发到本机回环端口，不记录正文、查询参数或认证头。
4. 首次启动选用以下命令。可在导入已打包镜像后跳过 build。数据库和代理仍需各自的固定版本镜像。默认 8042、8443 仅绑定回环。PG 初始化时创建非超级用户 argus。迁移服务成功退出后 API 才启动。

```bash
umask 077
python3 deploy/init_secrets.py private/team
cp deploy/team.env.example private/team/team.env
# 在本机编辑 private/team/team.env 并放好专用证书副本，再执行以下步骤。
cfg=(--env-file private/team/team.env -f deploy/compose.yaml)
stack=(docker compose -p argus "${cfg[@]}" --profile tls)
"${stack[@]}" config -q
"${stack[@]}" build api
"${stack[@]}" up -d --no-build --wait
"${stack[@]}" ps -a
"${stack[@]}" exec -T api argus-server healthcheck
curl --fail --silent --show-error https://team.example.org:8443/v1/health
```

按实际域名调整请求。内部 CA 用 --cacert 指定可信根，勿关闭证书校验。检查迁移退出码 0、db 与 api 为 healthy、TLS 端点返回 schema 1、status ok、version 7.0.0。无凭据访问 /v1/events 应得到 401。健康检查只验证服务和数据库就绪，登录需单独验证。

```bash
read -r -p "Initial administrator sub " ARGUS_ADMIN_SUB
export ARGUS_ADMIN_SUB
"${stack[@]}" exec -T -e ARGUS_ADMIN_SUB -e ARGUS_TEAM_NAME=Engineering api argus-server init
unset ARGUS_ADMIN_SUB
"${stack[@]}" exec -T api argus-server verify
```

每次 init 都会创建新工作区。保存返回的 workspace UUID。首次管理员业务角色为只读，默认无导出权。用团队登录入口核对域名，完成系统浏览器授权，在成员页单独配置分析员、复核员、管理员及导出权。测试撤权、重登与独立审批。身份提供方不兼容时停留在登录页，个人数据仍可离线使用。

## 运维与密钥

- 部署前为数据库卷、私有配置、密钥和备份配置磁盘加密及访问审计。使用独立的管理员和应用口令。数据库已经初始化后只改文件不会旋转数据库内密码。维护窗口用 PostgreSQL 的受控口令管理流程先更换目标角色密码，再原子替换对应挂载文件并重建依赖容器。不要在日志、命令行、仓库或 CI 输出口令。
- ARGUS_WORKER 可设 paused 后重建 api，已有作业保存在库内。需要时可取消来源或重试失败页。数据库有可过期租约，提交前复核会话与权限。团队分析仅提供授权材料预览。服务不读取个人凭据、不自动发起计费调用。
- 检查来源最后成功时间、队列错误、审计中的拒绝及数据库剩余容量。限制反向代理的并发和请求速率，对登录入口配置组织的访问控制。默认应用层正文上限为 8 MiB，代理示例另限制为 8 MB。只允许向配置的身份端点和已启用的公开情报源出站。
- 私有部署环境和备份不要进入 Docker 构建上下文。构建白名单见根目录 .dockerignore。Caddy 的内部目标 api 通过本地服务网桥访问。证书到期前更换受控副本，再重建 tls 并核验。

## 备份、恢复、升级与回退

在维护窗口暂停写入入口并等队列稳定，保留源库及旧镜像。在源实例执行以下步骤。备份为包含业务和权限的 PostgreSQL 自定义格式，排除活跃会话、登录挑战和未提交导入预览。自动生成的 SHA-256 用于完整性检查，不提供保密性和来源认证。另行加密并将校验值保存在可信位置。

```bash
mkdir -m 700 -p private/backups
snapshot=private/backups/argus-$(date -u +%Y%m%dT%H%M%SZ).dump
"${stack[@]}" exec -T api argus-server verify > "$snapshot.before.json"
python3 deploy/database.py backup "$snapshot" --via-compose "${stack[@]}"
```

使用另一台受控主机或新的 Compose 项目、独立空卷及未占用的回环端口。目标只启动数据库。脚本拒绝往非空库恢复，使用 pg_restore 单事务，恢复时不运行 init。只还原已验证来源的备份，数据库备份可以包含可执行的 SQL。

```bash
recovered=(docker compose -p argus-restore "${cfg[@]}")
export ARGUS_PORT=18043 ARGUS_WORKER=paused
"${recovered[@]}" up -d --no-build --wait db
python3 deploy/database.py restore-empty "$snapshot" --via-compose "${recovered[@]}"
"${recovered[@]}" up -d --no-build --wait api
"${recovered[@]}" exec -T api argus-server verify > "$snapshot.after.json"
cmp "$snapshot.before.json" "$snapshot.after.json"
curl --fail http://127.0.0.1:18043/v1/health
unset ARGUS_PORT ARGUS_WORKER
```

verify 在一致性快照中对元数据、成员、修订、组件、任务、决定、标注、报告、引用、来源及审计做稳定排序后的摘要，并检查各工作区有有效管理员。比对须在成员重新登录前完成，新的登录会写审计。之后用受控账号逐项复核权限、历史引用、旧会话失效、报告与来源。恢复后按需重新授权作业。如使用直连数据库，省略 --via-compose，设置不含密码的 ARGUS_DATABASE_URL 和 ARGUS_DATABASE_PASSWORD_FILE，主机安装兼容版本的 psql、pg_dump 及 pg_restore。

升级前在副本上恢复并通过上述比对。记录新旧镜像摘要和配置，运行新版本 migrate、verify、healthcheck、登录及权限测试，再按组织流程切换入口。若不兼容，保留失败库隔离排查，把旧镜像重新指向升级前的相容副本。切换后新增业务需另行核对。不要让旧二进制直接写入新版表结构。停止测试项目用对应的 docker compose down，保留命名数据卷。

## 可复核资料

[HTTP 规范](../contracts/team-v1.openapi.yaml) · [身份、事务及审核约束](../docs/decisions/007-team.md) · [部署实测](../docs/evidence/deployment.txt)。工作区双租户、策略、并发与恢复的隔离测试为 tests/team_contract.py，企业生产身份提供方须另验。
