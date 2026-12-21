import Foundation
import XCTest
@testable import PinShotCore

final class PinShotStudioCoreTests: XCTestCase {
    func testPiiRedactionAndQrParser() {
        XCTAssertTrue(PiiRedactionEngine.isValidCnIdCard("11010519491231002X"))
        XCTAssertFalse(PiiRedactionEngine.isValidCnIdCard("110105194912310021"))
        XCTAssertTrue(PiiRedactionEngine.isValidLuhnCard("4532015112830366"))

        let blocks = [
            OcrTextBlock(id: "1", text: "电话 13812345678 邮箱 admin@fwpt.cn 金额 ¥8,800.00", bounds: RectAreaInt(x: 10, y: 10, width: 420, height: 28)),
            OcrTextBlock(id: "2", text: "身份证 11010519491231002X 密钥 sk-proj-abcdefghijklmnopqrstuvwxyz1234", bounds: RectAreaInt(x: 10, y: 50, width: 460, height: 28))
        ]
        let hits = PiiRedactionEngine.detectPiiInOcrBlocks(blocks, imageWidth: 800, imageHeight: 600)
        let cats = Set(hits.map(\.category))
        XCTAssertTrue(cats.contains(.phone))
        XCTAssertTrue(cats.contains(.email))
        XCTAssertTrue(cats.contains(.idCard))
        XCTAssertTrue(cats.contains(.amount))
        XCTAssertTrue(cats.contains(.apiToken))

        let wifi = QrPayloadParser.parseQrPayload("WIFI:T:WPA;S:Studio\\;5G;P:pass\\:8888;;")
        XCTAssertEqual(wifi.kind, .wifi)
        XCTAssertEqual(wifi.wifiSsid, "Studio;5G")
        XCTAssertEqual(wifi.wifiPassword, "pass:8888")
        XCTAssertFalse(QrPayloadParser.isSafeHttpUrl("javascript:alert(1)"))
        XCTAssertTrue(QrPayloadParser.isSafeHttpUrl("https://fwpt.cn/pinshot.html"))
    }

    func testColorOcrClipboardAndPinyin() {
        let info = ColorToolkit.analyze(37, 99, 235)
        XCTAssertEqual(info.hex, "#2563EB")
        XCTAssertTrue(info.wcag.onWhite >= 4.5)
        XCTAssertEqual(info.scale.count, 9)

        let unwrapped = OcrPostFormatter.smartRemoveNewlines("瞬贴支持离线\n识字排版。")
        XCTAssertEqual(unwrapped, "瞬贴支持离线识字排版。")

        let tbl = OcrPostFormatter.formatOcrAsTable([
            OcrTextBlock(id: "1", text: "名称", bounds: RectAreaInt(x: 0, y: 0, width: 50, height: 20)),
            OcrTextBlock(id: "2", text: "¥1,200.50", bounds: RectAreaInt(x: 100, y: 0, width: 80, height: 20))
        ])
        XCTAssertEqual(tbl.rows[0][1], "1200.50")

        let sens = ClipboardStudioEngine.createTextEntry("sk-test-1234567890abcdefghij", autoBurnSec: 60, nowMs: 1000)
        XCTAssertTrue(sens.isSensitive)
        XCTAssertEqual(ClipboardStudioEngine.purgeExpiredSensitive([sens], nowMs: 65_000).count, 0)
        XCTAssertEqual(try? ClipboardStudioEngine.transformText("hello", mode: .uppercase).get(), "HELLO")

        let py = PinyinSearchEngine.extractPinyinInitials("报销发票")
        XCTAssertEqual(py, "bxfp")
    }

    func testPdfSopGifScrollAndCloudSigV4() throws {
        let jpg = Data([0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0xD9])
        let pdf = try Pdf14Exporter.buildPdfFromJpegs([PdfPageInput(widthPx: 800, heightPx: 600, jpegData: jpg)], mode: .a4Portrait).get()
        let pdfStr = String(decoding: pdf, as: UTF8.self)
        XCTAssertTrue(pdfStr.hasPrefix("%PDF-1.4"))
        XCTAssertTrue(pdfStr.contains("%%EOF"))

        let html = SopGuideExporter.renderGuideHtml(
            docTitle: "<script>手册", subtitle: "测试", dateStr: "2026-12-21",
            steps: [SopGuideExporter.GuideStepInput(stepNumber: 1, title: "步骤1", note: "说明", imageSrc: "javascript:evil()")]
        )
        XCTAssertTrue(html.contains("&lt;script&gt;手册"))
        XCTAssertFalse(html.contains("javascript:evil()"))

        let f1 = Data((0..<(16 * 16 * 4)).map { UInt8(($0 * 7) % 255) })
        let gif = try Gif89aEncoder.encodeGif89a(framesRgba: [f1, f1], width: 16, height: 16, fps: 8).get()
        XCTAssertEqual(String(decoding: gif.prefix(6), as: UTF8.self), "GIF89a")
        XCTAssertEqual(gif.last, 0x3B)

        let signed = try CloudUploadCore.signS3Request(
            endpoint: "https://minio.example.com", bucket: "pinshot", objectKey: "a/demo.png",
            region: "us-east-1", accessKey: "AKIAEXAMPLE", secretKey: "secret",
            payloadSha256Hex: CloudUploadCore.sha256Hex(Data("ok".utf8)),
            amzDate: "20261221T020000Z"
        ).get()
        XCTAssertTrue(signed.authorization.hasPrefix("AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20261221/us-east-1/s3/aws4_request"))

        XCTAssertFalse(ProFeatureKey.basicCaptureAnnotate.requiresPro)
        XCTAssertFalse(ProFeatureKey.universalMediaPlayback.requiresPro)
        XCTAssertTrue(ProFeatureKey.offlineOcr.requiresPro)
        XCTAssertFalse(AnnotationToolId.mosaic.isPro)
        XCTAssertFalse(AnnotationToolId.blur.isPro)
    }
}
