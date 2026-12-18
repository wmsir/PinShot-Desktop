package cn.fwpt.pinshot.mobile.billing

import android.app.Activity
import android.content.Context
import android.content.SharedPreferences
import android.os.Handler
import android.os.Looper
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
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger

data class StoreProductOffer(
    val productId: String,
    val title: String,
    val formattedPrice: String,
    val isSubscription: Boolean,
    val hasFreeTrial: Boolean = false,
    val details: ProductDetails? = null
)

/**
 * Official Google Play Billing Library 7.1.1 integration for PinShot Mobile (`play` flavor).
 * - Unlocks ONLY after `acknowledgePurchase` succeeds (prevents 3-day auto-refund bug).
 * - Revokes local entitlement when both SUBS and INAPP queries succeed with zero active purchases.
 * - Thread-safe `ConcurrentHashMap` product cache + Main-looper callback dispatch + reconnect backoff.
 */
class PlayBillingManager(
    context: Context,
    private val prefs: SharedPreferences,
    private val onEntitlementUpdated: (EntitlementSnapshot, String) -> Unit
) : PurchasesUpdatedListener {

    companion object {
        const val PRODUCT_PRO_YEARLY = "cn.fwpt.pinshot.pro.yearly"
        const val PRODUCT_PRO_LIFETIME = "cn.fwpt.pinshot.pro.lifetime"
        private val VALID_PRODUCTS = setOf(PRODUCT_PRO_YEARLY, PRODUCT_PRO_LIFETIME)
        private const val MAX_RECONNECT_ATTEMPTS = 4
    }

    private val mainHandler = Handler(Looper.getMainLooper())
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

    @Volatile
    private var ended: Boolean = false

    private val reconnectAttempts = AtomicInteger(0)
    private val cachedProducts = ConcurrentHashMap<String, ProductDetails>()

    private fun postMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            block()
        } else {
            mainHandler.post(block)
        }
    }

    fun connect(onReady: (List<StoreProductOffer>) -> Unit = {}) {
        if (ended) return
        if (connected) {
            queryCatalogAndRestore(onReady)
            return
        }
        billingClient.startConnection(object : BillingClientStateListener {
            override fun onBillingSetupFinished(result: BillingResult) {
                if (result.responseCode == BillingClient.BillingResponseCode.OK) {
                    connected = true
                    reconnectAttempts.set(0)
                    queryCatalogAndRestore(onReady)
                } else {
                    connected = false
                    postMain { onReady(emptyList()) }
                }
            }

            override fun onBillingServiceDisconnected() {
                connected = false
                val attempt = reconnectAttempts.incrementAndGet()
                if (!ended && attempt <= MAX_RECONNECT_ATTEMPTS) {
                    val delayMs = (1000L shl (attempt - 1)).coerceAtMost(16_000L)
                    mainHandler.postDelayed({ connect(onReady) }, delayMs)
                }
            }
        })
    }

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
                val price = d.oneTimePurchaseOfferDetails?.formattedPrice.orEmpty()
                if (price.isNotEmpty()) {
                    offers.add(
                        StoreProductOffer(
                            productId = d.productId,
                            title = d.name.ifBlank { "PinShot Pro 永久买断" },
                            formattedPrice = price,
                            isSubscription = false,
                            hasFreeTrial = false,
                            details = d
                        )
                    )
                }
            }
            billingClient.queryProductDetailsAsync(subParams) { _, subsList ->
                subsList.forEach { d ->
                    cachedProducts[d.productId] = d
                    val selectedOffer = selectPreferredSubOffer(d)
                    val phases = selectedOffer?.pricingPhases?.pricingPhaseList.orEmpty()
                    val recurringPhase = phases.lastOrNull()
                    val hasFreeTrial = phases.any { it.priceAmountMicros == 0L }
                    val price = recurringPhase?.formattedPrice.orEmpty()
                    if (price.isNotEmpty()) {
                        offers.add(
                            StoreProductOffer(
                                productId = d.productId,
                                title = d.name.ifBlank { "PinShot Pro 按年订阅" },
                                formattedPrice = price,
                                isSubscription = true,
                                hasFreeTrial = hasFreeTrial,
                                details = d
                            )
                        )
                    }
                }
                restorePurchases(silent = true)
                val snapshot = offers.toList()
                postMain { onReady(snapshot) }
            }
        }
    }

    private fun selectPreferredSubOffer(details: ProductDetails): ProductDetails.SubscriptionOfferDetails? {
        val list = details.subscriptionOfferDetails.orEmpty()
        // Prefer an eligible free-trial offer when available, otherwise fall back to base plan
        return list.firstOrNull { offer ->
            offer.pricingPhases.pricingPhaseList.any { it.priceAmountMicros == 0L }
        } ?: list.firstOrNull()
    }

    fun launchPurchase(activity: Activity, productId: String, onError: (String) -> Unit) {
        val details = cachedProducts[productId]
        if (!connected || details == null) {
            postMain { onError("暂未连接到 Google Play 计费服务，请确认设备已登录 Google 账号后重试") }
            return
        }
        val productParamsBuilder = BillingFlowParams.ProductDetailsParams.newBuilder()
            .setProductDetails(details)
        if (details.productType == BillingClient.ProductType.SUBS) {
            val offerToken = selectPreferredSubOffer(details)?.offerToken
            if (offerToken.isNullOrBlank()) {
                postMain { onError("未找到可用的 Google Play 订阅方案") }
                return
            }
            productParamsBuilder.setOfferToken(offerToken)
        }
        val flowParams = BillingFlowParams.newBuilder()
            .setProductDetailsParamsList(listOf(productParamsBuilder.build()))
            .build()
        val res = billingClient.launchBillingFlow(activity, flowParams)
        if (res.responseCode == BillingClient.BillingResponseCode.ITEM_ALREADY_OWNED) {
            restorePurchases(silent = false)
        } else if (res.responseCode != BillingClient.BillingResponseCode.OK) {
            postMain { onError("无法拉起 Google Play 支付弹窗：${res.debugMessage}") }
        }
    }

    fun restorePurchases(silent: Boolean = false) {
        if (!connected) {
            if (!silent) {
                postMain {
                    onEntitlementUpdated(
                        WhisperAndEntitlementCore.loadEntitlement(prefs),
                        "请先联网并登录 Google Play 后再恢复购买"
                    )
                }
            }
            return
        }
        val subQuery = QueryPurchasesParams.newBuilder()
            .setProductType(BillingClient.ProductType.SUBS)
            .build()
        val inappQuery = QueryPurchasesParams.newBuilder()
            .setProductType(BillingClient.ProductType.INAPP)
            .build()

        billingClient.queryPurchasesAsync(subQuery) { subRes, subPurchases ->
            billingClient.queryPurchasesAsync(inappQuery) { inappRes, inappPurchases ->
                val allPurchases = subPurchases + inappPurchases
                val validPurchased = allPurchases.filter { p ->
                    p.purchaseState == Purchase.PurchaseState.PURCHASED &&
                        p.products.any { it in VALID_PRODUCTS }
                }
                val hasPending = allPurchases.any { p ->
                    p.purchaseState == Purchase.PurchaseState.PENDING &&
                        p.products.any { it in VALID_PRODUCTS }
                }

                if (validPurchased.isNotEmpty()) {
                    validPurchased.forEach { acknowledgeAndUnlock(it, silent) }
                } else if (
                    subRes.responseCode == BillingClient.BillingResponseCode.OK &&
                    inappRes.responseCode == BillingClient.BillingResponseCode.OK
                ) {
                    // Authoritative empty result from Google Play -> revoke expired/cancelled Play entitlement
                    if (prefs.getString("pro_license_code", "") == "GOOGLE_PLAY" &&
                        prefs.getBoolean("pro_unlocked", false)
                    ) {
                        prefs.edit()
                            .putBoolean("pro_unlocked", false)
                            .remove("pro_license_code")
                            .apply()
                    }
                    val snap = WhisperAndEntitlementCore.loadEntitlement(prefs)
                    val msg = when {
                        hasPending -> "您的 Google Play 订单正在处理中（待确认），确认后将自动解锁 Pro"
                        !silent -> "当前 Google 账号暂无有效的 Pro 购买记录"
                        else -> ""
                    }
                    if (!silent || hasPending || !snap.isPro) {
                        postMain { onEntitlementUpdated(snap, msg) }
                    }
                } else if (!silent) {
                    postMain {
                        onEntitlementUpdated(
                            WhisperAndEntitlementCore.loadEntitlement(prefs),
                            "暂时无法验证 Google Play 购买记录，请稍后重试"
                        )
                    }
                }
            }
        }
    }

    override fun onPurchasesUpdated(result: BillingResult, purchases: MutableList<Purchase>?) {
        when (result.responseCode) {
            BillingClient.BillingResponseCode.OK -> {
                val list = purchases.orEmpty()
                val valid = list.filter { p ->
                    p.purchaseState == Purchase.PurchaseState.PURCHASED &&
                        p.products.any { it in VALID_PRODUCTS }
                }
                val pending = list.any { p ->
                    p.purchaseState == Purchase.PurchaseState.PENDING &&
                        p.products.any { it in VALID_PRODUCTS }
                }
                valid.forEach { acknowledgeAndUnlock(it, silent = false) }
                if (valid.isEmpty() && pending) {
                    postMain {
                        onEntitlementUpdated(
                            WhisperAndEntitlementCore.loadEntitlement(prefs),
                            "支付待确认中（Pending），Google Play 入账后将自动激活 PinShot Pro"
                        )
                    }
                }
            }
            BillingClient.BillingResponseCode.ITEM_ALREADY_OWNED -> {
                restorePurchases(silent = false)
            }
            BillingClient.BillingResponseCode.USER_CANCELED -> {
                postMain {
                    onEntitlementUpdated(WhisperAndEntitlementCore.loadEntitlement(prefs), "已取消购买")
                }
            }
            else -> {
                postMain {
                    onEntitlementUpdated(
                        WhisperAndEntitlementCore.loadEntitlement(prefs),
                        "Google Play 交易未完成：${result.debugMessage}"
                    )
                }
            }
        }
    }

    private fun acknowledgeAndUnlock(purchase: Purchase, silent: Boolean) {
        if (!purchase.products.any { it in VALID_PRODUCTS }) return
        val grantEntitlement = {
            prefs.edit()
                .putBoolean("pro_unlocked", true)
                .putString("pro_license_code", "GOOGLE_PLAY")
                .apply()
            val snap = WhisperAndEntitlementCore.loadEntitlement(prefs)
            val msg = if (silent) "" else "PinShot Pro 专业版已通过 Google Play 解锁！"
            postMain { onEntitlementUpdated(snap, msg) }
        }
        if (purchase.isAcknowledged) {
            grantEntitlement()
            return
        }
        val ack = AcknowledgePurchaseParams.newBuilder()
            .setPurchaseToken(purchase.purchaseToken)
            .build()
        billingClient.acknowledgePurchase(ack) { ackResult ->
            if (ackResult.responseCode == BillingClient.BillingResponseCode.OK) {
                grantEntitlement()
            } else {
                postMain {
                    onEntitlementUpdated(
                        WhisperAndEntitlementCore.loadEntitlement(prefs),
                        "Google Play 订单确认暂未完成（${ackResult.debugMessage}），请稍后点击「恢复购买」重试"
                    )
                }
            }
        }
    }

    fun endConnection() {
        ended = true
        mainHandler.removeCallbacksAndMessages(null)
        runCatching { billingClient.endConnection() }
        connected = false
    }
}
