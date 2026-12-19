/**
 * 瞬贴 PinShot Desktop — Built-in Offline Legal Documents (v1.3.1)
 * Authoritative in-app Privacy Policy (v2.2.0, with Dual Disclosure Lists) &
 * Terms of Service (v1.3), synchronized 1:1 with fwpt.cn/pinshot-{privacy,terms}.html.
 */

export type LegalDocTab = 'privacy' | 'terms';
export type LegalDocKind = LegalDocTab;

export interface LegalBullet {
  lead: string;
  text: string;
}

export interface LegalTable {
  headers: readonly string[];
  rows: readonly (readonly string[])[];
}

export interface LegalSection {
  id: string;
  shortLabel: string;
  title: string;
  paragraphs?: readonly string[];
  bullets?: readonly LegalBullet[];
  table?: LegalTable;
  crossRef?: {
    targetTab: LegalDocTab;
    label: string;
  };
}

export interface LegalDocument {
  id: LegalDocTab;
  tabLabel: string;
  title: string;
  version: string;
  effectiveDate: string;
  summaryTitle: string;
  summaryText: string;
  sections: readonly LegalSection[];
}

export type LegalDoc = LegalDocument;

export const PRIVACY_POLICY_DOC: LegalDocument = {
  id: 'privacy',
  tabLabel: '隐私政策与双清单',
  title: '《瞬贴 PinShot 隐私政策》',
  version: 'v2.2.0',
  effectiveDate: '2026年12月9日',
  summaryTitle: '核心隐私摘要（v2.2.0）',
  summaryText:
    '瞬贴 PinShot 桌面版（Windows / macOS，cn.fwpt.pinshot.desktop）与鸿蒙电脑版（HarmonyOS PC，cn.fwpt.pinshot）所有截屏、贴图、标注、滚动长截图、多图拼图、多页 PDF 与图文操作手册导出、区域 GIF、高清录屏、离线扫码、系统原生离线识字（含智能打码与历史全文文字检索）均默认 100% 在您的本机离线完成，零广告、零第三方统计追踪 SDK、绝不自动上传您的屏幕画面、音频或识别文本。本政策全文已内置在软件中，断网亦可随时查阅。',
  sections: [
    {
      id: 'privacy-intro',
      shortLabel: '适用范围',
      title: '一、引言与适用范围',
      paragraphs: [
        '本隐私政策由 fwpt.cn（瞬贴 PinShot 开发团队，网站备案号：陕ICP备2026025219号-1，隐私与客服联系邮箱：admin@fwpt.cn）制定，统一适用于瞬贴 PinShot 全平台客户端产品（以下统称“本应用”）：',
        '我们严格遵守《中华人民共和国个人信息保护法》《中华人民共和国网络安全法》及各平台应用市场隐私合规规范。本应用不集成任何第三方广告 SDK、行为埋点统计 SDK 或社交分享 SDK，坚持端侧本地离线优先原则。',
      ],
      bullets: [
        {
          lead: '瞬贴 PinShot 桌面版：',
          text: '支持 Windows 10/11 与 macOS 12+，应用标识为 cn.fwpt.pinshot.desktop。',
        },
        {
          lead: '瞬贴 PinShot 鸿蒙电脑版：',
          text: '支持 HarmonyOS 5 / API 14+ 鸿蒙电脑及 2in1 设备（原名“品图 PinShot”，现已统一并入瞬贴 PinShot 品牌体系），应用包名为 cn.fwpt.pinshot。',
        },
      ],
    },
    {
      id: 'privacy-functions',
      shortLabel: '业务功能',
      title: '二、我们如何收集与使用您的信息（按业务功能逐项说明）',
      bullets: [
        {
          lead: '1. 截图、多屏切换、全屏确认、窗口拾取、长截图、拼图、PDF 与一键操作手册：',
          text: '仅在您主动触发时于本机读取屏幕像素或您明确选取的本地图片文件。导出单文件高清 HTML、Markdown 或分页 PDF 操作手册均在本地完成；仅当您手动勾选 Markdown 外链上传选项并已配置自有图床时，才会上传所选步骤图片至您自己的图床。',
        },
        {
          lead: '2. 系统原生离线识字（OCR）、智能敏感信息打码、离线扫码与 1,000 条历史文字搜索索引：',
          text: '直接调用操作系统内置离线识字引擎在本机完成文字提取、敏感信息打码与二维码解析，不联网、不下载额外模型、不上传图片或文字。历史记录最多保留 1,000 条，开启自动文字索引后，提取的文字摘要与全文索引严格保存在您本机应用数据目录，支持随时单条删除或一键清空。',
        },
        {
          lead: '3. 原生硬件录屏（全屏与区域）、区域 GIF 与按需 FFmpeg 扩展插件：',
          text: '在您主动发起录制、压缩或抽帧时，直接调用系统原生多媒体硬件框架（或您主动启用的本机 / SHA-256 校验独立 FFmpeg 插件）在本地完成编码导出。仅当您主动开启麦克风或系统音频开关时才采集对应音频；转码临时文件导出后自动清理。',
        },
        {
          lead: '4. 本地剪贴板历史管理、自定义存储目录与一键贴图（默认 100% 离线本机存储，支持随时暂停或关闭）：',
          text: '同意本政策后，桌面端提供可随时暂停或彻底关闭的本地剪贴板历史与快捷贴图功能（默认自动豁免 1Password、Bitwarden、KeePass、系统钥匙串及网银控件，并支持密钥/敏感信息阅后即焚自动销毁）。所有图片、录屏与剪贴板数据默认仅保存在当前可执行程序同级目录（安装目录只读时自动回退至本机应用数据目录），或由您主动指定的本机云盘同步目录 / 局域网 NAS 目录中，支持随时单条删除或一键清空，绝不向 FWPT 服务器上传任何内容。',
        },
        {
          lead: '5. 可选「自有云盘账号 / NAS 远程同步与图床直连」（默认严格关闭）：',
          text: '本功能默认关闭且绝不经过 FWPT 服务器中转。仅当您在「设置 → 云盘账号与 NAS」主动填写自有存储端点（支持群晖 / 飞牛 / 威联通 / 绿联·极空间 NAS、坚果云、Alist/OpenList、Nextcloud、MinIO、阿里云 OSS / 腾讯云 COS / 华为云 OBS / 七牛云 Kodo / Cloudflare R2、WebDAV 或自定义 HTTP 接口）并主动点击上传/同步或开启自动同步时，本应用才会将您选定的图片、录屏或非敏感剪贴板直接由本机发送至您自己的存储端点（敏感阅后即焚剪贴板默认自动跳过不同步）。您的账号密码或访问密钥严格保存在本机操作系统钥匙串（Windows Credential Manager / macOS Keychain），绝不写入明文配置文件或运行日志，可随时一键清除。',
        },
        {
          lead: '6. 自动 7 天全功能免费体验与专业版授权核验：',
          text: '仅在您同意本隐私政策后生效，绝不在同意前读写系统钥匙串或硬件标识。新安装自动开启每台设备限享 1 次的 7 天全功能免费体验，免注册免绑卡，到期平滑恢复免费版且绝不自动扣费。桌面版使用操作系统钥匙串保存加盐匿名硬件标识及非对称数字签名授权凭证，支持断网连续使用 30 天（联网自动滚动续期）；仅当您主动发起登录 FWPT 官方账号、应用内免登录扫码下单、激活授权码、同步设备或远程解绑换机时，才会与官方授权网关（https://fwpt.cn/pinshot-api）通信。鸿蒙电脑版通过系统匿名标识与华为官方 IAPKit 处理结算。',
        },
        {
          lead: '7. 可选手动版本检查与本地脱敏故障诊断：',
          text: '仅在您主动点击「检查新版本」或「一键自动更新」时匿名请求静态发布清单（latest.json）与签名安装包，不携带任何用户身份或设备码。发生异常时仅将剥离路径、邮箱与密钥后的脱敏摘要写入本机 crash_log.txt（上限 10 条），绝不自动上传；仅在您主动点击「复制脱敏诊断报告」或「一键复制诊断并邮件反馈」时由您自行决定是否发送给客服。',
        },
      ],
    },
    {
      id: 'privacy-permissions',
      shortLabel: '系统权限',
      title: '三、系统权限调用明细',
      bullets: [
        {
          lead: '屏幕捕获权限：',
          text: 'Windows 桌面捕获 / macOS「录屏与系统录音」/ HarmonyOS 屏幕捕获权限，仅在您主动触发截图、长截图、离线识字、离线扫码、区域 GIF 或高清录屏时使用。',
        },
        {
          lead: '麦克风权限（可选）：',
          text: '仅在您录屏时主动开启麦克风收音或刷新麦克风设备列表时调用，关闭开关即停止采集。',
        },
        {
          lead: '辅助功能权限（仅 macOS 可选）：',
          text: '仅用于滚动长截图自动翻页模式；未授权时自动降级为手动缓慢滚动引导拼接，不影响其他任何功能。',
        },
        {
          lead: '置顶窗口与按需网络权限：',
          text: '置顶权限仅用于独立悬浮贴图与录屏控制条；网络访问仅在您主动触发检查更新、授权激活/同步/下单、或主动启用自带云端图床上传时按需发起。',
        },
      ],
    },
    {
      id: 'privacy-collected',
      shortLabel: '已收集清单',
      title: '四、《已收集个人信息清单》',
      paragraphs: [
        '为充分保障您的知情权与透明合规要求，本应用全部涉及的信息项、存储位置与是否上传情况逐项列明如下：',
      ],
      table: {
        headers: ['信息类别', '具体内容', '使用场景', '处理目的', '存储位置', '保存期限', '是否上传服务器'],
        rows: [
          [
            '屏幕画面与本地图片',
            '用户主动框选或打开的桌面图像、窗口截图、录屏视频帧',
            '截图、多屏切换、本地图片标注、长截图、拼图、PDF 与操作手册导出、录屏、GIF、扫码',
            '完成裁剪、标注、美化、贴图、拼接、手册生成、PDF/GIF/MP4 编码与二维码解码',
            '本机内存及本地应用数据目录（仅开启历史或主动导出时落盘）',
            '未开启历史时任务结束即释放；历史记录最多保留 1,000 条，可随时一键清空',
            '否（默认 100% 本机离线处理；仅用户主动触发自带图床时直传自有端点）',
          ],
          [
            '语音与系统音频',
            '用户选定的麦克风解说音频、系统内录音频',
            '用户录屏时主动开启音频开关',
            '显示实时音量条并混流输出本地 MP4 录屏文件',
            '本机应用数据目录或用户指定的导出目录',
            '随本地视频文件由用户自主保留或删除',
            '否（100% 本机离线处理）',
          ],
          [
            '离线识字文本与历史全文索引',
            '系统原生离线识字提取的文字内容、摘要及 1,000 条历史全文索引',
            '离线识字、智能敏感信息打码、后台自动建立历史文字搜索索引',
            '展示提取文字、精准打码敏感信息并支持在历史记录中按图内文字秒搜',
            '本机应用数据目录（仅本地存储）',
            '随历史记录保留，用户单条删除、清空历史或卸载应用后立即删除',
            '否（纯本机系统引擎推理）',
          ],
          [
            '剪贴板内容（本地历史与一键贴图）',
            '用户开启本机剪贴板管理时的文本、图片、链接及快捷贴图内容（自动跳过密码管理器与网银控件）',
            '本地剪贴板搜索、常用话术片段、队列粘贴、敏感内容阅后即焚及“剪贴板一键贴图”',
            '方便用户在离线环境下快速回查历史复制记录或渲染为桌面置顶贴图',
            '仅保存在本机内存及本机应用数据目录（支持在设置中随时暂停或关闭）',
            '按用户设置上限循环淘汰，敏感内容到期自动销毁，可随时单条删除或一键清空',
            '否（100% 纯本机离线处理，绝不上传）',
          ],
          [
            '可选自带图床配置与访问密钥',
            '用户主动填写的 S3/OSS/COS/R2/WebDAV/自定义 HTTP 端点、桶名、访问密钥或密码',
            '仅在用户主动配置并启用「自带云端图床自动上传」时',
            '由本机直连用户自有图床上传所选截图并自动复制 Markdown / HTML 链接',
            '非敏感参数存本机 settings.json；密钥严格存于本机系统钥匙串（绝不明文落盘）',
            '由用户自主管理，可随时在设置中一键清除密钥或关闭图床',
            '绝不上传至 FWPT 服务器；仅触发上传时直连用户自有存储地址',
          ],
          [
            '本机加盐硬件标识与 7 天体验记录',
            '桌面版系统钥匙串保存的加盐匿名硬件标识与 7 天体验起止记录；鸿蒙版匿名设备标识',
            '仅在用户同意本隐私政策后，用于自动开启并核验每台设备 1 次的 7 天全功能体验及设备席位绑定',
            '落实 7 天免费体验与个人多设备席位管理，绝不用于广告画像或跨站追踪',
            '本机系统钥匙串（Credential Manager / Keychain）或鸿蒙安全存储',
            '持久化保存于本机以维护体验与授权状态',
            '默认否；仅当用户主动在线激活、账号同步或换机解绑时以哈希/脱敏方式核验',
          ],
          [
            '专业版授权凭证与订单信息',
            '数字签名离线授权凭证、授权码哈希、订单号与已绑定设备脱敏名称',
            '用户主动在客户端或官网购码、激活专业版、同步账号或远程解绑换机时',
            '验证专业版权益、维持 30 天断网可用保护与管理多台个人电脑席位（不保存银行卡号或支付密码）',
            '本机系统钥匙串；在线账本仅存授权码与设备标识的哈希及脱敏尾号',
            '在权益有效期内保留，用户解绑、退款或授权失效后清除/撤销',
            '仅用户主动发起在线购码、激活、同步或解绑时经 HTTPS 加密传输至官方授权网关',
          ],
          [
            '本地应用偏好与脱敏故障摘要',
            '界面主题、快捷键、导出格式、工具样式记忆及脱敏后的本地故障摘要',
            '保存个性化配置与排查本地异常',
            '维持顺畅使用体验，并在用户主动反馈问题时辅助定位',
            '本机应用数据目录（settings.json 与 crash_log.txt，最多保留 10 条故障摘要）',
            '卸载应用或清理应用数据目录后删除',
            '否（绝不自动上报；仅用户主动复制并发送邮件反馈时由用户自主提交）',
          ],
        ],
      },
    },
    {
      id: 'privacy-third-party',
      shortLabel: '第三方清单',
      title: '五、《第三方信息共享与 SDK 清单》',
      paragraphs: [
        '除下方明确列明的情形外，本应用不集成任何其他第三方 SDK，绝不向任何第三方出售、共享、转让或公开披露您的屏幕画面、贴图、录屏、音频或识别文字。',
      ],
      table: {
        headers: ['SDK / 服务名称', '适用平台', '提供方', '使用目的', '涉及处理的数据', '说明'],
        rows: [
          [
            '无第三方商业 / 统计 / 广告 / 崩溃上报 SDK',
            'Windows / macOS 桌面版',
            '不适用（本地离线优先架构）',
            '桌面版不集成任何第三方统计、广告、推送、社交或自动崩溃上报 SDK',
            '无',
            '纯原生桌面架构',
          ],
          [
            '用户自有云端图床端点（可选、默认关闭）',
            'Windows / macOS 桌面版（仅用户主动配置后）',
            '由用户自行选定的对象存储 / WebDAV / 私有图床服务商',
            '按用户主动指令上传所选截图以生成 Markdown / HTML 外链',
            '仅包含用户明确触发上传的该张图片及对应存储鉴权头',
            '本机直连用户自有端点，不经过 FWPT 中转；密钥仅存于本机系统钥匙串',
          ],
          [
            '华为应用内支付服务（HarmonyOS IAPKit）',
            '仅 HarmonyOS PC 鸿蒙电脑版',
            '华为软件技术有限公司',
            '提供鸿蒙版商品价格展示、订单结算、已购恢复与签名凭证下发',
            '华为账号登录态（由系统独立管理）、应用包名（cn.fwpt.pinshot）、商品 ID 与订单状态',
            '桌面版不集成此 SDK；仅鸿蒙电脑版按华为应用市场规范使用',
          ],
        ],
      },
    },
    {
      id: 'privacy-storage',
      shortLabel: '存储安全',
      title: '六、数据存储地点、安全措施与保存期限',
      bullets: [
        {
          lead: '存储地点：',
          text: '您的截图历史（最多 1,000 条）、本地文字搜索索引、偏好设置、脱敏故障摘要、7 天体验记录、图床密钥与专业版授权凭证均严格保存在您本人的电脑设备本地。',
        },
        {
          lead: '安全措施：',
          text: '桌面版使用操作系统原生钥匙串（Windows Credential Manager / macOS Keychain）隔离保护图床密钥、体验记录与非对称数字签名授权凭证，明文密钥绝不写入配置文件或日志；官方在线授权网关仅保存授权码与设备标识的哈希及脱敏尾号，并启用每日加密滚动备份。',
        },
        {
          lead: '保存期限：',
          text: '历史记录与全文索引按 1,000 条上限在本地循环保留（随时可单条删除或一键清空）；故障摘要仅保留最近 10 条；扫码与视频转码临时文件在任务完成后立即自动清理。',
        },
      ],
    },
    {
      id: 'privacy-minors',
      shortLabel: '未成年人',
      title: '七、未成年人保护',
      paragraphs: [
        '本应用主要面向具备完全民事行为能力的桌面办公、研发与设计用户。我们不会主动收集未满十四周岁未成年人的个人信息。如您为未成年人，请在监护人陪同与指导下阅读本隐私政策，并在取得监护人明确同意后使用本应用或进行付费授权。',
        '如监护人发现未成年人在未经许可的情况下使用了本应用并产生相关订单，请随时发邮件至 admin@fwpt.cn 联系我们，我们将在核实后第一时间协助处理。',
      ],
    },
    {
      id: 'privacy-rights',
      shortLabel: '权利与联系',
      title: '八、您的权利、撤回隐私同意与联系我们',
      bullets: [
        {
          lead: '查阅、更正与删除：',
          text: '您可随时在「历史记录」中查看、单条删除或一键清空全部本地历史与文字索引；在「设置中心」随时修改偏好、清除已保存的图床密钥或解绑当前电脑授权。',
        },
        {
          lead: '撤回隐私同意：',
          text: '您可随时进入「设置中心 → 关于瞬贴 PinShot 与合规支持 → 撤回隐私同意」，撤回后应用将立即停止全局快捷键与后台托盘服务并安全退出，下次启动时重新征求您的明确同意。',
        },
        {
          lead: '撤回系统权限：',
          text: '您可随时在 Windows、macOS 或 HarmonyOS 系统设置中关闭本应用的屏幕捕获、麦克风或辅助功能权限。',
        },
        {
          lead: '联系我们与响应承诺：',
          text: '运营主体：fwpt.cn（瞬贴 PinShot 开发团队） · 网站备案号：陕ICP备2026025219号-1 · 官方联系、隐私保护与退款邮箱：admin@fwpt.cn。隐私合规咨询将在 15 个工作日内完成核查答复；官网及客户端直购订单的 7 天无理由退款申请将在 24 小时内处理完成。',
        },
      ],
    },
  ],
};

