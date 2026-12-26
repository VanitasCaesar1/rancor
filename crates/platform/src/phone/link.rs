//! The connection a watch would have.
use super::{buffer, bytes, In};
use std::sync::mpsc::Sender;
use windows::core::{Result, GUID, HSTRING};
use windows::Devices::Bluetooth::GenericAttributeProfile::*;
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;

pub const ANCS: GUID = GUID::from_u128(0x7905f431_b5ce_4e99_a40f_4b1e122d00d0);
const SOURCE: GUID = GUID::from_u128(0x9fbf120d_6301_42d9_8c58_25e699a21dbd);
const CONTROL: GUID = GUID::from_u128(0x69d1d8f3_45e1_49a8_9821_9bbdfdaad9d9);
const DATA: GUID = GUID::from_u128(0x22eac6e9_24d6_4bb5_be44_b36ace7c7bfb);
const AMS: GUID = GUID::from_u128(0x89d3502b_0f36_433a_8ef4_c502ad55f8dc);
const REMOTE: GUID = GUID::from_u128(0x9b3c81d8_57b1_4a8a_b8df_0e56f7ca51c2);
const UPDATE: GUID = GUID::from_u128(0x2f7cabce_808d_411f_9a0c_bb92ba96c102);
const ENTITY: GUID = GUID::from_u128(0xc6b2f38c_23ab_46d8_a6ab_a3a870bbd5d7);

pub enum Why {
    NoBluetooth,
    None,
    Away(Option<Watch>),
    /// It answers, but shows no notifications.
    Closed(Watch),
    /// It has to be paired first, by this id.
    Stranger(String),
}
/// Tells when the phone comes or goes.
pub struct Watch {
    device: BluetoothLEDevice,
    session: Option<GattSession>,
    token: i64,
}
impl Watch {
    fn new(device: BluetoothLEDevice, tx: &Sender<In>) -> Result<Self> {
        let send = tx.clone();
        let token = device.ConnectionStatusChanged(&TypedEventHandler::new(move |d: windows::core::Ref<BluetoothLEDevice>, _| {
            if let Some(s) = d.as_ref().and_then(|d| d.ConnectionStatus().ok()) {
                let _ = send.send(In::There(s == BluetoothConnectionStatus::Connected));
            }
            Ok(())
        }))?;
        // Windows connects by itself as soon as it is near, which costs less than trying.
        let session = GattSession::FromDeviceIdAsync(&device.BluetoothDeviceId()?).and_then(|s| s.join()).ok();
        if let Some(s) = &session {
            let _ = s.SetMaintainConnection(true);
        }
        Ok(Watch { device, session, token })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.device.RemoveConnectionStatusChanged(self.token);
        if let Some(s) = &self.session {
            let _ = s.SetMaintainConnection(false);
            let _ = s.Close();
        }
        let _ = self.device.Close();
    }
}

pub struct Link {
    pub address: u64,
    pub name: String,
    n: u32,
    tx: Sender<In>,
    services: Vec<GattDeviceService>,
    source: GattCharacteristic,
    control: GattCharacteristic,
    data: GattCharacteristic,
    music: Option<(GattCharacteristic, GattCharacteristic, GattCharacteristic)>,
    battery: Option<GattCharacteristic>,
    // Last, so that it outlives the rest.
    _watch: Watch,
}
impl Drop for Link {
    fn drop(&mut self) {
        for s in &self.services {
            let _ = s.Close();
        }
    }
}

