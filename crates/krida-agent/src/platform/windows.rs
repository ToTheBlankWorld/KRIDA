//! Windows device tree access through the Configuration Manager and SetupAPI.
//!
//! This is the only module in the workspace allowed to write `unsafe`, and the
//! only one that knows what a `HDEVINFO` is. It does two jobs:
//!
//! - **Enumerate.** `SetupDiGetClassDevsW` with `DIGCF_PRESENT` walks every
//!   device node the driver stack currently reports, and the registry property
//!   API fills in the fields the rest of the agent classifies on.
//! - **Notify.** `CM_Register_Notification` delivers device-change callbacks on
//!   a system thread. The callback must return quickly, because Windows
//!   dispatches it inline and stalls device processing while it runs, so it
//!   does nothing but push into a bounded queue. Dropping a notification when
//!   the queue is full is deliberate: a full snapshot follows, and a stall is
//!   worse than a dropped hint.
//!
//! ## Why the callback context is a reference-counted box
//!
//! The callback is a bare `extern \"system\"` function with a raw `context`
//! pointer, so the pointer must stay valid from registration until
//! unregistration. `Notifier` owns one reference to the box and the
//! registration keeps the box alive independently by holding a second
//! reference that the callback re-borrows; `Drop` unregisters *before*
//! releasing its own reference.

#![allow(unsafe_code)]

use std::collections::VecDeque;
use std::ffi::c_void;
use std::fmt;
use std::mem::size_of;
use std::sync::{Arc, Mutex};

use krida_core::inventory::{
    DeviceProperties, DeviceRecord, PROP_BUS_DESC, PROP_COMPATIBLE_IDS, PROP_DEVICE_DESC,
    PROP_FRIENDLY_NAME, PROP_HARDWARE_IDS, PROP_INSTANCE_ID, PROP_LOCATION_INFO,
    PROP_LOCATION_PATHS, PROP_MANUFACTURER, PROP_PARENT,
};
use tracing::{debug, error};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_IDW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW,
    CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICEINSTANCEENUMERATED,
    CM_NOTIFY_ACTION_DEVICEINSTANCEREMOVED, CM_NOTIFY_ACTION_DEVICEINSTANCESTARTED,
    CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL, CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL,
    CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_FLAG_ALL_DEVICE_INSTANCES,
    CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES, CM_NOTIFY_FILTER_TYPE_DEVICEINSTANCE,
    CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CM_Register_Notification, CM_Unregister_Notification,
    CR_SUCCESS, DIGCF_ALLCLASSES, DIGCF_PRESENT, HCMNOTIFICATION, HDEVINFO,
    SETUP_DI_REGISTRY_PROPERTY, SP_DEVINFO_DATA, SPDRP_CLASS, SPDRP_CLASSGUID, SPDRP_COMPATIBLEIDS,
    SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SPDRP_HARDWAREID, SPDRP_LOCATION_INFORMATION,
    SPDRP_LOCATION_PATHS, SPDRP_MFG, SPDRP_SERVICE, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW,
    SetupDiGetDevicePropertyW, SetupDiGetDeviceRegistryPropertyW,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPROP_TYPE_STRING, DEVPROPTYPE,
};
use windows::core::PCWSTR;

use super::{ChangeKind, DeviceChange, DeviceSnapshot, DeviceSource};
use crate::error::PlatformError;

/// Maximum notifications buffered between the driver callback and the agent.
///
/// A venue PC sees a handful of device events per minute. This absorbs a driver
/// reinstall burst, and is small enough that a producer faster than the consumer
/// cannot grow memory without limit.
pub const NOTIFICATION_CAPACITY: usize = 512;

/// Maximum devices one enumeration will report.
///
/// A developer workstation reports around two hundred present device nodes. The
/// bound stops a malfunctioning enumerator from allocating without limit on an
/// unattended machine.
pub const MAX_DEVICES: usize = 4096;

/// Buffer for one property value, in bytes.
const PROPERTY_BUFFER: usize = 4096;