export const TERMS_OF_SERVICE_DOC: LegalDocument = {
  id: 'terms',
  tabLabel: '用户服务协议',
  title: '《瞬贴 PinShot 用户服务协议》',
  version: 'v1.4',
  effectiveDate: '2026年12月10日',
  summaryTitle: '核心服务承诺（v1.4）',
  summaryText:
    '常用截图、手动打码、多图导 PDF 与同时 5 张置顶贴图永久免费无水印；新安装自动赠 7 天全功能免费体验且绝不自动扣费；专业版统一 ¥11/年（累计满 3 年自动升级永久）或 ¥30 一次买断，享 7 天无理由全额退款（24 小时内处理）；所有截图、贴图、录屏与离线识字默认 100% 本机离线完成。',
  sections: [
    {
      id: 'terms-free-trial',
      shortLabel: '免费与体验',
      title: '一、免费版与 7 天全功能免费体验',
      paragraphs: [
        '欢迎使用由 fwpt.cn 运营并提供技术支持的瞬贴 PinShot（涵盖 Windows / macOS 桌面版 cn.fwpt.pinshot.desktop，以及已统一并入瞬贴 PinShot 品牌的鸿蒙 PC 版 cn.fwpt.pinshot）。下载、安装、体验或购买本软件即表示您已阅读并同意本协议。',
      ],
      bullets: [
        {
          lead: '永久免费能力：',
          text: '区域/窗口截图、多屏切换、一键全屏确认、常用标注（含手动马赛克与局部模糊）、多图合并导出 PDF（1–50 页）、屏幕像素取色、离线二维码解码以及同时 5 张桌面置顶贴图永久免费，无水印、无广告。',
        },
        {
          lead: '自动 7 天全功能免费体验：',
          text: '首次同意隐私政策后，桌面端自动为您开启 7 天全功能专业版体验（含无限贴图、滚动长截图、离线识字与 1,000 条历史文字秒搜、自带云端图床自动上传、一键图文操作手册与高清录屏），免注册、免绑卡，到期平滑恢复免费版，绝不进行任何自动扣费。',
        },
      ],
    },
    {
      id: 'terms-plans',
      shortLabel: '授权与升级',
      title: '二、专业版授权方案、设备配额与版本升级政策',
      table: {
        headers: ['方案名称', '官方定价', '设备配额与适用平台', '版本更新与升级政策'],
        rows: [
          [
            '永久买断版（推荐）',
            '¥30 一次买断',
            '最多 3 台个人 Windows / macOS 电脑',
            '一次买断比连买 3 年立省 ¥3；v1.x 全系列版本永久免费更新，未来推出 v2.x 大版本时老用户享 5 折优惠升级（原 v1.x 仍可永久使用）',
          ],
          [
            '按年订阅版',
            '¥11 / 年',
            '最多 3 台个人 Windows / macOS 电脑',
            '有效期内畅享全部桌面端更新；累计满 3 年自动升级为永久专业版，到期自动恢复免费版，绝不静默续扣',
          ],
        ],
      },
      bullets: [
        {
          lead: '买满 3 年自动升级永久规则：',
          text: '同一官方账号下连续或累计购买按年订阅，或在同一电脑/同一账号下叠加激活多枚 1 年 / 2 年 / 3 年有效期激活码，累计有效时长达到 3 年（含）即刻自动升级为永久买断专业版，无需补差价。已办理全额退款的订单或年份不计入 3 年累计额度（若退款导致剩余有效年份不足 3 年，将平滑恢复为剩余有效年期的按年订阅）。',
        },
        {
          lead: '多年度激活码首次激活起算规则：',
          text: '官方或企业签发的 1 年、2 年或自定义时长激活码（PS-XXXX-...）默认在客户端首次激活并绑定设备时开始计算有效期，未激活库存码不会提前消耗时长；同一授权码绑定第 2、3 台电脑时共享首次激活确立的到期时间，不会重置倒计时。',
        },
        {
          lead: '断网 30 天离线可用保护：',
          text: '激活专业版后，设备在断网状态下可持续正常使用 30 天；恢复联网后自动静默刷新有效期，不影响内网办公或出差使用。',
        },
        {
          lead: '自助换机与防共享规则：',
          text: '单个授权仅供您本人的个人设备使用。为防止恶意共享倒卖，单个授权每 30 天支持最多 2 次、每年最多 6 次自助远程解绑换机；如因硬件维修或重装系统超出自助额度，可邮件联系 admin@fwpt.cn 人工协助免费处理。',
        },
        {
          lead: '鸿蒙 PC 版结算说明：',
          text: '通过华为应用市场下载的鸿蒙 PC 版遵循华为应用内支付规则独立结算；Windows / macOS 桌面版通过本页统一方案激活，请按实际使用平台选购，避免重复购买。',
        },
      ],
    },
    {
      id: 'terms-refund',
      shortLabel: '7天退款',
      title: '三、7 天无理由退款政策（24 小时内处理）',
      bullets: [
        {
          lead: '无理由退款保障：',
          text: '通过 fwpt.cn 官网或瞬贴 PinShot 客户端内直接下单购买的专业版授权，自支付确认之日起 7 个自然日内，如产品未达预期，均可申请无理由全额退款。',
        },
        {
          lead: '24 小时内极速处理：',
          text: '请将您的订单号（ORD-...）或付款凭证截图发送至官方客服邮箱 admin@fwpt.cn，我们在收到邮件后的 24 小时内完成核实并按原支付渠道全额退回。',
        },
        {
          lead: '退款后状态说明：',
          text: '退款完成后，该笔订单对应的专业版授权码与绑定席位将同步收回失效，免费版全部能力仍可继续正常使用。第三方应用商店内购订单依对应商店退款规则办理。',
        },
      ],
    },
    {
      id: 'terms-enterprise',
      shortLabel: '企业授权',
      title: '四、企业与团队批量授权、开票协助',
      paragraphs: [
        '企业、高校、工作室或研发团队如需采购 10 台以上席位、签订采购合同、获取收据/开票协助或申请专网隔离环境专属设备绑定离线授权凭证，请联系 admin@fwpt.cn（邮件标题注明“瞬贴 PinShot 企业批量授权”），我们将提供阶梯报价与定制交付支持。',
      ],
    },
    {
      id: 'terms-privacy-byo',
      shortLabel: '隐私与图床',
      title: '五、隐私保护、用户内容所有权与自带图床责任说明',
      paragraphs: [
        '瞬贴 PinShot 坚持本地离线优先原则：您使用本软件截取的图片、生成的图文操作手册、录制的视频/GIF、识别的文字及剪贴板内容均归您本人完整所有，默认仅保存于您的本机设备，fwpt.cn 绝不会收集、查看、上传或将其用于任何模型训练。',
        '若您主动开启并配置「自带云端图床自动上传（S3 / 阿里云 OSS / 腾讯云 COS / Cloudflare R2 / MinIO / WebDAV / 自定义 HTTP）」功能，本软件仅按您的指令将图片由本机直传至您自己指定的第三方或私有存储地址。请您自行妥善保管存储桶权限、外链访问控制与合规内容审查，fwpt.cn 无法访问您的图床服务器，亦不对您自有图床服务商的可用性、资费或数据存储承担责任。',
      ],
      crossRef: {
        targetTab: 'privacy',
        label: '在软件内切换查看《瞬贴 PinShot 隐私政策与双清单》 →',
      },
    },
    {
      id: 'terms-ip',
      shortLabel: '知识产权',
      title: '六、知识产权与合法使用规范',
      bullets: [
        {
          lead: '软件权属：',
          text: '瞬贴 PinShot 的程序代码、界面设计、图标标识与文档资料的知识产权均归 fwpt.cn 依法享有。本协议仅授予您在合法授权范围内安装、运行本软件的非独占许可。',
        },
        {
          lead: '禁止滥用：',
          text: '您不得对本软件进行反向工程、反编译、破解授权核验机制，亦不得公开传播、出租、转售个人授权码或二次打包冒充官方版本分发。',
        },
        {
          lead: '合法合规使用：',
          text: '您在使用截图、贴图、录屏、操作手册生成或图床外链分享功能时，应遵守所在地区法律法规，不得侵犯他人隐私权、肖像权、著作权或商业秘密。',
        },
      ],
    },
    {
      id: 'terms-disclaimer',
      shortLabel: '免责与修订',
      title: '七、免责声明与协议修订',
      paragraphs: [
        '本软件按“现状”及“可用”状态提供。对于因不可抗力、操作系统版本变更、第三方安全软件误拦截或用户自行操作造成的数据丢失，我们将在合理范围内尽快提供兼容更新，但不承担超出您当期实际支付软件费用总额之外的间接损失赔偿责任。',
        '本协议如有实质性修订，我们将在软件版本更新及官网页面公示最新版本号与生效日期。',
      ],
    },
    {
      id: 'terms-contact',
      shortLabel: '联系我们',
      title: '八、联系我们',
      paragraphs: [
        '运营主体：fwpt.cn（瞬贴 PinShot 开发团队） · 网站备案号：陕ICP备2026025219号-1',
        '客服、隐私保护、7 天退款与企业批量授权邮箱：admin@fwpt.cn（支持选中复制，也可在下方一键复制邮箱地址）。',
      ],
    },
  ],
};

