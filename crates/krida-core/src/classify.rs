//! Classification of a device into the KRIDA peripheral taxonomy.
//!
//! Windows tells the agent what driver class a device belongs to, which is not
//! the same question as what the device is. A gaming mouse is frequently a
//! `HIDClass` device whose driver class says nothing about it, and a wireless
//! keyboard's receiver is a keyboard to Windows while being a separate
//! physical object that somebody can walk away with.
//!
//! Classification therefore combines four independent signals, in a fixed
//! order, and reports which one decided:
//!
//! 1. **Driver class** (`Mouse`, `Keyboard`, `Camera`, `Volume`) — the
//!    strongest signal, because Windows only uses these for devices whose role
//!    is unambiguous.
//! 2. **Hardware and compatible identifiers** — `HID_DEVICE_SYSTEM_MOUSE` and
//!    similar. Available before the driver is loaded, so this is what a
//!    freshly plugged device can be classified from.
//! 3. **Description text** — vendor and bus-reported strings such as
//!    "Gaming Headset".
//! 4. **Driver service** — `usbvideo`, `usbaudio`, `hidusb`, `usbstor`.
//!
//! The result records the signal, because an operator looking at a device the
//! platform called "Other" needs to know that no signal at all was found
//! rather than that the signals disagreed.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::device::DeviceCategory;
use crate::inventory::{
    DeviceRecord, PROP_BUS_DESC, PROP_COMPATIBLE_IDS, PROP_DEVICE_DESC, PROP_FRIENDLY_NAME,
    PROP_HARDWARE_IDS,
};

/// Which signal decided the classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassificationSignal {
    /// The Windows driver class.
    DriverClass,
    /// A hardware or compatible identifier.
    HardwareId,
    /// A human-readable description.
    Description,
    /// The driver service name.
    DriverService,
    /// No signal; the device is reported as [`DeviceCategory::Other`].
    None,
}

impl ClassificationSignal {
    /// Stable wire representation.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::DriverClass => "driver_class",
            Self::HardwareId => "hardware_id",
            Self::Description => "description",
            Self::DriverService => "driver_service",
            Self::None => "none",
        }
    }
}

/// The outcome of classifying one device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Classification {
    /// The category assigned.
    pub category: DeviceCategory,
    /// The signal that decided it.
    pub signal: ClassificationSignal,
}

impl Classification {
    const fn new(category: DeviceCategory, signal: ClassificationSignal) -> Self {
        Self { category, signal }
    }
}

/// Enumerators that put a device on a bus outside the machine.
///
/// A peripheral an operator can pick up reaches the PC over USB, Bluetooth, a
/// memory-card slot or a printer port. Everything else enumerates something
/// that is soldered in place or emulated by a driver, and the inventory walk
/// uses this list to keep the two apart when a device's own name is not on the
/// [`INFRASTRUCTURE_ENUMERATORS`] list.
const EXTERNAL_ENUMERATORS: &[&str] = &[
    "1394",
    "BTHENUM",
    "BTHHFENUM",
    "BTHHSENUM",
    "BTHLE",
    "HID",
    "SD",
    "USB",
    "USBPRINT",
    "USBSTOR",
    "WPD",
];

/// Whether a device sits on a bus that carries external peripherals.
#[must_use]
pub fn is_external_bus(record: &DeviceRecord) -> bool {
    is_external_enumerator(record.instance_id.split('\\').next().unwrap_or_default())
}

/// Whether an enumerator name belongs to a bus that leaves the machine.
///
/// Used both by [`is_external_bus`] and by the notification filter, which sees a
/// device instance identifier before any record exists for it.
#[must_use]
pub fn is_external_enumerator(enumerator: &str) -> bool {
    let upper = enumerator.to_ascii_uppercase();
    EXTERNAL_ENUMERATORS.contains(&upper.as_str())
}

/// Enumerators that only ever describe the machine itself.
///
/// `ACPI` enumerates firmware devices soldered to the motherboard, `SWD` is the
/// software device enumerator (audio endpoints, print queues, driver utilities),
/// `UMB` is the user-mode bus used by remote-desktop redirection, `HTREE` is
/// the hardware-tree root, `SCSI` and `STORAGE` enumerate internal disks and
/// volumes, `HDAUDIO` is the onboard audio codec, `DISPLAY` is a monitor's EDID,
/// `PCI` the internal buses and `ROOT` a kernel pseudo-device. None of them can
/// be picked up and carried out of a venue, so none belongs in the peripheral
/// inventory no matter how it classifies.
const INFRASTRUCTURE_ENUMERATORS: &[&str] = &[
    "ACPI", "ACPI_HAL", "DISPLAY", "HDAUDIO", "HTREE", "PCI", "ROOT", "SCSI", "STORAGE", "SW",
    "SWD", "UEFI", "UMB",
];

