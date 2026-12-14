//! Declarative device inventory: what the platform reports about a device.
//!
//! This module is the boundary between the platform layer and the reasoning in
//! [`crate::classify`] and [`crate::device`]. The Windows enumerator produces
//! these values; everything downstream consumes them and has no idea whether
//! they came from SetupAPI, a text dump taken on a support call, or a fixture.
//!
//! Two consequences shape the design. First, the type is *declarative*: it only
//! describes a device, so a bug in the classifier is reproducible from a saved
//! inventory file without any hardware. Second, parsing is separated from
//! acquisition: [`parse_pnputil`] turns the documented text output of
//! `pnputil /enum-devices` into inventory rows, which means the parser can be
//! fuzzed on any operating system even though the product only ships on Windows.
//!
//! Values arriving from a device are untrusted. A vendor controls its own
//! strings, so property parsing is bounded ([`MAX_PROPERTY_VALUES`],
//! [`MAX_VALUE_BYTES`]) and never allocates in proportion to an attacker-chosen
//! length.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Maximum number of values retained for one multi-valued property.
///
/// Hardware ID lists are short by specification; a device that reports
/// thousands of them is either broken or hostile, and either way the extra
/// values carry no information.
pub const MAX_PROPERTY_VALUES: usize = 32;

/// Maximum UTF-8 length retained for one property value.
///
/// Windows device property strings are far shorter than this; the bound exists
/// so a malformed dump cannot drive a large allocation.
pub const MAX_VALUE_BYTES: usize = 512;

/// Maximum number of properties retained for one device.
pub const MAX_PROPERTIES: usize = 64;

/// Why a property could not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Truncated {
    /// The property the limit applied to.
    pub property: &'static str,
    /// The limit that was exceeded.
    pub limit: usize,
}

impl fmt::Display for Truncated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} exceeded {} units", self.property, self.limit)
    }
}

/// Clamps an untrusted string to [`MAX_VALUE_BYTES`] on a character boundary.
///
/// Truncation is by characters, never by bytes: slicing a multi-byte character
/// in half would produce invalid UTF-8 and panic in a later `&str` operation.
#[must_use]
pub fn bounded_value(raw: &str) -> (&str, Option<Truncated>) {
    if raw.len() <= MAX_VALUE_BYTES {
        return (raw, None);
    }
    let mut end = MAX_VALUE_BYTES;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    (
        &raw[..end],
        Some(Truncated {
            property: "value",
            limit: MAX_VALUE_BYTES,
        }),
    )
}

/// The properties of one device, as reported by the platform.
///
/// Kept as a map keyed by canonical property name rather than as a struct of
/// optional fields, because the set of properties a device reports varies by
/// bus, driver and vendor, and an unknown property must not be an error: the
/// device is still monitored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceProperties {
    values: BTreeMap<String, Vec<String>>,
}

impl DeviceProperties {
    /// Inserts or replaces a property, applying the retention bounds.
    ///
    /// Returns which limit shortened the value, so the caller can record the
    /// fact instead of silently reporting a partial name as if it were whole.
    pub fn insert<I, S>(&mut self, name: &str, values: I) -> Option<Truncated>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut truncated = None;
        if self.values.len() >= MAX_PROPERTIES && !self.values.contains_key(name) {
            return Some(Truncated {
                property: "properties",
                limit: MAX_PROPERTIES,
            });
        }
        let mut kept: Vec<String> = Vec::new();
        for value in values {
            if kept.len() == MAX_PROPERTY_VALUES {
                truncated = Some(Truncated {
                    property: "values",
                    limit: MAX_PROPERTY_VALUES,
                });
                break;
            }
            let (value, cut) = bounded_value(value.as_ref());
            truncated = truncated.or(cut);
            kept.push(value.to_owned());
        }
        self.values.insert(name.to_owned(), kept);
        truncated
    }

    /// Returns the first value of a property.
    #[must_use]
    pub fn first(&self, name: &str) -> Option<&str> {
        self.values
            .get(name)
            .and_then(|values| values.first())
            .map(String::as_str)
            .filter(|value| !value.trim().is_empty())
    }

    /// Returns every value of a property.
    #[must_use]
    pub fn all(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }

    /// Returns whether the property was reported at all.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// Number of properties retained.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether no property was reported.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// One device as the platform reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRecord {
    /// Windows device instance identifier, for example
    /// `USB\\VID_046D&PID_C077\\5&2A1B4C3D&0&2`.
    pub instance_id: String,
    /// Driver class name such as `HIDClass`, `Camera` or `USB`.
    pub class: Option<String>,
    /// Class GUID, lowercase without braces.
    pub class_guid: Option<String>,
    /// Enumerator, `USB`, `HID`, `BTHENUM`, `SWD`, `ROOT`.
    pub enumerator: Option<String>,
    /// Whether the device is currently present and started.
    pub present: bool,
    /// Driver service name.
    pub service: Option<String>,
    /// Every reported property.
    pub properties: DeviceProperties,
}

