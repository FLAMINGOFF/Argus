# 构建、安装和卸载

Argus 7.0.0 · 应用标识 io.github.flamingoff.argus

面向 Windows x64 与 Apple Silicon。安装包内含前端、应用核心、SQLite、中文文档字体与第三方声明。个人版不需要开发工具、账号或服务端。每个文件的来源、字节数、签名与实测状态应与同一批交付清单核对。当前记录见[验收表](../acceptance/results.csv)和[限制说明](limits.md)。

## 安装测试包

本批 [Windows 安装记录](evidence/native-x86_64-pc-windows-msvc.json)对应当前用户范围的 x64 MSVC 版本。它没有 Authenticode 签名。[Apple Silicon 安装记录](evidence/native-aarch64-apple-darwin.json)对应整包临时签名、没有 Developer ID 和公证票据的测试应用。这两份记录都有配套的[产物来源与摘要](DELIVERY.md)。

使用受信任的来源和隔离的测试账户。将 SHA-256 与通过可信途径留存的清单比较。摘要可发现传输损坏，不能单独证明发布者身份。若系统安全策略拒绝包，请向管理员申请组织认可的构建。不要移除隔离标记或关闭系统防护。

### Windows

1. 检查 Windows 为 x64，具备 [WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)。需要断网试装时请先部署运行时。缺少它时安装程序会尝试下载微软引导程序。
2. 在 PowerShell 中用 Get-FileHash 与 Get-AuthenticodeSignature 检查文件。下例假设当前目录只有本次的 NSIS 安装程序。

~~~powershell
Get-FileHash -Algorithm SHA256 -Path .\Argus_7.0.0_x64-setup.exe
Get-AuthenticodeSignature -FilePath .\Argus_7.0.0_x64-setup.exe
~~~

3. 双击安装程序，选择语言，确认安装位置。采用当前用户范围。NSIS 引导程序为 x86，应用本体要求 x64。启动菜单打开 Argus。可按[中文手册](manual-zh-CN.md)回放演示。
4. 退出应用后从系统的「已安装的应用」中选择 Argus 并卸载。保留用户资料。需要清除个人工作区时，在卸载前按[数据管理](data.md)单独处理。

### macOS

1. 目标为 Apple Silicon。打包配置的最低系统版本为 macOS 12.0，实际可用范围还取决于 WebKit 和系统政策。
2. 在下载目录使用以下命令检查本次 DMG，先确认通配符只匹配一个文件。

~~~sh
shasum -a 256 ./Argus*.dmg
hdiutil verify ./Argus*.dmg
xcrun stapler validate ./Argus*.dmg
~~~

3. 双击挂载，复制 Argus.app 到「应用程序」，弹出镜像。确认签名、受信任的发布者和系统许可后再启动。临时签名只用于测试，不能证明 Developer ID 身份或公证。
4. 退出后移除应用程序副本即可卸载。用户目录下的资料和先前导出的文件仍保留。

