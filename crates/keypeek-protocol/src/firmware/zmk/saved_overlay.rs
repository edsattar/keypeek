//! Opt-in, Windows-only ZMK overlay. Only a user-initiated, unlocked
//! connection can populate the cache. Reopen listens for live notifications
//! without opening a Studio session or exposing a keymap editor.
use crate::platform::hid::NativeHidTransport;
use crate::protocols::{
    pump_hid_reader, EventSubscription, RawHidTransport, StopSignal, ZmkTransportConfig,
};
use crate::{
    ConnectionSpec, DeviceError, DiscoveredDevice, Keyboard, KeyboardProtocol, Reopener,
    WriteSupport,
};
use hidapi::{BusType, HidApi};
use keypeek_core::{KeySpec, KeyboardDefinition, KeyboardLayout, KeymapSnapshot, LayerInfo};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use windows::{
    core::HSTRING,
    Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothLEDevice},
};

const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
struct SavedLayer {
    id: u32,
    name: Option<String>,
    bindings: Vec<Option<KeySpec>>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SavedOverlay {
    version: u8,
    name: String,
    vid: u16,
    pid: u16,
    ble_id: String,
    layout: KeyboardLayout,
    layers: Vec<SavedLayer>,
}

fn cache_path() -> Result<PathBuf, String> {
    directories::ProjectDirs::from("dev", "srwi", "KeyPeek")
        .map(|d| d.data_local_dir().join("ble-overlay-v1.json"))
        .ok_or_else(|| "Windows local data folder is unavailable".into())
}

impl SavedOverlay {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn capture(device: &DiscoveredDevice, keyboard: &Keyboard) -> Result<Self, String> {
        let ConnectionSpec::Zmk {
            vid,
            pid,
            transport: ZmkTransportConfig::Ble(id),
        } = &device.spec
        else {
            return Err("Connect a ZMK keyboard over Bluetooth first.".into());
        };
        if keyboard.write_support() != WriteSupport::Staged || !keyboard.is_alive() {
            return Err("Use a live, unlocked ZMK connection to save the layout.".into());
        }
        let layout = keyboard.layout();
        let layers = keyboard
            .layer_infos()
            .into_iter()
            .enumerate()
            .map(|(index, layer)| SavedLayer {
                id: layer.id,
                name: layer.name,
                bindings: (0..layout.keys.len())
                    .map(|col| keyboard.get_action(index, 0, col))
                    .collect(),
            })
            .collect();
        let saved = Self {
            version: 1,
            name: device.base_name.clone(),
            vid: *vid,
            pid: *pid,
            ble_id: id.clone(),
            layout,
            layers,
        };
        saved.validate()?;
        Ok(saved)
    }

    fn validate(&self) -> Result<(), String> {
        let n = self.layout.keys.len();
        if self.version != 1
            || self.name.trim().is_empty()
            || self.vid == 0
            || !(1..=256).contains(&n)
            || !(1..=32).contains(&self.layers.len())
            || self.layout.keys.iter().enumerate().any(|(i, k)| {
                k.row != 0
                    || k.col != i
                    || !(0.0..=32.0).contains(&k.w)
                    || !(0.0..=32.0).contains(&k.h)
                    || k.w == 0.0
                    || k.h == 0.0
                    || k.x.abs() > 1024.0
                    || k.y.abs() > 1024.0
            })
            || self.layers.iter().any(|l| l.bindings.len() != n)
        {
            return Err("Invalid saved overlay. Reconnect and save the layout again.".into());
        }
        self.windows_id()?;
        Ok(())
    }

    // The Windows BLE transport uses bluest's JSON-serialized OsString ID.
    fn windows_id(&self) -> Result<String, String> {
        serde_json::from_str::<OsString>(&self.ble_id)
            .ok()
            .and_then(|s| s.into_string().ok())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "The saved Bluetooth identity cannot be read.".to_string())
    }

    pub fn device(&self) -> DiscoveredDevice {
        DiscoveredDevice {
            base_name: self.name.clone(),
            vid: self.vid,
            pid: self.pid,
            driver_id: "zmk",
            protocol_label: "ZMK BLE",
            requires_layout_file: false,
            spec: ConnectionSpec::Zmk {
                vid: self.vid,
                pid: self.pid,
                transport: ZmkTransportConfig::Ble(self.ble_id.clone()),
            },
        }
    }