fn radio() -> bool {
    let on = || -> Result<bool> { Ok(Radio::GetRadiosAsync()?.join()?.into_iter().any(|r| r.Kind().is_ok_and(|k| k == RadioKind::Bluetooth) && r.State().is_ok_and(|s| s == RadioState::On))) };
    on().unwrap_or(false)
}
/// All paired phones, the likeliest first.
fn phones() -> Vec<u64> {
    let ids = |s: Result<HSTRING>| -> Vec<HSTRING> {
        let all = s.and_then(|s| DeviceInformation::FindAllAsyncAqsFilter(&s)).and_then(|a| a.join());
        all.map(|a| a.into_iter().filter_map(|d| d.Id().ok()).collect()).unwrap_or_default()
    };
    let mut out = vec![];
    for id in ids(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)) {
        let Ok(d) = BluetoothLEDevice::FromIdAsync(&id).and_then(|d| d.join()) else { continue };
        let known = d.GetGattServicesForUuidWithCacheModeAsync(ANCS, BluetoothCacheMode::Cached).and_then(|s| s.join()).and_then(|s| s.Services()).and_then(|s| s.Size()).is_ok_and(|n| n > 0);
        // 1: a phone, in the list of what things look like.
        let looks = d.Appearance().and_then(|a| a.Category()).is_ok_and(|c| c == 1);
        if known || looks {
            out.extend(d.BluetoothAddress());
        }
        let _ = d.Close();
    }
    for id in ids(BluetoothDevice::GetDeviceSelectorFromPairingState(true)) {
        let Ok(d) = BluetoothDevice::FromIdAsync(&id).and_then(|d| d.join()) else { continue };
        if d.ClassOfDevice().and_then(|c| c.MajorClass()).is_ok_and(|m| m == BluetoothMajorClass::Phone) {
            if let Ok(a) = d.BluetoothAddress() {
                if !out.contains(&a) {
                    out.push(a);
                }
            }
        }
        let _ = d.Close();
    }
    out
}

pub fn open(n: u32, address: Option<u64>, tx: &Sender<In>) -> std::result::Result<Box<Link>, Why> {
    if !radio() {
        return Err(Why::NoBluetooth);
    }
    let all = address.map_or_else(phones, |a| vec![a]);
    let mut why = if all.is_empty() { Why::None } else { Why::Away(None) };
    for a in all {
        match one(n, a, tx) {
            Ok(l) => return Ok(l),
            // Anything it says is more telling than that it is away.
            Err(w @ Why::Away(_)) if matches!(why, Why::Away(_)) => why = w,
            Err(Why::Away(_)) => {}
            Err(w) => why = w,
        }
    }
    Err(why)
}
fn one(n: u32, address: u64, tx: &Sender<In>) -> std::result::Result<Box<Link>, Why> {
    // A phone that was never near over this kind of Bluetooth is not known at all.
    let device = BluetoothLEDevice::FromBluetoothAddressAsync(address).and_then(|d| d.join()).map_err(|_| Why::Away(None))?;
    let info = device.DeviceInformation();
    let paired = info.as_ref().is_ok_and(|i| i.Pairing().and_then(|p| p.IsPaired()).unwrap_or(false));
    let id = info.and_then(|i| i.Id()).map(|i| i.to_string()).unwrap_or_default();
    let name = device.Name().map(|n| n.to_string()).unwrap_or_default();
    let watch = Watch::new(device, tx).map_err(|_| Why::Away(None))?;
    // What Windows remembers of it may be from before it was allowed.
    let (status, ancs) = match service(&watch.device, ANCS) {
        Ok((s, a)) if s != GattCommunicationStatus::Unreachable => (s, a),
        _ => return Err(Why::Away(Some(watch))),
    };
    if status == GattCommunicationStatus::AccessDenied && !paired {
        return Err(Why::Stranger(id));
    }
    let Some(ancs) = ancs else {
        return Err(if paired { Why::Closed(watch) } else { Why::Stranger(id) });
    };
    let mut services = vec![ancs.clone()];
    let find = || -> Result<_> { Ok((characteristic(&ancs, SOURCE)?, characteristic(&ancs, CONTROL)?, characteristic(&ancs, DATA)?)) };
    let (source, control, data) = match find() {
        Ok(x) => x,
        Err(_) if !paired => return Err(Why::Stranger(id)),
        Err(_) => return Err(Why::Closed(watch)),
    };
    let mut more = |id: GUID| service(&watch.device, id).ok().and_then(|s| s.1).inspect(|s| services.push(s.clone()));
    let music = more(AMS).and_then(|s| Some((characteristic(&s, REMOTE).ok()?, characteristic(&s, UPDATE).ok()?, characteristic(&s, ENTITY).ok()?)));
    let battery = GattServiceUuids::Battery().ok().and_then(&mut more).and_then(|s| characteristic(&s, GattCharacteristicUuids::BatteryLevel().ok()?).ok());
    Ok(Box::new(Link { address, name, n, tx: tx.clone(), services, source, control, data, music, battery, _watch: watch }))
}
fn service(d: &BluetoothLEDevice, id: GUID) -> Result<(GattCommunicationStatus, Option<GattDeviceService>)> {
    let r = d.GetGattServicesForUuidWithCacheModeAsync(id, BluetoothCacheMode::Uncached)?.join()?;
    Ok((r.Status()?, r.Services().and_then(|s| s.GetAt(0)).ok()))
}
fn characteristic(s: &GattDeviceService, id: GUID) -> Result<GattCharacteristic> {
    s.GetCharacteristicsForUuidWithCacheModeAsync(id, BluetoothCacheMode::Uncached)?.join()?.Characteristics()?.GetAt(0)
}
fn write(c: &GattCharacteristic, b: &[u8]) -> Result<bool> {
    Ok(c.WriteValueWithOptionAsync(&buffer(b)?, GattWriteOption::WriteWithResponse)?.join()? == GattCommunicationStatus::Success)
}

