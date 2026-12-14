//! From raw platform records to the devices the agent reports.
//!
//! A snapshot from [`DeviceSource`](crate::platform::DeviceSource) is a flat
//! list of every node in the Windows device tree: composite parents, their
//! interface children, HID collections under those children, USB root hubs,
//! and PCI controllers. Reporting that list would show a venue owner dozens of
//! rows per physical peripheral, and would report one unplugged webcam as
//! three disappearances.
//!
//! [`assemble`] turns it into the peripheral list:
//!
//! 1. Drop machine infrastructure ([`is_infrastructure`]).
//! 2. Classify every remaining node.
//! 3. Resolve identity, preferring the strongest evidence tier.
//! 4. Collapse the nodes of one physical device into one entry, keeping the
//!    strongest tier, the union of the categories, and the best name.
//! 5. Record parent-child links so a removal caused by a parent's removal can
//!    be attributed to the parent.
//! 6. Demote wireless receivers to [`DeviceCategory::Receiver`] and suppress
//!    the HID collections they expose, so a dongle is never presented as the
//!    mouse or keyboard it serves.
//!
//! The output is a pure function of the snapshot: same input, same entries,
//! same order. That matters because the agent's presence tracker keys on these
//! entries, and an unstable key would look like a device leaving and another
//! arriving on every enumeration.

use std::collections::{BTreeMap, BTreeSet};

use krida_core::classify::{
    Classification, ClassificationSignal, classify, is_external_bus, is_infrastructure,
};
use krida_core::device::{DeviceCategory, DeviceIdentity, IdentityTier, is_wireless_receiver};
use krida_core::inventory::{
    DeviceRecord, PROP_BUS_DESC, PROP_DEVICE_DESC, PROP_FRIENDLY_NAME, PROP_LOCATION_INFO,
    PROP_LOCATION_PATHS, PROP_MANUFACTURER, PROP_SERIAL, serial_from_instance_id, vendor_product,
};

/// One peripheral as the agent sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryEntry {
    /// Identity key from [`krida_core::device::DeviceIdentity::resolve`].
    pub key: String,
    /// Evidence tier behind the key.
    pub tier: IdentityTier,
    /// Category assigned to the primary node.
    pub category: DeviceCategory,
    /// Whether the category came from a strong signal or from none at all.
    pub signal: ClassificationSignal,
    /// Human-readable name.
    pub name: String,
    /// Every Windows instance identifier that belongs to this peripheral, in
    /// enumeration order and normalised to lowercase.
    pub instances: Vec<String>,
    /// Vendor identifier, when the device reports one.
    pub vendor_id: Option<u16>,
    /// Product identifier, when the device reports one.
    pub product_id: Option<u16>,
    /// Physical port description, when Windows reports one.
    pub port: Option<String>,
    /// Key of the peripheral this one is attached through, if any.
    pub parent: Option<String>,
    /// Whether the peripheral is a wireless dongle rather than the device it
    /// serves.
    pub is_receiver: bool,
}

impl InventoryEntry {
    /// Whether losing this peripheral is a security event worth alerting on.
    #[must_use]
    pub fn is_protected(&self) -> bool {
        self.category.is_protected_peripheral() && !self.is_receiver
    }
}

/// Everything the agent knows after one enumeration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    /// Peripherals, ordered by key so repeated enumerations are stable.
    pub entries: Vec<InventoryEntry>,
    /// Devices dropped because they are part of the machine.
    pub infrastructure_count: usize,
    /// HID collections hidden because the receiver that exposes them is the
    /// tracked asset.
    pub suppressed_receiver_children: usize,
    /// Raw nodes examined.
    pub examined: usize,
}

impl Inventory {
    /// Returns the entry for a key.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&InventoryEntry> {
        self.entries.iter().find(|entry| entry.key == key)
    }

    /// Returns the keys of every peripheral, in reporting order.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        self.entries.iter().map(|entry| entry.key.clone()).collect()
    }

    /// Returns the entry that owns a Windows instance identifier.
    ///
    /// Used to translate a platform removal notification, which names a raw
    /// node, into the peripheral it belongs to.
    #[must_use]
    pub fn entry_for_instance(&self, instance_id: &str) -> Option<&InventoryEntry> {
        let needle = instance_id.to_ascii_lowercase();
        self.entries
            .iter()
            .find(|entry| entry.instances.contains(&needle))
    }
}