    pub fn load() -> Result<Option<Self>, String> {
        Self::load_from(&cache_path()?)
    }

    fn load_from(path: &Path) -> Result<Option<Self>, String> {
        match fs::metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
            Ok(info) if info.len() > MAX_BYTES => return Err("Saved layout is too large.".into()),
            Ok(_) => {}
        }
        let data = fs::read(path).map_err(|e| e.to_string())?;
        let overlay: Self = serde_json::from_slice(&data).map_err(|_| {
            "Could not load the saved layout. Connect manually to replace it.".to_string()
        })?;
        overlay.validate()?;
        Ok(Some(overlay))
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&cache_path()?)
    }

    fn save_to(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let data = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if data.len() as u64 > MAX_BYTES {
            return Err("Layout is too large to save.".into());
        }
        let tmp = path.with_extension("tmp");
        fs::create_dir_all(path.parent().ok_or("No local storage directory")?)
            .and_then(|_| fs::write(&tmp, data))
            .and_then(|_| fs::rename(tmp, path))
            .map_err(|e| e.to_string())
    }

    pub fn forget() -> Result<(), String> {
        match fs::remove_file(cache_path()?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn definition(&self) -> KeyboardDefinition {
        KeyboardDefinition {
            vid: self.vid,
            pid: self.pid,
            rows: 1,
            cols: self.layout.keys.len(),
            layouts: vec![self.layout.clone()],
        }
    }

    fn snapshot(&self) -> KeymapSnapshot {
        KeymapSnapshot {
            layers: self
                .layers
                .iter()
                .map(|l| LayerInfo {
                    id: l.id,
                    name: l.name.clone(),
                })
                .collect(),
            actions: self
                .layers
                .iter()
                .map(|l| vec![l.bindings.clone()])
                .collect(),
        }
    }
}

// VID/PID are shared by many ZMK boards. Match the BLE address from Windows
// as a complete field in the HID serial or device path, never just the name.
fn matches_address(serial: Option<&str>, path: &str, address: u64) -> bool {
    if address == 0 {
        return false;
    }
    let target = format!("{address:012x}");
    serial.is_some_and(|s| s.replace([':', '-'], "").eq_ignore_ascii_case(&target))
        || path
            .split(|c: char| !c.is_ascii_hexdigit())
            .any(|field| field.eq_ignore_ascii_case(&target))
}

fn connected(device: &BluetoothLEDevice) -> bool {
    device
        .ConnectionStatus()
        .is_ok_and(|s| s == BluetoothConnectionStatus::Connected)
}

impl Reopener for SavedOverlay {
    fn reopen(&self) -> Result<Box<dyn KeyboardProtocol>, DeviceError> {
        let waiting = || DeviceError::Transport("Waiting for the saved Bluetooth keyboard".into());
        let id = self.windows_id().map_err(DeviceError::Protocol)?;
        let device = BluetoothLEDevice::FromIdAsync(&HSTRING::from(id.as_str()))
            .and_then(|operation| operation.join())
            .map_err(|_| waiting())?;
        if !connected(&device) {
            return Err(waiting());
        }
        let address = device.BluetoothAddress().map_err(|_| waiting())?;
        let api = HidApi::new().map_err(|_| waiting())?;
        let mut matches = api.device_list().filter(|d| {
            matches!(d.bus_type(), BusType::Bluetooth)
                && d.vendor_id() == self.vid
                && d.product_id() == self.pid
                && d.usage_page() == 0xff60
                && d.usage() == 0x61
                && matches_address(d.serial_number(), &d.path().to_string_lossy(), address)
        });
        let info = matches.next().ok_or_else(waiting)?;
        if matches.next().is_some() {
            return Err(waiting());
        }
        let mut hid = NativeHidTransport::new(api.open_path(info.path()).map_err(|_| waiting())?);
        let (tx, rx) = mpsc::channel();
        let stop = StopSignal::new();
        let reader = stop.clone();
        std::thread::spawn(move || {
            let mut check = Instant::now();
            pump_hid_reader(
                || {
                    if check.elapsed() >= Duration::from_secs(2) {
                        if !connected(&device) {
                            return Err("Bluetooth disconnected".into());
                        }
                        check = Instant::now();
                    }
                    hid.read_input_report(Duration::from_millis(200))
                        .map_err(|e| e.to_string())
                },
                tx,
                "Saved Bluetooth overlay disconnected",
                reader,
            );
        });
        Ok(Box::new(OverlayProtocol {
            saved: Arc::new(self.clone()),
            definition: self.definition(),
            events: Some(EventSubscription::new(rx, stop.clone())),
            stop,
        }))
    }
}

struct OverlayProtocol {
    saved: Arc<SavedOverlay>,
    definition: KeyboardDefinition,
    events: Option<EventSubscription>,
    stop: StopSignal,
}

impl Drop for OverlayProtocol {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

impl KeyboardProtocol for OverlayProtocol {
    fn get_layout_definition(&self) -> &KeyboardDefinition {
        &self.definition
    }
    fn read_keymap(&self) -> Result<KeymapSnapshot, DeviceError> {
        Ok(self.saved.snapshot())
    }
    fn subscribe_events(&mut self) -> Result<EventSubscription, DeviceError> {
        self.events
            .take()
            .ok_or_else(|| DeviceError::Protocol("Already subscribed".into()))
    }
    fn disconnect(&mut self) {
        self.stop.stop();
    }
    fn reopener(&self) -> Option<Arc<dyn Reopener>> {
        Some(self.saved.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> SavedOverlay {
        let keys = (0..42)
            .map(|col| keypeek_core::Key {
                row: 0,
                col,
                x: col as f32,
                y: 0.,
                w: 1.,
                h: 1.,
                r: 0.,
            })
            .collect();
        SavedOverlay {
            version: 1,
            name: "Example".into(),
            vid: 42,
            pid: 11,
            ble_id: serde_json::to_string(&OsString::from("example keyboard")).unwrap(),
            layout: KeyboardLayout {
                name: "split".into(),
                keys,
            },
            layers: (0..5)
                .map(|id| SavedLayer {
                    id,
                    name: Some(format!("Layer {id}")),
                    bindings: vec![Some(KeySpec::Transparent); 42],
                })
                .collect(),
        }
    }

    #[test]
    fn saves_and_refreshes_only_the_local_layout() {
        let dir = std::env::temp_dir().join(format!("keypeek-{}-saved-layout", std::process::id()));
        let path = dir.join("overlay.json");
        let mut sample = example();
        sample.save_to(&path).unwrap();
        let loaded = SavedOverlay::load_from(&path).unwrap().unwrap();
        assert_eq!(sample.snapshot(), loaded.snapshot());
        assert!(sample.definition() == loaded.definition());
        assert_eq!(loaded.windows_id().unwrap(), "example keyboard");
        sample.layers[4].bindings[41] = Some(KeySpec::None);
        sample.save_to(&path).unwrap();
        assert_eq!(
            SavedOverlay::load_from(&path).unwrap().unwrap().snapshot(),
            sample.snapshot()
        );
        fs::write(&path, b"broken").unwrap();
        assert!(SavedOverlay::load_from(&path).is_err());
        fs::remove_file(&path).unwrap();
        assert!(SavedOverlay::load_from(&path).unwrap().is_none());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn same_model_does_not_mean_same_device() {
        let addr = 0x123456abcdef;
        assert!(matches_address(Some("12:34:56:AB:CD:EF"), "", addr));
        assert!(matches_address(None, "hid#ble_123456ABCDEF#test", addr));
        assert!(!matches_address(None, "hid#ble_123456ABCDE0#test", addr));
        assert!(!matches_address(None, "hid#ble_1123456ABCDEF#test", addr));
        assert!(!matches_address(None, "", 0));
    }

    #[test]
    fn rejects_mismatched_bindings_and_incompatible_versions() {
        let mut saved = example();
        saved.layers[2].bindings.pop();
        assert!(saved.validate().is_err());
        let mut saved = example();
        saved.version = 0;
        assert!(saved.validate().is_err());
    }

    #[test]
    fn saved_protocol_never_writes_to_studio() {
        let saved = example();
        let mut p = OverlayProtocol {
            definition: saved.definition(),
            saved: Arc::new(saved),
            events: None,
            stop: StopSignal::new(),
        };
        assert_eq!(p.write_support(), WriteSupport::None);
        let layer = p.read_keymap().unwrap().layers[0].clone();
        assert!(p.set_key(&layer, 0, 0, 1, &KeySpec::None).is_err());
        assert!(p.reopener().is_some());
        p.disconnect();
        assert!(p.stop.is_stopped());
    }
}
