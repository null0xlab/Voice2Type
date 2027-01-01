use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};

use crate::error::PlatformError;

pub const DEFAULT_SNAPSHOT_LIMIT: usize = 64 * 1024 * 1024;

const CF_BITMAP: u32 = 2;
const CF_METAFILEPICT: u32 = 3;
const CF_PALETTE: u32 = 9;
const CF_UNICODETEXT: u32 = 13;
const CF_ENHMETAFILE: u32 = 14;
const CF_OWNERDISPLAY: u32 = 0x0080;

#[derive(Clone, Debug)]
struct ClipboardEntry {
    format: u32,
    data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ClipboardSnapshot {
    entries: Vec<ClipboardEntry>,
    sequence: u32,
    total_bytes: usize,
    incomplete: bool,
    empty: bool,
}

impl ClipboardSnapshot {
    pub fn capture(limit_bytes: usize) -> Result<Self, PlatformError> {
        let _guard = ClipboardGuard::open()?;
        let sequence = unsafe { GetClipboardSequenceNumber() };
        let mut entries = Vec::new();
        let mut total_bytes = 0usize;
        let mut incomplete = false;
        let mut previous = 0u32;
        loop {
            let format = unsafe { EnumClipboardFormats(previous) };
            if format == 0 {
                break;
            }
            previous = format;
            if format == CF_OWNERDISPLAY {
                incomplete = true;
                continue;
            }
            let handle = match unsafe { GetClipboardData(format) } {
                Ok(handle) if !handle.is_invalid() && !handle.0.is_null() => handle,
                _ => {
                    if !is_optional_gdi_format(format) {
                        incomplete = true;
                    }
                    continue;
                }
            };
            let global = HGLOBAL(handle.0);
            let size = unsafe { GlobalSize(global) };
            if size == 0 {
                if !is_optional_gdi_format(format) {
                    incomplete = true;
                }
                continue;
            }
            if size > limit_bytes || total_bytes.saturating_add(size) > limit_bytes {
                return Err(PlatformError::message(format!(
                    "clipboard snapshot exceeds the {limit_bytes} byte limit"
                )));
            }
            let pointer = unsafe { GlobalLock(global) };
            if pointer.is_null() {
                incomplete = true;
                continue;
            }
            let data = unsafe { std::slice::from_raw_parts(pointer as *const u8, size) }.to_vec();
            let _ = unsafe { GlobalUnlock(global) };
            total_bytes += data.len();
            entries.push(ClipboardEntry { format, data });
        }
        Ok(Self {
            empty: entries.is_empty() && !incomplete,
            entries,
            sequence,
            total_bytes,
            incomplete,
        })
    }

    pub fn sequence(&self) -> u32 {
        self.sequence
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn is_complete(&self) -> bool {
        !self.incomplete
    }

    pub fn is_empty(&self) -> bool {
        self.empty
    }

    pub fn formats(&self) -> Vec<u32> {
        self.entries.iter().map(|entry| entry.format).collect()
    }

    pub fn restore_if_unchanged(
        &self,
        expected_sequence: u32,
    ) -> Result<RestoreOutcome, PlatformError> {
        if unsafe { GetClipboardSequenceNumber() } != expected_sequence {
            return Ok(RestoreOutcome {
                restored: false,
                skipped_because_changed: true,
                failed_formats: 0,
            });
        }
        let _guard = ClipboardGuard::open()?;
        unsafe { EmptyClipboard() }.map_err(|error| PlatformError::os("EmptyClipboard", error))?;
        let mut failed_formats = 0usize;
        for entry in &self.entries {
            match write_entry(entry) {
                Ok(()) => {}
                Err(_) => failed_formats += 1,
            }
        }
        Ok(RestoreOutcome {
            restored: true,
            skipped_because_changed: false,
            failed_formats,
        })
    }

    pub fn restore_unconditionally(&self) -> Result<RestoreOutcome, PlatformError> {
        let _guard = ClipboardGuard::open()?;
        unsafe { EmptyClipboard() }.map_err(|error| PlatformError::os("EmptyClipboard", error))?;
        let mut failed_formats = 0usize;
        for entry in &self.entries {
            if write_entry(entry).is_err() {
                failed_formats += 1;
            }
        }
        Ok(RestoreOutcome {
            restored: true,
            skipped_because_changed: false,
            failed_formats,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub restored: bool,
    pub skipped_because_changed: bool,
    pub failed_formats: usize,
}

fn is_optional_gdi_format(format: u32) -> bool {
    matches!(
        format,
        CF_BITMAP | CF_METAFILEPICT | CF_PALETTE | CF_ENHMETAFILE
    )
}

fn write_entry(entry: &ClipboardEntry) -> Result<(), PlatformError> {
    let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, entry.data.len()) }
        .map_err(|error| PlatformError::os("GlobalAlloc", error))?;
    let pointer = unsafe { GlobalLock(global) };
    if pointer.is_null() {
        let _ = unsafe { GlobalFree(Some(global)) };
        return Err(PlatformError::message(
            "GlobalLock failed for clipboard data",
        ));
    }
    unsafe {
        std::ptr::copy_nonoverlapping(entry.data.as_ptr(), pointer as *mut u8, entry.data.len());
    }
    let _ = unsafe { GlobalUnlock(global) };
    let result = unsafe { SetClipboardData(entry.format, Some(HANDLE(global.0))) };
    match result {
        Ok(_) => Ok(()),
        Err(error) => {
            let _ = unsafe { GlobalFree(Some(global)) };
            Err(PlatformError::os("SetClipboardData", error))
        }
    }
}

struct ClipboardGuard;

impl ClipboardGuard {
    fn open() -> Result<Self, PlatformError> {
        for attempt in 0..12 {
            match unsafe { OpenClipboard(None) } {
                Ok(()) => return Ok(Self),
                Err(error) => {
                    if attempt == 11 {
                        return Err(PlatformError::os("OpenClipboard", error));
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
        Err(PlatformError::message("clipboard is busy"))
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

pub fn sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn write_unicode_text(text: &str) -> Result<u32, PlatformError> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_ne_bytes()).collect();
    {
        let _guard = ClipboardGuard::open()?;
        unsafe { EmptyClipboard() }.map_err(|error| PlatformError::os("EmptyClipboard", error))?;
        write_entry(&ClipboardEntry {
            format: CF_UNICODETEXT,
            data: bytes,
        })?;
    }
    Ok(sequence_number())
}

pub fn read_unicode_text() -> Result<Option<String>, PlatformError> {
    let _guard = ClipboardGuard::open()?;
    let handle = match unsafe { GetClipboardData(CF_UNICODETEXT) } {
        Ok(handle) if !handle.is_invalid() && !handle.0.is_null() => handle,
        _ => return Ok(None),
    };
    let global = HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(global) };
    if size == 0 {
        return Ok(None);
    }
    let pointer = unsafe { GlobalLock(global) };
    if pointer.is_null() {
        return Ok(None);
    }
    let units = unsafe { std::slice::from_raw_parts(pointer as *const u16, size / 2) };
    let text = decode_utf16_until_nul(units);
    let _ = unsafe { GlobalUnlock(global) };
    Ok(Some(text))
}

fn decode_utf16_until_nul(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}
