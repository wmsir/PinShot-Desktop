import Foundation
import PinShotCore
import SwiftUI
import UIKit

// ============================================================================
// App Group Shared Import Queue Reader (group.cn.fwpt.pinshot)
// ============================================================================

struct IosSharedImportItem: Identifiable, Codable, Equatable {
    var id: String { "\(relativePath)_\(createdAtMs)" }
    let fileName: String
    let relativePath: String
    let route: String
    let createdAtMs: Int64
}

enum IosSharedImportBridge {
    static let appGroupId = "group.cn.fwpt.pinshot"
    static let queueFileName = "SharedImportQueue.json"

    static func consumePendingImports(into destDir: URL) -> (items: [URL], preferredRoute: String) {
        let baseDir = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroupId)
            ?? FileManager.default.temporaryDirectory
        let queueUrl = baseDir.appendingPathComponent(queueFileName)
        guard let data = try? Data(contentsOf: queueUrl),
              let records = try? JSONDecoder().decode([IosSharedImportItem].self, from: data),
              !records.isEmpty else {
            return ([], "")
        }
        var urls: [URL] = []
        let route = records.last?.route ?? ""
        for rec in records {
            let src = baseDir.appendingPathComponent(rec.relativePath)
            guard FileManager.default.fileExists(atPath: src.path) else { continue }
            let dst = destDir.appendingPathComponent("share_\(UUID().uuidString.prefix(6))_\(rec.fileName)")
            try? FileManager.default.removeItem(at: dst)
            if (try? FileManager.default.copyItem(at: src, to: dst)) != nil {
                urls.append(dst)
                try? FileManager.default.removeItem(at: src)
            }
        }
        try? FileManager.default.removeItem(at: queueUrl)
        return (urls, route)
    }
}

enum IosQuickRouteIntent: String, CaseIterable, Identifiable {
    case ocr = "识字提取"
    case convert = "转 Word·Excel·PDF"
    case viewer = "看图 / 压缩包解压"
    case vault = "存入个人云空间"
    case pin = "悬浮贴图"
    var id: String { rawValue }

    var subtitle: String {
        switch self {
        case .ocr: return "端侧离线文字识别、三线表与公式拓扑提取"
        case .convert: return "高保真排版还原与页眉页脚保留"
        case .viewer: return "极速看图、7Z / RAR / 加密 ZIP 免解压浏览"
        case .vault: return "4 MB 分片断点续传 + SHA-256 秒传"
        case .pin: return "画中画 / 边缘磁吸悬浮参考贴图"
        }
    }
}

// ============================================================================
// Incoming Shared File Quick-Route Sheet
// ============================================================================

struct IncomingSharedQuickRouteSheet: View {
    let urls: [URL]
    let onSelect: (IosQuickRouteIntent) -> Void
    let onDismiss: () -> Void

    var body: some View {
        NavigationStack {
            List {
                headerSection
                routeButtonsSection
            }
            .navigationTitle("快捷导入分流")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("稍后") { onDismiss() }
                }
            }
        }
    }

    @ViewBuilder
    private var headerSection: some View {
        Section {
            Text("收到 \(urls.count) 份系统分享或导入文件，请选择下一步处理流向：")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var routeButtonsSection: some View {
        Section("选择快捷操作") {
            ForEach(IosQuickRouteIntent.allCases) { intent in
                Button {
                    onSelect(intent)
                } label: {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(intent.rawValue).font(.subheadline.weight(.semibold))
                        Text(intent.subtitle).font(.caption2).foregroundStyle(.secondary)
                    }
                    .padding(.vertical, 2)
                }
            }
        }
    }
}

// ============================================================================
// Photo Ultimate v1.17 Toolkit Sheet (.7z / .rar / Encrypted ZIP / APNG / PSD / CR3 / DWG)
// ============================================================================

struct PhotoUltimateV17SheetView: View {
    let onAction: (String) -> Void
    let onDismiss: () -> Void

    @State private var archivePassword: String = ""
    @State private var selectedBlend: PsdBlendModeV17 = .multiply
    @State private var statusLine: String = "支持 7Z / RAR / 加密 ZIP、24位透明 APNG、PSD 27种混合模式与 CMYK、CR3 原片及 DWG AC1018+"