impl DeviceRecord {
    /// Builds a record with only an instance identifier.
    #[must_use]
    pub fn new(instance_id: impl Into<String>) -> Self {
        Self {
            instance_id: instance_id.into(),
            ..Self::default()
        }
    }

    /// Builds a complete record.
    #[must_use]
    pub fn with_class(
        instance_id: impl Into<String>,
        class: impl Into<String>,
        enumerator: impl Into<String>,
        present: bool,
    ) -> Self {
        Self {
            instance_id: instance_id.into(),
            class: Some(class.into()),
            enumerator: Some(enumerator.into()),
            present,
            ..Self::default()
        }
    }

    /// Returns the instance identifier lowercased and trimmed.
    #[must_use]
    pub fn normalised_instance_id(&self) -> String {
        self.instance_id.trim().to_ascii_lowercase()
    }

    /// Returns the parent instance identifier, when the platform reports one.
    #[must_use]
    pub fn parent(&self) -> Option<&str> {
        self.properties.first(PROP_PARENT)
    }

    /// Returns the child instance identifiers.
    #[must_use]
    pub fn children(&self) -> &[String] {
        self.properties.all(PROP_CHILDREN)
    }

    /// Returns the interface number for a composite child, parsed from the `MI_`
    /// segment of its instance identifier.
    #[must_use]
    pub fn interface_number(&self) -> Option<u8> {
        interface_number(&self.instance_id)
    }
}