/// Builds the peripheral inventory from a raw device list.
#[must_use]
pub fn assemble(devices: &[DeviceRecord]) -> Inventory {
    let mut inventory = Inventory {
        examined: devices.len(),
        ..Inventory::default()
    };

    // Only present devices are inventory. A node that is absent is a driver
    // package Windows remembers, not hardware on the desk.
    let present: Vec<&DeviceRecord> = devices.iter().filter(|device| device.present).collect();

    let mut by_instance: BTreeMap<String, &DeviceRecord> = BTreeMap::new();
    let mut parent_instances: BTreeMap<String, String> = BTreeMap::new();
    for device in &present {
        let instance = device.normalised_instance_id();
        if let Some(parent) = device.parent() {
            parent_instances.insert(instance.clone(), parent.to_ascii_lowercase());
        }
        by_instance.insert(instance, device);
    }

    // Group the nodes that describe one physical device. A composite USB
    // device exposes its functions as interface children and, below them, HID
    // collections; all of them must resolve to the single asset somebody can
    // pick up. `anchor_of` walks such a node up to the top of its family.
    let mut groups: BTreeMap<String, Vec<&DeviceRecord>> = BTreeMap::new();
    for device in &present {
        // Something is inventory only if it can leave the building. A node that
        // is not on an external bus — a remote-desktop redirection hub, a
        // kernel pseudo-device — describes the machine, however plausible its
        // driver class looks.
        if is_infrastructure(device) || !has_external_ancestor(device, &by_instance) {
            inventory.infrastructure_count += 1;
            continue;
        }
        groups
            .entry(anchor_of(device, &by_instance))
            .or_default()
            .push(device);
    }

    // Instance identifier -> key of the group it belongs to, so the parent
    // lookup below can translate a raw parent id into a peripheral key.
    let mut owner: BTreeMap<String, String> = BTreeMap::new();
    let mut merged: BTreeMap<String, InventoryEntry> = BTreeMap::new();
    // Category of the strongest node folded into a peripheral. A composite
    // parent carries no interface information; its children do.
    let mut strongest: BTreeMap<String, (ClassificationSignal, DeviceCategory)> = BTreeMap::new();

    for (anchor, members) in &groups {
        let Some(anchor_record) = by_instance.get(anchor) else {
            continue;
        };
        // Identity is resolved once, from the head of the family: an interface
        // child has no serial of its own, so resolving it separately would
        // invent a port-derived key for a device that has a serial.
        let (tier, key) = identity_of(anchor_record).resolve();
        let (vendor_id, product_id) = vendor_product(&anchor_record.instance_id);

        for member in members {
            owner.insert(member.normalised_instance_id(), key.clone());
        }

        for member in members {
            let classification = classify(member);
            let receiver = is_wireless_receiver(model_of(member), manufacturer_of(member));
            let instance = member.normalised_instance_id();
            let port = port_of(member);

            match merged.get_mut(&key) {
                None => {
                    strongest.insert(
                        key.clone(),
                        (classification.signal, classification.category),
                    );
                    merged.insert(
                        key.clone(),
                        InventoryEntry {
                            key: key.clone(),
                            tier,
                            category: classification.category,
                            signal: classification.signal,
                            name: identity_of(member).display_name(classification.category),
                            instances: vec![instance],
                            vendor_id,
                            product_id,
                            port,
                            parent: None,
                            is_receiver: receiver,
                        },
                    );
                }
                Some(entry) => {
                    // The entry keeps the strongest node's name and category,
                    // because that is the node that says what the device is:
                    // the parent only reports "composite device".
                    let best = strongest
                        .get(&key)
                        .map(|(signal, category)| (*signal, *category));
                    if upgrade(best, &classification) {
                        strongest.insert(
                            key.clone(),
                            (classification.signal, classification.category),
                        );
                        entry.category = classification.category;
                        entry.signal = classification.signal;
                        entry.name = identity_of(member).display_name(classification.category);
                    }
                    if !entry.instances.contains(&instance) {
                        entry.instances.push(instance);
                    }
                    entry.is_receiver |= receiver;
                    if entry.port.is_none() {
                        entry.port = port;
                    }
                }
            }
        }
    }

    // Translate parent instance identifiers into peripheral keys, walking up
    // the raw node tree because the parent of an interface child is usually a
    // raw node rather than a peripheral.
    //
    // Infrastructure nodes are not owners at all (they were dropped above), so
    // a controller or root hub can never become a peripheral's parent. A link
    // is only made to the nearest ancestor that is itself reported, and an
    // ancestor inside the same composite family is skipped because it is the
    // same asset.
    let parents: Vec<(String, Option<String>)> = merged
        .values()
        .map(|entry| {
            let parent = entry
                .instances
                .iter()
                .find_map(|instance| walk_up(instance, &parent_instances, &owner, &entry.key));
            (entry.key.clone(), parent)
        })
        .collect();
    for (key, parent) in parents {
        if let Some(entry) = merged.get_mut(&key) {
            entry.parent = parent;
        }
    }

    // A receiver is the asset that physically leaves the desk. The HID
    // collections it exposes describe a wireless mouse or keyboard that cannot
    // be tracked independently — they are not separate rows, and their
    // disappearance is explained by the receiver's.
    let receiver_keys: BTreeSet<String> = merged
        .values()
        .filter(|entry| entry.is_receiver)
        .map(|entry| entry.key.clone())
        .collect();
    for entry in &mut merged.values_mut() {
        if entry.is_receiver {
            entry.category = DeviceCategory::Receiver;
            entry.name = "Wireless receiver".to_owned();
            // Every folded node beyond the receiver itself is a collection
            // that would otherwise have become a phantom mouse or keyboard.
            inventory.suppressed_receiver_children += entry.instances.len().saturating_sub(1);
        }
    }
    if !receiver_keys.is_empty() {
        let mut suppressed = Vec::new();
        for entry in merged.values() {
            if entry.is_receiver {
                continue;
            }
            if has_receiver_ancestor(entry, &merged, &receiver_keys) {
                suppressed.push(entry.key.clone());
            }
        }
        inventory.suppressed_receiver_children += suppressed.len();
        for key in suppressed {
            merged.remove(&key);
        }
    }

    inventory.entries = merged.into_values().collect();
    inventory
}