export const PRIVACY_POLICY_DOC_ZH_TW: LegalDocument = {
  id: 'privacy',
  tabLabel: '隱私權政策與雙清單',
  title: '《瞬貼 PinShot 隱私權政策》',
  version: 'v2.2.0',
  effectiveDate: '2026年12月9日',
  summaryTitle: '核心隱私摘要（v2.2.0）',
  summaryText:
    '瞬貼 PinShot 桌面版（Windows / macOS，cn.fwpt.pinshot.desktop）與鴻蒙電腦版（HarmonyOS PC，cn.fwpt.pinshot）所有截圖、貼圖、標註、捲動長截圖、多圖拼圖、多頁 PDF 與圖文操作手冊匯出、區域 GIF、高畫質錄影、離線掃碼、系統原生離線識字（含智慧打碼與歷史全文文字檢索）均預設 100% 在您的本機離線完成，零廣告、零第三方統計追蹤 SDK、絕不自動上傳您的螢幕畫面、音訊或辨識文字。本政策全文已內建在軟體中，斷網亦可隨時查閱。',
  sections: [
    {
      id: 'privacy-intro',
      shortLabel: '適用範圍',
      title: '一、引言與適用範圍',
      paragraphs: [
        '本隱私權政策由 fwpt.cn（瞬貼 PinShot 開發團隊，網站備案號：陝ICP備2026025219號-1，隱私與客服聯絡信箱：admin@fwpt.cn）制定，統一適用於瞬貼 PinShot 全平台用戶端產品（以下統稱「本應用」）：',
        '我們嚴格遵守相關個人資料保護與網路安全法規及各平台應用市集隱私合規規範。本應用不整合任何第三方廣告 SDK、行為埋點統計 SDK 或社群分享 SDK，堅持端側本機離線優先原則。',
      ],
      bullets: [
        {
          lead: '瞬貼 PinShot 桌面版：',
          text: '支援 Windows 10/11 與 macOS 12+，應用識別碼為 cn.fwpt.pinshot.desktop。',
        },
        {
          lead: '瞬貼 PinShot 鴻蒙電腦版：',
          text: '支援 HarmonyOS 5 / API 14+ 鴻蒙電腦及 2in1 裝置（原名「品圖 PinShot」，現已統一併入瞬貼 PinShot 品牌體系），應用套件名為 cn.fwpt.pinshot。',
        },
      ],
    },
    {
      id: 'privacy-functions',
      shortLabel: '業務功能',
      title: '二、我們如何蒐集與使用您的資訊（按業務功能逐項說明）',
      bullets: [
        {
          lead: '1. 截圖、多螢幕切換、全螢幕確認、視窗拾取、長截圖、拼圖、PDF 與一鍵操作手冊：',
          text: '僅在您主動觸發時於本機讀取螢幕像素或您明確選取的本機圖片檔案。匯出單檔案高畫質 HTML、Markdown 或分頁 PDF 操作手冊均在本機完成；僅當您手動勾選 Markdown 外連上傳選項並已設定自有圖床時，才會上傳所選步驟圖片至您自己的圖床。',
        },
        {
          lead: '2. 系統原生離線識字（OCR）、智慧敏感資訊打碼、離線掃碼與 1,000 筆歷史文字搜尋索引：',
          text: '直接呼叫作業系統內建離線識字引擎在本機完成文字擷取、敏感資訊打碼與二維碼解析，不連網、不下載額外模型、不上傳圖片或文字。歷史紀錄最多保留 1,000 筆，開啟自動文字索引後，擷取的文字摘要與全文索引嚴格保存在您本機應用資料目錄，支援隨時單筆刪除或一鍵清空。',
        },
        {
          lead: '3. 原生硬體錄影（全螢幕與區域）、區域 GIF 與按需 FFmpeg 擴充外掛：',
          text: '在您主動發起錄製、壓縮或抽影格時，直接呼叫系統原生多媒體硬體框架（或您主動啟用的本機 / SHA-256 校驗獨立 FFmpeg 外掛）在本機完成編碼匯出。僅當您主動開啟麥克風或系統音訊開關時才擷取對應音訊；轉檔暫存檔案匯出後自動清理。',
        },
        {
          lead: '4. 本機剪貼簿歷史管理、自訂儲存目錄與一鍵貼圖（預設 100% 離線本機儲存，支援隨時暫停或關閉）：',
          text: '同意本政策後，桌面端提供可隨時暫停或徹底關閉的本機剪貼簿歷史與快捷貼圖功能（預設自動豁免 1Password、Bitwarden、KeePass、系統鑰匙圈及網銀元件，並支援金鑰/敏感資訊閱後即焚自動銷毀）。所有圖片、錄影與剪貼簿資料預設僅保存在目前可執行檔同級目錄（安裝目錄唯讀時自動回退至本機應用資料目錄），或由您主動指定的本機雲端硬碟同步目錄 / 區域網路 NAS 目錄中，支援隨時單筆刪除或一鍵清空，絕不向 FWPT 伺服器上傳任何內容。',
        },
        {
          lead: '5. 選用「自有雲端硬碟帳號 / NAS 遠端同步與圖床直連」（預設嚴格關閉）：',
          text: '本功能預設關閉且絕不經過 FWPT 伺服器中轉。僅當您在「設定 → 雲端硬碟帳號與 NAS」主動填寫自有儲存端點（支援群暉 / 飛牛 / 威聯通 / 綠聯·極空間 NAS、堅果雲、Alist/OpenList、Nextcloud、MinIO、阿里雲 OSS / 騰訊雲 COS / 華為雲 OBS / 七牛雲 Kodo / Cloudflare R2、WebDAV 或自訂 HTTP 介面）並主動點擊上傳/同步或開啟自動同步時，本應用才會將您選定的圖片、錄影或非敏感剪貼簿直接由本機傳送至您自己的儲存端點（敏感閱後即焚剪貼簿預設自動略過不同步）。您的帳號密碼或存取金鑰嚴格保存在本機作業系統鑰匙圈（Windows Credential Manager / macOS Keychain），絕不寫入明文設定檔或執行日誌，可隨時一鍵清除。',
        },
        {
          lead: '6. 自動 7 天全功能免費體驗與專業版授權核驗：',
          text: '僅在您同意本隱私權政策後生效，絕不在同意前讀寫系統鑰匙圈或硬體識別碼。新安裝自動開啟每台裝置限享 1 次的 7 天全功能免費體驗，免註冊免綁卡，到期平滑恢復免費版且絕不自動扣款。桌面版使用作業系統鑰匙圈保存加鹽匿名硬體識別碼及非對稱數位簽章授權憑證，支援斷網連續使用 30 天（連網自動滾動續期）；僅當您主動發起登入 FWPT 官方帳號、應用內免登入掃碼下單、啟用授權碼、同步裝置或遠端解綁換機時，才會與官方授權閘道（https://fwpt.cn/pinshot-api）通訊。鴻蒙電腦版透過系統匿名識別碼與華為官方 IAPKit 處理結帳。',
        },
        {
          lead: '7. 選用手動版本檢查與本機去識別化故障診斷：',
          text: '僅在您主動點擊「檢查新版本」或「一鍵自動更新」時匿名請求靜態發布清單（latest.json）與簽章安裝套件，不攜帶任何使用者身分或裝置碼。發生異常時僅將剝離路徑、信箱與金鑰後的去識別化摘要寫入本機 crash_log.txt（上限 10 筆），絕不自動上傳；僅在您主動點擊「複製去識別化診斷報告」或「一鍵複製診斷並郵件回饋」時由您自行決定是否寄送給客服。',
        },
      ],
    },
    {
      id: 'privacy-permissions',
      shortLabel: '系統權限',
      title: '三、系統權限呼叫明細',
      bullets: [
        {
          lead: '螢幕擷取權限：',
          text: 'Windows 桌面擷取 / macOS「螢幕錄製與系統音訊錄製」/ HarmonyOS 螢幕擷取權限，僅在您主動觸發截圖、長截圖、離線識字、離線掃碼、區域 GIF 或高畫質錄影時使用。',
        },
        {
          lead: '麥克風權限（選用）：',
          text: '僅在您錄影時主動開啟麥克風收音或重新整理麥克風裝置清單時呼叫，關閉開關即停止擷取。',
        },
        {
          lead: '輔助使用權限（僅 macOS 選用）：',
          text: '僅用於捲動長截圖自動翻頁模式；未授權時自動降級為手動緩慢捲動引導拼接，不影響其他任何功能。',
        },
        {
          lead: '置頂視窗與按需網路權限：',
          text: '置頂權限僅用於獨立懸浮貼圖與錄影控制列；網路存取僅在您主動觸發檢查更新、授權啟用/同步/下單，或主動啟用自帶雲端圖床上傳時按需發起。',
        },
      ],
    },
    {
      id: 'privacy-collected',
      shortLabel: '已蒐集清單',
      title: '四、《已蒐集個人資訊清單》',
      paragraphs: [
        '為充分保障您的知情權與透明合規要求，本應用全部涉及的資訊項目、儲存位置與是否上傳情況逐項列明如下：',
      ],
      table: {
        headers: ['資訊類別', '具體內容', '使用場景', '處理目的', '儲存位置', '保存期限', '是否上傳伺服器'],
        rows: [
          [
            '螢幕畫面與本機圖片',
            '使用者主動框選或開啟的桌面影像、視窗截圖、錄影視訊影格',
            '截圖、多螢幕切換、本機圖片標註、長截圖、拼圖、PDF 與操作手冊匯出、錄影、GIF、掃碼',
            '完成裁切、標註、美化、貼圖、拼接、手冊產生、PDF/GIF/MP4 編碼與二維碼解碼',
            '本機記憶體及本機應用資料目錄（僅開啟歷史或主動匯出時寫入磁碟）',
            '未開啟歷史時任務結束即釋放；歷史紀錄最多保留 1,000 筆，可隨時一鍵清空',
            '否（預設 100% 本機離線處理；僅使用者主動觸發自帶圖床時直傳自有端點）',
          ],
          [
            '語音與系統音訊',
            '使用者選定的麥克風解說音訊、系統內錄音訊',
            '使用者錄影時主動開啟音訊開關',
            '顯示即時音量條並混流輸出本機 MP4 錄影檔案',
            '本機應用資料目錄或使用者指定的匯出目錄',
            '隨本機視訊檔案由使用者自主保留或刪除',
            '否（100% 本機離線處理）',
          ],
          [
            '離線識字文字與歷史全文索引',
            '系統原生離線識字擷取的文字內容、摘要及 1,000 筆歷史全文索引',
            '離線識字、智慧敏感資訊打碼、背景自動建立歷史文字搜尋索引',
            '展示擷取文字、精準打碼敏感資訊並支援在歷史紀錄中按圖內文字秒搜',
            '本機應用資料目錄（僅本機儲存）',
            '隨歷史紀錄保留，使用者單筆刪除、清空歷史或解除安裝應用後立即刪除',
            '否（純本機系統引擎推論）',
          ],
          [
            '剪貼簿內容（本機歷史與一鍵貼圖）',
            '使用者開啟本機剪貼簿管理時的文字、圖片、連結及快捷貼圖內容（自動略過密碼管理器與網銀元件）',
            '本機剪貼簿搜尋、常用話術片段、佇列貼上、敏感內容閱後即焚及「剪貼簿一鍵貼圖」',
            '方便使用者在離線環境下快速回查歷史複製紀錄或渲染為桌面置頂貼圖',
            '僅保存在本機記憶體及本機應用資料目錄（支援在設定中隨時暫停或關閉）',
            '依使用者設定上限循環淘汰，敏感內容到期自動銷毀，可隨時單筆刪除或一鍵清空',
            '否（100% 純本機離線處理，絕不上傳）',
          ],
          [
            '選用自帶圖床設定與存取金鑰',
            '使用者主動填寫的 S3/OSS/COS/R2/WebDAV/自訂 HTTP 端點、儲存桶名稱、存取金鑰或密碼',
            '僅在使用者主動設定並啟用「自帶雲端圖床自動上傳」時',
            '由本機直連使用者自有圖床上傳所選截圖並自動複製 Markdown / HTML 連結',
            '非敏感參數存本機 settings.json；金鑰嚴格存於本機系統鑰匙圈（絕不明文落盤）',
            '由使用者自主管理，可隨時在設定中一鍵清除金鑰或關閉圖床',
            '絕不上傳至 FWPT 伺服器；僅觸發上傳時直連使用者自有儲存位址',
          ],
          [
            '本機加鹽硬體識別碼與 7 天體驗紀錄',
            '桌面版系統鑰匙圈保存的加鹽匿名硬體識別碼與 7 天體驗起迄紀錄；鴻蒙版匿名裝置識別碼',
            '僅在使用者同意本隱私權政策後，用於自動開啟並核驗每台裝置 1 次的 7 天全功能體驗及裝置席位綁定',
            '落實 7 天免費體驗與個人多裝置席位管理，絕不用於廣告畫像或跨站追蹤',
            '本機系統鑰匙圈（Credential Manager / Keychain）或鴻蒙安全儲存',
            '持久化保存於本機以維護體驗與授權狀態',
            '預設否；僅當使用者主動線上啟用、帳號同步或換機解綁時以雜湊/去識別化方式核驗',
          ],
          [
            '專業版授權憑證與訂單資訊',
            '數位簽章離線授權憑證、授權碼雜湊、訂單編號與已綁定裝置去識別化名稱',
            '使用者主動在用戶端或官網購碼、啟用專業版、同步帳號或遠端解綁換機時',
            '驗證專業版權益、維持 30 天斷網可用保護與管理多台個人電腦席位（不保存銀行卡號或付款密碼）',
            '本機系統鑰匙圈；線上帳本僅存授權碼與裝置識別碼的雜湊及去識別化尾碼',
            '在權益有效期內保留，使用者解綁、退款或授權失效後清除/撤銷',
            '僅使用者主動發起線上購碼、啟用、同步或解綁時經 HTTPS 加密傳輸至官方授權閘道',
          ],
          [
            '本機應用偏好與去識別化故障摘要',
            '介面主題、快捷鍵、匯出格式、工具樣式記憶及去識別化後的本機故障摘要',
            '保存個人化設定與排查本機異常',
            '維持順暢使用體驗，並在使用者主動回饋問題時輔助定位',
            '本機應用資料目錄（settings.json 與 crash_log.txt，最多保留 10 筆故障摘要）',
            '解除安裝應用或清理應用資料目錄後刪除',
            '否（絕不自動回報；僅使用者主動複製並寄送郵件回饋時由使用者自主提交）',
          ],
        ],
      },
    },
    {
      id: 'privacy-third-party',
      shortLabel: '第三方清單',
      title: '五、《第三方資訊共享與 SDK 清單》',
      paragraphs: [
        '除下方明確列明的情形外，本應用不整合任何其他第三方 SDK，絕不向任何第三方出售、共享、轉讓或公開揭露您的螢幕畫面、貼圖、錄影、音訊或辨識文字。',
      ],
      table: {
        headers: ['SDK / 服務名稱', '適用平台', '提供方', '使用目的', '涉及處理的資料', '說明'],
        rows: [
          [
            '無第三方商業 / 統計 / 廣告 / 當機回報 SDK',
            'Windows / macOS 桌面版',
            '不適用（本機離線優先架構）',
            '桌面版不整合任何第三方統計、廣告、推播、社群或自動當機回報 SDK',
            '無',
            '純原生桌面架構',
          ],
          [
            '使用者自有雲端圖床端點（選用、預設關閉）',
            'Windows / macOS 桌面版（僅使用者主動設定後）',
            '由使用者自行選定的物件儲存 / WebDAV / 私有圖床服務商',
            '依使用者主動指令上傳所選截圖以產生 Markdown / HTML 外連',
            '僅包含使用者明確觸發上傳的該張圖片及對應儲存驗證標頭',
            '本機直連使用者自有端點，不經過 FWPT 中轉；金鑰僅存於本機系統鑰匙圈',
          ],
          [
            '華為應用內支付服務（HarmonyOS IAPKit）',
            '僅 HarmonyOS PC 鴻蒙電腦版',
            '華為軟體技術有限公司',
            '提供鴻蒙版商品價格展示、訂單結帳、已購恢復與簽章憑證核發',
            '華為帳號登入態（由系統獨立管理）、應用套件名（cn.fwpt.pinshot）、商品 ID 與訂單狀態',
            '桌面版不整合此 SDK；僅鴻蒙電腦版依華為應用市集規範使用',
          ],
        ],
      },
    },
    {
      id: 'privacy-storage',
      shortLabel: '儲存安全',
      title: '六、資料儲存地點、安全措施與保存期限',
      bullets: [
        {
          lead: '儲存地點：',
          text: '您的截圖歷史（最多 1,000 筆）、本機文字搜尋索引、偏好設定、去識別化故障摘要、7 天體驗紀錄、圖床金鑰與專業版授權憑證均嚴格保存在您本人的電腦裝置本機。',
        },
        {
          lead: '安全措施：',
          text: '桌面版使用作業系統原生鑰匙圈（Windows Credential Manager / macOS Keychain）隔離保護圖床金鑰、體驗紀錄與非對稱數位簽章授權憑證，明文金鑰絕不寫入設定檔或日誌；官方線上授權閘道僅保存授權碼與裝置識別碼的雜湊及去識別化尾碼，並啟用每日加密滾動備份。',
        },
        {
          lead: '保存期限：',
          text: '歷史紀錄與全文索引依 1,000 筆上限在本機循環保留（隨時可單筆刪除或一鍵清空）；故障摘要僅保留最近 10 筆；掃碼與視訊轉檔暫存檔案在任務完成後立即自動清理。',
        },
      ],
    },
    {
      id: 'privacy-minors',
      shortLabel: '未成年人',
      title: '七、未成年人保護',
      paragraphs: [
        '本應用主要面向具備完全民事行為能力的桌面辦公、研發與設計使用者。我們不會主動蒐集未滿十四週歲未成年人的個人資訊。如您為未成年人，請在監護人陪同與指導下閱讀本隱私權政策，並在取得監護人明確同意後使用本應用或進行付費授權。',
        '如監護人發現未成年人在未經許可的情況下使用了本應用並產生相關訂單，請隨時寄信至 admin@fwpt.cn 聯絡我們，我們將在核實後第一時間協助處理。',
      ],
    },
    {
      id: 'privacy-rights',
      shortLabel: '權利與聯絡',
      title: '八、您的權利、撤回隱私同意與聯絡我們',
      bullets: [
        {
          lead: '查閱、更正與刪除：',
          text: '您可隨時在「歷史紀錄」中查看、單筆刪除或一鍵清空全部本機歷史與文字索引；在「設定中心」隨時修改偏好、清除已保存的圖床金鑰或解綁目前電腦授權。',
        },
        {
          lead: '撤回隱私同意：',
          text: '您可隨時進入「設定中心 → 關於瞬貼 PinShot 與合規支援 → 撤回隱私同意」，撤回後應用將立即停止全域快捷鍵與背景系統匣服務並安全結束，下次啟動時重新徵求您的明確同意。',
        },
        {
          lead: '撤回系統權限：',
          text: '您可隨時在 Windows、macOS 或 HarmonyOS 系統設定中關閉本應用的螢幕擷取、麥克風或輔助使用權限。',
        },
        {
          lead: '聯絡我們與回應承諾：',
          text: '營運主體：fwpt.cn（瞬貼 PinShot 開發團隊） · 網站備案號：陝ICP備2026025219號-1 · 官方聯絡、隱私保護與退款信箱：admin@fwpt.cn。隱私合規諮詢將在 15 個工作天內完成核查答覆；官網及用戶端直購訂單的 7 天無理由退款申請將在 24 小時內處理完成。',
        },
      ],
    },
  ],
};

