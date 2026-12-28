//! Tells Android phones near by over Bluetooth that somebody wants to share. Only then do they show themselves on
//! the Wi-Fi.
//!
//! Source: google/nearby (Apache 2.0), sharing/fast_initiation and its fast_init_ble_beacon.h.

use windows::{
    Devices::Bluetooth::Advertisement::{BluetoothLEAdvertisementDataSection, BluetoothLEAdvertisementPublisher},
    Storage::Streams::DataWriter,
};

use crate::{crypto::random, files::Code};

/// Bluetooth's number for "data of a service", and the service that Google has there.
const SERVICE_DATA: u8 = 0x16;
const SERVICE: [u8; 2] = [0x2C, 0xFE];
/// The start that phones look for: sharing, and "notify the user".
const START: [u8; 5] = [0xFC, 0x12, 0x8E, 0x01, 0x42];
const SIZE: usize = 26;

/// Calls until it is dropped.
pub struct Beacon(BluetoothLEAdvertisementPublisher);

impl Beacon {
    /// Fails on a PC without Bluetooth, or when it is off.
    pub fn new() -> Result<Self, Code> {
        start().map_err(|_| "no_bluetooth")
    }
}

fn start() -> windows::core::Result<Beacon> {
    let publisher = BluetoothLEAdvertisementPublisher::new()?;
    let writer = DataWriter::new()?;
    // Random, so that nobody can follow this PC by it.
    let noise = random::<10>().unwrap_or_default();
    writer.WriteBytes(&content(noise))?;
    let section = BluetoothLEAdvertisementDataSection::Create(SERVICE_DATA, &writer.DetachBuffer()?)?;
    publisher.Advertisement()?.DataSections()?.Append(&section)?;
    publisher.Start()?;
    Ok(Beacon(publisher))
}

fn content(noise: [u8; 10]) -> [u8; SIZE] {
    let mut content = [0; SIZE];
    content[..2].copy_from_slice(&SERVICE);
    content[2..7].copy_from_slice(&START);
    // Between them is the address for a radio that PCs do not have. It stays empty.
    content[15..25].copy_from_slice(&noise);
    content
}

impl Drop for Beacon {
    fn drop(&mut self) {
        let _ = self.0.Stop();
    }
}

#[cfg(test)]
#[path = "../../tests/unit/network/beacon.rs"]
mod tests;
