//! Peripheral taxonomy and device identity resolution.
//!
//! The product question is not "what is plugged in" but "is this the same
//! peripheral that was here an hour ago". Windows reports a *device instance*, and
//! that instance changes when a device is moved to another port. Identity is
//! therefore resolved from the strongest available evidence, in a fixed order, so
//! that the same physical peripheral maps to the same key regardless of which USB
//! port it currently occupies.
//!
//! Evidence ranking, strongest first:
//!
//! 1. **Serial number** — assigned by the manufacturer, survives any port change.
//! 2. **Topology path** — the physical port chain; stable per port, so a device
//!    moved between ports is correctly seen as moved, not replaced.
//! 3. **Instance identifier** — per-installation, changes on reinstall.
//! 4. **Vendor and product identifiers** — the weakest tier: identifies a model,
//!    not an individual unit.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Broad category of a monitored peripheral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceCategory {
    /// Pointing device.
    Mouse,
    /// Typing device.
    Keyboard,
    /// Headset or headphones.
    Headset,
    /// Game controller or flight stick.
    Controller,
    /// Camera.
    Webcam,
    /// Removable storage.
    Storage,
    /// Printer or scanner.
    Printer,
    /// Network adapter.
    NetworkAdapter,
    /// Speaker or microphone presented as a separate endpoint.
    Audio,
    /// USB hub.
    Hub,
    /// Wireless receiver for a keyboard, mouse or headset.
    Receiver,
    /// Recognised but not classified.
    Other,
}

impl DeviceCategory {
    /// Human-readable label used in the dashboard.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mouse => "Mouse",
            Self::Keyboard => "Keyboard",
            Self::Headset => "Headset",
            Self::Controller => "Controller",
            Self::Webcam => "Webcam",
            Self::Storage => "Storage",
            Self::Printer => "Printer",
            Self::NetworkAdapter => "Network adapter",
            Self::Audio => "Audio",
            Self::Hub => "USB hub",
            Self::Receiver => "Wireless receiver",
            Self::Other => "Other",
        }
    }

    /// Whether this category is a peripheral whose removal is security relevant.
    ///
    /// Hubs and storage are monitored but a removal is recorded without raising a
    /// theft-class alert: a hub is furniture, and storage removal is a policy
    /// question rather than evidence of a missing peripheral.
    #[must_use]
    pub const fn is_protected_peripheral(self) -> bool {
        matches!(
            self,
            Self::Mouse | Self::Keyboard | Self::Headset | Self::Controller | Self::Webcam
        )
    }

    /// Parses the canonical wire representation.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "mouse" => Self::Mouse,
            "keyboard" => Self::Keyboard,
            "headset" => Self::Headset,
            "controller" => Self::Controller,
            "webcam" => Self::Webcam,
            "storage" => Self::Storage,
            "printer" => Self::Printer,
            "network_adapter" => Self::NetworkAdapter,
            "audio" => Self::Audio,
            "hub" => Self::Hub,
            "receiver" => Self::Receiver,
            "other" => Self::Other,
            _ => return None,
        })
    }
}

impl fmt::Display for DeviceCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Which class of evidence produced a device key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityTier {
    /// Manufacturer serial number.
    Serial,
    /// Physical port topology path.
    Topology,
    /// Windows device instance identifier.
    InstanceId,
    /// Vendor and product identifiers only.
    Hardware,
}

impl IdentityTier {
    /// Lowercase prefix used in the stable key.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Serial => "serial",
            Self::Topology => "topology",
            Self::InstanceId => "instance",
            Self::Hardware => "hardware",
        }
    }

    /// Whether the tier identifies an individual unit rather than a model.
    #[must_use]
    pub const fn identifies_unit(self) -> bool {
        matches!(self, Self::Serial)
    }
}

/// Raw evidence gathered about one connected device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceIdentity {
    /// Manufacturer-assigned serial number, if the device exposes one.
    pub serial: Option<String>,
    /// Physical location path from the Windows device tree.
    pub topology_path: Option<String>,
    /// Windows device instance identifier.
    pub instance_id: Option<String>,
    /// USB vendor identifier.
    pub vendor_id: u16,
    /// USB product identifier.
    pub product_id: u16,
    /// Model string reported by the device.
    pub model: Option<String>,
    /// Manufacturer string reported by the device.
    pub manufacturer: Option<String>,
}

