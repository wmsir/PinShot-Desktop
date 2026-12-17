use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::types::{
    EntitlementStatus, EntitlementTier, ProFeatureKey, TrialStatus, AUTO_UPGRADE_LIFETIME_YEARS,
    DEFAULT_FREE_PIN_LIMIT, TRIAL_DURATION_MS,
};

pub const LICENSE_PREFIX: &str = "PINSHOT1";
pub const CLOCK_ROLLBACK_TOLERANCE_MS: u64 = 300_000; // 5 minutes NTP tolerance

/// Official production Ed25519 public verifying key compiled into PinShot Desktop releases.
pub const DEFAULT_LICENSE_PUBLIC_KEY: [u8; 32] = [
    0x59, 0xf3, 0x74, 0xe3, 0x3c, 0xc7, 0xf5, 0x0c, 0x46, 0x14, 0xbb, 0xac, 0x2a, 0x80, 0x86, 0x47,
    0x3e, 0xd1, 0xc6, 0xa1, 0x17, 0x0b, 0x60, 0x1f, 0x00, 0x95, 0x46, 0xb2, 0x95, 0x86, 0x81, 0x69,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LicensePayload {
    pub license_id: String,
    pub product_id: String,
    pub tier: EntitlementTier,
    pub issued_at: u64,
    #[serde(default)]
    pub expires_at: u64,
    #[serde(default)]
    pub lease_expires_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_devices: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licensee_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_years: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cumulative_years: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_upgraded_to_lifetime: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedLicense {
    pub payload: LicensePayload,
    pub verified_by_signature: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredTrialRecord {
    pub device_id: String,
    pub started_at: u64,
    pub expires_at: u64,
    pub last_seen_at: u64,
    pub clock_tampered: bool,
}

/// Masks sensitive order IDs, license tokens, or secrets before writing any log entry.
pub fn mask_sensitive_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "<empty>".to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 4 {
        return "****".to_string();
    }
    let tail: String = chars[(chars.len() - 4)..].iter().collect();
    format!("***{tail}")
}

/// Cryptographically verifies an offline Ed25519 license token of the form:
/// `PINSHOT1.<base64url(payload_json)>.<base64url(64_byte_signature)>`.
///
/// Security invariants:
/// - Signature is strictly verified over `b"PINSHOT1." + payload_b64`.
/// - `ProYearly` MUST include a valid future `expires_at > 0` (never defaults to free time).
/// - Device-bound tokens must match `current_device_id`.
pub fn verify_license_token(
    token: &str,
    pubkey_bytes: &[u8; 32],
    current_device_id: &str,
    now_ms: u64,
) -> Result<VerifiedLicense, String> {
    let trimmed = token.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 || parts[0] != LICENSE_PREFIX {
        return Err("授权凭证格式不正确，请核对后重新输入".to_string());
    }

    let payload_b64 = parts[1];
    let sig_b64 = parts[2];

    let sig_bytes = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| "授权凭证格式不正确，请核对后重新输入".to_string())?;
    let sig_array: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "授权凭证格式不正确，请核对后重新输入".to_string())?;
    let signature = Signature::from_bytes(&sig_array);

    let verifying_key = VerifyingKey::from_bytes(pubkey_bytes)
        .map_err(|_| "授权校验服务初始化异常，请更新到最新版本".to_string())?;

    let signing_input = format!("{LICENSE_PREFIX}.{payload_b64}");
    verifying_key
        .verify(signing_input.as_bytes(), &signature)
        .map_err(|_| "授权校验未通过，请确认使用官方正版授权码".to_string())?;

    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| "授权凭证内容损坏，请重新复制或同步授权".to_string())?;
    let payload: LicensePayload = serde_json::from_slice(&payload_bytes)
        .map_err(|_| "授权凭证内容损坏，请重新复制或同步授权".to_string())?;

    if payload.license_id.trim().is_empty() || payload.product_id.trim().is_empty() {
        return Err("授权凭证信息不完整，请联系客服核实".to_string());
    }

    match payload.tier {
        EntitlementTier::ProLifetime => {}
        EntitlementTier::ProYearly => {
            if payload.expires_at == 0 {
                return Err("按年会员授权信息不完整，请联系客服核实".to_string());
            }
            if now_ms > payload.expires_at {
                return Err("按年会员已到期，请续费或升级永久版".to_string());
            }
        }
        EntitlementTier::Free | EntitlementTier::ProTrial => {
            return Err("该凭证不支持作为专业版授权使用".to_string());
        }
    }

    if payload.lease_expires_at > 0 && now_ms > payload.lease_expires_at {
        return Err("离线有效保护已超过 30 天，请联网同步刷新授权".to_string());
    }

    if let Some(bound_device) = &payload.device_id {
        if !bound_device.trim().is_empty() && bound_device.trim() != current_device_id.trim() {
            return Err("该授权码已绑定到其他电脑，请先解绑旧设备或联系客服".to_string());
        }
    }

    Ok(VerifiedLicense {
        payload,
        verified_by_signature: true,
    })
}

