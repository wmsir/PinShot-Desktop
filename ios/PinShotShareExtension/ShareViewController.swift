import Foundation
import UIKit
import UniformTypeIdentifiers

private struct SharedQueueRecord: Codable {
    let fileName: String
    let relativePath: String
    let route: String
    let createdAtMs: Int64
}

final class ShareViewController: UIViewController {
    private static let appGroupId = "group.cn.fwpt.pinshot"
    private static let queueFileName = "SharedImportQueue.json"

    private let titleLabel = UILabel()
    private let statusLabel = UILabel()
    private let actionsStack = UIStackView()

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(red: 11.0 / 255.0, green: 14.0 / 255.0, blue: 20.0 / 255.0, alpha: 1.0)
        setupLayout()
    }

    private func setupLayout() {
        titleLabel.text = "瞬贴 PinShot · 系统快捷导入"
        titleLabel.font = .boldSystemFont(ofSize: 17)
        titleLabel.textColor = .white
        titleLabel.translatesAutoresizingMaskIntoConstraints = false

        statusLabel.text = "请选择分享内容进入瞬贴后的快捷流向："
        statusLabel.font = .systemFont(ofSize: 13)
        statusLabel.textColor = UIColor(red: 148.0 / 255.0, green: 163.0 / 255.0, blue: 184.0 / 255.0, alpha: 1.0)
        statusLabel.numberOfLines = 2
        statusLabel.translatesAutoresizingMaskIntoConstraints = false

        actionsStack.axis = .vertical
        actionsStack.spacing = 10
        actionsStack.translatesAutoresizingMaskIntoConstraints = false

        let routes: [(String, String)] = [
            ("ocr", "识字提取（离线 OCR / 表格提取）"),
            ("convert", "转 Word · Excel · PDF"),
            ("viewer", "极速看图 / 7Z·RAR·ZIP 解压"),
            ("vault", "存入个人云空间（秒传 / 分片）"),
            ("pin", "悬浮贴图（跨应用参考卡片）")
        ]
        for (routeId, label) in routes {
            let btn = UIButton(type: .system)
            btn.setTitle(label, for: .normal)
            btn.setTitleColor(.white, for: .normal)
            btn.titleLabel?.font = .systemFont(ofSize: 14, weight: .semibold)
            btn.backgroundColor = UIColor(red: 27.0 / 255.0, green: 36.0 / 255.0, blue: 54.0 / 255.0, alpha: 1.0)
            btn.layer.cornerRadius = 10
            btn.contentEdgeInsets = UIEdgeInsets(top: 12, left: 14, bottom: 12, right: 14)
            btn.addAction(UIAction { [weak self] _ in
                self?.importAndHandoff(route: routeId)
            }, for: .touchUpInside)
            actionsStack.addArrangedSubview(btn)
        }

        let cancelBtn = UIButton(type: .system)
        cancelBtn.setTitle("取消", for: .normal)
        cancelBtn.setTitleColor(UIColor(red: 148.0 / 255.0, green: 163.0 / 255.0, blue: 184.0 / 255.0, alpha: 1.0), for: .normal)
        cancelBtn.addAction(UIAction { [weak self] _ in
            self?.extensionContext?.completeRequest(returningItems: nil, completionHandler: nil)
        }, for: .touchUpInside)
        actionsStack.addArrangedSubview(cancelBtn)

        view.addSubview(titleLabel)
        view.addSubview(statusLabel)
        view.addSubview(actionsStack)

        NSLayoutConstraint.activate([
            titleLabel.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 20),
            titleLabel.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 18),
            titleLabel.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -18),
            statusLabel.topAnchor.constraint(equalTo: titleLabel.bottomAnchor, constant: 6),
            statusLabel.leadingAnchor.constraint(equalTo: titleLabel.leadingAnchor),
            statusLabel.trailingAnchor.constraint(equalTo: titleLabel.trailingAnchor),
            actionsStack.topAnchor.constraint(equalTo: statusLabel.bottomAnchor, constant: 16),
            actionsStack.leadingAnchor.constraint(equalTo: titleLabel.leadingAnchor),
            actionsStack.trailingAnchor.constraint(equalTo: titleLabel.trailingAnchor)
        ])
    }

    private func importAndHandoff(route: String) {
        statusLabel.text = "正在安全暂存文件并唤起瞬贴..."
        guard let items = extensionContext?.inputItems as? [NSExtensionItem] else {
            finishAndOpenHost(route: route)
            return
        }
        let providers = items.compactMap(\.attachments).flatMap { $0 }
        guard !providers.isEmpty else {
            finishAndOpenHost(route: route)
            return
        }

        let supportedTypes: [UTType] = [.image, .pdf, .zip, .data, .item]
        let group = DispatchGroup()
        let lock = NSLock()
        var savedRecords: [SharedQueueRecord] = []

        let baseDir = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.appGroupId)
            ?? FileManager.default.temporaryDirectory
        let inboxDir = baseDir.appendingPathComponent("SharedInbox", isDirectory: true)
        try? FileManager.default.createDirectory(at: inboxDir, withIntermediateDirectories: true)

        for provider in providers {
            guard let matchedType = supportedTypes.first(where: { provider.hasItemConformingToTypeIdentifier($0.identifier) }) else {
                continue
            }
            group.enter()
            provider.loadFileRepresentation(forTypeIdentifier: matchedType.identifier) { url, _ in
                defer { group.leave() }
                guard let src = url else { return }
                let ext = src.pathExtension.isEmpty ? (matchedType.preferredFilenameExtension ?? "dat") : src.pathExtension
                let fname = "share_\(Int(Date().timeIntervalSince1970))_\(UUID().uuidString.prefix(6)).\(ext)"
                let dst = inboxDir.appendingPathComponent(fname)
                try? FileManager.default.removeItem(at: dst)
                if (try? FileManager.default.copyItem(at: src, to: dst)) != nil {
                    let rec = SharedQueueRecord(
                        fileName: src.lastPathComponent.isEmpty ? fname : src.lastPathComponent,
                        relativePath: "SharedInbox/\(fname)",
                        route: route,
                        createdAtMs: Int64(Date().timeIntervalSince1970 * 1000)
                    )
                    lock.lock()
                    savedRecords.append(rec)
                    lock.unlock()
                }
            }
        }

        group.notify(queue: .main) { [weak self] in
            if !savedRecords.isEmpty {
                let queueUrl = baseDir.appendingPathComponent(Self.queueFileName)
                var existing: [SharedQueueRecord] = []
                if let prev = try? Data(contentsOf: queueUrl),
                   let decoded = try? JSONDecoder().decode([SharedQueueRecord].self, from: prev) {
                    existing = decoded
                }
                existing.append(contentsOf: savedRecords)
                if let encoded = try? JSONEncoder().encode(existing) {
                    try? encoded.write(to: queueUrl, options: .atomic)
                }
            }
            self?.finishAndOpenHost(route: route)
        }
    }

    private func finishAndOpenHost(route: String) {
        if let url = URL(string: "pinshot://import?route=\(route)") {
            openHostURL(url)
        }
        extensionContext?.completeRequest(returningItems: nil, completionHandler: nil)
    }

    private func openHostURL(_ url: URL) {
        extensionContext?.open(url, completionHandler: nil)
        let selector = NSSelectorFromString("openURL:")
        var responder: UIResponder? = self
        while let current = responder {
            if current.responds(to: selector) {
                _ = current.perform(selector, with: url)
                return
            }
            responder = current.next
        }
    }
}