/// Extracts the `MI_nn` interface number from an instance identifier.
///
/// Windows encodes the interface of a composite device in the identifier, for
/// example `USB\\VID_046D&PID_094C&MI_00\\...`. An identifier without a decimal
/// is an interface number by definition: hexadecimal segments appear only after
/// the instance separator, never in the `MI_` position.
#[must_use]
pub fn interface_number(instance_id: &str) -> Option<u8> {
    let upper = instance_id.to_ascii_uppercase();
    let start = upper.find("&MI_")? + 4;
    let rest = &upper[start..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 3 {
        return None;
    }
    digits.parse().ok()
}

/// Extracts the vendor and product identifiers from an instance identifier.
#[must_use]
pub fn vendor_product(instance_id: &str) -> (Option<u16>, Option<u16>) {
    let upper = instance_id.to_ascii_uppercase();
    (hex_after(&upper, "VID_"), hex_after(&upper, "PID_"))
}

/// Extracts a manufacturer-assigned USB serial number from an instance
/// identifier.
///
/// Windows builds a USB instance identifier as
/// `USB\VID_046D&PID_C547\<instance>`. When the device reports a serial
/// descriptor, `<instance>` is that serial (`3F9A21C0`). When it does not,
/// Windows synthesises a location-derived value from the port chain
/// (`5&2A1B4C3D&0&2`). Only the first form identifies a unit, so the
/// location-derived form is rejected rather than mistaken for a serial — two
/// identical mice would otherwise share one key and hide a theft.
///
/// Non-USB enumerators are not parsed: a Bluetooth address or an ACPI device
/// identifier is not a USB serial descriptor, and the identity tiers handle
/// them through topology or instance identity instead.
#[must_use]
pub fn serial_from_instance_id(instance_id: &str) -> Option<&str> {
    let mut parts = instance_id.split('\\');
    let enumerator = parts.next()?;
    let _hardware = parts.next()?;
    let instance = parts.next()?;
    if !enumerator.eq_ignore_ascii_case("USB")
        || instance.is_empty()
        || instance.contains("&MI_")
        || is_location_instance(instance)
    {
        return None;
    }
    Some(instance)
}

/// Whether an instance segment is a Windows location path rather than a serial.
///
/// The synthesised form is at least three `&`-separated fields where the first
/// and last are decimal, for example `5&2A1B4C3D&0&2`.
fn is_location_instance(instance: &str) -> bool {
    let fields: Vec<&str> = instance.split('&').collect();
    fields.len() >= 3
        && fields[0]
            .chars()
            .all(|character| character.is_ascii_digit())
        && fields
            .last()
            .is_some_and(|last| last.chars().all(|character| character.is_ascii_digit()))
}

fn hex_after(haystack: &str, marker: &str) -> Option<u16> {
    let start = haystack.find(marker)? + marker.len();
    let digits: String = haystack[start..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .take(4)
        .collect();
    if digits.len() != 4 {
        return None;
    }
    u16::from_str_radix(&digits, 16).ok()
}

/// Property name: parent instance identifier.
pub const PROP_PARENT: &str = "DEVPKEY_Device_Parent";
/// Property name: child instance identifiers.
pub const PROP_CHILDREN: &str = "DEVPKEY_Device_Children";
/// Property name: hardware identifiers.
pub const PROP_HARDWARE_IDS: &str = "DEVPKEY_Device_HardwareIds";
/// Property name: compatible identifiers.
pub const PROP_COMPATIBLE_IDS: &str = "DEVPKEY_Device_CompatibleIds";
/// Property name: device description.
pub const PROP_DEVICE_DESC: &str = "DEVPKEY_Device_DeviceDesc";
/// Property name: friendly name, usually the vendor's marketing name.
pub const PROP_FRIENDLY_NAME: &str = "DEVPKEY_Device_FriendlyName";
/// Property name: bus-reported description.
pub const PROP_BUS_DESC: &str = "DEVPKEY_Device_BusReportedDeviceDesc";
/// Property name: manufacturer.
pub const PROP_MANUFACTURER: &str = "DEVPKEY_Device_Manufacturer";
/// Property name: location path, for example `PCIROOT(0)#USB(4)`.
pub const PROP_LOCATION_PATHS: &str = "DEVPKEY_Device_LocationPaths";
/// Property name: port and hub, for example `Port_#0004.Hub_#0001`.
pub const PROP_LOCATION_INFO: &str = "DEVPKEY_Device_LocationInfo";
/// Property name: serial number.
pub const PROP_SERIAL: &str = "DEVPKEY_Device_Serial";
/// Property name: device instance identifier.
pub const PROP_INSTANCE_ID: &str = "DEVPKEY_Device_InstanceId";
/// Property name: devnode status bitmask.
pub const PROP_DEVNODE_STATUS: &str = "DEVPKEY_Device_DevNodeStatus";

/// Devnode status bit: the device has a problem.
pub const DN_HAS_PROBLEM: u32 = 0x0000_0400;
/// Devnode status bit: the driver is not loaded.
pub const DN_DRIVER_LOADED: u32 = 0x0000_0002;

const INSTANCE_ID_PREFIX: &str = "Instance ID:";

/// Parses the documented text output of `pnputil /enum-devices`.
///
/// The format is stable across supported Windows versions and is the same one
/// an operator can save from a support call, which is why it is the fallback
/// acquisition path when SetupAPI is unavailable or when replaying a field
/// report. The parser is total: unrecognised lines are ignored rather than
/// rejected, because a newer Windows build adding a property must not stop the
/// agent from starting.
#[must_use]
pub fn parse_pnputil(output: &str) -> Vec<DeviceRecord> {
    let mut records: Vec<DeviceRecord> = Vec::new();
    let mut current: Option<DeviceRecord> = None;
    let mut property: Option<String> = None;
    let mut property_values: Vec<String> = Vec::new();

    // Writes the open property into its device and closes it. Called whenever a
    // new device, a new property, or the end of the dump ends the block.
    fn flush(record: &mut DeviceRecord, name: &mut Option<String>, values: &mut Vec<String>) {
        let Some(name) = name.take() else {
            return;
        };
        if !values.is_empty() {
            record
                .properties
                .insert(&name, values.iter().map(String::as_str));
        }
        values.clear();
    }

    fn push_done(done: DeviceRecord, out: &mut Vec<DeviceRecord>) {
        if !done.instance_id.trim().is_empty() {
            out.push(done);
        }
    }

    fn header_name(line: &str) -> Option<String> {
        // `DEVPKEY_Device_HardwareIds [String List]:`
        if !line.starts_with("DEVPKEY_") {
            return None;
        }
        let end = line.find(" [")?;
        Some(line[..end].to_owned())
    }

    for raw_line in output.lines() {
        // Trailing whitespace is insignificant; leading whitespace marks a
        // value line belonging to the property opened above it.
        let line = raw_line.trim_end();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("Microsoft PnP Utility") {
            continue;
        }

        let Some(record) = current.as_mut() else {
            // A device starts only at an instance identifier; anything before
            // one is the utility banner or noise.
            if let Some(rest) = instance_value(trimmed) {
                current = Some(DeviceRecord::new(rest));
            }
            continue;
        };

        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(name) = header_name(trimmed) {
                flush(record, &mut property, &mut property_values);
                property = Some(name);
            } else if property.is_some() && property_values.len() < MAX_PROPERTY_VALUES {
                property_values.push(trimmed.to_owned());
            }
            continue;
        }

        flush(record, &mut property, &mut property_values);

        // A new device starts here, so the previous one is complete.
        if let Some(rest) = instance_value(trimmed) {
            let done = current.take().expect("current device checked above");
            push_done(done, &mut records);
            current = Some(DeviceRecord::new(rest.trim()));
            continue;
        }

        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            k if k.eq_ignore_ascii_case("Class Name") => record.class = Some(value.to_owned()),
            k if k.eq_ignore_ascii_case("Class GUID") => {
                record.class_guid = Some(value.trim_matches(['{', '}']).to_ascii_lowercase());
            }
            k if k.eq_ignore_ascii_case("Status") => record.present = status_is_started(value),
            k if k.eq_ignore_ascii_case("Driver Name") => record.service = Some(value.to_owned()),
            _ => {}
        }
    }

    if let Some(mut done) = current.take() {
        flush(&mut done, &mut property, &mut property_values);
        push_done(done, &mut records);
    }

    for record in &mut records {
        if record.enumerator.is_none() {
            record.enumerator = record
                .instance_id
                .split('\\')
                .next()
                .filter(|segment| !segment.is_empty())
                .map(str::to_ascii_uppercase);
        }
    }

    records
}