pub fn start_new_trial(device_id: &str, now_ms: u64) -> StoredTrialRecord {
    StoredTrialRecord {
        device_id: device_id.to_string(),
        started_at: now_ms,
        expires_at: now_ms.saturating_add(TRIAL_DURATION_MS),
        last_seen_at: now_ms,
        clock_tampered: false,
    }
}

/// Evaluates a persisted 3-day trial record with strict 72h cap and 5-minute clock-rollback guard.
pub fn evaluate_trial_record(
    record: &StoredTrialRecord,
    now_ms: u64,
) -> (TrialStatus, StoredTrialRecord) {
    let capped_expires = record
        .expires_at
        .min(record.started_at.saturating_add(TRIAL_DURATION_MS));
    let rolled_back = now_ms.saturating_add(CLOCK_ROLLBACK_TOLERANCE_MS) < record.last_seen_at
        || now_ms.saturating_add(CLOCK_ROLLBACK_TOLERANCE_MS) < record.started_at;
    let clock_tampered = record.clock_tampered || rolled_back;
    let expired = !clock_tampered && now_ms >= capped_expires;
    let active = !clock_tampered && !expired && now_ms < capped_expires;
    let remaining_ms = if active {
        capped_expires.saturating_sub(now_ms)
    } else {
        0
    };
    let updated_last_seen = if rolled_back {
        record.last_seen_at
    } else {
        record.last_seen_at.max(now_ms)
    };

    let updated = StoredTrialRecord {
        device_id: record.device_id.clone(),
        started_at: record.started_at,
        expires_at: capped_expires,
        last_seen_at: updated_last_seen,
        clock_tampered,
    };

    let status = TrialStatus {
        device_id: record.device_id.clone(),
        used: true,
        active,
        expired,
        clock_tampered,
        started_at: record.started_at,
        expires_at: capped_expires,
        last_seen_at: updated_last_seen,
        remaining_ms,
    };

    (status, updated)
}