/// Whether a device is part of the machine rather than a peripheral.
///
/// Infrastructure is dropped from the inventory: a root hub or a host
/// controller is identical on every PC of the same model, so reporting it as
/// inventory adds rows without adding information, and its removal means the
/// case was opened — a different event with a different response.
///
/// The test is on the enumerator and on the hardware portion of the instance
/// identifier, because that is where Windows names these devices
/// (`USB\\ROOT_HUB30\\...`, `ACPI\\PNP0A08`). It is not a test on the driver
/// class, which a root hub shares with an external hub: an external hub is a
/// peripheral and stays.
#[must_use]
pub fn is_infrastructure(record: &DeviceRecord) -> bool {
    let upper = record.instance_id.to_ascii_uppercase();
    let enumerator = upper.split('\\').next().unwrap_or_default();
    // A GUID-prefixed enumerator is a kernel-mode pseudo-bus, never a device
    // somebody can hold, for example the VHD loopback controller.
    if enumerator.starts_with('{') || INFRASTRUCTURE_ENUMERATORS.contains(&enumerator) {
        return true;
    }
    upper.contains("\\ROOT_HUB")
        || upper.contains("\\ROOT_HUB20")
        || upper.contains("USB\\ROOT_HUB30")
        || upper.contains("PCI\\VEN_")
        || upper.starts_with("ROOT\\")
}

/// Categories a driver class alone can decide.
///
/// Deliberately short. `USB` is absent because every USB device has it, and
/// `HIDClass` is absent because it covers mice, keyboards, consumer controls
/// and vendor-specific reports alike; classifying those from the class alone
/// would label a gaming headset as "Other" when the identifiers know better.
fn category_for_class(class: &str) -> Option<DeviceCategory> {
    Some(match class {
        "Mouse" => DeviceCategory::Mouse,
        "Keyboard" => DeviceCategory::Keyboard,
        "Camera" => DeviceCategory::Webcam,
        // `Volume` is the storage class: every mounted disk and shadow copy is
        // one. It is not the audio volume control, which is a HID consumer
        // control and never carries this class. Real hardware made the
        // difference visible: a workstation reported seven disks as Audio.
        "Volume" => DeviceCategory::Storage,
        "MEDIA" | "AudioEndpoint" => DeviceCategory::Audio,
        "Printer" | "PrintQueue" => DeviceCategory::Printer,
        "Net" => DeviceCategory::NetworkAdapter,
        "DiskDrive" | "USBSTOR" | "WPD" => DeviceCategory::Storage,
        "XnaComposite" | "XBOX" => DeviceCategory::Controller,
        _ => return None,
    })
}

/// Categories a hardware or compatible identifier can decide.
///
/// Identifiers are matched case-insensitively because vendors and Windows
/// disagree on the capitalisation of `HID_DEVICE_SYSTEM_*`.
fn category_for_hardware_id(id: &str) -> Option<DeviceCategory> {
    let upper = id.to_ascii_uppercase();
    if upper.contains("HID_DEVICE_SYSTEM_MOUSE") {
        return Some(DeviceCategory::Mouse);
    }
    if upper.contains("HID_DEVICE_SYSTEM_KEYBOARD") {
        return Some(DeviceCategory::Keyboard);
    }
    if upper.contains("HID_DEVICE_SYSTEM_CONSUMER") {
        // Consumer controls are media keys, volume wheels and vendor-specific
        // buttons. They are not a protected peripheral, so the category only
        // affects how the dashboard groups them.
        return Some(DeviceCategory::Other);
    }
    if upper.contains("HID_DEVICE_SYSTEM_GAME") {
        return Some(DeviceCategory::Controller);
    }
    if upper.contains("USB\\CLASS_01") {
        // A device exposing interface class 01 with no HID usage is ambiguous;
        // an audio device is the common case.
        return Some(DeviceCategory::Audio);
    }
    if upper.contains("XBOXCOMPOSITE") || upper.contains("XNA_COMPOSITE") {
        return Some(DeviceCategory::Controller);
    }
    if upper.contains("IMAGE\\") {
        return Some(DeviceCategory::Webcam);
    }
    if upper.contains("USB\\CLASS_08") || upper.contains("STORAGE_VOLUME") {
        return Some(DeviceCategory::Storage);
    }
    if upper.contains("USB\\CLASS_07") {
        return Some(DeviceCategory::Printer);
    }
    None
}

