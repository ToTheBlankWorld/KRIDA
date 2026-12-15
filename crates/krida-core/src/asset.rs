//! The venue's asset register: the peripherals the venue owns.
//!
//! An agent reports what it *sees*. The register records what the venue *has*:
//! "Mouse 12", bought on this date, assigned to PC-03. The two are deliberately
//! separate, because a peripheral can be missing, unregistered, or sitting on a
//! machine it was never assigned to, and an operator needs to tell those apart
//! before deciding whether anything was stolen.
//!
//! The link between the two is the serial number. A registered asset that
//! carries a serial is matched against the `serial:` identity tier the detection
//! engine derives (D-021), so the same physical unit is recognisable on any port
//! and on any PC. An asset without a serial is a label on a shelf: it can be
//! assigned, but the fleet cannot confirm where it is, and this module says so
//! rather than guessing.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::ids::PcId;

/// Where an asset is in its lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetState {
    /// Owned by the venue and not currently assigned to a PC.
    InStock,
    /// Expected on one specific PC.
    Assigned,
    /// No longer part of the venue's working equipment. Kept for history.
    Retired,
}

impl AssetState {
    /// Canonical wire and database code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InStock => "in_stock",
            Self::Assigned => "assigned",
            Self::Retired => "retired",
        }
    }

    /// Parses a wire code.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "in_stock" => Some(Self::InStock),
            "assigned" => Some(Self::Assigned),
            "retired" => Some(Self::Retired),
            _ => None,
        }
    }

    /// Human-readable label used in the dashboard.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::InStock => "In stock",
            Self::Assigned => "Assigned",
            Self::Retired => "Retired",
        }
    }

    /// Whether an operator may assign this asset to a PC.
    ///
    /// Retired equipment is history; reinstating it is a deliberate `restore`,
    /// not an assignment, so the audit trail shows the decision.
    #[must_use]
    pub const fn is_assignable(self) -> bool {
        !matches!(self, Self::Retired)
    }
}

impl fmt::Display for AssetState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// What the fleet currently says about a registered asset.
///
/// Derived from three facts — lifecycle state, the assignment, and where the
/// serial was last seen present — never stored. A stored copy would be a second
/// source of truth that drifts the moment a PC goes offline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetObservation {
    /// In stock and not plugged into any PC: exactly as expected.
    InStock,
    /// Assigned and seen on the PC it is assigned to.
    InPlace,
    /// Assigned but not seen on any PC.
    Missing,
    /// Seen, but on a different PC than the one it is assigned to.
    Moved,
    /// In stock yet plugged into a PC, so it was never assigned or was moved
    /// without being recorded.
    PluggedIn,
    /// Retired: no longer expected anywhere.
    Retired,
    /// No serial number, so no agent report can ever confirm it.
    Unobservable,
}

impl AssetObservation {
    /// Canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InStock => "in_stock",
            Self::InPlace => "in_place",
            Self::Missing => "missing",
            Self::Moved => "moved",
            Self::PluggedIn => "plugged_in",
            Self::Retired => "retired",
            Self::Unobservable => "unobservable",
        }
    }

    /// Human-readable label used in the dashboard.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::InStock => "In stock",
            Self::InPlace => "In place",
            Self::Missing => "Missing",
            Self::Moved => "On another PC",
            Self::PluggedIn => "Plugged in, unassigned",
            Self::Retired => "Retired",
            Self::Unobservable => "No serial",
        }
    }

    /// Whether the observation deserves an operator's attention.
    ///
    /// The dashboard sorts and colours by this, so a missing keyboard is not
    /// buried among equipment that is where it should be.
    #[must_use]
    pub const fn needs_attention(self) -> bool {
        matches!(self, Self::Missing | Self::Moved | Self::PluggedIn)
    }
}