/// Whether any node from this device up to the root sits on an external bus.
///
/// A peripheral is reachable only through a bus that leaves the case. The walk
/// stops when the chain reaches a node the enumeration does not contain, which
/// is what happens for a device whose parent was removed between two snapshots;
/// such a node is judged on the evidence it has.
fn has_external_ancestor(
    device: &DeviceRecord,
    by_instance: &BTreeMap<String, &DeviceRecord>,
) -> bool {
    let mut current = device;
    for _ in 0..MAX_PARENT_DEPTH {
        if is_external_bus(current) {
            return true;
        }
        let Some(parent) = current.parent() else {
            return false;
        };
        let Some(parent) = by_instance.get(&parent.to_ascii_lowercase()) else {
            return false;
        };
        current = parent;
    }
    false
}

/// Returns the instance identifier of the top of a node's composite family.
///
/// A composite USB device exposes its functions as interface children
/// (`USB\\...&MI_00`) and, below them, HID collections. They are one physical
/// object, so they must resolve to one identity; resolving an interface on its
/// own produces a duplicate row and a port-derived key for a device that has a
/// serial.
///
/// A hub's downstream device is *not* part of the hub even though the hub is
/// its parent: it reports its own vendor and product identifiers and no
/// interface prefix, which is exactly what [`is_interface_of`] distinguishes.
fn anchor_of(node: &DeviceRecord, by_instance: &BTreeMap<String, &DeviceRecord>) -> String {
    let mut current = node;
    for _ in 0..MAX_PARENT_DEPTH {
        let Some(parent_id) = current.parent().map(str::to_ascii_lowercase) else {
            break;
        };
        let Some(parent) = by_instance.get(&parent_id) else {
            break;
        };
        if is_infrastructure(parent) || !is_interface_of(current, parent) {
            break;
        }
        current = parent;
    }
    current.normalised_instance_id()
}