/// Returns the value of an `Instance ID:` line, if the line is one.
///
/// Matching is case-insensitive because the utility's capitalisation has
/// varied across Windows builds, and the prefix is compared on a character
/// boundary so a non-ASCII line can never split a character.
fn instance_value(line: &str) -> Option<&str> {
    let prefix_len = INSTANCE_ID_PREFIX.len();
    if line.len() <= prefix_len {
        return None;
    }
    let (head, rest) = line.split_at(prefix_len);
    head.eq_ignore_ascii_case(INSTANCE_ID_PREFIX)
        .then(|| rest.trim())
        .filter(|value| !value.is_empty())
}

fn status_is_started(status: &str) -> bool {
    status.trim().eq_ignore_ascii_case("Started")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Microsoft PnP Utility\r\n\r\nInstance ID:                USB\\VID_046D&PID_094C\\4F2A9C11\r\nDevice Description:         USB Composite Device\r\nClass Name:                 USB\r\nClass GUID:                 {36fc9e60-c465-11cf-8056-444553540000}\r\nManufacturer Name:          (Standard USB Host Controller)\r\nStatus:                     Started\r\nDriver Name:                usb.inf\r\nProperties:\r\n    DEVPKEY_Device_HardwareIds [String List]:\r\n        USB\\VID_046D&PID_094C&REV_9915\r\n        USB\\VID_046D&PID_094C\r\n    DEVPKEY_Device_Children [String List]:\r\n        USB\\VID_046D&PID_094C&MI_00\\6&354ae296&0&0000\r\n        USB\\VID_046D&PID_094C&MI_02\\6&354ae296&0&0002\r\n    DEVPKEY_Device_Parent [String]:\r\n        USB\\ROOT_HUB30\\4&245175cc&0&0\r\n    DEVPKEY_Device_LocationPaths [String List]:\r\n        PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(4)\r\n\r\nInstance ID:                USB\\VID_04CA&PID_00BD&MI_01\\6&4ad9697&0&0001\r\nClass Name:                 HIDClass\r\nStatus:                     Disconnected\r\n";

    #[test]
    fn parses_each_device_block() {
        let records = parse_pnputil(SAMPLE);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].instance_id, "USB\\VID_046D&PID_094C\\4F2A9C11");
        assert_eq!(records[0].class.as_deref(), Some("USB"));
        assert!(records[0].present);
        assert_eq!(records[1].class.as_deref(), Some("HIDClass"));
        assert!(!records[1].present);
    }

    #[test]
    fn parses_multi_valued_properties() {
        let records = parse_pnputil(SAMPLE);
        let device = &records[0];
        assert_eq!(device.children().len(), 2);
        assert_eq!(
            device.properties.all(PROP_HARDWARE_IDS),
            ["USB\\VID_046D&PID_094C&REV_9915", "USB\\VID_046D&PID_094C"]
        );
        assert_eq!(device.parent(), Some("USB\\ROOT_HUB30\\4&245175cc&0&0"));
    }

    #[test]
    fn instance_id_values_are_not_split_across_lines() {
        // A value such as `PCIROOT(0)#...` contains no colon, but a description
        // can contain one. Indented lines are always values.
        let text = "Instance ID: USB\\A\nProperties:\n    DEVPKEY_Device_DeviceDesc [String]:\n        HDMI: Splitter\n";
        let records = parse_pnputil(text);
        assert_eq!(
            records[0].properties.first(PROP_DEVICE_DESC),
            Some("HDMI: Splitter")
        );
    }

    #[test]
    fn empty_and_garbage_input_yields_no_devices() {
        assert!(parse_pnputil("").is_empty());
        assert!(parse_pnputil("\u{0}\u{1}garbage\n&&&&").is_empty());
        assert!(parse_pnputil("Instance ID:\n").is_empty());
    }

    #[test]
    fn unknown_lines_do_not_stop_the_parser() {
        let text =
            "Instance ID: USB\\A\nSome Future Field: value\n    unexplained\nStatus: Started\n";
        let records = parse_pnputil(text);
        assert_eq!(records.len(), 1);
        assert!(records[0].present);
    }

    #[test]
    fn interface_number_is_read_from_composite_children() {
        assert_eq!(
            interface_number("USB\\VID_046D&PID_094C&MI_02\\6&354ae296&0&0002"),
            Some(2)
        );
        assert_eq!(interface_number("USB\\VID_046D&PID_094C\\2621"), None);
        assert_eq!(interface_number("USB\\A&MI_XYZ"), None);
        assert_eq!(interface_number("&MI_1234"), None);
    }

    #[test]
    fn vendor_and_product_are_hex_parsed() {
        assert_eq!(
            vendor_product("USB\\VID_046D&PID_094C\\X"),
            (Some(0x046D), Some(0x094C))
        );
        assert_eq!(vendor_product("BTHENUM\\{0000}"), (None, None));
        assert_eq!(
            vendor_product("USB\\VID_ZZZZ&PID_094C\\X"),
            (None, Some(0x094C))
        );
    }

    #[test]
    fn a_usb_serial_is_recognised_in_the_instance_identifier() {
        assert_eq!(
            serial_from_instance_id("USB\\VID_046D&PID_C547\\3F9A21C0"),
            Some("3F9A21C0")
        );
        assert_eq!(
            serial_from_instance_id("USB\\VID_046D&PID_C547\\4F2A9C11"),
            Some("4F2A9C11")
        );
    }

    #[test]
    fn a_port_derived_instance_segment_is_not_a_serial() {
        // Windows synthesises this from the port chain when no descriptor exists.
        assert_eq!(
            serial_from_instance_id("USB\\VID_046D&PID_C547\\5&2A1B4C3D&0&2"),
            None
        );
        assert_eq!(
            serial_from_instance_id("USB\\VID_046D&PID_C094&MI_00\\6&354AE296&0&0000"),
            None
        );
    }

    #[test]
    fn only_usb_instance_identifiers_carry_a_usb_serial() {
        assert_eq!(serial_from_instance_id("HID\\VID_1&PID_2\\A"), None);
        assert_eq!(serial_from_instance_id("BTHENUM\\{0000}\\8&1"), None);
        assert_eq!(serial_from_instance_id("USB\\VID_1&PID_2"), None);
        assert_eq!(serial_from_instance_id("USB\\VID_1&PID_2\\"), None);
    }

    #[test]
    fn oversized_values_are_truncated_on_a_character_boundary() {
        let long = "é".repeat(MAX_VALUE_BYTES);
        let (cut, truncated) = bounded_value(&long);
        assert!(truncated.is_some());
        assert!(cut.len() <= MAX_VALUE_BYTES);
        assert_eq!(cut.chars().count() * 2, cut.len());
    }

    #[test]
    fn value_lists_are_bounded() {
        let mut properties = DeviceProperties::default();
        let values: Vec<String> = (0..MAX_PROPERTY_VALUES + 5)
            .map(|i| i.to_string())
            .collect();
        let truncated = properties.insert("x", values).expect("truncated");
        assert_eq!(truncated.limit, MAX_PROPERTY_VALUES);
        assert_eq!(properties.all("x").len(), MAX_PROPERTY_VALUES);
    }

    #[test]
    fn property_count_is_bounded() {
        let mut properties = DeviceProperties::default();
        for index in 0..MAX_PROPERTIES {
            assert!(properties.insert(&format!("p{index}"), ["v"]).is_none());
        }
        assert!(properties.insert("overflow", ["v"]).is_some());
        assert_eq!(properties.len(), MAX_PROPERTIES);
    }

    #[test]
    fn blank_values_are_not_returned_as_first() {
        let mut properties = DeviceProperties::default();
        properties.insert("x", ["   "]);
        assert_eq!(properties.first("x"), None);
        assert!(properties.contains("x"));
    }
}