/// Upper bound when a property needs a second, larger read.
///
/// Windows reports the required size when the first buffer is too small. The
/// retry is bounded because the size comes from a driver's property store and a
/// malfunctioning driver must not be able to make an unattended agent allocate
/// without limit.
const MAX_PROPERTY_BUFFER: usize = 64 * 1024;

/// Maximum length of a device instance identifier, in UTF-16 units.
const INSTANCE_ID_MAX: usize = 512;

/// Reinterprets a signed Windows status code as its unsigned bit pattern.
///
/// `HRESULT` and `CONFIGRET` values are 32-bit; the agent reports them as
/// `u32` so a negative `HRESULT` keeps its exact bits instead of becoming a
/// different number through a sign-changing cast.
const fn status_code(code: i32) -> u32 {
    u32::from_ne_bytes(code.to_ne_bytes())
}

/// Shared state between the agent thread and the driver callback.
#[derive(Debug)]
struct NotificationContext {
    queue: Mutex<VecDeque<DeviceChange>>,
    dropped: Mutex<u64>,
}

/// `extern \"system\"` callback registered with the Configuration Manager.
///
/// # Safety
///
/// `context` must be the pointer handed to `CM_Register_Notification`, which is
/// an `Arc<NotificationContext>` kept alive by [`Notifier`] for exactly as long
/// as the registration exists. `eventdata` is validated against
/// `eventdatasize` before it is read.
unsafe extern "system" fn notification_callback(
    _handle: HCMNOTIFICATION,
    context: *const c_void,
    action: CM_NOTIFY_ACTION,
    eventdata: *const CM_NOTIFY_EVENT_DATA,
    eventdatasize: u32,
) -> u32 {
    // SAFETY: the caller contract above guarantees both pointers are valid for
    // this call and point to a live `NotificationContext`.
    let context = unsafe { &*(context as *const NotificationContext) };

    // Every branch below must avoid panicking: an unwind across the FFI
    // boundary is undefined behaviour, so a poisoned lock or an absent pointer
    // is counted and dropped rather than propagated.
    let kind = match action {
        CM_NOTIFY_ACTION_DEVICEINSTANCEENUMERATED
        | CM_NOTIFY_ACTION_DEVICEINSTANCESTARTED
        | CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL => ChangeKind::Arrived,
        CM_NOTIFY_ACTION_DEVICEINSTANCEREMOVED | CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL => {
            ChangeKind::Removed
        }
        _ => ChangeKind::Changed,
    };
    if kind == ChangeKind::Changed {
        // Enumerated and started both mean \"present\"; the remaining actions
        // describe property changes the next snapshot sees anyway.
        return 0;
    }

    // SAFETY: the caller contract above guarantees the payload pointer is valid
    // for `eventdatasize` bytes or null.
    let Some(instance_id) = (unsafe { event_instance_id(eventdata, eventdatasize) }) else {
        count_dropped(context);
        return 0;
    };

    let change = DeviceChange { instance_id, kind };
    let Ok(mut queue) = context.queue.lock() else {
        return 0;
    };
    if queue.len() >= NOTIFICATION_CAPACITY {
        queue.pop_front();
        if let Ok(mut dropped) = context.dropped.lock() {
            *dropped += 1;
        }
    }
    queue.push_back(change);
    0
}

fn count_dropped(context: &NotificationContext) {
    if let Ok(mut dropped) = context.dropped.lock() {
        *dropped += 1;
    }
}

