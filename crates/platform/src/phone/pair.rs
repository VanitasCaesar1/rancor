//! Finding each other for the first time. Only while somebody asks for it.
use super::{buffer, link::ANCS, Event, Failed, In, Near};
use crate::Post;
use std::sync::{mpsc::Sender, Arc, Mutex};
use windows::core::{h, Interface, Ref, Result, GUID, HSTRING};
use windows::Devices::Bluetooth::Advertisement::*;
use windows::Devices::Bluetooth::GenericAttributeProfile::*;
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Foundation::{IReference, TypedEventHandler};

/// Ours. It is only there so that there is something to connect to.
const PRESENCE: GUID = GUID::from_u128(0x52616e63_6f72_4c49_8b1e_5d0f3c2a7e10);
const HELLO: GUID = GUID::from_u128(0x52616e63_6f72_4c49_8b1e_5d0f3c2a7e11);

pub struct Meet {
    pub seen: bool,
    host: Option<GattServiceProvider>,
    call: Option<BluetoothLEAdvertisementPublisher>,
    looks: Vec<DeviceWatcher>,
}
impl Meet {
    pub fn start(tx: &Sender<In>, post: &Post<Event>) -> Self {
        let host = host().ok();
        let call = call().ok();
        let looks = [came(tx), near(post)].into_iter().flatten().collect();
        Meet { seen: host.is_some(), host, call, looks }
    }
}
impl Drop for Meet {
    fn drop(&mut self) {
        if let Some(h) = &self.host {
            let _ = h.StopAdvertising();
        }
        if let Some(c) = &self.call {
            let _ = c.Stop();
        }
        for l in &self.looks {
            let _ = l.Stop();
        }
    }
}