export const TERMS_OF_SERVICE_DOC_ZH_TW: LegalDocument = {
  id: 'terms',
  tabLabel: '使用者服務條款',
  title: '《瞬貼 PinShot 使用者服務條款》',
  version: 'v1.4',
  effectiveDate: '2026年12月10日',
  summaryTitle: '核心服務承諾（v1.4）',
  summaryText:
    '常用截圖、手動打碼、多圖匯出 PDF 與同時 5 張置頂貼圖永久免費無浮水印；新安裝自動贈送 7 天全功能免費體驗且絕不自動扣款；專業版統一 ¥11/年（累計滿 3 年自動升級永久）或 ¥30 一次買斷，享 7 天無理由全額退款（24 小時內處理）；所有截圖、貼圖、錄影與離線識字預設 100% 本機離線完成。',
  sections: [
    {
      id: 'terms-free-trial',
      shortLabel: '免費與體驗',
      title: '一、免費版與 7 天全功能免費體驗',
      paragraphs: [
        '歡迎使用由 fwpt.cn 營運並提供技術支援的瞬貼 PinShot（涵蓋 Windows / macOS 桌面版 cn.fwpt.pinshot.desktop，以及已統一併入瞬貼 PinShot 品牌的鴻蒙 PC 版 cn.fwpt.pinshot）。下載、安裝、體驗或購買本軟體即表示您已閱讀並同意本條款。',
      ],
      bullets: [
        {
          lead: '永久免費能力：',
          text: '區域/視窗截圖、多螢幕切換、一鍵全螢幕確認、常用標註（含手動馬賽克與局部模糊）、多圖合併匯出 PDF（1–50 頁）、螢幕像素取色、離線二維碼解碼以及同時 5 張桌面置頂貼圖永久免費，無浮水印、無廣告。',
        },
        {
          lead: '自動 7 天全功能免費體驗：',
          text: '首次同意隱私權政策後，桌面端自動為您開啟 7 天全功能專業版體驗（含無限貼圖、捲動長截圖、離線識字與 1,000 筆歷史文字秒搜、自帶雲端圖床自動上傳、一鍵圖文操作手冊與高畫質錄影），免註冊、免綁卡，到期平滑恢復免費版，絕不進行任何自動扣款。',
        },
      ],
    },
    {
      id: 'terms-plans',
      shortLabel: '授權與升級',
      title: '二、專業版授權方案、裝置配額與版本升級政策',
      table: {
        headers: ['方案名稱', '官方定價', '裝置配額與適用平台', '版本更新與升級政策'],
        rows: [
          [
            '永久買斷版（推薦）',
            '¥30 一次買斷',
            '最多 3 台個人 Windows / macOS 電腦',
            '一次買斷比連買 3 年現省 ¥3；v1.x 全系列版本永久免費更新，未來推出 v2.x 大版本時老用戶享 5 折優惠升級（原 v1.x 仍可永久使用）',
          ],
          [
            '按年訂閱版',
            '¥11 / 年',
            '最多 3 台個人 Windows / macOS 電腦',
            '有效期內暢享全部桌面端更新；累計滿 3 年自動升級為永久專業版，到期自動恢復免費版，絕不靜默續扣',
          ],
        ],
      },
      bullets: [
        {
          lead: '買滿 3 年自動升級永久規則：',
          text: '同一官方帳號下連續或累計購買按年訂閱，或在同一電腦/同一帳號下疊加啟用多枚 1 年 / 2 年 / 3 年有效期啟用碼，累計有效時長達到 3 年（含）即刻自動升級為永久買斷專業版，無須補差價。已辦理全額退款的訂單或年份不計入 3 年累計額度（若退款導致剩餘有效年份不足 3 年，將平滑恢復為剩餘有效年期的按年訂閱）。',
        },
        {
          lead: '多年度啟用碼首次啟用起算規則：',
          text: '官方或企業簽發的 1 年、2 年或自訂時長啟用碼（PS-XXXX-...）預設在用戶端首次啟用並綁定裝置時開始計算有效期，未啟用庫存碼不會提前消耗時長；同一授權碼綁定第 2、3 台電腦時共享首次啟用確立的到期時間，不會重置倒數。',
        },
        {
          lead: '斷網 30 天離線可用保護：',
          text: '啟用專業版後，裝置在斷網狀態下可持續正常使用 30 天；恢復連網後自動靜默重新整理有效期，不影響內網辦公或出差使用。',
        },
        {
          lead: '自助換機與防共享規則：',
          text: '單個授權僅供您本人的個人裝置使用。為防止惡意共享轉賣，單個授權每 30 天支援最多 2 次、每年最多 6 次自助遠端解綁換機；如因硬體維修或重灌系統超出自助額度，可寄信聯絡 admin@fwpt.cn 人工協助免費處理。',
        },
        {
          lead: '鴻蒙 PC 版結帳說明：',
          text: '透過華為應用市集下載的鴻蒙 PC 版遵循華為應用內支付規則獨立結帳；Windows / macOS 桌面版透過本頁統一方案啟用，請依實際使用平台選購，避免重複購買。',
        },
      ],
    },
    {
      id: 'terms-refund',
      shortLabel: '7天退款',
      title: '三、7 天無理由退款政策（24 小時內處理）',
      bullets: [
        {
          lead: '無理由退款保障：',
          text: '透過 fwpt.cn 官網或瞬貼 PinShot 用戶端內直接下單購買的專業版授權，自付款確認之日起 7 個日曆日內，如產品未達預期，均可申請無理由全額退款。',
        },
        {
          lead: '24 小時內極速處理：',
          text: '請將您的訂單編號（ORD-...）或付款憑證截圖寄送至官方客服信箱 admin@fwpt.cn，我們在收到郵件後的 24 小時內完成核實並依原付款管道全額退回。',
        },
        {
          lead: '退款後狀態說明：',
          text: '退款完成後，該筆訂單對應的專業版授權碼與綁定席位將同步收回失效，免費版全部能力仍可繼續正常使用。第三方應用商店內購訂單依對應商店退款規則辦理。',
        },
      ],
    },
    {
      id: 'terms-enterprise',
      shortLabel: '企業授權',
      title: '四、企業與團隊批次授權、開票協助',
      paragraphs: [
        '企業、大專院校、工作室或研發團隊如需採購 10 台以上席位、簽訂採購合約、取得收據/開票協助或申請專網隔離環境專屬裝置綁定離線授權憑證，請聯絡 admin@fwpt.cn（郵件主旨註明「瞬貼 PinShot 企業批次授權」），我們將提供階梯報價與客製交付支援。',
      ],
    },
    {
      id: 'terms-privacy-byo',
      shortLabel: '隱私與圖床',
      title: '五、隱私保護、使用者內容所有權與自帶圖床責任說明',
      paragraphs: [
        '瞬貼 PinShot 堅持本機離線優先原則：您使用本軟體擷取的圖片、產生的圖文操作手冊、錄製的視訊/GIF、辨識的文字及剪貼簿內容均歸您本人完整所有，預設僅保存於您的本機裝置，fwpt.cn 絕不會蒐集、查看、上傳或將其用於任何模型訓練。',
        '若您主動開啟並設定「自帶雲端圖床自動上傳（S3 / 阿里雲 OSS / 騰訊雲 COS / Cloudflare R2 / MinIO / WebDAV / 自訂 HTTP）」功能，本軟體僅依您的指令將圖片由本機直傳至您自己指定的第三方或私有儲存位址。請您自行妥善保管儲存桶權限、外連存取控制與合規內容審查，fwpt.cn 無法存取您的圖床伺服器，亦不對您自有圖床服務商的可用性、資費或資料儲存承擔責任。',
      ],
      crossRef: {
        targetTab: 'privacy',
        label: '在軟體內切換查看《瞬貼 PinShot 隱私權政策與雙清單》 →',
      },
    },
    {
      id: 'terms-ip',
      shortLabel: '智慧財產權',
      title: '六、智慧財產權與合法使用規範',
      bullets: [
        {
          lead: '軟體權屬：',
          text: '瞬貼 PinShot 的程式碼、介面設計、圖示識別與文件資料的智慧財產權均歸 fwpt.cn 依法享有。本條款僅授予您在合法授權範圍內安裝、執行本軟體的非獨占授權。',
        },
        {
          lead: '禁止濫用：',
          text: '您不得對本軟體進行逆向工程、反編譯、破解授權核驗機制，亦不得公開傳播、出租、轉售個人授權碼或二次打包冒充官方版本散佈。',
        },
        {
          lead: '合法合規使用：',
          text: '您在使用截圖、貼圖、錄影、操作手冊產生或圖床外連分享功能時，應遵守所在地區法律法規，不得侵害他人隱私權、肖像權、著作權或營業秘密。',
        },
      ],
    },
    {
      id: 'terms-disclaimer',
      shortLabel: '免責與修訂',
      title: '七、免責聲明與條款修訂',
      paragraphs: [
        '本軟體按「現狀」及「可用」狀態提供。對於因不可抗力、作業系統版本變更、第三方安全軟體誤攔截或使用者自行操作造成的資料遺失，我們將在合理範圍內儘快提供相容更新，但不承擔超出您當期實際支付軟體費用總額之外的間接損失賠償責任。',
        '本條款如有實質性修訂，我們將在軟體版本更新及官網頁面公示最新版本號與生效日期。',
      ],
    },
    {
      id: 'terms-contact',
      shortLabel: '聯絡我們',
      title: '八、聯絡我們',
      paragraphs: [
        '營運主體：fwpt.cn（瞬貼 PinShot 開發團隊） · 網站備案號：陝ICP備2026025219號-1',
        '客服、隱私保護、7 天退款與企業批次授權信箱：admin@fwpt.cn（支援選取複製，也可在下方一鍵複製信箱位址）。',
      ],
    },
  ],
};