/// Resolves effective entitlement using strict priority:
/// `ProLifetime > ProYearly > ProTrial > Free`.
/// Enforces monotonic `last_seen_at` anti-clock-rollback on both `ProYearly` and any leased token (`lease_expires_at > 0`).
pub fn resolve_entitlement(
    verified_license: Option<&VerifiedLicense>,
    cached_last_seen: u64,
    trial: TrialStatus,
    now_ms: u64,
) -> EntitlementStatus {
    if let Some(lic) = verified_license {
        if lic.verified_by_signature
            && matches!(
                lic.payload.tier,
                EntitlementTier::ProLifetime | EntitlementTier::ProYearly
            )
        {
            let requires_monotonic =
                lic.payload.tier == EntitlementTier::ProYearly || lic.payload.lease_expires_at > 0;
            let clock_tampered = requires_monotonic
                && now_ms.saturating_add(CLOCK_ROLLBACK_TOLERANCE_MS) < cached_last_seen;
            let lease_valid =
                lic.payload.lease_expires_at == 0 || now_ms <= lic.payload.lease_expires_at;
            let expiry_valid = match lic.payload.tier {
                EntitlementTier::ProLifetime => true,
                EntitlementTier::ProYearly => {
                    lic.payload.expires_at > 0 && now_ms <= lic.payload.expires_at
                }
                EntitlementTier::Free | EntitlementTier::ProTrial => false,
            };

            if clock_tampered {
                return EntitlementStatus {
                    is_pro: false,
                    tier: EntitlementTier::Free,
                    last_verified_at: now_ms,
                    last_seen_at: cached_last_seen,
                    clock_tampered: true,
                    free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
                    trial,
                    ..EntitlementStatus::default()
                };
            }

            if expiry_valid && lease_valid {
                let plan_scope = lic
                    .payload
                    .plan_scope
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        if lic.payload.product_id.contains(".all.") {
                            "all_platforms".to_string()
                        } else {
                            "desktop".to_string()
                        }
                    });
                let max_devices = lic.payload.max_devices.unwrap_or(if plan_scope == "all_platforms" {
                    5
                } else {
                    3
                });
                let expires_at = if lic.payload.tier == EntitlementTier::ProLifetime {
                    0
                } else {
                    lic.payload.expires_at
                };
                let (duration_years, cumulative_years, auto_upgraded_to_lifetime) =
                    match lic.payload.tier {
                        EntitlementTier::ProYearly => {
                            let dur = lic.payload.duration_years.unwrap_or(1);
                            let cum = lic.payload.cumulative_years.unwrap_or(dur.max(1));
                            (dur, cum, false)
                        }
                        EntitlementTier::ProLifetime => {
                            let upgraded = lic.payload.auto_upgraded_to_lifetime.unwrap_or(false);
                            let cum = lic.payload.cumulative_years.unwrap_or(if upgraded {
                                AUTO_UPGRADE_LIFETIME_YEARS
                            } else {
                                0
                            });
                            let dur = lic.payload.duration_years.unwrap_or(0);
                            (dur, cum, upgraded)
                        }
                        EntitlementTier::Free | EntitlementTier::ProTrial => (0, 0, false),
                    };
                return EntitlementStatus {
                    is_pro: true,
                    tier: lic.payload.tier,
                    active_product_id: lic.payload.product_id.clone(),
                    expires_at,
                    lease_expires_at: lic.payload.lease_expires_at,
                    plan_scope,
                    account_id: lic.payload.account_id.clone().unwrap_or_default(),
                    max_devices,
                    last_verified_at: now_ms,
                    last_seen_at: if requires_monotonic {
                        cached_last_seen.max(now_ms)
                    } else {
                        now_ms
                    },
                    clock_tampered: false,
                    license_id: lic.payload.license_id.clone(),
                    free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
                    verified_by_signature: true,
                    duration_years,
                    cumulative_years,
                    auto_upgraded_to_lifetime,
                    auto_upgrade_threshold_years: AUTO_UPGRADE_LIFETIME_YEARS,
                    trial,
                    ..EntitlementStatus::default()
                };
            }
        }
    }

    if trial.active && !trial.expired && !trial.clock_tampered && trial.expires_at > now_ms {
        return EntitlementStatus {
            is_pro: true,
            tier: EntitlementTier::ProTrial,
            active_product_id: "cn.fwpt.pinshot.pro.trial".to_string(),
            expires_at: trial.expires_at,
            last_verified_at: now_ms,
            last_seen_at: now_ms,
            clock_tampered: false,
            free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
            verified_by_signature: false,
            trial,
            ..EntitlementStatus::default()
        };
    }

    EntitlementStatus {
        is_pro: false,
        tier: EntitlementTier::Free,
        last_verified_at: now_ms,
        last_seen_at: cached_last_seen.max(now_ms),
        clock_tampered: false,
        free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
        verified_by_signature: false,
        trial,
        ..EntitlementStatus::default()
    }
}