升级前先做加密备份与恢复演练，保留上一版应用及其相容数据。应用不执行静默升级。若数据库不相容，请按[升级与回退](data.md#升级与回退)恢复。

## 从源码构建

全新检出后从根目录运行。需要 Git、rustup、Node.js 24、npm、Python 3.11 及以上。Rust 由 [rust-toolchain.toml](../rust-toolchain.toml) 选定 1.94.0。先按 [Tauri 前置条件](https://v2.tauri.app/start/prerequisites/) 配置平台编译器与系统库。所有依赖使用 Cargo.lock 和 apps/desktop/package-lock.json。首次准备开发依赖、平台工具和打包工具需要联网或可信的离线缓存。

~~~sh
rustc --version
cargo fetch --locked
cd apps/desktop
npm ci
npm run build
cd ../..
python3 scripts/licenses.py --check
~~~

Windows 的 Python 命令按安装方式使用 python 或 py -3。开发时在 apps/desktop 执行 npm run tauri -- dev。它会启动仅监听回环的 Vite。直接打开开发网页无法获得原生权限。发布模式直接加载随包资源。下面各节均从仓库根目录开始。

### Windows 原生 MSVC

使用 x64 的 Visual Studio Build Tools、C++ 桌面工具集、Windows SDK、WebView2 Runtime 和 7-Zip。确认 rustup 使用 MSVC 主机。检查工具会在 PATH 和 Program Files 中查找 7z，也可设置 SEVENZIP 为可信的可执行文件路径。

~~~powershell
rustup target add x86_64-pc-windows-msvc
Set-Location apps/desktop
npm run tauri -- build --target x86_64-pc-windows-msvc --bundles nsis --ci
Set-Location ../..
python scripts/verify_package.py x86_64-pc-windows-msvc nsis
~~~

安装程序位于 target/x86_64-pc-windows-msvc/release/bundle/nsis/。静态检查包括解包、PE 架构、签名目录、加载器、应用与打包前二进制的对应关系及许可摘要。只接受已知的 Tauri 包类型标记变化。

### macOS arm64

在带 Xcode Command Line Tools 的 Apple Silicon 主机上执行。检查脚本需要 hdiutil、ditto、lipo、codesign 及 xcrun。若需要公证核验，请安装包含 stapler 的 Xcode。

~~~sh
rustup target add aarch64-apple-darwin
(cd apps/desktop && APPLE_SIGNING_IDENTITY=- npm run tauri -- build --target aarch64-apple-darwin --bundles dmg --ci)
python3 scripts/verify_package.py aarch64-apple-darwin dmg
~~~

示例通过 Tauri 为整个测试应用包加临时签名，要求不设置其他签名或公证凭据。检查器在运行程序前要求 codesign --verify --deep --strict 成功。镜像位于 target/aarch64-apple-darwin/release/bundle/dmg/。脚本验证镜像并只读挂载，把应用复制到临时目录，检查架构、应用标识、最低系统、资源、签名完整性和附带票据。没有附带公证票据不能单独判定在线公证状态。签名、公证和对外发布均需要另外的合规凭据与授权。

### Linux 交叉构建及断网自检

本次交叉构建使用 Debian 13 x86_64、MinGW-w64 x64、NSIS 3.11、7-Zip、CMake 和 Tauri CLI。另行编译 Linux 自检程序需要 GTK 3、WebKitGTK 4.1、librsvg、libxdo、OpenSSL 与 pkg-config 开发包。运行文件对话框需要可用的 XDG Desktop Portal。默认 NSIS 安装带 makensis 及标准插件，首次打包还需取得 Tauri 的 NSIS 工具资源。

~~~sh
rustup target add x86_64-pc-windows-gnu
(cd apps/desktop && npm run tauri -- build --target x86_64-pc-windows-gnu --bundles nsis --ci)
python3 scripts/verify_package.py x86_64-pc-windows-gnu nsis
(cd apps/desktop && npm run tauri -- build --no-bundle --ci)
python3 scripts/container_check.py
~~~

GNU 安装程序位于 target/x86_64-pc-windows-gnu/release/bundle/nsis/。Linux 自检单独使用本机 Docker、Debian、WebKitGTK、Xvfb 和 D-Bus，在只读且无网络的临时容器里运行 target/release/argus-desktop。此路径只验证 Linux 原生界面。详见[交叉包记录](evidence/native-x86_64-pc-windows-gnu.json)与[断网记录](evidence/native-linux-container.json)。

### Linux 附加测试程序

交付清单还列出 Debian 13 x86_64 断网自检所用的未签名二进制归档。它依赖系统的 GTK 3、WebKitGTK 4.1、libsoup 3、D-Bus、桌面门户与中文字体。核对外层 SHA-256 后，解压到空目录。在图形会话中用普通用户进入解压目录，执行 sha256sum --check SHA256SUMS，随后运行 ./argus-desktop。随附文件含第三方许可、入门样例和这次原生自检的独立记录。Linux 测试版未接入 Windows 和 macOS 才支持的系统凭据存储，只能选用本机模型。个人工作区单独保留在用户数据目录中。

### 复核团队归档

[部署手册](../deploy/README.md)给出构建及运行步骤。使用自己的可信构建时，在构建前记录 Git 提交和干净状态，构建后用 docker image inspect 核对镜像 ID。下面以 Bash 为例，要求本地完整 Git 检出、Python 3.11+ 和未被占用的归档路径。示例假设当前 HEAD 正是实际参与构建的提交。

~~~bash
set -o pipefail
source_sha=$(git rev-parse HEAD)
image_id=$(docker image inspect argus-team:7.0.0 --format '{{.Id}}')
mkdir -p artifacts
docker image save argus-team:7.0.0 | gzip -n > artifacts/team-image.tar.gz
python3 scripts/package_team.py "$source_sha" "$image_id" artifacts/team-image.tar.gz artifacts/team.zip
~~~

脚本校验镜像标识、层摘要、用户和启动命令，从指定 Git 提交读取构建输入与部署文件。ZIP 中 SHA256SUMS 可在解压后复核。使用外部清单核对整体 ZIP。工具不能单独证明来路不明的镜像来自某一份源码。

## 在干净原生系统试装

仅在没有 Argus 数据和既有安装的独立原生测试机上执行。两个命令分别在对应平台运行。工具依赖当前构建输出，要求该目录中只有待验的一个同类包。保留代码提交、工具链、包和 artifacts/native-*.json 供复核。

~~~powershell
python scripts/verify_package.py x86_64-pc-windows-msvc nsis --install
~~~

~~~sh
python3 scripts/verify_package.py aarch64-apple-darwin dmg --install
~~~

[检查器](../scripts/verify_package.py)使用含中文和空格的独立路径。Windows 使用当前用户安装，放入一个无关标记文件，测试静默卸载后标记和应用数据仍在。macOS 只移除本次复制的临时应用。安装后使用两个独立 UUID，在 install-checks 下创建两套合成资料。每套都执行一次首启和一次重开。通过演示、选择历史、返回最新、搜索、报告及导出记录共九步，再由外部 Python 读取 SQLite 与 PDF 复核记录数、外键、完整性和 SHA-256。卸载后验证两个数据库文件仍在。附加的 Linux 断网检查只运行一套资料。

自检期间使用测试目录代替原生保存对话框，应用联网和模型关闭。窗口按 DOM 更新检查各步结果，额外记录探测次数和耗时。报告页先等待初始列表，再生成并核对 64 位十六进制摘要。原生 CI 机器本身可能仍能访问网络。发放前另在受控断网系统上通过图形安装界面完成一次人工验收，包括文件选择、系统凭据、显示缩放、读屏与系统安全提示。失败时保留记录，换一台干净机器重试。[团队服务部署](../deploy/README.md)有独立流程。