/// Reads the device instance identifier a notification payload refers to.
///
/// Two filters are registered, and each carries the device differently. A
/// device-instance notification carries the identifier itself; a
/// device-interface notification carries a symbolic link
/// (`\\?\USB#VID_0BDA&PID_0328#2820…#{class}`), which names the same instance
/// with `#` separators. Both are normalised here, so the rest of the agent sees
/// one kind of value.
///
/// Interface notifications are filtered to external buses: an interface change
/// on a software device or a display adapter says nothing about a peripheral,
/// and letting them through would fill the queue and the log with noise.
///
/// # Safety
///
/// `eventdata` must be null or point to at least `eventdatasize` readable bytes
/// of a `CM_NOTIFY_EVENT_DATA`.
unsafe fn event_instance_id(
    eventdata: *const CM_NOTIFY_EVENT_DATA,
    eventdatasize: u32,
) -> Option<String> {
    if eventdata.is_null()
        || eventdatasize < u32::try_from(size_of::<CM_NOTIFY_EVENT_DATA>()).unwrap_or(u32::MAX)
    {
        return None;
    }
    // SAFETY: validated above; the payload is only read during this call.
    let header = unsafe { &*eventdata };
    // Where the variable-length field starts, and therefore how many UTF-16
    // units can still be read inside the payload Windows declared.
    let remaining =
        (eventdatasize as usize).saturating_sub(std::mem::offset_of!(CM_NOTIFY_EVENT_DATA, u));
    let max_units = remaining / 2;
    if header.FilterType == CM_NOTIFY_FILTER_TYPE_DEVICEINSTANCE {
        // SAFETY: for a device-instance notification the payload carries a
        // NUL-terminated UTF-16 instance identifier inside the same buffer.
        let name = unsafe { (*eventdata).u.DeviceInstance.InstanceId.as_ptr() };
        // SAFETY: `name` points into the payload validated above; `max_units`
        // bounds the scan to the bytes Windows declared.
        let id = unsafe { read_utf16(name, max_units) };
        return id.map(|id| id.to_ascii_lowercase());
    }
    if header.FilterType == CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE {
        // SAFETY: for a device-interface notification the payload carries the
        // symbolic link in the same buffer, for the same reason.
        let link = unsafe { (*eventdata).u.DeviceInterface.SymbolicLink.as_ptr() };
        // SAFETY: `link` points into the payload validated above; `max_units`
        // bounds the scan to the bytes Windows declared.
        let link = unsafe { read_utf16(link, max_units) };
        return link.and_then(|link| instance_from_link(&link));
    }
    None
}

/// Reads a NUL-terminated UTF-16 string from a notification payload.
///
/// # Safety
///
/// `pointer` must be non-null and point to at least `max_units` readable `u16`
/// values, or to a NUL terminator before the end of that range.
unsafe fn read_utf16(pointer: *const u16, max_units: usize) -> Option<String> {
    if pointer.is_null() || max_units == 0 {
        return None;
    }
    // SAFETY: the caller guarantees `max_units` readable `u16` values.
    let length = unsafe {
        (0..max_units)
            .take_while(|index| *pointer.add(*index) != 0)
            .count()
    };
    if length == 0 || length == max_units {
        // Empty, or no terminator inside the payload: refuse rather than read
        // past the buffer looking for one.
        return None;
    }
    // SAFETY: `length` was found inside the readable range.
    let slice = unsafe { std::slice::from_raw_parts(pointer, length) };
    Some(String::from_utf16_lossy(slice))
}

