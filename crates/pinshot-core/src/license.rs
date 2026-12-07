use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::types::{
    EntitlementStatus, EntitlementTier, ProFeatureKey, TrialStatus, DEFAULT_FREE_PIN_LIMIT,
    TRIAL_DURATION_MS,
};

pub const LICENSE_PREFIX: &str = "PINSHOT1";
pub const CLOCK_ROLLBACK_TOLERANCE_MS: u64 = 300_000; // 5 minutes NTP tolerance

/// Official production Ed25519 public verifying key placeholder (replace with
/// production signing keypair public bytes before publishing commercial license keys).
pub const DEFAULT_LICENSE_PUBLIC_KEY: [u8; 32] = [
    0x7d, 0x4d, 0x0e, 0x7f, 0x61, 0x53, 0xa6, 0x9b, 0x62, 0x42, 0xb5, 0x22, 0xab, 0xbe, 0xe6, 0x85,
    0xfd, 0xa4, 0x42, 0x0f, 0x88, 0x34, 0xb1, 0x08, 0xc3, 0xbd, 0xae, 0x36, 0x9e, 0xf5, 0x49, 0xfa,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licensee_hint: Option<String>,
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
        return Err("授权码格式无效（需以 PINSHOT1. 开头）".to_string());
    }

    let payload_b64 = parts[1];
    let sig_b64 = parts[2];

    let sig_bytes = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| "授权签名 Base64 解码失败".to_string())?;
    let sig_array: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "Ed25519 签名长度无效（需为 64 字节）".to_string())?;
    let signature = Signature::from_bytes(&sig_array);

    let verifying_key = VerifyingKey::from_bytes(pubkey_bytes)
        .map_err(|_| "内置 Ed25519 验签公钥无效".to_string())?;

    let signing_input = format!("{LICENSE_PREFIX}.{payload_b64}");
    verifying_key
        .verify(signing_input.as_bytes(), &signature)
        .map_err(|_| "授权码数字签名核验失败".to_string())?;

    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| "授权载荷 Base64 解码失败".to_string())?;
    let payload: LicensePayload = serde_json::from_slice(&payload_bytes)
        .map_err(|_| "授权载荷 JSON 解析失败".to_string())?;

    if payload.license_id.trim().is_empty() || payload.product_id.trim().is_empty() {
        return Err("授权载荷缺少必要标识字段".to_string());
    }

    match payload.tier {
        EntitlementTier::ProLifetime => {}
        EntitlementTier::ProYearly => {
            if payload.expires_at == 0 {
                return Err("按年订阅授权缺少有效到期时间".to_string());
            }
            if now_ms > payload.expires_at {
                return Err("按年订阅授权已过期".to_string());
            }
        }
        EntitlementTier::Free | EntitlementTier::ProTrial => {
            return Err("授权等级不支持作为付费凭证".to_string());
        }
    }

    if let Some(bound_device) = &payload.device_id {
        if !bound_device.trim().is_empty() && bound_device.trim() != current_device_id.trim() {
            return Err("该授权码已绑定至其他设备".to_string());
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
/// Enforces monotonic `last_seen_at` anti-clock-rollback and mandatory `expires_at` on `ProYearly`.
pub fn resolve_entitlement(
    verified_license: Option<&VerifiedLicense>,
    cached_yearly_last_seen: u64,
    trial: TrialStatus,
    now_ms: u64,
) -> EntitlementStatus {
    if let Some(lic) = verified_license {
        if lic.verified_by_signature && lic.payload.tier == EntitlementTier::ProLifetime {
            return EntitlementStatus {
                is_pro: true,
                tier: EntitlementTier::ProLifetime,
                active_product_id: lic.payload.product_id.clone(),
                expires_at: 0,
                last_verified_at: now_ms,
                last_seen_at: now_ms,
                clock_tampered: false,
                license_id: lic.payload.license_id.clone(),
                free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
                verified_by_signature: true,
                trial,
            };
        }

        if lic.verified_by_signature && lic.payload.tier == EntitlementTier::ProYearly {
            let clock_tampered =
                now_ms.saturating_add(CLOCK_ROLLBACK_TOLERANCE_MS) < cached_yearly_last_seen;
            let valid_expiry = lic.payload.expires_at > 0 && now_ms <= lic.payload.expires_at;
            if !clock_tampered && valid_expiry {
                return EntitlementStatus {
                    is_pro: true,
                    tier: EntitlementTier::ProYearly,
                    active_product_id: lic.payload.product_id.clone(),
                    expires_at: lic.payload.expires_at,
                    last_verified_at: now_ms,
                    last_seen_at: cached_yearly_last_seen.max(now_ms),
                    clock_tampered: false,
                    license_id: lic.payload.license_id.clone(),
                    free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
                    verified_by_signature: true,
                    trial,
                };
            }
            if clock_tampered {
                return EntitlementStatus {
                    is_pro: false,
                    tier: EntitlementTier::Free,
                    active_product_id: String::new(),
                    expires_at: 0,
                    last_verified_at: now_ms,
                    last_seen_at: cached_yearly_last_seen,
                    clock_tampered: true,
                    license_id: String::new(),
                    free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
                    verified_by_signature: false,
                    trial,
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
            license_id: String::new(),
            free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
            verified_by_signature: false,
            trial,
        };
    }

    EntitlementStatus {
        is_pro: false,
        tier: EntitlementTier::Free,
        active_product_id: String::new(),
        expires_at: 0,
        last_verified_at: now_ms,
        last_seen_at: cached_yearly_last_seen.max(now_ms),
        clock_tampered: false,
        license_id: String::new(),
        free_pin_limit: DEFAULT_FREE_PIN_LIMIT,
        verified_by_signature: false,
        trial,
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
        | ProFeatureKey::ScreenRecord => false,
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
            device_id: Some("dev-abc".to_string()),
            licensee_hint: None,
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
            device_id: None,
            licensee_hint: None,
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
        let (active_trial, rec1) = evaluate_trial_record(&rec, t0 + 3_600_000);
        assert!(active_trial.active);
        assert!(!active_trial.expired);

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
            device_id: None,
            licensee_hint: None,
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
            device_id: None,
            licensee_hint: None,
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

        assert_eq!(mask_sensitive_id("LIC-2026-0001"), "***0001");
        assert_eq!(mask_sensitive_id("abc"), "****");
    }
}