    var body: some View {
        NavigationStack {
            Form {
                archiveUnlockSection
                proImageFormatsSection
                blendPreviewSection
            }
            .navigationTitle("专业影像与归档工具箱")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { onDismiss() }
                }
            }
        }
    }

    @ViewBuilder
    private var archiveUnlockSection: some View {
        Section("7Z / RAR / 加密 ZIP 解锁看图") {
            SecureField("压缩包解锁密码（无密码可留空）", text: $archivePassword)
            Button("打开或解锁加密压缩包") {
                onAction("archive_unlock:\(archivePassword)")
            }
        }
    }

    @ViewBuilder
    private var proImageFormatsSection: some View {
        Section("专业格式与动图引擎") {
            Button("合成 24 位 RGBA 透明通道 APNG 动图") { onAction("export_apng") }
            Button("解析 PSD（27 种混合模式 / CMYK / 嵌套图层组 / 文字层）") { onAction("inspect_psd") }
            Button("解析 Canon CR3 原片预览与 EXIF 元数据") { onAction("inspect_cr3") }
            Button("解析 DWG AC1018+（块参照 / 尺寸标注 / 剖面填充）") { onAction("inspect_dwg") }
            Text(statusLine).font(.caption2).foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var blendPreviewSection: some View {
        Section("PSD 混合模式选择") {
            Picker("混合模式", selection: $selectedBlend) {
                ForEach(PsdBlendModeV17.allCases, id: \.self) { m in
                    Text(m.label).tag(m)
                }
            }
        }
    }
}

// ============================================================================
// Media Karaoke, Vocal Isolation, ±0.1s Offset, Tags, PGS & HDR10->SDR Sheet
// ============================================================================

struct MediaKaraokeAndHdrV17Sheet: View {
    @Binding var vocalMode: VocalIsolationModeV17
    @Binding var lyricsOffsetMs: Int64
    @Binding var hdrMode: HdrTransferModeV17
    @Binding var toneCurve: ToneMapCurvePresetV17
    let onSaveMetadata: (String, String) -> Void
    let onDismiss: () -> Void

    @State private var tagTitle: String = ""
    @State private var tagLyrics: String = ""

    var body: some View {
        NavigationStack {
            Form {
                vocalAndLyricsSection
                hdrSection
                audioTagsSection
            }
            .navigationTitle("卡拉OK人声 · 音频标签 · HDR影院")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { onDismiss() }
                }
            }
        }
    }

    @ViewBuilder
    private var vocalAndLyricsSection: some View {
        Section("实时人声分离与逐字歌词偏移") {
            Picker("声场模式", selection: $vocalMode) {
                ForEach(VocalIsolationModeV17.allCases, id: \.self) { m in
                    Text(m.rawValue).tag(m)
                }
            }
            HStack {
                Text("歌词偏移：\(CloudVaultAndKaraokeV17Core.formatOffsetBadge(lyricsOffsetMs))")
                    .font(.subheadline)
                Spacer()
                Button("-0.1s") {
                    lyricsOffsetMs = CloudVaultAndKaraokeV17Core.adjustLyricsOffsetMs(lyricsOffsetMs, deltaStepsOf100Ms: -1)
                }
                .buttonStyle(.bordered)
                Button("归零") { lyricsOffsetMs = 0 }
                    .buttonStyle(.bordered)
                Button("+0.1s") {
                    lyricsOffsetMs = CloudVaultAndKaraokeV17Core.adjustLyricsOffsetMs(lyricsOffsetMs, deltaStepsOf100Ms: 1)
                }
                .buttonStyle(.bordered)
            }
        }
    }

    @ViewBuilder
    private var hdrSection: some View {
        Section("HDR10 / HLG → SDR 影院色调映射 & 蓝光 PGS 字幕") {
            Picker("HDR 传输标准", selection: $hdrMode) {
                ForEach(HdrTransferModeV17.allCases, id: \.self) { m in
                    Text(m.rawValue).tag(m)
                }
            }
            Picker("色调映射曲线", selection: $toneCurve) {
                ForEach(ToneMapCurvePresetV17.allCases, id: \.self) { c in
                    Text(c.rawValue).tag(c)
                }
            }
            Text("同步支持蓝光原盘 PGS (.sup) 图形字幕实时解析叠加")
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var audioTagsSection: some View {
        Section("MP3 / FLAC / M4A 内嵌标签与歌词写入") {
            TextField("曲目标题（留空保持不变）", text: $tagTitle)
            TextField("内嵌同步 LRC 歌词", text: $tagLyrics, axis: .vertical)
                .lineLimit(3...6)
            Button("保存内嵌标签与歌词") {
                onSaveMetadata(tagTitle, tagLyrics)
                onDismiss()
            }
            .bold()
        }
    }
}