/// Turns an interface symbolic link into a device instance identifier.
///
/// `\\?\USB#VID_0BDA&PID_0328#2820…#{a5dcbf10-…}` becomes
/// `usb\vid_0bda&pid_0328\2820…`, which is the form the inventory stores. Only
/// external buses are accepted.
fn instance_from_link(link: &str) -> Option<String> {
    let rest = link.strip_prefix(r"\\?\")?;
    let rest = rest.split("#{").next()?;
    if !rest.contains('#') {
        return None;
    }
    let instance = rest.replace('#', "\\").to_ascii_lowercase();
    if instance.len() > 512 {
        return None;
    }
    let enumerator = instance.split('\\').next().unwrap_or_default();
    krida_core::classify::is_external_enumerator(enumerator).then_some(instance)
}

/// One registration with the Configuration Manager, and the callback reference
/// it owns.
#[derive(Debug)]
struct Registration {
    handle: HCMNOTIFICATION,
    /// The strong reference handed to the callback. Reclaimed in [`Self::close`]
    /// after the registration is gone, so the context lives exactly as long as
    /// Windows might call into it.
    callback_ref: *const NotificationContext,
}

impl Registration {
    fn close(&self) {
        // SAFETY: `handle` came from a successful `CM_Register_Notification` and
        // has not been unregistered, which is the documented precondition.
        let ret = unsafe { CM_Unregister_Notification(self.handle) };
        if ret != CR_SUCCESS {
            error!(
                code = ret.0,
                "CM_Unregister_Notification failed; the driver keeps this registration until exit"
            );
        }
        // SAFETY: `callback_ref` came from `Arc::into_raw` for this registration
        // and is reclaimed exactly once, after Windows can no longer call the
        // callback. Not reclaiming it leaks one reference per registration.
        drop(unsafe { Arc::from_raw(self.callback_ref) });
    }
}

/// Registration of the driver callbacks.
#[derive(Debug)]
struct Notifier {
    context: Arc<NotificationContext>,
    registrations: Vec<Registration>,
}

// The registration handle is an opaque pointer that Windows hands to the
// callback thread and reads only through its own API. Moving the source
// between threads with it is the documented way to own a registration.
// SAFETY: see the comment above.
unsafe impl Send for Notifier {}

/// Filter for every device instance.
fn device_instance_filter() -> CM_NOTIFY_FILTER {
    CM_NOTIFY_FILTER {
        cbSize: u32::try_from(size_of::<CM_NOTIFY_FILTER>()).unwrap_or(0),
        // Notify for every device instance, not for one named instance.
        Flags: CM_NOTIFY_FILTER_FLAG_ALL_DEVICE_INSTANCES,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINSTANCE,
        Reserved: 0,
        // SAFETY: `CM_NOTIFY_FILTER` is a plain C union of zeroed-initialisable
        // integers; a zeroed value means \"no sub-filter\", which is what the
        // device-instance filter type expects.
        u: unsafe { std::mem::zeroed() },
    }
}

/// Filter for the interface of every device class.
///
/// The device-instance filter reports an enumerated device and, on the
/// reference machine, nothing at all when a device is disabled or deleted
/// (D-022). The interface filter reports that departure, which is what makes a
/// removal visible before the next resync. It is registered for all classes
/// because the class GUID differs per device type (USB device interface, HID,
/// image, disk) and a venue PC must not lose a removal because a vendor invented
/// a class nobody listed.
fn device_interface_filter() -> CM_NOTIFY_FILTER {
    CM_NOTIFY_FILTER {
        cbSize: u32::try_from(size_of::<CM_NOTIFY_FILTER>()).unwrap_or(0),
        Flags: CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        Reserved: 0,
        // SAFETY: with `ALL_INTERFACE_CLASSES` Windows ignores the class GUID,
        // so the zeroed union is the documented \"all classes\" value.
        u: unsafe { std::mem::zeroed() },
    }
}

impl Notifier {
    fn open() -> Result<Self, PlatformError> {
        let context = Arc::new(NotificationContext {
            queue: Mutex::new(VecDeque::new()),
            dropped: Mutex::new(0),
        });

        let mut registrations: Vec<Registration> = Vec::with_capacity(2);
        for filter in [device_instance_filter(), device_interface_filter()] {
            // The registration keeps this reference for its lifetime.
            let raw = Arc::into_raw(Arc::clone(&context));
            let mut handle = HCMNOTIFICATION::default();
            // SAFETY: `filter` is initialised and outlives the call; `raw` is a
            // valid reference-counted pointer the registration now owns;
            // `handle` is a valid out-parameter; `notification_callback` matches
            // the expected signature and upholds the contract documented on it.
            let ret = unsafe {
                CM_Register_Notification(
                    &filter,
                    Some(raw.cast()),
                    Some(notification_callback),
                    &mut handle,
                )
            };
            if ret != CR_SUCCESS {
                // SAFETY: the registration failed, so nothing else holds `raw`.
                drop(unsafe { Arc::from_raw(raw) });
                for registration in registrations.drain(..) {
                    registration.close();
                }
                return Err(PlatformError::Subscribe {
                    message: format!("CM_Register_Notification({})", filter.FilterType.0),
                    code: ret.0,
                });
            }
            registrations.push(Registration {
                handle,
                callback_ref: raw,
            });
        }

        Ok(Self {
            context,
            registrations,
        })
    }

    fn drain(&self, max: usize) -> Vec<DeviceChange> {
        let Ok(mut queue) = self.context.queue.lock() else {
            return Vec::new();
        };
        let take = max.min(queue.len());
        queue.drain(..take).collect()
    }

    fn dropped(&self) -> u64 {
        self.context
            .dropped
            .lock()
            .map(|count| *count)
            .unwrap_or_default()
    }
}

impl Drop for Notifier {
    fn drop(&mut self) {
        // Close in reverse order so the last registration opened is the first
        // released; the order does not matter to Windows, but it mirrors open.
        while let Some(registration) = self.registrations.pop() {
            registration.close();
        }
    }
}

/// The Windows device tree.
#[derive(Debug)]
pub struct WindowsDeviceSource {
    notifier: Option<Notifier>,
}

impl WindowsDeviceSource {
    /// Opens the Windows device tree and subscribes to changes.
    ///
    /// # Errors
    ///
    /// Returns [`PlatformError::Subscribe`] when Windows refuses the
    /// notification registration. That is fatal for the agent rather than
    /// degraded: without notifications the agent would only see changes at the
    /// polling interval, and a removal inside that interval would be attributed
    /// to the wrong moment.
    pub fn open() -> Result<Self, PlatformError> {
        let notifier = Notifier::open()?;
        Ok(Self {
            notifier: Some(notifier),
        })
    }

    /// Opens the tree without subscribing. Used by the diagnostic CLI.
    pub fn open_quiet() -> Result<Self, PlatformError> {
        Ok(Self { notifier: None })
    }
}

impl DeviceSource for WindowsDeviceSource {
    fn name(&self) -> &'static str {
        "windows-setupapi"
    }

    fn snapshot(&mut self) -> Result<DeviceSnapshot, PlatformError> {
        let devices = enumerate()?;
        debug!(devices = devices.len(), "device enumeration complete");
        Ok(DeviceSnapshot {
            devices,
            dropped_notifications: self
                .notifier
                .as_ref()
                .map(Notifier::dropped)
                .unwrap_or_default(),
        })
    }

    fn poll_changes(&mut self, max: usize) -> Vec<DeviceChange> {
        self.notifier
            .as_ref()
            .map_or_else(Vec::new, |notifier| notifier.drain(max))
    }
}