/// Whether `child` is an interface or collection belonging to `parent`.
///
/// Both the interface of a composite USB device (`USB\\VID_x&PID_y&MI_00`) and
/// a HID collection (`HID\\VID_x&PID_y&MI_01&COL01`) name the same vendor and
/// product as the device they belong to. Requiring the identifiers to match
/// keeps a hub's downstream devices — which have their own identifiers — as
/// separate assets.
fn is_interface_of(child: &DeviceRecord, parent: &DeviceRecord) -> bool {
    let (child_vendor, child_product) = vendor_product(&child.instance_id);
    let (parent_vendor, parent_product) = vendor_product(&parent.instance_id);
    if child_vendor.is_none() || child_vendor != parent_vendor || child_product != parent_product {
        return false;
    }
    let enumerator = child.instance_id.split('\\').next().unwrap_or_default();
    let hardware = child.instance_id.split('\\').nth(1).unwrap_or_default();
    enumerator.eq_ignore_ascii_case("HID") || hardware.to_ascii_uppercase().contains("&MI_")
}

/// Whether any ancestor of an entry is a receiver.
fn has_receiver_ancestor(
    entry: &InventoryEntry,
    entries: &BTreeMap<String, InventoryEntry>,
    receiver_keys: &BTreeSet<String>,
) -> bool {
    let mut parent = entry.parent.as_deref();
    for _ in 0..MAX_PARENT_DEPTH {
        let Some(key) = parent else {
            return false;
        };
        if receiver_keys.contains(key) {
            return true;
        }
        parent = entries.get(key).and_then(|next| next.parent.as_deref());
    }
    false
}

/// Walks from a node to the nearest ancestor that is itself a peripheral.
fn walk_up(
    instance: &str,
    parent_instances: &BTreeMap<String, String>,
    owner: &BTreeMap<String, String>,
    self_key: &str,
) -> Option<String> {
    let mut current = parent_instances.get(instance);
    // The device tree is a tree, but a cycle in a corrupt tree must not hang the
    // agent, so the walk is bounded by a depth no USB stack can exceed.
    for _ in 0..MAX_PARENT_DEPTH {
        let parent = current?;
        if let Some(key) = owner.get(parent) {
            if key != self_key {
                return Some(key.clone());
            }
        }
        current = parent_instances.get(parent);
    }
    None
}

/// Whether the candidate node should replace the peripheral's current identity.
///
/// A node that names a function ("Brio 100", "HID-compliant mouse") describes
/// the peripheral better than a node that names a bus ("USB Composite Device").
/// The interface child wins ties because it is the end of the chain.
fn upgrade(
    current: Option<(ClassificationSignal, DeviceCategory)>,
    candidate: &Classification,
) -> bool {
    let Some((current_signal, current_category)) = current else {
        return true;
    };
    if rank(candidate.signal) != rank(current_signal) {
        return rank(candidate.signal) > rank(current_signal);
    }
    // Equally strong signals disagree, which is normal on a composite device:
    // a webcam that also exposes a microphone is a `Camera` interface and a
    // `MEDIA` interface, both decided by driver class. The device is the camera,
    // so a category the venue protects wins, and a known category beats
    // "Other".
    if candidate.category.is_protected_peripheral() != current_category.is_protected_peripheral() {
        return candidate.category.is_protected_peripheral();
    }
    current_category == DeviceCategory::Other && candidate.category != DeviceCategory::Other
}

/// How much a classification signal is worth when choosing a name.
const fn rank(signal: ClassificationSignal) -> u8 {
    match signal {
        ClassificationSignal::DriverClass => 4,
        ClassificationSignal::HardwareId => 3,
        ClassificationSignal::Description => 2,
        ClassificationSignal::DriverService => 1,
        ClassificationSignal::None => 0,
    }
}

/// Maximum ancestors walked before concluding a node is unattached.
const MAX_PARENT_DEPTH: usize = 16;

/// Builds the identity evidence for one record.
///
/// The serial number is taken from the property store when the platform put one
/// there, and otherwise from the USB instance identifier. Either way it must not
/// be one of the placeholder values that devices report instead of a serial: a
/// placeholder is shared by every unit of a model, so trusting it would merge
/// twenty identical mice into one peripheral and hide nineteen thefts. The
/// placeholder filter lives in
/// [`DeviceIdentity::normalised_serial`](krida_core::device::DeviceIdentity::normalised_serial).
#[must_use]
pub fn identity_of(record: &DeviceRecord) -> DeviceIdentity {
    let (vendor_id, product_id) = vendor_product(&record.instance_id);
    DeviceIdentity {
        serial: record
            .properties
            .first(PROP_SERIAL)
            .map(str::to_owned)
            .or_else(|| serial_from_instance_id(&record.instance_id).map(str::to_owned)),
        topology_path: topology_of(record),
        instance_id: Some(record.instance_id.clone()),
        vendor_id: vendor_id.unwrap_or_default(),
        product_id: product_id.unwrap_or_default(),
        model: model_of(record).map(str::to_owned),
        manufacturer: manufacturer_of(record).map(str::to_owned),
    }
}