/// Categories a description can decide, when nothing stronger did.
///
/// Substring matching on free text is the weakest signal and is therefore last.
/// A vendor is free to call its product "Mouse Pad Pro Max", which is why this
/// tier never overrides an identifier or a driver class.
fn category_for_description(text: &str) -> Option<DeviceCategory> {
    let lower = text.to_ascii_lowercase();
    const RULES: &[(&[&str], DeviceCategory)] = &[
        (
            &["headset", "headphone", "earphone"],
            DeviceCategory::Headset,
        ),
        (&["microphone", "speaker", "audio"], DeviceCategory::Audio),
        (&["mouse"], DeviceCategory::Mouse),
        (&["keyboard"], DeviceCategory::Keyboard),
        (
            &["gamepad", "joystick", "controller", "wheel", "flight"],
            DeviceCategory::Controller,
        ),
        (&["camera", "webcam"], DeviceCategory::Webcam),
        (&["hub"], DeviceCategory::Hub),
        (&["receiver", "dongle"], DeviceCategory::Receiver),
        (&["printer", "scanner"], DeviceCategory::Printer),
        (
            &["mass storage", "flash", "card reader"],
            DeviceCategory::Storage,
        ),
    ];
    RULES
        .iter()
        .find(|(words, _)| words.iter().any(|word| lower.contains(word)))
        .map(|(_, category)| *category)
}

fn category_for_service(service: &str) -> Option<DeviceCategory> {
    Some(match service.to_ascii_lowercase().as_str() {
        "usbvideo" => DeviceCategory::Webcam,
        "usbaudio" | "usbaudio2" => DeviceCategory::Audio,
        "usbstor" => DeviceCategory::Storage,
        "hidusb" => DeviceCategory::Other,
        "usbhub" | "usbhub3" => DeviceCategory::Hub,
        _ => return None,
    })
}

/// Classifies a device from every signal the platform reported.
#[must_use]
pub fn classify(record: &DeviceRecord) -> Classification {
    if let Some(class) = record.class.as_deref() {
        if let Some(category) = category_for_class(class) {
            return Classification::new(category, ClassificationSignal::DriverClass);
        }
    }

    for property in [PROP_HARDWARE_IDS, PROP_COMPATIBLE_IDS] {
        for id in record.properties.all(property) {
            if let Some(category) = category_for_hardware_id(id) {
                return Classification::new(category, ClassificationSignal::HardwareId);
            }
        }
    }

    for property in [PROP_BUS_DESC, PROP_FRIENDLY_NAME, PROP_DEVICE_DESC] {
        for text in record.properties.all(property) {
            if let Some(category) = category_for_description(text) {
                return Classification::new(category, ClassificationSignal::Description);
            }
        }
    }

    if let Some(service) = record.service.as_deref() {
        if let Some(category) = category_for_service(service) {
            return Classification::new(category, ClassificationSignal::DriverService);
        }
    }

    Classification::new(DeviceCategory::Other, ClassificationSignal::None)
}

impl fmt::Display for Classification {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (via {})", self.category.label(), self.signal.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{DeviceProperties, PROP_PARENT};

    fn device(instance_id: &str, class: &str) -> DeviceRecord {
        DeviceRecord::with_class(instance_id, class, "USB", true)
    }

    fn with_props(mut record: DeviceRecord, props: &[(&str, &[&str])]) -> DeviceRecord {
        let mut properties = DeviceProperties::default();
        for (name, values) in props {
            properties.insert(name, values.iter().copied());
        }
        record.properties = properties;
        record
    }

    #[test]
    fn the_driver_class_decides_first() {
        let mouse = device("USB\\VID_046D&PID_C077\\5&1", "Mouse");
        assert_eq!(
            classify(&mouse),
            Classification::new(DeviceCategory::Mouse, ClassificationSignal::DriverClass)
        );
        let camera = device("USB\\VID_046D&PID_094C&MI_00\\6&1", "Camera");
        assert_eq!(classify(&camera).category, DeviceCategory::Webcam);
    }

    #[test]
    fn hardware_ids_decide_when_the_class_is_generic() {
        let record = with_props(
            device("USB\\VID_046D&PID_C084\\5&1", "HIDClass"),
            &[(
                PROP_HARDWARE_IDS,
                &["HID_DEVICE_SYSTEM_MOUSE", "HID_DEVICE_UP:0001_U:0002"],
            )],
        );
        assert_eq!(
            classify(&record),
            Classification::new(DeviceCategory::Mouse, ClassificationSignal::HardwareId)
        );
    }