impl fmt::Display for WindowsDeviceSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "windows-setupapi")
    }
}

/// Enumerates every present device node.
///
/// # Errors
///
/// Returns [`PlatformError::Enumerate`] when Windows refuses to create a device
/// information set. A partially readable set is not an error: one property
/// failing for one device is normal (a node can be mid-removal) and only costs
/// that property.
fn enumerate() -> Result<Vec<DeviceRecord>, PlatformError> {
    let mut records = Vec::new();

    // SAFETY: with `DIGCF_ALLCLASSES` SetupAPI ignores the class GUID and the
    // enumerator, so both are null; the returned handle is owned and freed by
    // `SetGuard`. `DIGCF_PRESENT` restricts the set to devices the driver
    // stack currently reports.
    let set = unsafe {
        SetupDiGetClassDevsW(None, PCWSTR::null(), None, DIGCF_ALLCLASSES | DIGCF_PRESENT)
    }
    .map_err(|error| PlatformError::Enumerate {
        message: "SetupDiGetClassDevsW".to_owned(),
        code: status_code(error.code().0),
    })?;

    struct SetGuard(HDEVINFO);
    impl Drop for SetGuard {
        fn drop(&mut self) {
            // SAFETY: `0` was created by `SetupDiGetClassDevsW`, is destroyed
            // exactly once here, and is not used afterwards.
            unsafe {
                let _ = SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }
    let set = SetGuard(set);

    for index in 0..MAX_DEVICES {
        let mut info = SP_DEVINFO_DATA {
            cbSize: u32::try_from(size_of::<SP_DEVINFO_DATA>()).unwrap_or(0),
            ..Default::default()
        };
        let member = u32::try_from(index).unwrap_or(u32::MAX);
        // SAFETY: `set` is live; `info.cbSize` is set to the struct size as the
        // API requires; the out-parameter points to a fully owned struct.
        if unsafe { SetupDiEnumDeviceInfo(set.0, member, &mut info) }.is_err() {
            // Exhausted: SetupAPI signals the end of the set with an error.
            break;
        }

        let Some(instance_id) = instance_id_of(set.0, &info) else {
            continue;
        };
        records.push(read_record(set.0, &info, instance_id));
    }

    Ok(records)
}

fn instance_id_of(set: HDEVINFO, info: &SP_DEVINFO_DATA) -> Option<String> {
    let mut buffer = [0u16; INSTANCE_ID_MAX];
    // SAFETY: `set` is live, `info` belongs to it, and `buffer` is a writable
    // slice of exactly the declared length.
    unsafe { SetupDiGetDeviceInstanceIdW(set, info, Some(&mut buffer), None) }.ok()?;
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    let value = String::from_utf16_lossy(&buffer[..end]);
    (!value.is_empty()).then_some(value)
}

fn read_record(set: HDEVINFO, info: &SP_DEVINFO_DATA, instance_id: String) -> DeviceRecord {
    let mut properties = DeviceProperties::default();

    let enumerator = instance_id
        .split('\\')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();

    let class = registry_string(set, info, SPDRP_CLASS).unwrap_or_else(|| "Unknown".to_owned());

    let mut record = DeviceRecord::with_class(instance_id.clone(), class, enumerator, true);

    // `DIGCF_PRESENT` already limited the set to present devices, so presence
    // is the fact that we are looking at this record at all; the per-node
    // status property adds nothing that the enumeration set does not already
    // encode. Nodes the driver stack remembers but cannot start are not in the
    // set, which is what the dashboard should show.
    record.present = true;

    if let Some(guid) = registry_string(set, info, SPDRP_CLASSGUID) {
        record.class_guid = Some(
            guid.trim_matches(|c| c == '{' || c == '}')
                .to_ascii_lowercase(),
        );
    }
    if let Some(service) = registry_string(set, info, SPDRP_SERVICE) {
        record.service = Some(service);
    }

    for (property, key) in [
        (SPDRP_DEVICEDESC, PROP_DEVICE_DESC),
        (SPDRP_FRIENDLYNAME, PROP_FRIENDLY_NAME),
        (SPDRP_LOCATION_INFORMATION, PROP_LOCATION_INFO),
        (SPDRP_LOCATION_PATHS, PROP_LOCATION_PATHS),
    ] {
        if let Some(value) = registry_string(set, info, property) {
            let _ = properties.insert(key, [value]);
        }
    }

    // Hardware and compatible identifiers are what classify a device whose
    // driver class is generic (`USB`, `HIDClass`). Without them a gaming
    // headset is indistinguishable from a USB stick until somebody looks at
    // the label.
    for (property, key) in [
        (SPDRP_HARDWAREID, PROP_HARDWARE_IDS),
        (SPDRP_COMPATIBLEIDS, PROP_COMPATIBLE_IDS),
    ] {
        let values = registry_multi_string(set, info, property);
        if !values.is_empty() {
            let _ = properties.insert(key, values);
        }
    }

    if let Some(manufacturer) = registry_string(set, info, SPDRP_MFG) {
        let _ = properties.insert(PROP_MANUFACTURER, [manufacturer]);
    }

    // The bus-reported description is the device's own name for itself — for
    // USB, the `iProduct` descriptor. `SPDRP_DEVICEDESC` is the class driver's
    // generic text ("USB Composite Device") and `SPDRP_FRIENDLYNAME` is whatever
    // the INF chose, so this is the only human-readable name Windows did not
    // invent, and the one classification should prefer.
    if let Some(description) = bus_reported_description(set, info) {
        let _ = properties.insert(PROP_BUS_DESC, [description]);
    }

    // The parent is not a registry property on every class; the documented
    // source is the driver-key value read by `parent_of`.
    if let Some(parent) = parent_of(&instance_id) {
        let _ = properties.insert(PROP_PARENT, [parent]);
    }

    let _ = properties.insert(PROP_INSTANCE_ID, [instance_id.clone()]);

    record.properties = properties;
    record
}

/// Reads a registry property as raw bytes, growing the buffer once if Windows
/// reports that the first one was too small.
fn registry_raw(
    set: HDEVINFO,
    info: &SP_DEVINFO_DATA,
    property: SETUP_DI_REGISTRY_PROPERTY,
) -> Option<Vec<u8>> {
    let mut buffer = vec![0u8; PROPERTY_BUFFER];
    let mut required = 0u32;
    // SAFETY: `set` is live, `info` belongs to it, and `buffer` is a writable
    // byte slice of exactly the declared length; `required` is an out-parameter.
    let result = unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            set,
            info,
            property,
            None,
            Some(&mut buffer),
            Some(&mut required),
        )
    };
    if result.is_ok() {
        return Some(buffer);
    }

    let needed = usize::try_from(required).ok()?;
    if needed <= buffer.len() || needed > MAX_PROPERTY_BUFFER {
        return None;
    }
    let mut buffer = vec![0u8; needed];
    // SAFETY: as above; the buffer now matches the size Windows reported.
    unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            set,
            info,
            property,
            None,
            Some(&mut buffer),
            Some(&mut required),
        )
    }
    .ok()?;
    Some(buffer)
}