pub fn is_feature_unlocked(
    status: &EntitlementStatus,
    feature: ProFeatureKey,
    active_pin_count: u32,
) -> bool {
    if status.is_pro {
        return true;
    }
    match feature {
        ProFeatureKey::UnlimitedPin => active_pin_count < status.free_pin_limit,
        ProFeatureKey::LongScreenshot
        | ProFeatureKey::AdvancedAnnotation
        | ProFeatureKey::OfflineOcr
        | ProFeatureKey::ScreenRecord
        | ProFeatureKey::CloudUpload
        | ProFeatureKey::GuideExport
        | ProFeatureKey::AiSubtitleStudy
        | ProFeatureKey::MediaPosterWall
        | ProFeatureKey::ProVideoEnhance => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn sign_test_token(signing_key: &SigningKey, payload: &LicensePayload) -> String {
        let json = serde_json::to_vec(payload).unwrap();
        let payload_b64 = URL_SAFE_NO_PAD.encode(json);
        let signing_input = format!("{LICENSE_PREFIX}.{payload_b64}");
        let sig = signing_key.sign(signing_input.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(sig.to_bytes());
        format!("{LICENSE_PREFIX}.{payload_b64}.{sig_b64}")
    }

    #[test]
    fn verifies_signed_lifetime_and_rejects_forgeries_or_missing_yearly_expiry() {
        let signing_key = SigningKey::from_bytes(&[42u8; 32]);
        let pubkey = signing_key.verifying_key().to_bytes();
        let now = 1_765_000_000_000u64;

        let lifetime_payload = LicensePayload {
            license_id: "LIC-2026-0001".to_string(),
            product_id: "cn.fwpt.pinshot.pro.lifetime".to_string(),
            tier: EntitlementTier::ProLifetime,
            issued_at: now,
            expires_at: 0,
            lease_expires_at: 0,
            plan_scope: None,
            account_id: None,
            max_devices: None,
            device_id: Some("dev-abc".to_string()),
            licensee_hint: None,
            duration_years: None,
            cumulative_years: None,
            auto_upgraded_to_lifetime: None,
        };
        let token = sign_test_token(&signing_key, &lifetime_payload);
        let verified = verify_license_token(&token, &pubkey, "dev-abc", now).expect("valid");
        assert!(verified.verified_by_signature);
        assert_eq!(verified.payload.tier, EntitlementTier::ProLifetime);

        // Wrong device rejected
        assert!(verify_license_token(&token, &pubkey, "dev-other", now).is_err());

        // Tampered payload rejected
        let tampered = token.replacen("PINSHOT1.e", "PINSHOT1.f", 1);
        assert!(verify_license_token(&tampered, &pubkey, "dev-abc", now).is_err());

        // Yearly missing expires_at MUST be rejected
        let bad_yearly = LicensePayload {
            license_id: "LIC-YR-0".to_string(),
            product_id: "cn.fwpt.pinshot.pro.yearly".to_string(),
            tier: EntitlementTier::ProYearly,
            issued_at: now,
            expires_at: 0,
            lease_expires_at: 0,
            plan_scope: None,
            account_id: None,
            max_devices: None,
            device_id: None,
            licensee_hint: None,
            duration_years: None,
            cumulative_years: None,
            auto_upgraded_to_lifetime: None,
        };
        let bad_token = sign_test_token(&signing_key, &bad_yearly);
        assert!(verify_license_token(&bad_token, &pubkey, "dev-abc", now).is_err());
    }

    #[test]
    fn enforces_trial_expiry_clock_rollback_and_priority() {
        let signing_key = SigningKey::from_bytes(&[9u8; 32]);
        let pubkey = signing_key.verifying_key().to_bytes();
        let t0 = 1_765_000_000_000u64;

        let rec = start_new_trial("dev-1", t0);
        assert_eq!(rec.expires_at - rec.started_at, 7 * 86_400_000);
        let (active_trial, rec1) = evaluate_trial_record(&rec, t0 + 3_600_000);
        assert!(active_trial.active);
        assert!(!active_trial.expired);

        // Free tier allows up to 5 concurrent pins, blocks 6th and Phase 2 Pro features
        let free_ent = EntitlementStatus::default();
        assert_eq!(free_ent.free_pin_limit, 5);
        assert!(is_feature_unlocked(&free_ent, ProFeatureKey::UnlimitedPin, 4));
        assert!(!is_feature_unlocked(&free_ent, ProFeatureKey::UnlimitedPin, 5));
        assert!(!is_feature_unlocked(&free_ent, ProFeatureKey::CloudUpload, 0));
        assert!(!is_feature_unlocked(&free_ent, ProFeatureKey::GuideExport, 0));

        // Rollback > 5 minutes revokes trial permanently
        let (tampered_trial, _) = evaluate_trial_record(&rec1, t0 + 3_600_000 - 400_000);
        assert!(tampered_trial.clock_tampered);
        assert!(!tampered_trial.active);

        // Yearly clock rollback revokes yearly offline access
        let yearly_payload = LicensePayload {
            license_id: "LIC-YR-1".to_string(),
            product_id: "cn.fwpt.pinshot.pro.yearly".to_string(),
            tier: EntitlementTier::ProYearly,
            issued_at: t0,
            expires_at: t0 + 86_400_000 * 365,
            lease_expires_at: 0,
            plan_scope: None,
            account_id: None,
            max_devices: None,
            device_id: None,
            licensee_hint: None,
            duration_years: None,
            cumulative_years: None,
            auto_upgraded_to_lifetime: None,
        };
        let yr_token = sign_test_token(&signing_key, &yearly_payload);
        let yr_verified = verify_license_token(&yr_token, &pubkey, "dev-1", t0 + 1000).unwrap();
        let rolled_back_ent = resolve_entitlement(
            Some(&yr_verified),
            t0 + 1_000_000,
            TrialStatus::default(),
            t0 + 100_000,
        );
        assert!(!rolled_back_ent.is_pro);
        assert!(rolled_back_ent.clock_tampered);

        // Priority: ProLifetime > ProTrial
        let lt_payload = LicensePayload {
            license_id: "LIC-LT-1".to_string(),
            product_id: "cn.fwpt.pinshot.pro.lifetime".to_string(),
            tier: EntitlementTier::ProLifetime,
            issued_at: t0,
            expires_at: 0,
            lease_expires_at: 0,
            plan_scope: None,
            account_id: None,
            max_devices: None,
            device_id: None,
            licensee_hint: None,
            duration_years: None,
            cumulative_years: None,
            auto_upgraded_to_lifetime: None,
        };
        let lt_verified = verify_license_token(
            &sign_test_token(&signing_key, &lt_payload),
            &pubkey,
            "dev-1",
            t0 + 1000,
        )
        .unwrap();
        let resolved =
            resolve_entitlement(Some(&lt_verified), 0, active_trial, t0 + 3_600_000);
        assert_eq!(resolved.tier, EntitlementTier::ProLifetime);
        assert!(is_feature_unlocked(&resolved, ProFeatureKey::ScreenRecord, 5));
        assert!(is_feature_unlocked(&resolved, ProFeatureKey::CloudUpload, 5));
        assert!(is_feature_unlocked(&resolved, ProFeatureKey::GuideExport, 5));

        assert_eq!(mask_sensitive_id("LIC-2026-0001"), "***0001");
        assert_eq!(mask_sensitive_id("abc"), "****");
    }

    #[test]
    fn enforces_rolling_lease_expiry_clock_rollback_and_plan_scope_propagation() {
        let signing_key = SigningKey::from_bytes(&[77u8; 32]);
        let pubkey = signing_key.verifying_key().to_bytes();
        let t0 = 1_765_000_000_000u64;
        let lease_deadline = t0 + 30 * 86_400_000;

        let leased_lifetime = LicensePayload {
            license_id: "LIC-ALL-1".to_string(),
            product_id: "cn.fwpt.pinshot.pro.all.lifetime".to_string(),
            tier: EntitlementTier::ProLifetime,
            issued_at: t0,
            expires_at: 0,
            lease_expires_at: lease_deadline,
            plan_scope: Some("all_platforms".to_string()),
            account_id: Some("usr_42".to_string()),
            max_devices: Some(5),
            device_id: Some("hw2-0123456789abcdef0123456789abcdef".to_string()),
            licensee_hint: None,
            duration_years: None,
            cumulative_years: None,
            auto_upgraded_to_lifetime: None,
        };
        let tok = sign_test_token(&signing_key, &leased_lifetime);

        // Within 30-day lease window -> accepted & plan_scope/max_devices propagated
        let verified = verify_license_token(
            &tok,
            &pubkey,
            "hw2-0123456789abcdef0123456789abcdef",
            t0 + 10 * 86_400_000,
        )
        .expect("within lease window");
        let resolved = resolve_entitlement(
            Some(&verified),
            t0 + 5 * 86_400_000,
            TrialStatus::default(),
            t0 + 10 * 86_400_000,
        );
        assert!(resolved.is_pro);
        assert_eq!(resolved.tier, EntitlementTier::ProLifetime);
        assert_eq!(resolved.lease_expires_at, lease_deadline);
        assert_eq!(resolved.plan_scope, "all_platforms");
        assert_eq!(resolved.max_devices, 5);
        assert_eq!(resolved.account_id, "usr_42");
        assert!(!resolved.clock_tampered);

        // Clock rollback on leased ProLifetime -> denied with clock_tampered = true
        let rolled_back = resolve_entitlement(
            Some(&verified),
            t0 + 15 * 86_400_000,
            TrialStatus::default(),
            t0 + 10 * 86_400_000,
        );
        assert!(!rolled_back.is_pro);
        assert!(rolled_back.clock_tampered);

        // Past 30-day lease deadline -> rejected with plain-language offline protection message
        let expired_err = verify_license_token(
            &tok,
            &pubkey,
            "hw2-0123456789abcdef0123456789abcdef",
            lease_deadline + 1,
        )
        .expect_err("expired lease must fail");
        assert!(expired_err.contains("30 天"));
        assert!(!expired_err.contains("租约"));
    }

    #[test]
    fn multi_year_yearly_progress_3yr_auto_lifetime_and_legacy_token_backcompat() {
        let signing_key = SigningKey::from_bytes(&[88u8; 32]);
        let pubkey = signing_key.verifying_key().to_bytes();
        let now = 1_766_000_000_000u64;

        // 1) 1-year and 2-year ProYearly tokens propagate durationYears & cumulativeYears
        let yr1_payload = LicensePayload {
            license_id: "LIC-YR-1Y".to_string(),
            product_id: "cn.fwpt.pinshot.pro.yearly".to_string(),
            tier: EntitlementTier::ProYearly,
            issued_at: now,
            expires_at: now + 365 * 86_400_000,
            lease_expires_at: now + 30 * 86_400_000,
            plan_scope: Some("desktop".to_string()),
            account_id: None,
            max_devices: Some(3),
            device_id: Some("dev-1".to_string()),
            licensee_hint: None,
            duration_years: Some(1),
            cumulative_years: Some(1),
            auto_upgraded_to_lifetime: None,
        };
        let yr1_ver = verify_license_token(
            &sign_test_token(&signing_key, &yr1_payload),
            &pubkey,
            "dev-1",
            now + 1000,
        )
        .expect("1y token");
        let yr1_ent = resolve_entitlement(Some(&yr1_ver), 0, TrialStatus::default(), now + 1000);
        assert!(yr1_ent.is_pro);
        assert_eq!(yr1_ent.tier, EntitlementTier::ProYearly);
        assert_eq!(yr1_ent.duration_years, 1);
        assert_eq!(yr1_ent.cumulative_years, 1);
        assert!(!yr1_ent.auto_upgraded_to_lifetime);
        assert_eq!(yr1_ent.auto_upgrade_threshold_years, AUTO_UPGRADE_LIFETIME_YEARS);

        let yr2_payload = LicensePayload {
            license_id: "LIC-YR-2Y".to_string(),
            expires_at: now + 730 * 86_400_000,
            duration_years: Some(2),
            cumulative_years: Some(2),
            ..yr1_payload
        };
        let yr2_ver = verify_license_token(
            &sign_test_token(&signing_key, &yr2_payload),
            &pubkey,
            "dev-1",
            now + 1000,
        )
        .expect("2y token");
        let yr2_ent = resolve_entitlement(Some(&yr2_ver), 0, TrialStatus::default(), now + 1000);
        assert_eq!(yr2_ent.duration_years, 2);
        assert_eq!(yr2_ent.cumulative_years, 2);
        assert!(!yr2_ent.auto_upgraded_to_lifetime);

        // 2) 3-year auto-upgraded ProLifetime token verifies and surfaces autoUpgradedToLifetime
        let upgraded_payload = LicensePayload {
            license_id: "LIC-AUTO-LT".to_string(),
            product_id: "cn.fwpt.pinshot.pro.lifetime".to_string(),
            tier: EntitlementTier::ProLifetime,
            issued_at: now,
            expires_at: 0,
            lease_expires_at: now + 30 * 86_400_000,
            plan_scope: Some("desktop".to_string()),
            account_id: Some("usr_99".to_string()),
            max_devices: Some(3),
            device_id: Some("dev-1".to_string()),
            licensee_hint: None,
            duration_years: None,
            cumulative_years: Some(3),
            auto_upgraded_to_lifetime: Some(true),
        };
        let up_ver = verify_license_token(
            &sign_test_token(&signing_key, &upgraded_payload),
            &pubkey,
            "dev-1",
            now + 1000,
        )
        .expect("auto-upgraded lifetime token");
        let up_ent = resolve_entitlement(Some(&up_ver), 0, TrialStatus::default(), now + 1000);
        assert!(up_ent.is_pro);
        assert_eq!(up_ent.tier, EntitlementTier::ProLifetime);
        assert_eq!(up_ent.expires_at, 0);
        assert!(up_ent.auto_upgraded_to_lifetime);
        assert_eq!(up_ent.cumulative_years, 3);
        assert_eq!(up_ent.auto_upgrade_threshold_years, AUTO_UPGRADE_LIFETIME_YEARS);

        // 3) Legacy v1.3 token JSON without the 3 new optional fields deserializes & defaults 1/3 yr
        let legacy_json = serde_json::json!({
            "licenseId": "LIC-LEGACY-YR",
            "productId": "cn.fwpt.pinshot.pro.yearly",
            "tier": "pro_yearly",
            "issuedAt": now,
            "expiresAt": now + 365 * 86_400_000,
            "leaseExpiresAt": 0,
            "deviceId": "dev-1"
        });
        let legacy_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&legacy_json).unwrap());
        let sig = signing_key.sign(format!("{LICENSE_PREFIX}.{legacy_b64}").as_bytes());
        let legacy_tok = format!(
            "{LICENSE_PREFIX}.{legacy_b64}.{}",
            URL_SAFE_NO_PAD.encode(sig.to_bytes())
        );
        let legacy_ver =
            verify_license_token(&legacy_tok, &pubkey, "dev-1", now + 1000).expect("legacy token");
        assert_eq!(legacy_ver.payload.duration_years, None);
        assert_eq!(legacy_ver.payload.cumulative_years, None);
        assert_eq!(legacy_ver.payload.auto_upgraded_to_lifetime, None);
        let legacy_ent =
            resolve_entitlement(Some(&legacy_ver), 0, TrialStatus::default(), now + 1000);
        assert_eq!(legacy_ent.duration_years, 1);
        assert_eq!(legacy_ent.cumulative_years, 1);
        assert!(!legacy_ent.auto_upgraded_to_lifetime);
        assert_eq!(
            legacy_ent.auto_upgrade_threshold_years,
            AUTO_UPGRADE_LIFETIME_YEARS
        );
    }
}