export const PRIVACY_POLICY_DOC_EN: LegalDocument = {
  id: 'privacy',
  tabLabel: 'Privacy Policy & Data Disclosures',
  title: 'PinShot Privacy Policy',
  version: 'v2.2.0',
  effectiveDate: 'December 9, 2026',
  summaryTitle: 'Core Privacy Summary (v2.2.0)',
  summaryText:
    'All screenshot capture, floating pins, annotations, scrolling capture, image stitching, multi-page PDF & visual guide export, region GIFs, HD screen recording, offline QR scanning, and native offline OCR (including smart redaction and full-text history search) in PinShot Desktop (Windows / macOS, cn.fwpt.pinshot.desktop) and PinShot for HarmonyOS PC (cn.fwpt.pinshot) run 100% locally offline by default. Zero ads, zero third-party analytics or tracking SDKs, and we never automatically upload your screen content, audio, or recognized text. This full policy is bundled in the app and readable offline anytime.',
  sections: [
    {
      id: 'privacy-intro',
      shortLabel: 'Scope',
      title: '1. Introduction & Scope',
      paragraphs: [
        'This Privacy Policy is established by fwpt.cn (PinShot Development Team, Website ICP Registration: ICP Shaanxi-2026025219-1, Privacy & Support Email: admin@fwpt.cn) and applies uniformly across all PinShot client applications (collectively, the "App"):',
        'We strictly comply with applicable personal data protection and cybersecurity regulations as well as platform app store privacy guidelines. The App integrates zero third-party advertising SDKs, behavioral analytics SDKs, or social sharing SDKs, and follows a strict local-first, offline-first architecture.',
      ],
      bullets: [
        {
          lead: 'PinShot Desktop:',
          text: 'Supports Windows 10/11 and macOS 12+, with application identifier cn.fwpt.pinshot.desktop.',
        },
        {
          lead: 'PinShot for HarmonyOS PC:',
          text: 'Supports HarmonyOS 5 / API 14+ PCs and 2-in-1 devices (previously distributed under a separate HarmonyOS title, now unified under the PinShot brand), with package name cn.fwpt.pinshot.',
        },
      ],
    },
    {
      id: 'privacy-functions',
      shortLabel: 'Features',
      title: '2. How We Collect & Use Information (By Feature)',
      bullets: [
        {
          lead: '1. Screenshot Capture, Multi-Display Switching, Fullscreen Confirm, Window Picking, Scrolling Capture, Stitching, PDF & Operation Guides:',
          text: 'Reads screen pixels or local image files you explicitly choose only when triggered by you. Exporting standalone HD HTML, Markdown, or paginated PDF operation guides happens strictly locally; step images are uploaded only if you manually enable Markdown external image upload and configure your own image host.',
        },
        {
          lead: '2. Native Offline OCR, Smart Sensitive-Info Redaction, Offline QR Scanning & 1,000-Item History Text Index:',
          text: 'Invokes the operating system built-in offline text recognition engine locally for text extraction, sensitive-info redaction, and QR decoding—no internet required, no extra model uploads, and no images or text leave your device. History keeps up to 1,000 items; when automatic text indexing is enabled, extracted summaries and full-text indexes stay strictly in your local app data folder and can be deleted individually or cleared in one click anytime.',
        },
        {
          lead: '3. Native Hardware Screen Recording (Fullscreen & Region), Region GIF & Optional FFmpeg Plugin:',
          text: 'Uses native system multimedia hardware frameworks (or a local / SHA-256-verified standalone FFmpeg plugin enabled by you) to encode exports locally when you start recording, compressing, or extracting frames. Microphone or system audio is captured only when you explicitly turn on the corresponding audio switch; temporary transcoding files are cleaned up automatically after export.',
        },
        {
          lead: '4. Local Clipboard History, Custom Storage Directory & Quick Pinning (100% Local Offline by Default; Pause or Disable Anytime):',
          text: 'After you accept this policy, the desktop app offers a local clipboard history and quick-pinning feature that can be paused or completely disabled at any time (automatically excluding 1Password, Bitwarden, KeePass, system keychains, and banking controls by default, with optional auto-burn expiry for sensitive items). All images, recordings, and clipboard items are stored locally beside the app executable (falling back to the local app data folder if read-only) or in a local cloud-drive sync / LAN NAS folder you specify, can be deleted individually or cleared in one click, and are never uploaded to FWPT servers.',
        },
        {
          lead: '5. Optional "BYO Cloud / NAS Remote Sync & Direct Image Host" (Strictly Off by Default):',
          text: 'This feature is disabled by default and never relays data through FWPT servers. Only when you explicitly configure your own storage endpoint under "Settings -> Cloud Drives & NAS" (supporting Synology, fnOS, QNAP, UGREEN/ZSpace NAS, Nutstore, Alist/OpenList, Nextcloud, MinIO, Alibaba Cloud OSS, Tencent Cloud COS, Huawei Cloud OBS, Qiniu Kodo, Cloudflare R2, WebDAV, or custom HTTP endpoints) and manually trigger upload/sync or enable auto-sync will the App send selected images, recordings, or non-sensitive clipboard items directly from your computer to your own endpoint (sensitive auto-burn clipboard items are skipped by default). Your credentials and access keys are stored strictly in the OS keychain (Windows Credential Manager / macOS Keychain), never written to plaintext config files or logs, and can be cleared in one click.',
        },
        {
          lead: '6. Automatic 7-Day Full-Feature Free Trial & Pro License Verification:',
          text: 'Takes effect only after you accept this Privacy Policy; the App never reads or writes the OS keychain or hardware identifiers prior to consent. New installations automatically start a one-time-per-device 7-day full-feature free trial with no registration or payment card required, smoothly reverting to the Free edition upon expiry with zero auto-charging. Desktop editions store a salted anonymous hardware identifier and asymmetric digitally signed license credential in the OS keychain, supporting 30 days of continuous offline use (auto-renewed when online). The App communicates with the official license gateway (https://fwpt.cn/pinshot-api) only when you explicitly sign in to your FWPT account, place an in-app guest QR order, activate a license key, sync devices, or remotely unbind a device. HarmonyOS PC handles billing via system anonymous IDs and Huawei IAPKit.',
        },
        {
          lead: '7. Optional Manual Update Checks & Redacted Local Diagnostics:',
          text: 'Anonymously fetches the static release manifest (latest.json) and signed installer only when you click "Check for Updates" or "Auto-Update", without sending any user identity or device code. If an error occurs, only a redacted summary stripped of file paths, emails, and keys is saved locally to crash_log.txt (max 10 entries) and is never auto-uploaded; you decide whether to send it when clicking "Copy Redacted Diagnostic Report" or email feedback.',
        },
      ],
    },
    {
      id: 'privacy-permissions',
      shortLabel: 'Permissions',
      title: '3. System Permissions Breakdown',
      bullets: [
        {
          lead: 'Screen Capture Permission:',
          text: 'Windows desktop capture / macOS "Screen & System Audio Recording" / HarmonyOS screen capture permission, used only when you explicitly initiate screenshots, scrolling capture, offline OCR, QR scanning, region GIF, or HD screen recording.',
        },
        {
          lead: 'Microphone Permission (Optional):',
          text: 'Used only when you explicitly enable microphone recording or refresh the microphone device list during screen recording; turning the switch off stops capture immediately.',
        },
        {
          lead: 'Accessibility Permission (macOS Optional Only):',
          text: 'Used solely for automatic scroll-paging during scrolling capture; if not granted, the feature gracefully falls back to manual slow-scroll guided stitching without affecting any other features.',
        },
        {
          lead: 'Always-on-Top Window & On-Demand Network Permission:',
          text: 'Always-on-top is used solely for floating pins and the recording control bar; network access is initiated strictly on demand when you check for updates, activate/sync/purchase a license, or upload to your own configured image host.',
        },
      ],
    },
    {
      id: 'privacy-collected',
      shortLabel: 'Data List',
      title: '4. Personal Information Collection Disclosure List',
      paragraphs: [
        'To ensure full transparency and compliance with your right to know, every data category processed by the App, its storage location, and whether it is ever uploaded are itemized below:',
      ],
      table: {
        headers: [
          'Category',
          'Specific Data',
          'Usage Scenario',
          'Purpose',
          'Storage Location',
          'Retention Period',
          'Uploaded to Server?',
        ],
        rows: [
          [
            'Screen Content & Local Images',
            'Desktop regions, window captures, local images opened by you, and recorded video frames',
            'Screenshots, multi-display switching, image annotation, scrolling capture, stitching, PDF & guide export, recording, GIF, QR scan',
            'Cropping, annotating, beautifying, pinning, stitching, guide generation, PDF/GIF/MP4 encoding, and QR decoding',
            'Local memory & local app data directory (written to disk only when history is enabled or exported)',
            'Released upon task completion if history is off; history keeps up to 1,000 items and can be cleared anytime',
            'No (100% local offline by default; sent directly to your own endpoint only if you trigger BYO image host)',
          ],
          [
            'Voice & System Audio',
            'Selected microphone narration audio and system loopback audio',
            'Only when you explicitly enable audio toggles during screen recording',
            'Live audio meter display and muxing into local MP4 recordings',
            'Local app data directory or your chosen export folder',
            'Retained or deleted by you along with your local video files',
            'No (100% local offline processing)',
          ],
          [
            'Offline OCR Text & History Full-Text Index',
            'Text extracted by the OS native offline OCR engine, summaries, and full-text index for up to 1,000 history items',
            'Offline OCR, smart sensitive-info redaction, and background local history text indexing',
            'Display extracted text, accurately redact sensitive data, and enable instant search by text inside screenshots',
            'Local app data directory (local storage only)',
            'Kept alongside history items; removed immediately upon single delete, clear history, or uninstall',
            'No (pure local OS engine processing)',
          ],
          [
            'Clipboard Content (Local History & Quick Pin)',
            'Text, images, links, and quick-pin content copied while local clipboard history is enabled (automatically skips password managers & banking controls)',
            'Local clipboard search, snippet templates, paste stack, sensitive auto-burn, and quick clipboard pinning',
            'Quick offline lookup of past copies or rendering clipboard items as floating pins',
            'Local memory & local app data directory only (can be paused or turned off anytime in Settings)',
            'Rotated by your configured limit; sensitive items auto-expire; delete individually or clear all anytime',
            'No (100% local offline, never uploaded)',
          ],
          [
            'Optional BYO Image Host Config & Keys',
            'User-entered S3/OSS/COS/R2/WebDAV/custom HTTP endpoints, bucket names, access keys, or passwords',
            'Only when you manually configure and enable "BYO Cloud Image Host Auto-Upload"',
            'Upload selected screenshots directly from your device to your own host and copy Markdown / HTML links',
            'Non-sensitive settings in local settings.json; secrets strictly in OS keychain (never stored in plaintext)',
            'Managed by you; clear keys or disable image host in one click anytime in Settings',
            'Never uploaded to FWPT servers; connects directly to your own storage endpoint only on upload',
          ],
          [
            'Local Salted Hardware ID & 7-Day Trial Record',
            'Salted anonymous hardware ID and 7-day trial timestamps stored in OS keychain (Desktop); anonymous device ID (HarmonyOS)',
            'Activated only after privacy consent to run the 1-per-device 7-day free trial and manage device seats',
            'Enforce the 7-day free trial and personal multi-device seat management; never used for ads or cross-site tracking',
            'OS keychain (Windows Credential Manager / macOS Keychain) or HarmonyOS secure storage',
            'Persisted locally to maintain trial and license state',
            'No by default; hashed/redacted verification only when you initiate online activation, sync, or unbind',
          ],
          [
            'Pro License Credentials & Order Metadata',
            'Digitally signed offline license token, license key hash, order ID, and masked device name',
            'When you purchase, activate Pro, sync your account, or remotely unbind a device',
            'Verify Pro entitlement, maintain 30-day offline grace period, and manage up to 3 personal computers (never stores card numbers or payment passwords)',
            'Local OS keychain; online ledger stores only hashes and masked suffixes of license keys & device IDs',
            'Retained while entitlement is active; cleared/revoked upon unbind, refund, or expiration',
            'Transmitted over HTTPS to the official license gateway only when you trigger purchase, activation, sync, or unbind',
          ],
          [
            'Local App Preferences & Redacted Crash Summary',
            'UI theme, hotkeys, export format, tool style memory, and redacted local crash summaries',
            'Save personalized settings and troubleshoot local issues',
            'Maintain your preferences and assist troubleshooting if you choose to report an issue',
            'Local app data directory (settings.json and crash_log.txt, max 10 summaries)',
            'Removed upon uninstalling the App or clearing its app data directory',
            'No (never auto-reported; submitted only if you manually copy and email support)',
          ],
        ],
      },
    },
    {
      id: 'privacy-third-party',
      shortLabel: 'Third-Party List',
      title: '5. Third-Party Information Sharing & SDK Disclosure List',
      paragraphs: [
        'Except as explicitly listed below, the App integrates no third-party SDKs and never sells, shares, transfers, or publicly discloses your screenshots, pins, recordings, audio, or recognized text to any third party.',
      ],
      table: {
        headers: ['SDK / Service', 'Platform', 'Provider', 'Purpose', 'Data Involved', 'Notes'],
        rows: [
          [
            'No Third-Party Commercial / Analytics / Ad / Crash SDKs',
            'Windows / macOS Desktop',
            'N/A (Local Offline-First Architecture)',
            'Desktop builds include zero third-party analytics, ads, push, social, or auto crash-reporting SDKs',
            'None',
            'Pure local desktop architecture',
          ],
          [
            'User-Owned Cloud Image Host Endpoint (Optional, Off by Default)',
            'Windows / macOS Desktop (only if configured by user)',
            'Object storage / WebDAV / private image host chosen by the user',
            'Upload selected screenshots on user command to generate Markdown / HTML links',
            'Only the specific image triggered for upload and its storage auth header',
            'Direct device-to-endpoint upload with no FWPT relay; keys stay strictly in OS keychain',
          ],
          [
            'Huawei In-App Purchases (HarmonyOS IAPKit)',
            'HarmonyOS PC Edition Only',
            'Huawei Software Technologies Co., Ltd.',
            'Display pricing, process orders, restore purchases, and issue signed receipts on HarmonyOS',
            'Huawei ID login state (managed by OS), package name (cn.fwpt.pinshot), product ID, and order status',
            'Not included in Desktop editions; used only in HarmonyOS PC per AppGallery rules',
          ],
        ],
      },
    },
    {
      id: 'privacy-storage',
      shortLabel: 'Security',
      title: '6. Data Storage Location, Security Measures & Retention',
      bullets: [
        {
          lead: 'Storage Location:',
          text: 'Your screenshot history (up to 1,000 items), local text search index, preferences, redacted crash summaries, 7-day trial record, image host secrets, and Pro license credentials are all stored strictly locally on your own computer.',
        },
        {
          lead: 'Security Measures:',
          text: 'Desktop builds isolate image host keys, trial records, and asymmetric digitally signed license tokens inside the OS native keychain (Windows Credential Manager / macOS Keychain); plaintext keys are never written to config files or logs. The official license gateway stores only hashes and masked suffixes of keys/device IDs with encrypted daily rolling backups.',
        },
        {
          lead: 'Retention Period:',
          text: 'History and full-text indexes rotate locally up to 1,000 items (delete individually or clear all anytime); crash logs keep only the latest 10 summaries; temporary QR and video transcoding files are cleaned up immediately upon completion.',
        },
      ],
    },
    {
      id: 'privacy-minors',
      shortLabel: 'Minors',
      title: '7. Protection of Minors',
      paragraphs: [
        'This App is intended primarily for adult productivity, engineering, and design users. We do not knowingly collect personal information from minors under 14 years of age. If you are a minor, please read this Privacy Policy under the guidance of your parent or legal guardian and obtain their explicit consent before using the App or making any purchase.',
        'If a guardian discovers that a minor has used the App or placed an order without permission, please contact admin@fwpt.cn and we will assist promptly after verification.',
      ],
    },
    {
      id: 'privacy-rights',
      shortLabel: 'Rights & Contact',
      title: '8. Your Rights, Withdrawing Consent & Contact Us',
      bullets: [
        {
          lead: 'Access, Correction & Deletion:',
          text: 'You may view, delete individual entries, or clear all local history and text indexes in "History" anytime, and update preferences, purge saved image host keys, or unbind your current device license in "Settings".',
        },
        {
          lead: 'Withdraw Privacy Consent:',
          text: 'You may go to "Settings -> About PinShot & Compliance -> Withdraw Privacy Consent" anytime. Upon withdrawal, the App immediately disables global hotkeys and background tray services, exits safely, and requests your explicit consent again on next launch.',
        },
        {
          lead: 'Revoke System Permissions:',
          text: 'You may revoke Screen Capture, Microphone, or Accessibility permissions for the App anytime in Windows, macOS, or HarmonyOS system settings.',
        },
        {
          lead: 'Contact & Response Commitment:',
          text: 'Operator: fwpt.cn (PinShot Development Team) · ICP Registration: ICP Shaanxi-2026025219-1 · Official Support, Privacy & Refund Email: admin@fwpt.cn. Privacy compliance inquiries are answered within 15 business days; 7-day no-questions-asked refund requests for direct website or in-app orders are processed within 24 hours.',
        },
      ],
    },
  ],
};