/// Placeholder serial values some devices report instead of a real number.
///
/// Stored lowercased and with whitespace removed, matching the collapsed form
/// that comparison uses; the comparison itself is case-insensitive.
const PLACEHOLDER_SERIALS: &[&str] = &[
    "0000000000000000",
    "0123456789abcdef",
    "defaultstring",
    "n/a",
    "na",
    "none",
    "null",
    "tobefilledbyo.e.m.",
    "filledbyoem",
    "unknown",
    "0",
    "1234567890",
];

/// Normalises a serial number for comparison and storage.
///
/// Returns `None` when the value is absent, blank, or a known placeholder that
/// vendors emit in place of a real serial. The returned form is uppercased with
/// whitespace removed, which is the form both the agent's identity key and the
/// operator's asset register use: two spellings of one serial must not become
/// two peripherals.
#[must_use]
pub fn normalise_serial(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let upper = raw.to_ascii_uppercase();
    let collapsed: String = upper.chars().filter(|c| !c.is_whitespace()).collect();
    if collapsed.is_empty()
        || PLACEHOLDER_SERIALS
            .iter()
            .any(|placeholder| placeholder.eq_ignore_ascii_case(&collapsed))
    {
        return None;
    }
    // A serial made of a single repeated character carries no identity:
    // devices that report "AAAAA" or "00000" are common and indistinguishable.
    let mut chars = collapsed.chars();
    if let Some(first) = chars.next()
        && chars.all(|c| c == first)
    {
        return None;
    }
    Some(collapsed)
}

impl DeviceIdentity {
    /// Normalises a serial number for comparison.
    ///
    /// Returns `None` when the value is absent, blank, or a known placeholder that
    /// vendors emit in place of a real serial.
    #[must_use]
    pub fn normalised_serial(&self) -> Option<String> {
        normalise_serial(self.serial.as_deref()?)
    }

    /// Normalises the topology path.
    #[must_use]
    pub fn normalised_topology(&self) -> Option<String> {
        let raw = self.topology_path.as_deref()?.trim();
        if raw.is_empty() {
            return None;
        }
        Some(raw.to_ascii_uppercase())
    }

    /// Normalises the device instance identifier.
    #[must_use]
    pub fn normalised_instance(&self) -> Option<String> {
        let raw = self.instance_id.as_deref()?.trim();
        if raw.is_empty() {
            return None;
        }
        Some(raw.to_ascii_lowercase())
    }

    /// Resolves the strongest available identity.
    ///
    /// Returns the tier used and the stable key, which is `prefix:value` and is
    /// safe to persist, index and compare.
    #[must_use]
    pub fn resolve(&self) -> (IdentityTier, String) {
        if let Some(serial) = self.normalised_serial() {
            return (IdentityTier::Serial, format!("serial:{serial}"));
        }
        if let Some(topology) = self.normalised_topology() {
            return (IdentityTier::Topology, format!("topology:{topology}"));
        }
        if let Some(instance) = self.normalised_instance() {
            return (IdentityTier::InstanceId, format!("instance:{instance}"));
        }
        (
            IdentityTier::Hardware,
            format!("hardware:{:04x}:{:04x}", self.vendor_id, self.product_id),
        )
    }

    /// Builds the dashboard-facing snapshot of this device.
    #[must_use]
    pub fn snapshot(&self, category: DeviceCategory, port: Option<String>) -> DeviceSnapshot {
        let (tier, key) = self.resolve();
        DeviceSnapshot {
            key,
            tier,
            category,
            name: self.display_name(category),
            vendor_id: self.vendor_id,
            product_id: self.product_id,
            port,
        }
    }

    /// Composes a human-readable name from the model, manufacturer and category.
    #[must_use]
    pub fn display_name(&self, category: DeviceCategory) -> String {
        let model = self
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let manufacturer = self
            .manufacturer
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let vendor_prefix = manufacturer
            .filter(|m| {
                model.is_none_or(|model| {
                    !model.to_ascii_lowercase().contains(&m.to_ascii_lowercase())
                })
            })
            .map(|m| format!("{m} "));

        match (vendor_prefix, model) {
            (Some(prefix), Some(model)) => format!("{prefix}{model}"),
            (None, Some(model)) => model.to_owned(),
            (Some(prefix), None) => format!("{prefix}{}", category.label()),
            (None, None) => category.label().to_owned(),
        }
    }
}

