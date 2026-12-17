import Foundation
import PinShotCore
import StoreKit

/// Apple App Store Guideline 3.1.1 compliant StoreKit 2 In-App Purchase manager.
@MainActor
final class StoreKitManager: ObservableObject {
    static let productIDYearly = "cn.fwpt.pinshot.pro.yearly"
    static let productIDLifetime = "cn.fwpt.pinshot.pro.lifetime"
    static let allProductIDs: [String] = [productIDLifetime, productIDYearly]

    @Published private(set) var products: [Product] = []
    @Published private(set) var isProUnlocked: Bool = false
    @Published private(set) var activeTierLabel: String = "免费版"
    @Published var statusMessage: String = ""
    @Published var isBusy: Bool = false

    private var updatesTask: Task<Void, Never>?

    init() {
        updatesTask = Task { [weak self] in
            for await result in Transaction.updates {
                guard let self else { return }
                if case .verified(let tx) = result {
                    await tx.finish()
                    await self.refreshEntitlements()
                }
            }
        }
        Task {
            await loadProducts()
            await refreshEntitlements()
        }
    }

    deinit {
        updatesTask?.cancel()
    }

    func isFeatureUnlocked(_ feature: ProFeatureKey) -> Bool {
        !feature.requiresPro || isProUnlocked
    }

    func loadProducts() async {
        do {
            let loaded = try await Product.products(for: Self.allProductIDs)
            products = loaded.sorted { a, _ in a.id == Self.productIDLifetime }
        } catch {
            statusMessage = "加载 App Store 商品信息失败，请检查网络连接"
        }
    }

    func purchase(_ product: Product) async {
        isBusy = true
        defer { isBusy = false }
        do {
            let result = try await product.purchase()
            switch result {
            case .success(let verification):
                switch verification {
                case .verified(let transaction):
                    await transaction.finish()
                    await refreshEntitlements()
                    statusMessage = "PinShot Pro 专业版已成功解锁！"
                case .unverified:
                    statusMessage = "购买凭据校验未通过，请联系支持 admin@fwpt.cn"
                }
            case .userCancelled:
                statusMessage = "已取消购买"
            case .pending:
                statusMessage = "购买等待家长审批或 App Store 确认中"
            @unknown default:
                break
            }
        } catch {
            statusMessage = "购买失败：\(error.localizedDescription)"
        }
    }

    func restorePurchases() async {
        isBusy = true
        defer { isBusy = false }
        do {
            try await AppStore.sync()
            await refreshEntitlements()
            statusMessage = isProUnlocked ? "已成功恢复您的 PinShot Pro 专业版权益" : "当前 Apple ID 暂无有效的 Pro 购买记录"
        } catch {
            statusMessage = "恢复购买失败：\(error.localizedDescription)"
        }
    }

    func refreshEntitlements() async {
        var unlocked = false
        var label = "免费版"
        for await result in Transaction.currentEntitlements {
            if case .verified(let tx) = result, tx.revocationDate == nil {
                if tx.productID == Self.productIDLifetime {
                    unlocked = true
                    label = "Pro 永久买断版"
                    break
                } else if tx.productID == Self.productIDYearly {
                    unlocked = true
                    label = "Pro 按年订阅版"
                }
            }
        }
        isProUnlocked = unlocked
        activeTierLabel = label
    }
}
