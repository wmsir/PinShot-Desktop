package cn.fwpt.pinshot.mobile.billing

import android.app.Activity
import android.content.Context
import android.content.SharedPreferences
import cn.fwpt.pinshot.mobile.core.EntitlementSnapshot
import cn.fwpt.pinshot.mobile.core.WhisperAndEntitlementCore
import com.android.billingclient.api.AcknowledgePurchaseParams
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.ProductDetails
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.PurchasesUpdatedListener
import com.android.billingclient.api.QueryProductDetailsParams
import com.android.billingclient.api.QueryPurchasesParams

data class StoreProductOffer(
    val productId: String,
    val title: String,
    val formattedPrice: String,
    val isSubscription: Boolean,
    val details: ProductDetails? = null
)

/**
 * Official Google Play Billing Library 7.1.1 integration for PinShot Mobile (`play` flavor).
 * Supports both auto-renewable yearly subscription (`cn.fwpt.pinshot.pro.yearly`) and
 * one-time permanent unlock (`cn.fwpt.pinshot.pro.lifetime`), plus Restore Purchases & acknowledgment.
 */
class PlayBillingManager(
    context: Context,
    private val prefs: SharedPreferences,
    private val onEntitlementUpdated: (EntitlementSnapshot, String) -> Unit
) : PurchasesUpdatedListener {

    companion object {
        const val PRODUCT_PRO_YEARLY = "cn.fwpt.pinshot.pro.yearly"
        const val PRODUCT_PRO_LIFETIME = "cn.fwpt.pinshot.pro.lifetime"
    }

    private val billingClient: BillingClient = BillingClient.newBuilder(context.applicationContext)
        .setListener(this)
        .enablePendingPurchases(
            PendingPurchasesParams.newBuilder()
                .enableOneTimeProducts()
                .build()
        )
        .build()

    @Volatile
    private var connected: Boolean = false

    private val cachedProducts = mutableMapOf<String, ProductDetails>()

    fun connect(onReady: (List<StoreProductOffer>) -> Unit = {}) {
        if (connected) {
            queryCatalogAndRestore(onReady)
            return
        }
        billingClient.startConnection(object : BillingClientStateListener {
            override fun onBillingSetupFinished(result: BillingResult) {
                if (result.responseCode == BillingClient.BillingResponseCode.OK) {
                    connected = true
                    queryCatalogAndRestore(onReady)
                } else {
                    onReady(defaultPlaceholderOffers())
                }
            }

            override fun onBillingServiceDisconnected() {
                connected = false
            }
        })
    }

    private fun defaultPlaceholderOffers(): List<StoreProductOffer> = listOf(
        StoreProductOffer(
            productId = PRODUCT_PRO_LIFETIME,
            title = "PinShot Pro 永久买断",
            formattedPrice = "¥30 / $4.99",
            isSubscription = false
        ),
        StoreProductOffer(
            productId = PRODUCT_PRO_YEARLY,
            title = "PinShot Pro 按年订阅（含 7 天免费试用）",
            formattedPrice = "¥11/年 / $1.99/yr",
            isSubscription = true
        )
    )

    private fun queryCatalogAndRestore(onReady: (List<StoreProductOffer>) -> Unit) {
        val offers = mutableListOf<StoreProductOffer>()

        val subParams = QueryProductDetailsParams.newBuilder()
            .setProductList(
                listOf(
                    QueryProductDetailsParams.Product.newBuilder()
                        .setProductId(PRODUCT_PRO_YEARLY)
                        .setProductType(BillingClient.ProductType.SUBS)
                        .build()
                )
            )
            .build()

        val inappParams = QueryProductDetailsParams.newBuilder()
            .setProductList(
                listOf(
                    QueryProductDetailsParams.Product.newBuilder()
                        .setProductId(PRODUCT_PRO_LIFETIME)
                        .setProductType(BillingClient.ProductType.INAPP)
                        .build()
                )
            )
            .build()

        billingClient.queryProductDetailsAsync(inappParams) { _, inappList ->
            inappList.forEach { d ->
                cachedProducts[d.productId] = d
                offers.add(
                    StoreProductOffer(
                        productId = d.productId,
                        title = d.name.ifBlank { "PinShot Pro 永久买断" },
                        formattedPrice = d.oneTimePurchaseOfferDetails?.formattedPrice ?: "¥30 / $4.99",
                        isSubscription = false,
                        details = d
                    )
                )
            }
            billingClient.queryProductDetailsAsync(subParams) { _, subsList ->
                subsList.forEach { d ->
                    cachedProducts[d.productId] = d
                    val price = d.subscriptionOfferDetails?.firstOrNull()
                        ?.pricingPhases?.pricingPhaseList?.lastOrNull()?.formattedPrice
                        ?: "¥11/年 / $1.99/yr"
                    offers.add(
                        StoreProductOffer(
                            productId = d.productId,
                            title = d.name.ifBlank { "PinShot Pro 按年订阅" },
                            formattedPrice = price,
                            isSubscription = true,
                            details = d
                        )
                    )
                }
                restorePurchases(silent = true)
                onReady(if (offers.isNotEmpty()) offers else defaultPlaceholderOffers())
            }
        }
    }

    fun launchPurchase(activity: Activity, productId: String, onError: (String) -> Unit) {
        val details = cachedProducts[productId]
        if (!connected || details == null) {
            onError("暂未连接到 Google Play 计费服务，请确认设备已登录 Google 账号后重试")
            return
        }
        val productParamsBuilder = BillingFlowParams.ProductDetailsParams.newBuilder()
            .setProductDetails(details)
        if (details.productType == BillingClient.ProductType.SUBS) {
            val offerToken = details.subscriptionOfferDetails?.firstOrNull()?.offerToken
            if (offerToken.isNullOrBlank()) {
                onError("未找到可用的 Google Play 订阅方案")
                return
            }
            productParamsBuilder.setOfferToken(offerToken)
        }
        val flowParams = BillingFlowParams.newBuilder()
            .setProductDetailsParamsList(listOf(productParamsBuilder.build()))
            .build()
        val res = billingClient.launchBillingFlow(activity, flowParams)
        if (res.responseCode != BillingClient.BillingResponseCode.OK) {
            onError("无法拉起 Google Play 支付弹窗：${res.debugMessage}")
        }
    }

    fun restorePurchases(silent: Boolean = false) {
        if (!connected) {
            if (!silent) {
                onEntitlementUpdated(
                    WhisperAndEntitlementCore.loadEntitlement(prefs),
                    "请先联网并登录 Google Play 后再恢复购买"
                )
            }
            return
        }
        var foundActive = false
        val subQuery = QueryPurchasesParams.newBuilder()
            .setProductType(BillingClient.ProductType.SUBS)
            .build()
        val inappQuery = QueryPurchasesParams.newBuilder()
            .setProductType(BillingClient.ProductType.INAPP)
            .build()

        billingClient.queryPurchasesAsync(subQuery) { _, subPurchases ->
            subPurchases.filter { it.purchaseState == Purchase.PurchaseState.PURCHASED }.forEach {
                foundActive = true
                acknowledgeAndUnlock(it)
            }
            billingClient.queryPurchasesAsync(inappQuery) { _, inappPurchases ->
                inappPurchases.filter { it.purchaseState == Purchase.PurchaseState.PURCHASED }.forEach {
                    foundActive = true
                    acknowledgeAndUnlock(it)
                }
                if (!silent) {
                    val snap = WhisperAndEntitlementCore.loadEntitlement(prefs)
                    val msg = if (foundActive) "已从 Google Play 恢复您的 Pro 专业版权益" else "当前 Google 账号暂无有效的 Pro 购买记录"
                    onEntitlementUpdated(snap, msg)
                }
            }
        }
    }

    override fun onPurchasesUpdated(result: BillingResult, purchases: MutableList<Purchase>?) {
        when (result.responseCode) {
            BillingClient.BillingResponseCode.OK -> {
                purchases?.filter { it.purchaseState == Purchase.PurchaseState.PURCHASED }
                    ?.forEach { acknowledgeAndUnlock(it) }
            }
            BillingClient.BillingResponseCode.USER_CANCELED -> {
                onEntitlementUpdated(WhisperAndEntitlementCore.loadEntitlement(prefs), "已取消购买")
            }
            else -> {
                onEntitlementUpdated(
                    WhisperAndEntitlementCore.loadEntitlement(prefs),
                    "Google Play 交易未完成：${result.debugMessage}"
                )
            }
        }
    }

    private fun acknowledgeAndUnlock(purchase: Purchase) {
        if (!purchase.isAcknowledged) {
            val ack = AcknowledgePurchaseParams.newBuilder()
                .setPurchaseToken(purchase.purchaseToken)
                .build()
            billingClient.acknowledgePurchase(ack) { /* handled */ }
        }
        prefs.edit()
            .putBoolean("pro_unlocked", true)
            .putString("pro_license_code", "GOOGLE_PLAY")
            .apply()
        onEntitlementUpdated(
            WhisperAndEntitlementCore.loadEntitlement(prefs),
            "PinShot Pro 专业版已通过 Google Play 解锁！"
        )
    }

    fun endConnection() {
        runCatching { billingClient.endConnection() }
        connected = false
    }
}