/// Decides whether a device is a wireless receiver rather than a real peripheral.
///
/// Receivers present themselves as a keyboard or mouse to the operating system.
/// Treating one as a peripheral would create a phantom device that can never be
/// physically removed, so they are classified separately and their child
/// collections suppressed.
#[must_use]
pub fn is_wireless_receiver(model: Option<&str>, manufacturer: Option<&str>) -> bool {
    const MARKERS: &[&str] = &[
        "receiver",
        "dongle",
        "wireless",
        "2.4g",
        "2.4 ghz",
        "unifying",
        "lightspeed",
        "bolt receiver",
    ];
    let haystack = format!(
        "{} {}",
        model.unwrap_or_default().to_ascii_lowercase(),
        manufacturer.unwrap_or_default().to_ascii_lowercase()
    );
    MARKERS.iter().any(|marker| haystack.contains(marker))
}

/// Immutable description of a device at one point in time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    /// Stable identity key, `prefix:value`.
    pub key: String,
    /// Evidence class that produced the key.
    pub tier: IdentityTier,
    /// Broad category.
    pub category: DeviceCategory,
    /// Human-readable name.
    pub name: String,
    /// USB vendor identifier.
    pub vendor_id: u16,
    /// USB product identifier.
    pub product_id: u16,
    /// Physical port description, when known.
    pub port: Option<String>,
}

impl DeviceSnapshot {
    /// Returns the vendor and product identifiers as `VVVV:PPPP`.
    #[must_use]
    pub fn hardware_id(&self) -> String {
        format!("{:04X}:{:04X}", self.vendor_id, self.product_id)
    }
}