/// Decodes the UTF-16 units of a property buffer up to the first terminator.
fn first_string(buffer: &[u8]) -> Option<String> {
    let units = utf16_units(buffer);
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    let value = String::from_utf16_lossy(&units[..end]).trim().to_owned();
    (!value.is_empty()).then_some(value)
}

/// Decodes every NUL-separated string in a `REG_MULTI_SZ` buffer.
fn multi_string(buffer: &[u8]) -> Vec<String> {
    utf16_units(buffer)
        .split(|unit| *unit == 0)
        .filter_map(|value| {
            let text = String::from_utf16_lossy(value).trim().to_owned();
            (!text.is_empty()).then_some(text)
        })
        .collect()
}

/// Decodes every UTF-16 unit in a property buffer, including terminators.
///
/// `REG_SZ` uses one terminator and `REG_MULTI_SZ` uses one between values plus
/// a double terminator at the end, so the caller decides where a value ends.
/// Non-UTF-16 properties (integers, GUIDs) decode to garbage but are never read
/// through this path.
fn utf16_units(buffer: &[u8]) -> Vec<u16> {
    // Odd trailing bytes cannot form a code unit and are dropped by the
    // length check rather than read past the end of the buffer.
    buffer
        .chunks(2)
        .filter(|pair| pair.len() == 2)
        .map(|pair| u16::from_ne_bytes([pair[0], pair[1]]))
        .collect()
}

