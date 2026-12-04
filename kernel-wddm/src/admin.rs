//! `\Device\NvAdminDevice` / `\DosDevices\NvAdminDevice` control device management.
//!
//! REA `[A]`: `621.47` `nvlddmkm.sys` (`0x1419969c0`) creates `\Device\NvAdminDevice`
//! (`DeviceType = 0x90DE`) and symbolic link `\DosDevices\NvAdminDevice`. Unmodified
//! `nvcuda64.dll` (`0x1804954cf`, `0x180413290..0x180414c00`) opens `\\.\NvAdminDevice`
//! and submits all `0x0500_xxxx` RM escapes via `DeviceIoControl(0x08DE0008)`.

use crate::nt::{
    DeviceObject, DriverObject, IoCreateDevice, IoCreateSymbolicLink, IoDeleteDevice,
    IoDeleteSymbolicLink, RtlInitUnicodeString, UnicodeString,
};
use core::sync::atomic::{AtomicPtr, Ordering};
use nv_win_abi::NtStatus;

/// Verified `DeviceType` passed to `IoCreateDeviceSecure` in `nvlddmkm.sys` (`0x141996a55`).
pub const NV_ADMIN_DEVICE_TYPE: u32 = 0x90DE;
pub const FILE_DEVICE_SECURE_OPEN: u32 = 0x0000_0100;

static ADMIN_DEVICE_OBJ: AtomicPtr<DeviceObject> = AtomicPtr::new(core::ptr::null_mut());

// UTF-16LE "\Device\NvAdminDevice"
const DEV_NAME_UTF16: [u16; 22] = [
    b'\\' as u16,
    b'D' as u16,
    b'e' as u16,
    b'v' as u16,
    b'i' as u16,
    b'c' as u16,
    b'e' as u16,
    b'\\' as u16,
    b'N' as u16,
    b'v' as u16,
    b'A' as u16,
    b'd' as u16,
    b'm' as u16,
    b'i' as u16,
    b'n' as u16,
    b'D' as u16,
    b'e' as u16,
    b'v' as u16,
    b'i' as u16,
    b'c' as u16,
    b'e' as u16,
    0,
];

// UTF-16LE "\DosDevices\NvAdminDevice"
const LINK_NAME_UTF16: [u16; 26] = [
    b'\\' as u16,
    b'D' as u16,
    b'o' as u16,
    b's' as u16,
    b'D' as u16,
    b'e' as u16,
    b'v' as u16,
    b'i' as u16,
    b'c' as u16,
    b'e' as u16,
    b's' as u16,
    b'\\' as u16,
    b'N' as u16,
    b'v' as u16,
    b'A' as u16,
    b'd' as u16,
    b'm' as u16,
    b'i' as u16,
    b'n' as u16,
    b'D' as u16,
    b'e' as u16,
    b'v' as u16,
    b'i' as u16,
    b'c' as u16,
    b'e' as u16,
    0,
];

/// Creates `\Device\NvAdminDevice` and its `\DosDevices\NvAdminDevice` symlink.
pub unsafe fn create_admin_device(driver_object: *mut DriverObject) -> NtStatus {
    if driver_object.is_null() {
        return NtStatus::INVALID_PARAMETER;
    }

    let mut dev_name = UnicodeString::empty();
    let mut link_name = UnicodeString::empty();
    unsafe {
        RtlInitUnicodeString(&mut dev_name, DEV_NAME_UTF16.as_ptr());
        RtlInitUnicodeString(&mut link_name, LINK_NAME_UTF16.as_ptr());
    }

    let mut dev_obj: *mut DeviceObject = core::ptr::null_mut();
    let st = unsafe {
        IoCreateDevice(
            driver_object,
            0,
            &dev_name,
            NV_ADMIN_DEVICE_TYPE,
            FILE_DEVICE_SECURE_OPEN,
            0,
            &mut dev_obj,
        )
    };
    if st < 0 || dev_obj.is_null() {
        return NtStatus(st);
    }

    let link_st = unsafe { IoCreateSymbolicLink(&link_name, &dev_name) };
    if link_st < 0 {
        unsafe { IoDeleteDevice(dev_obj) };
        return NtStatus(link_st);
    }

    ADMIN_DEVICE_OBJ.store(dev_obj, Ordering::Release);
    NtStatus::SUCCESS
}

/// Tears down `\DosDevices\NvAdminDevice` and `\Device\NvAdminDevice` on driver unload.
pub unsafe fn destroy_admin_device() {
    let dev_obj = ADMIN_DEVICE_OBJ.swap(core::ptr::null_mut(), Ordering::AcqRel);
    if !dev_obj.is_null() {
        let mut link_name = UnicodeString::empty();
        unsafe {
            RtlInitUnicodeString(&mut link_name, LINK_NAME_UTF16.as_ptr());
            IoDeleteSymbolicLink(&link_name);
            IoDeleteDevice(dev_obj);
        }
    }
}