/// With this, the phone lists the computer in its Bluetooth settings.
fn host() -> Result<GattServiceProvider> {
    let p = GattServiceProvider::CreateAsync(PRESENCE)?.join()?.ServiceProvider()?;
    let c = GattLocalCharacteristicParameters::new()?;
    c.SetCharacteristicProperties(GattCharacteristicProperties::Read)?;
    // Whoever reads it is asked to pair.
    c.SetReadProtectionLevel(GattProtectionLevel::EncryptionRequired)?;
    c.SetStaticValue(&buffer(b"Rancor")?)?;
    p.Service()?.CreateCharacteristicAsync(HELLO, &c)?.join()?;
    let a = GattServiceProviderAdvertisingParameters::new()?;
    a.SetIsConnectable(true)?;
    a.SetIsDiscoverable(true)?;
    p.StartAdvertisingWithParameters(&a)?;
    Ok(p)
}
/// "Is there somebody with notifications?", the way Apple wants it asked.
fn call() -> Result<BluetoothLEAdvertisementPublisher> {
    let p = BluetoothLEAdvertisementPublisher::new()?;
    let mut id = ANCS.to_u128().to_be_bytes();
    id.reverse();
    p.Advertisement()?.DataSections()?.Append(&BluetoothLEAdvertisementDataSection::Create(BluetoothLEAdvertisementDataTypes::ServiceSolicitation128BitUuids()?, &buffer(&id)?)?)?;
    p.Start()?;
    Ok(p)
}
/// Somebody who is not paired connected to us.
fn came(tx: &Sender<In>) -> Result<DeviceWatcher> {
    let w = DeviceInformation::CreateWatcherAqsFilter(&BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)?)?;
    let tx = tx.clone();
    w.Added(&TypedEventHandler::new(move |_, d: Ref<DeviceInformation>| {
        let d = d.ok()?;
        if !d.Pairing()?.IsPaired()? {
            let _ = tx.send(In::Came(d.Id()?.to_string()));
        }
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}
/// Phones that let themselves be found, which they do while their Bluetooth settings are open.
fn near(post: &Post<Event>) -> Result<DeviceWatcher> {
    const MAJOR: &HSTRING = h!("System.Devices.Aep.Bluetooth.Cod.Major");
    let props: windows_collections::IIterable<HSTRING> = vec![MAJOR.clone()].into();
    let w = DeviceInformation::CreateWatcherAqsFilterAndAdditionalProperties(&BluetoothDevice::GetDeviceSelectorFromPairingState(false)?, &props)?;
    let all: Arc<Mutex<Vec<DeviceInformation>>> = Default::default();
    let tell = {
        let post = post.clone();
        move |all: &[DeviceInformation]| {
            let one = |d: &DeviceInformation| -> Option<Near> {
                let v = d.Properties().ok()?.Lookup(MAJOR).ok()?;
                let major = v.cast::<IReference<u16>>().and_then(|v| v.Value()).map(i32::from).or_else(|_| v.cast::<IReference<i32>>()?.Value()).ok()?;
                let name = d.Name().ok()?.to_string();
                (major == BluetoothMajorClass::Phone.0 && !name.is_empty()).then(|| Near { id: d.Id().unwrap_or_default().to_string(), name })
            };
            post(Event::Near(all.iter().filter_map(one).collect()));
        }
    };
    let (a, t) = (all.clone(), tell.clone());
    w.Added(&TypedEventHandler::new(move |_, d: Ref<DeviceInformation>| {
        let mut a = a.lock().unwrap();
        a.push(d.ok()?.clone());
        t(&a);
        Ok(())
    }))?;
    let (a, t) = (all.clone(), tell.clone());
    w.Updated(&TypedEventHandler::new(move |_, u: Ref<DeviceInformationUpdate>| {
        let u = u.ok()?;
        let id = u.Id()?;
        let a = a.lock().unwrap();
        if let Some(d) = a.iter().find(|d| d.Id().is_ok_and(|i| i == id)) {
            d.Update(u)?;
            t(&a);
        }
        Ok(())
    }))?;
    w.Removed(&TypedEventHandler::new(move |_, u: Ref<DeviceInformationUpdate>| {
        let id = u.ok()?.Id()?;
        let mut a = all.lock().unwrap();
        a.retain(|d| d.Id().map_or(true, |i| i != id));
        tell(&a);
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}

/// Nothing is agreed to without somebody who looked at both screens.
pub fn pair(id: &str, tx: &Sender<In>) -> std::result::Result<u64, Failed> {
    let other = |e: windows::core::Error| Failed::Other(e.code().0);
    let id = HSTRING::from(id);
    let run = || -> Result<DevicePairingResultStatus> {
        let d = DeviceInformation::CreateFromIdAsync(&id)?.join()?;
        let c = d.Pairing()?.Custom()?;
        let (tx, name) = (tx.clone(), d.Name()?.to_string());
        c.PairingRequested(&TypedEventHandler::new(move |_, a: Ref<DevicePairingRequestedEventArgs>| {
            let a = a.ok()?;
            let pin = a.Pin().map(|p| p.to_string()).unwrap_or_default();
            let _ = tx.send(In::Ask(a.clone(), a.GetDeferral()?, name.clone(), pin));
            Ok(())
        }))?;
        let r = c.PairAsync(DevicePairingKinds::ConfirmOnly | DevicePairingKinds::ConfirmPinMatch | DevicePairingKinds::DisplayPin)?.join()?;
        r.Status()
    };
    type S = DevicePairingResultStatus;
    match run().map_err(other)? {
        S::Paired | S::AlreadyPaired => {}
        S::RejectedByHandler | S::ConnectionRejected | S::PairingCanceled | S::NotPaired => return Err(Failed::Refused),
        S::AuthenticationTimeout | S::NotReadyToPair => return Err(Failed::Late),
        S::RemoteDeviceHasAssociation | S::AuthenticationFailure => return Err(Failed::Stale),
        s => return Err(Failed::Other(s.0)),
    }
    let le = BluetoothLEDevice::FromIdAsync(&id).and_then(|d| d.join()).and_then(|d| d.BluetoothAddress());
    le.or_else(|_| BluetoothDevice::FromIdAsync(&id)?.join()?.BluetoothAddress()).map_err(other)
}