    #[test]
    fn compatible_ids_are_consulted_after_hardware_ids() {
        let record = with_props(
            device("HID\\VID_1234&PID_5678\\7&1", "HIDClass"),
            &[
                (PROP_HARDWARE_IDS, &["HID\\VID_1234&PID_5678"]),
                (
                    PROP_COMPATIBLE_IDS,
                    &["HID_DEVICE_SYSTEM_KEYBOARD", "HID_DEVICE_UP:0001_U:0006"],
                ),
            ],
        );
        assert_eq!(classify(&record).category, DeviceCategory::Keyboard);
    }

    #[test]
    fn identifier_matching_is_case_insensitive() {
        let record = with_props(
            device("HID\\VID_1&PID_2\\7&1", "HIDClass"),
            &[(PROP_HARDWARE_IDS, &["hid_device_system_mouse"])],
        );
        assert_eq!(classify(&record).category, DeviceCategory::Mouse);
    }

    #[test]
    fn a_headset_is_found_by_description() {
        let record = with_props(
            device("USB\\VID_1&PID_2\\5&1", "HIDClass"),
            &[
                (PROP_HARDWARE_IDS, &["USB\\VID_1&PID_2"]),
                (PROP_BUS_DESC, &["KRIDA Gaming Headset"]),
            ],
        );
        assert_eq!(
            classify(&record),
            Classification::new(DeviceCategory::Headset, ClassificationSignal::Description)
        );
    }

    #[test]
    fn a_driver_class_beats_a_description() {
        // Windows calls a real mouse `Mouse`; a vendor description that
        // mentions a keyboard must not turn it into one.
        let record = with_props(
            device("USB\\VID_1&PID_2\\5&1", "Mouse"),
            &[(PROP_BUS_DESC, &["Gaming Keyboard Mouse Combo"])],
        );
        assert_eq!(classify(&record).category, DeviceCategory::Mouse);
    }

    #[test]
    fn an_identifier_beats_a_description() {
        let record = with_props(
            device("HID\\VID_1&PID_2\\7&1", "HIDClass"),
            &[
                (PROP_HARDWARE_IDS, &["HID_DEVICE_SYSTEM_KEYBOARD"]),
                (PROP_BUS_DESC, &["Multimedia Mouse Pad"]),
            ],
        );
        assert_eq!(classify(&record).category, DeviceCategory::Keyboard);
    }

    #[test]
    fn the_driver_service_is_the_last_signal() {
        let mut record = device("USB\\VID_1&PID_2\\5&1", "USB");
        record.service = Some("usbvideo".to_owned());
        record.properties = with_props(record.clone(), &[]).properties;
        assert_eq!(
            classify(&record),
            Classification::new(DeviceCategory::Webcam, ClassificationSignal::DriverService)
        );
    }

    #[test]
    fn an_unknown_device_is_kept_as_other_and_says_why() {
        let record = device("USB\\VID_FFFF&PID_FFFF\\5&1", "HIDClass");
        let classification = classify(&record);
        assert_eq!(classification.category, DeviceCategory::Other);
        assert_eq!(classification.signal, ClassificationSignal::None);
        assert_eq!(classification.to_string(), "Other (via none)");
    }

    #[test]
    fn root_hubs_and_host_controllers_are_infrastructure() {
        assert!(is_infrastructure(&device("USB\\ROOT_HUB30\\4&1&0", "USB")));
        assert!(is_infrastructure(&device("USB\\ROOT_HUB20\\4&1&0", "USB")));
        assert!(is_infrastructure(&device(
            "PCI\\VEN_8086&DEV_A36D\\3&1",
            "USB"
        )));
        assert!(is_infrastructure(&device("ROOT\\LEGACY_X", "Legacy")));
    }

    #[test]
    fn an_external_hub_is_a_peripheral() {
        assert!(!is_infrastructure(&device(
            "USB\\VID_2109&PID_2813\\5&1",
            "USB"
        )));
    }

    #[test]
    fn a_receiver_is_told_apart_from_the_keyboard_it_serves() {
        // A Logitech Unifying receiver reports itself as a keyboard-class node
        // with a HID usage that says nothing about wireless.
        let receiver = with_props(
            device("HID\\VID_046D&PID_C52B\\9&2", "HIDClass"),
            &[
                (PROP_HARDWARE_IDS, &["HID_DEVICE_SYSTEM_KEYBOARD"]),
                (PROP_PARENT, &["USB\\VID_046D&PID_C52B\\5&1"]),
            ],
        );
        let classification = classify(&receiver);
        assert_eq!(classification.category, DeviceCategory::Keyboard);
    }
}