/// Reads a single-valued registry string.
fn registry_string(
    set: HDEVINFO,
    info: &SP_DEVINFO_DATA,
    property: SETUP_DI_REGISTRY_PROPERTY,
) -> Option<String> {
    let buffer = registry_raw(set, info, property)?;
    first_string(&buffer)
}

/// Reads a multi-valued registry property.
fn registry_multi_string(
    set: HDEVINFO,
    info: &SP_DEVINFO_DATA,
    property: SETUP_DI_REGISTRY_PROPERTY,
) -> Vec<String> {
    registry_raw(set, info, property)
        .map(|buffer| multi_string(&buffer))
        .unwrap_or_default()
}

/// Reads the description the device itself reports over its bus.
///
/// This lives in the property store rather than the registry, so it needs
/// `SetupDiGetDevicePropertyW` with a `DEVPROPKEY`. The property is absent for
/// most devices — only a USB device whose descriptor carries a product string
/// has one — and that absence is normal rather than an error.
fn bus_reported_description(set: HDEVINFO, info: &SP_DEVINFO_DATA) -> Option<String> {
    let mut kind = DEVPROPTYPE::default();
    let mut buffer = vec![0u8; PROPERTY_BUFFER];
    let mut required = 0u32;
    // SAFETY: `set` is live, `info` belongs to it, `kind` and `required` are
    // valid out-parameters, and `buffer` is a writable byte slice of exactly the
    // declared length.
    let first = unsafe {
        SetupDiGetDevicePropertyW(
            set,
            info,
            &DEVPKEY_Device_BusReportedDeviceDesc,
            &mut kind,
            Some(&mut buffer),
            Some(&mut required),
            0,
        )
    };
    let buffer = if first.is_ok() {
        buffer
    } else {
        let needed = usize::try_from(required).ok()?;
        if needed <= buffer.len() || needed > MAX_PROPERTY_BUFFER {
            return None;
        }
        let mut buffer = vec![0u8; needed];
        // SAFETY: as above; the buffer now matches the size Windows reported.
        unsafe {
            SetupDiGetDevicePropertyW(
                set,
                info,
                &DEVPKEY_Device_BusReportedDeviceDesc,
                &mut kind,
                Some(&mut buffer),
                Some(&mut required),
                0,
            )
        }
        .ok()?;
        buffer
    };
    // The property is declared as a string; decoding anything else would turn
    // an integer or a GUID into plausible-looking text.
    if kind != DEVPROP_TYPE_STRING {
        return None;
    }
    first_string(&buffer)
}