export const TERMS_OF_SERVICE_DOC_EN: LegalDocument = {
  id: 'terms',
  tabLabel: 'Terms of Service',
  title: 'PinShot Terms of Service',
  version: 'v1.4',
  effectiveDate: 'December 10, 2026',
  summaryTitle: 'Core Service Commitments (v1.4)',
  summaryText:
    'Everyday screenshots, manual redaction, multi-image PDF export, and up to 5 simultaneous floating pins are free forever with no watermarks. New installs receive an automatic 7-day full-feature free trial with zero auto-charging. Pro is uniformly priced at ¥11/year (auto-upgrades to Lifetime after 3 cumulative years) or ¥30 one-time Lifetime buyout, backed by a 7-day no-questions-asked full refund (processed within 24 hours). All screenshots, pins, recordings, and offline OCR run 100% locally by default.',
  sections: [
    {
      id: 'terms-free-trial',
      shortLabel: 'Free & Trial',
      title: '1. Free Edition & 7-Day Full-Feature Free Trial',
      paragraphs: [
        'Welcome to PinShot, operated and supported by fwpt.cn (covering PinShot Desktop for Windows / macOS cn.fwpt.pinshot.desktop and PinShot for HarmonyOS PC cn.fwpt.pinshot). By downloading, installing, evaluating, or purchasing this software, you acknowledge that you have read and agree to these Terms.',
      ],
      bullets: [
        {
          lead: 'Forever-Free Features:',
          text: 'Region/window capture, multi-display switching, one-click fullscreen confirm, standard annotations (including manual mosaic & local blur), multi-image PDF export (1-50 pages), pixel color picker, offline QR decoding, and up to 5 simultaneous floating desktop pins are free forever with zero watermarks and zero ads.',
        },
        {
          lead: 'Automatic 7-Day Full-Feature Free Trial:',
          text: 'Upon first accepting the Privacy Policy, the desktop edition automatically activates a 7-day full-feature Pro trial (including unlimited pins, scrolling capture, offline OCR with 1,000-item history text search, BYO cloud image host auto-upload, one-click visual operation guides, and HD screen recording) with no account or card required. It smoothly reverts to the Free edition upon expiration and never auto-charges.',
        },
      ],
    },
    {
      id: 'terms-plans',
      shortLabel: 'Plans & Upgrades',
      title: '2. Pro License Plans, Device Quotas & Upgrade Policy',
      table: {
        headers: ['Plan', 'Official Price', 'Device Quota & Platforms', 'Updates & Upgrade Policy'],
        rows: [
          [
            'Lifetime Buyout (Recommended)',
            '¥30 one-time',
            'Up to 3 personal Windows / macOS computers',
            'Saves ¥3 compared to 3 annual renewals; free lifetime updates for all v1.x releases, plus a 50% upgrade discount for future v2.x major versions (original v1.x remains usable forever)',
          ],
          [
            'Yearly Subscription',
            '¥11 / year',
            'Up to 3 personal Windows / macOS computers',
            'All desktop updates during active term; auto-upgrades to Lifetime Pro upon reaching 3 cumulative years; reverts to Free upon expiry with zero silent auto-renewal',
          ],
        ],
      },
      bullets: [
        {
          lead: '3-Year Cumulative Auto-Upgrade to Lifetime:',
          text: 'Consecutive or cumulative annual purchases under the same official account—or stacking multiple 1-year / 2-year / 3-year license keys on the same device or account—automatically upgrade to Lifetime Pro at no extra cost once total valid time reaches 3 years. Fully refunded orders or years do not count toward the 3-year total (if a refund lowers remaining valid time below 3 years, the plan smoothly returns to an annual license for the remaining duration).',
        },
        {
          lead: 'Multi-Year License Key Activation Rule:',
          text: 'Official or enterprise 1-year, 2-year, or custom-term license keys (PS-XXXX-...) begin their validity countdown only upon first activation and device binding in the client; unused inventory keys never burn time early. Binding a 2nd or 3rd computer to the same license shares the original expiration date without resetting the clock.',
        },
        {
          lead: '30-Day Offline Grace Protection:',
          text: 'Once Pro is activated, your computer can continue working offline for up to 30 consecutive days; reconnecting automatically refreshes your lease silently for seamless air-gapped or travel use.',
        },
        {
          lead: 'Self-Service Device Transfer & Anti-Abuse Policy:',
          text: 'Each personal license is strictly for your own personal computers. To prevent unauthorized sharing or resale, each license allows up to 2 self-service remote unbinds per 30 days and up to 6 per year. If hardware repair or OS reinstalls exceed self-service limits, email admin@fwpt.cn for free manual assistance.',
        },
        {
          lead: 'HarmonyOS PC Billing Note:',
          text: 'PinShot for HarmonyOS PC downloaded via Huawei AppGallery is billed independently through Huawei In-App Purchases; Windows / macOS desktop editions are activated via the unified desktop plans above. Please choose according to your platform to avoid duplicate purchases.',
        },
      ],
    },
    {
      id: 'terms-refund',
      shortLabel: '7-Day Refund',
      title: '3. 7-Day No-Questions-Asked Refund Policy (Within 24 Hours)',
      bullets: [
        {
          lead: 'Full Refund Guarantee:',
          text: 'Pro licenses purchased directly on fwpt.cn or inside the PinShot client qualify for a no-questions-asked full refund within 7 calendar days of payment confirmation if the software does not meet your expectations.',
        },
        {
          lead: '24-Hour Fast Processing:',
          text: 'Email your order ID (ORD-...) or payment receipt screenshot to admin@fwpt.cn. We will verify and issue a full refund via your original payment method within 24 hours of receiving your email.',
        },
        {
          lead: 'Post-Refund Status:',
          text: 'Once refunded, the associated Pro license key and bound seats are revoked, while all Free edition features remain available. Purchases made through third-party app stores follow the respective store refund policies.',
        },
      ],
    },
    {
      id: 'terms-enterprise',
      shortLabel: 'Enterprise',
      title: '4. Enterprise & Team Volume Licensing and Invoicing',
      paragraphs: [
        'Enterprises, universities, studios, or engineering teams needing 10+ seats, procurement contracts, receipts/invoices, or dedicated device-bound offline licenses for isolated intranet environments may contact admin@fwpt.cn (subject: "PinShot Enterprise Volume Licensing") for tiered pricing and custom delivery.',
      ],
    },
    {
      id: 'terms-privacy-byo',
      shortLabel: 'Privacy & BYO Host',
      title: '5. Privacy Protection, Content Ownership & BYO Image Host Responsibility',
      paragraphs: [
        'PinShot follows a strict local-first, offline-first design: all screenshots, visual guides, recordings/GIFs, recognized text, and clipboard items you create belong solely to you and remain on your local device by default. fwpt.cn never collects, views, uploads, or uses your content for model training.',
        'If you enable and configure "BYO Cloud Image Host Auto-Upload (S3 / Alibaba Cloud OSS / Tencent Cloud COS / Cloudflare R2 / MinIO / WebDAV / Custom HTTP)", the software uploads images directly from your device to your chosen third-party or private storage solely at your instruction. You are responsible for bucket permissions, link access control, and content compliance; fwpt.cn cannot access your storage server and assumes no liability for its availability, fees, or data retention.',
      ],
      crossRef: {
        targetTab: 'privacy',
        label: 'Switch to PinShot Privacy Policy & Data Disclosures in-app →',
      },
    },
    {
      id: 'terms-ip',
      shortLabel: 'IP & Usage',
      title: '6. Intellectual Property & Acceptable Use',
      bullets: [
        {
          lead: 'Software Ownership:',
          text: 'All intellectual property rights in PinShot—including software code, interface design, icons, branding, and documentation—belong to fwpt.cn. These Terms grant you a non-exclusive license to install and use the software within your authorized scope.',
        },
        {
          lead: 'Prohibited Misuse:',
          text: 'You may not reverse-engineer, decompile, or bypass license verification mechanisms, nor publicly distribute, rent, resell personal license keys, or repackage the software as an official release.',
        },
        {
          lead: 'Lawful Use:',
          text: 'When capturing screens, pinning images, recording video, generating guides, or sharing external image links, you must comply with local laws and respect others’ privacy, portrait rights, copyrights, and trade secrets.',
        },
      ],
    },
    {
      id: 'terms-disclaimer',
      shortLabel: 'Disclaimer',
      title: '7. Disclaimer & Revisions',
      paragraphs: [
        'This software is provided "as is" and "as available". For data loss caused by force majeure, OS version changes, third-party security software false positives, or user actions, we will provide reasonable compatibility updates promptly, but our total liability shall not exceed the actual fees you paid for the software during the applicable period, and we are not liable for indirect or consequential damages.',
        'If these Terms undergo material revisions, we will publish the updated version number and effective date in software updates and on our official website.',
      ],
    },
    {
      id: 'terms-contact',
      shortLabel: 'Contact',
      title: '8. Contact Us',
      paragraphs: [
        'Operator: fwpt.cn (PinShot Development Team) · Website ICP Registration: ICP Shaanxi-2026025219-1',
        'Support, Privacy, 7-Day Refund & Enterprise Licensing Email: admin@fwpt.cn (selectable text, or use the one-click Copy Email button below).',
      ],
    },
  ],
};

