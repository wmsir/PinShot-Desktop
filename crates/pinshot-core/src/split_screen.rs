use crate::types::RectArea;
use serde::{Deserialize, Serialize};

pub const MIN_SPLIT_DOCK_LOGICAL_WIDTH: u32 = 240;
pub const DEFAULT_SPLIT_DOCK_LOGICAL_WIDTH: u32 = 380;
pub const MAX_SPLIT_DOCK_LOGICAL_WIDTH: u32 = 760;
pub const COLLAPSED_DOCK_LOGICAL_WIDTH: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SplitDockEdge {
    Left,
    #[default]
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SplitDockItemKind {
    #[default]
    Image,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SplitDockItem {
    pub id: String,
    pub kind: SplitDockItemKind,
    pub title: String,
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub text_content: String,
    pub created_at: u64,
}

fn default_true_bool() -> bool {
    true
}

fn default_split_dock_width() -> u32 {
    DEFAULT_SPLIT_DOCK_LOGICAL_WIDTH
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SplitDockConfig {
    pub edge: SplitDockEdge,
    #[serde(default = "default_split_dock_width")]
    pub width_logical: u32,
    #[serde(default = "default_true_bool")]
    pub reserve_work_area: bool,
    #[serde(default = "default_true_bool")]
    pub exclude_from_capture: bool,
}

impl Default for SplitDockConfig {
    fn default() -> Self {
        Self {
            edge: SplitDockEdge::Right,
            width_logical: DEFAULT_SPLIT_DOCK_LOGICAL_WIDTH,
            reserve_work_area: true,
            exclude_from_capture: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SplitDockState {
    pub open: bool,
    pub collapsed: bool,
    pub edge: SplitDockEdge,
    #[serde(default = "default_split_dock_width")]
    pub width_logical: u32,
    #[serde(default = "default_true_bool")]
    pub reserve_work_area: bool,
    pub work_area_reserved_active: bool,
    #[serde(default = "default_true_bool")]
    pub exclude_from_capture: bool,
    pub display_id: u32,
    pub dock_rect: RectArea,
    pub remaining_work_rect: RectArea,
    pub items: Vec<SplitDockItem>,
}

impl Default for SplitDockState {
    fn default() -> Self {
        Self {
            open: false,
            collapsed: false,
            edge: SplitDockEdge::Right,
            width_logical: DEFAULT_SPLIT_DOCK_LOGICAL_WIDTH,
            reserve_work_area: true,
            work_area_reserved_active: false,
            exclude_from_capture: true,
            display_id: 0,
            dock_rect: RectArea::default(),
            remaining_work_rect: RectArea::default(),
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CompareViewMode {
    #[default]
    Curtain,
    SideBySide,
    Onion,
    Diff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CompareImageSlot {
    pub label: String,
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub source_kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SplitCompareSession {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<CompareImageSlot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<CompareImageSlot>,
    pub default_mode: CompareViewMode,
    pub updated_at: u64,
}

/// Computes physical `(dock_rect, remaining_work_rect)` on either the left or right edge of
/// `work_rect`, clamping the expanded dock width to at most 50% of `work_rect.width`.
pub fn compute_split_dock_geometry(
    work_rect: RectArea,
    scale_factor: f64,
    edge: SplitDockEdge,
    width_logical: u32,
    collapsed: bool,
) -> (RectArea, RectArea) {
    let scale = if scale_factor.is_finite() {
        scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };

    if work_rect.width == 0 || work_rect.height == 0 {
        return (RectArea::default(), RectArea::default());
    }

    let dock_w_px = if collapsed {
        ((f64::from(COLLAPSED_DOCK_LOGICAL_WIDTH) * scale).round() as u32)
            .max(24)
            .min(work_rect.width)
    } else {
        let clamped_logical =
            width_logical.clamp(MIN_SPLIT_DOCK_LOGICAL_WIDTH, MAX_SPLIT_DOCK_LOGICAL_WIDTH);
        let desired_px = (f64::from(clamped_logical) * scale).round() as u32;
        let max_px = (work_rect.width / 2).max(96).min(work_rect.width);
        desired_px.clamp(96.min(work_rect.width), max_px)
    };

    let rem_w_px = work_rect.width.saturating_sub(dock_w_px);
    match edge {
        SplitDockEdge::Left => {
            let dock = RectArea {
                x: work_rect.x,
                y: work_rect.y,
                width: dock_w_px,
                height: work_rect.height,
            };
            let remaining = RectArea {
                x: work_rect.x.saturating_add(dock_w_px as i32),
                y: work_rect.y,
                width: rem_w_px,
                height: work_rect.height,
            };
            (dock, remaining)
        }
        SplitDockEdge::Right => {
            let dock_x = work_rect.x.saturating_add(rem_w_px as i32);
            let dock = RectArea {
                x: dock_x,
                y: work_rect.y,
                width: dock_w_px,
                height: work_rect.height,
            };
            let remaining = RectArea {
                x: work_rect.x,
                y: work_rect.y,
                width: rem_w_px,
                height: work_rect.height,
            };
            (dock, remaining)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_dock_geometry_handles_left_right_hidpi_cap_and_collapse() {
        let fhd = RectArea {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        // Standard 100% DPI right dock
        let (dock_r, rem_r) = compute_split_dock_geometry(fhd, 1.0, SplitDockEdge::Right, 380, false);
        assert_eq!(dock_r, RectArea { x: 1540, y: 0, width: 380, height: 1040 });
        assert_eq!(rem_r, RectArea { x: 0, y: 0, width: 1540, height: 1040 });

        // 150% DPI left dock (400 logical -> 600 physical)
        let (dock_l, rem_l) = compute_split_dock_geometry(fhd, 1.5, SplitDockEdge::Left, 400, false);
        assert_eq!(dock_l, RectArea { x: 0, y: 0, width: 600, height: 1040 });
        assert_eq!(rem_l, RectArea { x: 600, y: 0, width: 1320, height: 1040 });

        // 200% DPI 700 logical -> 1400 desired, capped safely at 50% (960px)
        let (dock_cap, rem_cap) =
            compute_split_dock_geometry(fhd, 2.0, SplitDockEdge::Right, 700, false);
        assert_eq!(dock_cap.width, 960);
        assert_eq!(rem_cap.width, 960);
        assert_eq!(dock_cap.x, 960);

        // Collapsed 32pt strip at 200% DPI -> 64px wide flush to right edge
        let (dock_col, rem_col) =
            compute_split_dock_geometry(fhd, 2.0, SplitDockEdge::Right, 380, true);
        assert_eq!(dock_col, RectArea { x: 1856, y: 0, width: 64, height: 1040 });
        assert_eq!(rem_col, RectArea { x: 0, y: 0, width: 1856, height: 1040 });
    }

    #[test]
    fn split_dtos_roundtrip_camel_case_json() {
        let cfg = SplitDockConfig::default();
        let json = serde_json::to_string(&cfg).expect("serialize SplitDockConfig");
        assert!(json.contains("\"edge\":\"right\""));
        assert!(json.contains("\"widthLogical\":380"));
        assert!(json.contains("\"reserveWorkArea\":true"));
        assert!(json.contains("\"excludeFromCapture\":true"));
        assert_eq!(
            serde_json::from_str::<SplitDockConfig>(&json).expect("decode SplitDockConfig"),
            cfg
        );

        let cmp = SplitCompareSession {
            left: Some(CompareImageSlot {
                label: "基准图 A".to_string(),
                frame_id: "f_a".to_string(),
                width: 800,
                height: 600,
                source_kind: "pin".to_string(),
            }),
            right: Some(CompareImageSlot {
                label: "对比图 B".to_string(),
                frame_id: "f_b".to_string(),
                width: 800,
                height: 600,
                source_kind: "history".to_string(),
            }),
            default_mode: CompareViewMode::SideBySide,
            updated_at: 42,
        };
        let cmp_json = serde_json::to_string(&cmp).expect("serialize SplitCompareSession");
        assert!(cmp_json.contains("\"defaultMode\":\"side_by_side\""));
        assert!(cmp_json.contains("\"sourceKind\":\"pin\""));
        assert_eq!(
            serde_json::from_str::<SplitCompareSession>(&cmp_json).expect("decode SplitCompareSession"),
            cmp
        );
    }
}