/// Reads the parent device instance of a node.
///
/// The Configuration Manager devnode parent is used rather than a registry
/// property because the property is absent for some classes, while every node
/// in the tree has a parent except the root.
fn parent_of(instance_id: &str) -> Option<String> {
    let devnode = locate(instance_id)?;
    let mut parent = 0u32;
    // SAFETY: `devnode` came from a successful `CM_Locate_DevNodeW`; `parent`
    // is a valid out-parameter.
    if unsafe { CM_Get_Parent(&mut parent, devnode, 0) } != CR_SUCCESS {
        // The tree root has no parent, which is not an error.
        return None;
    }
    device_id(parent)
}

fn locate(instance_id: &str) -> Option<u32> {
    let wide: Vec<u16> = instance_id
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut devnode = 0u32;
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call.
    let ret = unsafe {
        CM_Locate_DevNodeW(
            &mut devnode,
            PCWSTR(wide.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        )
    };
    (ret == CR_SUCCESS).then_some(devnode)
}

fn device_id(devnode: u32) -> Option<String> {
    let mut buffer = [0u16; INSTANCE_ID_MAX];
    // SAFETY: `devnode` is live and `buffer` is a writable slice of exactly the
    // declared length, which the wrapper passes to the API.
    if unsafe { CM_Get_Device_IDW(devnode, &mut buffer, 0) } != CR_SUCCESS {
        return None;
    }
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    let value = String::from_utf16_lossy(&buffer[..end]);
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::{first_string, multi_string};

    /// Encodes a string the way `REG_SZ` stores it: UTF-16LE, one terminator.
    fn reg_sz(value: &str) -> Vec<u8> {
        value
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    /// Encodes strings the way `REG_MULTI_SZ` stores them: UTF-16LE, one
    /// terminator after each value and one extra at the end.
    fn reg_multi_sz(values: &[&str]) -> Vec<u8> {
        let mut units: Vec<u16> = Vec::new();
        for value in values {
            units.extend(value.encode_utf16());
            units.push(0);
        }
        units.push(0);
        units.into_iter().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn a_single_value_is_read_up_to_its_terminator() {
        assert_eq!(
            first_string(&reg_sz("USB Composite Device")).as_deref(),
            Some("USB Composite Device")
        );
        assert_eq!(first_string(&reg_sz("   ")), None);
        assert_eq!(first_string(&[]), None);
    }

    #[test]
    fn a_multi_value_property_keeps_every_entry() {
        let buffer = reg_multi_sz(&["USB\\VID_046D&PID_C547&REV_2200", "USB\\VID_046D&PID_C547"]);
        assert_eq!(
            multi_string(&buffer),
            ["USB\\VID_046D&PID_C547&REV_2200", "USB\\VID_046D&PID_C547"]
        );
    }

    #[test]
    fn blank_multi_values_are_dropped() {
        let buffer = reg_multi_sz(&["", "  ", "HID_DEVICE_SYSTEM_MOUSE"]);
        assert_eq!(multi_string(&buffer), ["HID_DEVICE_SYSTEM_MOUSE"]);
        assert!(multi_string(&[0u8, 0]).is_empty());
    }
}