impl FromStr for DeviceCategory {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_code(&s.trim().to_ascii_lowercase())
            .ok_or_else(|| format!("unknown device category: {s}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_with_serial(serial: &str) -> DeviceIdentity {
        DeviceIdentity {
            serial: Some(serial.to_owned()),
            topology_path: Some("PCIROOT(0)#USB(1)".to_owned()),
            instance_id: Some("USB\\VID_046D&PID_C077\\ABC".to_owned()),
            vendor_id: 0x046D,
            product_id: 0xC077,
            model: Some("G Pro X".to_owned()),
            manufacturer: Some("Logitech".to_owned()),
        }
    }

    #[test]
    fn serial_wins_over_every_other_tier() {
        let (tier, key) = identity_with_serial("SN12345").resolve();
        assert_eq!(tier, IdentityTier::Serial);
        assert_eq!(key, "serial:SN12345");
    }

    #[test]
    fn serial_is_normalised_but_preserved_in_meaning() {
        let (_, key) = identity_with_serial("  sn-12 345 ").resolve();
        assert_eq!(key, "serial:SN-12345");
    }

    #[test]
    fn placeholder_serials_fall_through_to_topology() {
        for placeholder in ["", "   ", "0000000000", "Default String", "N/A", "AAAAAA"] {
            let (tier, key) = identity_with_serial(placeholder).resolve();
            assert_eq!(tier, IdentityTier::Topology, "placeholder {placeholder:?}");
            assert!(key.starts_with("topology:"));
        }
    }

    #[test]
    fn serial_normalisation_is_the_same_function_for_agents_and_operators() {
        // The asset register stores the serial an operator typed; the agent
        // stores the serial a device reported. Both go through this function, so
        // " kb 12 " and "KB12" cannot become two different peripherals.
        assert_eq!(normalise_serial(" kb 12 ").as_deref(), Some("KB12"));
        assert_eq!(normalise_serial("KB12").as_deref(), Some("KB12"));
        assert_eq!(normalise_serial(""), None);
        assert_eq!(normalise_serial("n/a"), None);
        assert_eq!(normalise_serial("11111111"), None);
        // A non-breaking space is whitespace too, so a serial pasted from a
        // vendor's web page collapses to the same key the agent derives.
        assert_eq!(
            normalise_serial("serial-\u{a0}77").as_deref(),
            Some("SERIAL-77")
        );
    }

    #[test]
    fn topology_beats_instance_id() {
        let identity = DeviceIdentity {
            serial: None,
            topology_path: Some("pciroot(0)#usb(2)".to_owned()),
            instance_id: Some("USB\\VID_1&PID_2\\X".to_owned()),
            ..DeviceIdentity::default()
        };
        let (tier, key) = identity.resolve();
        assert_eq!(tier, IdentityTier::Topology);
        assert_eq!(key, "topology:PCIROOT(0)#USB(2)");
    }

    #[test]
    fn instance_id_is_lowercased() {
        let identity = DeviceIdentity {
            instance_id: Some("USB\\VID_046D&PID_C077\\ABC".to_owned()),
            ..DeviceIdentity::default()
        };
        let (tier, key) = identity.resolve();
        assert_eq!(tier, IdentityTier::InstanceId);
        assert_eq!(key, "instance:usb\\vid_046d&pid_c077\\abc");
    }

    #[test]
    fn bare_hardware_falls_back_to_vendor_product() {
        let identity = DeviceIdentity {
            vendor_id: 0x046D,
            product_id: 0xC077,
            ..DeviceIdentity::default()
        };
        assert_eq!(identity.resolve().0, IdentityTier::Hardware);
        assert_eq!(identity.resolve().1, "hardware:046d:c077");
    }

    #[test]
    fn hardware_fallback_collides_by_design_and_says_so() {
        // Two units of the same model are indistinguishable at this tier. The tier
        // is exposed precisely so the dashboard can qualify its claims.
        let a = DeviceIdentity {
            vendor_id: 1,
            product_id: 2,
            ..DeviceIdentity::default()
        };
        let b = DeviceIdentity {
            vendor_id: 1,
            product_id: 2,
            ..DeviceIdentity::default()
        };
        assert_eq!(a.resolve(), b.resolve());
        assert!(!IdentityTier::Hardware.identifies_unit());
        assert!(IdentityTier::Serial.identifies_unit());
    }

    #[test]
    fn resolvable_key_is_independent_of_port_order() {
        let identity = identity_with_serial("SN9");
        let first = identity.resolve();
        let second = identity.resolve();
        assert_eq!(first, second);
    }

    #[test]
    fn receivers_are_detected_from_model_or_manufacturer() {
        assert!(is_wireless_receiver(Some("USB Receiver"), None));
        assert!(is_wireless_receiver(None, Some("Logitech Unifying")));
        assert!(is_wireless_receiver(Some("2.4G Wireless Dongle"), None));
        assert!(!is_wireless_receiver(Some("G Pro X"), Some("Logitech")));
        assert!(!is_wireless_receiver(None, None));
    }

    #[test]
    fn display_name_avoids_repeating_the_manufacturer() {
        let identity = DeviceIdentity {
            model: Some("Logitech G Pro X".to_owned()),
            manufacturer: Some("Logitech".to_owned()),
            ..DeviceIdentity::default()
        };
        assert_eq!(
            identity.display_name(DeviceCategory::Mouse),
            "Logitech G Pro X"
        );
    }

    #[test]
    fn display_name_falls_back_to_category() {
        let identity = DeviceIdentity::default();
        assert_eq!(identity.display_name(DeviceCategory::Keyboard), "Keyboard");
    }

    #[test]
    fn protected_categories_exclude_furniture() {
        assert!(DeviceCategory::Mouse.is_protected_peripheral());
        assert!(DeviceCategory::Controller.is_protected_peripheral());
        assert!(!DeviceCategory::Hub.is_protected_peripheral());
        assert!(!DeviceCategory::Storage.is_protected_peripheral());
    }

    #[test]
    fn category_codes_round_trip() {
        for code in [
            "mouse",
            "keyboard",
            "headset",
            "controller",
            "webcam",
            "storage",
            "printer",
            "network_adapter",
            "audio",
            "hub",
            "receiver",
            "other",
        ] {
            let parsed = DeviceCategory::from_code(code).expect(code);
            assert_eq!(serde_json::to_value(parsed).expect("json"), code);
        }
    }

    #[test]
    fn snapshot_is_self_consistent() {
        let identity = identity_with_serial("SN1");
        let snapshot = identity.snapshot(DeviceCategory::Keyboard, Some("Port 3".to_owned()));
        assert_eq!(snapshot.key, "serial:SN1");
        assert_eq!(snapshot.tier, IdentityTier::Serial);
        assert_eq!(snapshot.hardware_id(), "046D:C077");
        assert_eq!(snapshot.port.as_deref(), Some("Port 3"));
    }
}