impl Link {
    fn hear(&self, c: &GattCharacteristic, what: fn(u32, Vec<u8>) -> In) -> Result<bool> {
        let (n, tx) = (self.n, self.tx.clone());
        c.ValueChanged(&TypedEventHandler::new(move |_, a: windows::core::Ref<GattValueChangedEventArgs>| {
            if let Some(b) = a.as_ref().and_then(|a| bytes(&a.CharacteristicValue().ok()?).ok()) {
                let _ = tx.send(what(n, b));
            }
            Ok(())
        }))?;
        Ok(c.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue::Notify)?.join()? == GattCommunicationStatus::Success)
    }
    /// From now on it tells us everything. The answers have to be heard before the first question is asked.
    pub fn listen(&self) -> bool {
        let on = |r: Result<bool>| r.unwrap_or(false);
        if !(on(self.hear(&self.data, In::Data)) && on(self.hear(&self.source, In::Source))) {
            return false;
        }
        if let Some((remote, update, _)) = &self.music {
            on(self.hear(remote, In::Commands));
            if on(self.hear(update, In::Player)) {
                for w in rancor_core::phone::ams::WANTED {
                    on(write(update, w));
                }
            }
        }
        if let Some(b) = &self.battery {
            if let Ok(v) = b.ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached).and_then(|v| v.join()).and_then(|v| v.Value()).and_then(|v| bytes(&v)) {
                let _ = self.tx.send(In::Battery(self.n, v));
            }
            on(self.hear(b, In::Battery));
        }
        true
    }
    pub fn ask(&self, b: &[u8]) -> bool {
        write(&self.control, b).unwrap_or(false)
    }
    pub fn music(&self, what: u8) {
        if let Some((remote, ..)) = &self.music {
            let _ = write(remote, &[what]);
        }
    }
    /// All of what did not fit into the message about it.
    pub fn whole(&self, which: [u8; 2]) -> Option<String> {
        let (.., entity) = self.music.as_ref()?;
        write(entity, &which).ok().filter(|ok| *ok)?;
        let v = entity.ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached).ok()?.join().ok()?.Value().ok()?;
        Some(String::from_utf8_lossy(&bytes(&v).ok()?).into_owned())
    }
}