impl fmt::Display for AssetObservation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Compares the register against the fleet.
///
/// `seen_on` is the PC whose agent currently reports the asset's serial as
/// present, or `None` when no PC does. Only one PC can be returned even if a
/// cloned serial appears twice; the caller reports that separately so the
/// ambiguity is visible rather than hidden behind whichever row sorted first.
#[must_use]
pub fn observe(
    state: AssetState,
    serial: Option<&str>,
    assigned_to: Option<PcId>,
    seen_on: Option<PcId>,
) -> AssetObservation {
    if state == AssetState::Retired {
        return AssetObservation::Retired;
    }
    if serial.is_none_or(str::is_empty) {
        // Without a serial there is nothing to match a report against, so no
        // claim about location is made in either direction.
        return AssetObservation::Unobservable;
    }
    match (assigned_to, seen_on) {
        (Some(assigned), Some(seen)) if assigned == seen => AssetObservation::InPlace,
        (Some(_), Some(_)) => AssetObservation::Moved,
        (Some(_), None) => AssetObservation::Missing,
        (None, Some(_)) => AssetObservation::PluggedIn,
        (None, None) => AssetObservation::InStock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(n: u128) -> PcId {
        PcId::from_uuid(uuid::Uuid::from_u128(n))
    }

    #[test]
    fn state_codes_round_trip() {
        for state in [
            AssetState::InStock,
            AssetState::Assigned,
            AssetState::Retired,
        ] {
            assert_eq!(AssetState::from_code(state.code()), Some(state));
        }
        assert_eq!(AssetState::from_code("lost"), None);
        assert_eq!(AssetState::from_code("InStock"), None);
    }

    #[test]
    fn observation_codes_round_trip_for_display() {
        // The codes are a wire contract; the dashboard parses them into badges.
        let codes: Vec<&str> = [
            AssetObservation::InStock,
            AssetObservation::InPlace,
            AssetObservation::Missing,
            AssetObservation::Moved,
            AssetObservation::PluggedIn,
            AssetObservation::Retired,
            AssetObservation::Unobservable,
        ]
        .iter()
        .map(|observation| observation.code())
        .collect();
        let mut unique = codes.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), codes.len(), "codes must be distinct");
        for code in codes {
            assert!(code.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        }
    }

    #[test]
    fn an_assigned_asset_that_is_present_is_in_place() {
        assert_eq!(
            observe(AssetState::Assigned, Some("KB-1"), Some(pc(1)), Some(pc(1))),
            AssetObservation::InPlace
        );
    }

    #[test]
    fn an_assigned_asset_on_another_pc_has_moved() {
        assert_eq!(
            observe(AssetState::Assigned, Some("KB-1"), Some(pc(1)), Some(pc(2))),
            AssetObservation::Moved
        );
    }

    #[test]
    fn an_assigned_asset_nobody_reports_is_missing() {
        assert_eq!(
            observe(AssetState::Assigned, Some("KB-1"), Some(pc(1)), None),
            AssetObservation::Missing
        );
    }

    #[test]
    fn stock_is_in_stock_or_plugged_in_but_never_missing() {
        assert_eq!(
            observe(AssetState::InStock, Some("KB-1"), None, None),
            AssetObservation::InStock
        );
        assert_eq!(
            observe(AssetState::InStock, Some("KB-1"), None, Some(pc(3))),
            AssetObservation::PluggedIn
        );
    }

    #[test]
    fn retired_wins_over_every_other_fact() {
        assert_eq!(
            observe(AssetState::Retired, Some("KB-1"), None, Some(pc(3))),
            AssetObservation::Retired
        );
    }

    #[test]
    fn an_asset_without_a_serial_is_never_claimed_to_be_present() {
        // An operator may register "red headset, no serial". The register must
        // not turn that into "missing" merely because it cannot be seen.
        assert_eq!(
            observe(AssetState::Assigned, None, Some(pc(1)), None),
            AssetObservation::Unobservable
        );
        assert_eq!(
            observe(AssetState::InStock, Some(""), None, None),
            AssetObservation::Unobservable
        );
    }

    #[test]
    fn only_unexpected_locations_need_attention() {
        assert!(AssetObservation::Missing.needs_attention());
        assert!(AssetObservation::Moved.needs_attention());
        assert!(AssetObservation::PluggedIn.needs_attention());
        assert!(!AssetObservation::InPlace.needs_attention());
        assert!(!AssetObservation::InStock.needs_attention());
        assert!(!AssetObservation::Retired.needs_attention());
        assert!(!AssetObservation::Unobservable.needs_attention());
    }

    #[test]
    fn retired_assets_cannot_be_assigned() {
        assert!(AssetState::InStock.is_assignable());
        assert!(AssetState::Assigned.is_assignable());
        assert!(!AssetState::Retired.is_assignable());
    }
}