fn model_of(record: &DeviceRecord) -> Option<&str> {
    record
        .properties
        .first(PROP_BUS_DESC)
        .or_else(|| record.properties.first(PROP_FRIENDLY_NAME))
        .or_else(|| record.properties.first(PROP_DEVICE_DESC))
}

fn manufacturer_of(record: &DeviceRecord) -> Option<&str> {
    record.properties.first(PROP_MANUFACTURER)
}

/// Returns the physical port chain of a device.
///
/// Windows reports both a PCI path (`PCIROOT(0)#PCI(1400)#USB(4)`) and an ACPI
/// path; only the PCI one names the physical port chain, so it is preferred.
/// The first path is taken because the alternatives describe the same socket.
fn topology_of(record: &DeviceRecord) -> Option<String> {
    record
        .properties
        .all(PROP_LOCATION_PATHS)
        .iter()
        .find(|path| path.contains("PCIROOT") || path.contains("USBROOT"))
        .or_else(|| record.properties.all(PROP_LOCATION_PATHS).first())
        .cloned()
}

fn port_of(record: &DeviceRecord) -> Option<String> {
    record
        .properties
        .first(PROP_LOCATION_INFO)
        .map(str::to_owned)
        .or_else(|| {
            record
                .properties
                .first(PROP_LOCATION_PATHS)
                .map(str::to_owned)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use krida_core::inventory::{DeviceProperties, PROP_HARDWARE_IDS, PROP_PARENT};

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

    const MOUSE_PARENT: &str = "USB\\VID_046D&PID_C547\\5&2A1B4C3D&0&1";
    const MOUSE_INTERFACE: &str = "USB\\VID_046D&PID_C547&MI_00\\6&3F2E1D0C&0&0000";

    #[test]
    fn one_physical_mouse_is_one_entry() {
        // A composite mouse: a USB parent and one interface child. Windows
        // reports the child on a different location path than the parent, so
        // only the parent link can say they are the same object.
        let parent = with_props(
            device(MOUSE_PARENT, "USB"),
            &[
                (PROP_BUS_DESC, &["G502 HERO Gaming Mouse"]),
                (PROP_MANUFACTURER, &["Logitech"]),
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(4)"]),
            ],
        );
        let interface = with_props(
            device(MOUSE_INTERFACE, "HIDClass"),
            &[
                (PROP_HARDWARE_IDS, &["HID_DEVICE_SYSTEM_MOUSE"]),
                (PROP_PARENT, &[MOUSE_PARENT]),
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(4)#USBMI(0)"]),
            ],
        );
        let inventory = assemble(&[parent, interface]);

        assert_eq!(inventory.entries.len(), 1);
        assert_eq!(inventory.entries[0].category, DeviceCategory::Mouse);
        assert_eq!(inventory.entries[0].instances.len(), 2);
        assert!(!inventory.entries[0].is_receiver);
        // The interface child has no serial, so the identity must come from the
        // parent; a topology derived from the child's path would move with it.
        assert_eq!(inventory.entries[0].tier, IdentityTier::Topology);
    }

    #[test]
    fn a_composite_device_keeps_the_parent_serial() {
        let parent = with_props(
            device("USB\\VID_046D&PID_094C\\4F2A9C11", "USB"),
            &[(PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(4)"])],
        );
        let camera = with_props(
            device("USB\\VID_046D&PID_094C&MI_00\\6&354AE296&0&0000", "Camera"),
            &[
                (PROP_PARENT, &["USB\\VID_046D&PID_094C\\4F2A9C11"]),
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(4)#USBMI(0)"]),
            ],
        );
        let inventory = assemble(&[parent, camera]);
        assert_eq!(inventory.entries.len(), 1);
        assert_eq!(inventory.entries[0].tier, IdentityTier::Serial);
        assert_eq!(inventory.entries[0].category, DeviceCategory::Webcam);
        assert_eq!(inventory.entries[0].instances.len(), 2);
    }

    #[test]
    fn infrastructure_is_not_inventory() {
        let inventory = assemble(&[
            device("USB\\ROOT_HUB30\\4&1&0", "USB"),
            device("PCI\\VEN_8086&DEV_A36D\\3&1", "USB"),
            device("ACPI\\PNP0A08\\0", "System"),
            device("SWD\\MMDEVAPI\\{0.0.0.00000000}", "AudioEndpoint"),
            device("USB\\VID_1&PID_2\\5&2A1B4C3D&0&1", "Mouse"),
        ]);
        assert_eq!(inventory.entries.len(), 1);
        assert_eq!(inventory.infrastructure_count, 4);
        assert_eq!(inventory.examined, 5);
    }

    #[test]
    fn absent_nodes_are_not_inventory() {
        let mut absent = device("USB\\VID_1&PID_2\\5&2A1B4C3D&0&1", "Mouse");
        absent.present = false;
        assert!(assemble(&[absent]).entries.is_empty());
    }

    #[test]
    fn a_receiver_is_a_receiver_and_its_collections_are_hidden() {
        let receiver = with_props(
            device("USB\\VID_046D&PID_C52B\\5&2A1B4C3D&0&2", "USB"),
            &[
                (PROP_FRIENDLY_NAME, &["Logitech USB Receiver"]),
                (PROP_MANUFACTURER, &["Logitech"]),
            ],
        );
        let mouse = with_props(
            device(
                "USB\\VID_046D&PID_C52B&MI_01\\7&1A2B3C4D&0&0001",
                "HIDClass",
            ),
            &[
                (PROP_HARDWARE_IDS, &["HID_DEVICE_SYSTEM_MOUSE"]),
                (PROP_PARENT, &["USB\\VID_046D&PID_C52B\\5&2A1B4C3D&0&2"]),
            ],
        );
        let inventory = assemble(&[receiver, mouse]);

        // The dongle is one asset, reported as a receiver, and the wireless
        // mouse's HID collection is not promoted to a mouse asset.
        assert_eq!(inventory.entries.len(), 1);
        assert_eq!(inventory.entries[0].category, DeviceCategory::Receiver);
        assert!(inventory.entries[0].is_receiver);
        assert!(!inventory.entries[0].is_protected());
        assert_eq!(inventory.suppressed_receiver_children, 1);
    }

    #[test]
    fn a_hub_is_a_parent_but_not_a_theft_target() {
        let hub = with_props(
            device("USB\\VID_2109&PID_2813\\5&6C4D2E1F&0&2", "USB"),
            &[
                (PROP_BUS_DESC, &["USB2.0 Hub"]),
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(2)"]),
            ],
        );
        let mouse = with_props(
            device("USB\\VID_046D&PID_C077\\6&3F2E1D0C&0&1", "Mouse"),
            &[
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(2)#USB(1)"]),
                (PROP_PARENT, &["USB\\VID_2109&PID_2813\\5&6C4D2E1F&0&2"]),
            ],
        );
        let inventory = assemble(&[hub, mouse]);

        assert_eq!(inventory.entries.len(), 2);
        let hub_entry = inventory
            .entries
            .iter()
            .find(|entry| entry.category == DeviceCategory::Hub)
            .expect("hub");
        let child = inventory
            .entries
            .iter()
            .find(|entry| entry.category == DeviceCategory::Mouse)
            .expect("mouse");
        assert_eq!(child.parent.as_deref(), Some(hub_entry.key.as_str()));
    }

    #[test]
    fn a_hub_child_with_the_hub_identifiers_is_still_separate() {
        // Some keyboards expose a built-in hub; the downstream port can carry a
        // device with the same vendor and product. It is still a separate
        // object and must not be folded into the hub.
        let parent = with_props(
            device("USB\\VID_046D&PID_C31C\\5&2A1B4C3D&0&1", "USB"),
            &[(PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(3)"])],
        );
        let child = with_props(
            device("USB\\VID_046D&PID_C31C\\6&3F2E1D0C&0&1", "USB"),
            &[
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(3)#USB(1)"]),
                (PROP_PARENT, &["USB\\VID_046D&PID_C31C\\5&2A1B4C3D&0&1"]),
            ],
        );
        let inventory = assemble(&[parent, child]);
        assert_eq!(inventory.entries.len(), 2);
    }

    #[test]
    fn a_serial_survives_a_port_change() {
        let first = with_props(
            device("USB\\VID_046D&PID_C547\\3F9A21C0", "Mouse"),
            &[(PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(4)"])],
        );
        let second = with_props(
            device("USB\\VID_046D&PID_C547\\3F9A21C0", "Mouse"),
            &[(PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(7)"])],
        );
        let a = assemble(&[first]);
        let b = assemble(&[second]);
        assert_eq!(a.entries[0].key, b.entries[0].key);
        assert_eq!(a.entries[0].tier, IdentityTier::Serial);
    }

    #[test]
    fn a_placeholder_serial_falls_back_to_the_port() {
        let device = with_props(
            device("USB\\VID_1&PID_2\\0000000000", "Mouse"),
            &[(PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(4)"])],
        );
        let inventory = assemble(&[device]);
        assert_eq!(inventory.entries[0].tier, IdentityTier::Topology);
    }

    #[test]
    fn classification_uses_the_best_node_in_the_assembly() {
        // The parent is a generic "USB Composite Device"; the child hardware ID
        // is what knows it is a keyboard.
        let parent = with_props(
            device("USB\\VID_0001&PID_0002\\7&1A2B3C4D&0&1", "USB"),
            &[
                (PROP_BUS_DESC, &["USB Composite Device"]),
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(5)"]),
            ],
        );
        let child = with_props(
            device(
                "USB\\VID_0001&PID_0002&MI_00\\6&2B3C4D5E&0&0000",
                "HIDClass",
            ),
            &[
                (PROP_HARDWARE_IDS, &["HID_DEVICE_SYSTEM_KEYBOARD"]),
                (PROP_PARENT, &["USB\\VID_0001&PID_0002\\7&1A2B3C4D&0&1"]),
            ],
        );
        let inventory = assemble(&[parent, child]);
        assert_eq!(inventory.entries.len(), 1);
        assert_eq!(inventory.entries[0].category, DeviceCategory::Keyboard);
        assert_eq!(
            inventory.entries[0].signal,
            ClassificationSignal::HardwareId
        );
    }

    #[test]
    fn assembly_is_stable_across_enumeration_order() {
        let mouse = with_props(
            device("USB\\VID_1&PID_2\\7&1A2B3C4D&0&1", "Mouse"),
            &[(PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(1)"])],
        );
        let keyboard = with_props(
            device("USB\\VID_3&PID_4\\8&5C6D7E8F&0&1", "Keyboard"),
            &[(PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(2)"])],
        );
        let forward = assemble(&[mouse.clone(), keyboard.clone()]);
        let reverse = assemble(&[keyboard, mouse]);
        assert_eq!(forward.entries, reverse.entries);
    }

    #[test]
    fn an_unknown_device_is_reported_rather_than_dropped() {
        let inventory = assemble(&[device("USB\\VID_FFFF&PID_FFFF\\9&1A2B3C4D&0&1", "USB")]);
        assert_eq!(inventory.entries.len(), 1);
        assert_eq!(inventory.entries[0].category, DeviceCategory::Other);
        assert!(!inventory.entries[0].is_protected());
    }

    #[test]
    fn an_entry_can_be_looked_up_by_any_of_its_instance_identifiers() {
        let parent = with_props(
            device(MOUSE_PARENT, "USB"),
            &[(PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(4)"])],
        );
        let interface = with_props(
            device(MOUSE_INTERFACE, "HIDClass"),
            &[
                (PROP_HARDWARE_IDS, &["HID_DEVICE_SYSTEM_MOUSE"]),
                (PROP_PARENT, &[MOUSE_PARENT]),
            ],
        );
        let inventory = assemble(&[parent, interface]);
        let key = &inventory.entries[0].key;
        assert_eq!(
            inventory
                .entry_for_instance(MOUSE_PARENT)
                .map(|entry| &entry.key),
            Some(key)
        );
        assert_eq!(
            inventory
                .entry_for_instance(&MOUSE_INTERFACE.to_ascii_lowercase())
                .map(|entry| &entry.key),
            Some(key)
        );
    }
}