export const LEGAL_DOCS: Record<LegalDocTab, LegalDocument> = {
  privacy: PRIVACY_POLICY_DOC,
  terms: TERMS_OF_SERVICE_DOC,
};

function resolveLegalDocLocale(locale?: string | null): 'zh-CN' | 'zh-TW' | 'en' {
  if (!locale) return 'en';
  const clean = locale.trim().replace(/_/g, '-').toLowerCase();
  if (!clean) return 'en';
  if (
    clean === 'zh-tw' ||
    clean === 'zh-hk' ||
    clean === 'zh-mo' ||
    clean.startsWith('zh-hant')
  ) {
    return 'zh-TW';
  }
  if (
    clean === 'zh' ||
    clean === 'zh-cn' ||
    clean === 'zh-sg' ||
    clean.startsWith('zh-hans') ||
    clean.startsWith('zh-')
  ) {
    return 'zh-CN';
  }
  return 'en';
}

export function getPinShotLegalDoc(kind: LegalDocTab, locale?: string | null): LegalDocument {
  const resolved = resolveLegalDocLocale(locale);
  if (resolved === 'zh-CN') {
    return kind === 'privacy' ? PRIVACY_POLICY_DOC : TERMS_OF_SERVICE_DOC;
  }
  if (resolved === 'zh-TW') {
    return kind === 'privacy' ? PRIVACY_POLICY_DOC_ZH_TW : TERMS_OF_SERVICE_DOC_ZH_TW;
  }
  return kind === 'privacy' ? PRIVACY_POLICY_DOC_EN : TERMS_OF_SERVICE_DOC_EN;
}
