//! Clean-room runtime GSP firmware file reader (`ZwCreateFile` / `ZwReadFile`).
//! Firmware blobs (`gsp_ga10x.bin`, `gsp_tu10x.bin`) are loaded at runtime from the
//! local Windows DriverStore and are never bundled into this repository.

use crate::nt::{
    ExAllocatePool2, ExFreePoolWithTag, FileStandardInformation, Handle, IoStatusBlock,
    ObjectAttributes, Pvoid, UnicodeString, ZwClose, ZwCreateFile, ZwQueryInformationFile,
    ZwReadFile, FILE_ATTRIBUTE_NORMAL, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_SHARE_READ,
    FILE_STANDARD_INFORMATION_CLASS, FILE_SYNCHRONOUS_IO_NONALERT, GENERIC_READ, NVWIN_POOL_TAG,
    OBJ_CASE_INSENSITIVE, OBJ_KERNEL_HANDLE, POOL_FLAG_NON_PAGED,
};
use nv_win_abi::NtStatus;

/// Maximum single firmware blob read size (128 MiB guard).
const MAX_FIRMWARE_BYTES: usize = 128 * 1024 * 1024;

pub struct FirmwareBuffer {
    ptr: *mut u8,
    len: usize,
}

impl FirmwareBuffer {
    pub fn as_slice(&self) -> &[u8] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

impl Drop for FirmwareBuffer {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { ExFreePoolWithTag(self.ptr.cast(), NVWIN_POOL_TAG) };
            self.ptr = core::ptr::null_mut();
            self.len = 0;
        }
    }
}

/// Reads an arbitrary DriverStore firmware file identified by NT path (`\SystemRoot\...` or `\??\...`).
pub unsafe fn load_firmware_file(nt_path: &mut UnicodeString) -> Result<FirmwareBuffer, NtStatus> {
    let mut handle: Handle = core::ptr::null_mut();
    let mut iosb = IoStatusBlock::default();
    let mut oa = ObjectAttributes {
        length: core::mem::size_of::<ObjectAttributes>() as u32,
        root_directory: core::ptr::null_mut(),
        object_name: nt_path as *mut UnicodeString,
        attributes: OBJ_CASE_INSENSITIVE | OBJ_KERNEL_HANDLE,
        security_descriptor: core::ptr::null_mut(),
        security_quality_of_service: core::ptr::null_mut(),
    };

    let st = unsafe {
        ZwCreateFile(
            &mut handle,
            GENERIC_READ,
            &mut oa,
            &mut iosb,
            core::ptr::null(),
            FILE_ATTRIBUTE_NORMAL,
            FILE_SHARE_READ,
            FILE_OPEN,
            FILE_SYNCHRONOUS_IO_NONALERT | FILE_NON_DIRECTORY_FILE,
            core::ptr::null_mut(),
            0,
        )
    };
    if st < 0 {
        return Err(NtStatus(st));
    }

    let mut std_info = FileStandardInformation {
        allocation_size: 0,
        end_of_file: 0,
        number_of_links: 0,
        delete_pending: 0,
        directory: 0,
        _pad: [0; 2],
    };
    let qst = unsafe {
        ZwQueryInformationFile(
            handle,
            &mut iosb,
            (&mut std_info as *mut FileStandardInformation).cast::<core::ffi::c_void>(),
            core::mem::size_of::<FileStandardInformation>() as u32,
            FILE_STANDARD_INFORMATION_CLASS,
        )
    };
    if qst < 0 || std_info.end_of_file <= 0 || (std_info.end_of_file as usize) > MAX_FIRMWARE_BYTES
    {
        unsafe { ZwClose(handle) };
        return Err(if qst < 0 {
            NtStatus(qst)
        } else {
            NtStatus::INVALID_PARAMETER
        });
    }

    let total_len = std_info.end_of_file as usize;
    let buf: Pvoid = unsafe { ExAllocatePool2(POOL_FLAG_NON_PAGED, total_len, NVWIN_POOL_TAG) };
    if buf.is_null() {
        unsafe { ZwClose(handle) };
        return Err(NtStatus::INSUFFICIENT_RESOURCES);
    }

    let offset: i64 = 0;
    let rst = unsafe {
        ZwReadFile(
            handle,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            &mut iosb,
            buf,
            total_len as u32,
            &offset,
            core::ptr::null(),
        )
    };
    unsafe { ZwClose(handle) };
    if rst < 0 {
        unsafe { ExFreePoolWithTag(buf, NVWIN_POOL_TAG) };
        return Err(NtStatus(rst));
    }

    Ok(FirmwareBuffer {
        ptr: buf.cast::<u8>(),
        len: iosb.information.min(total_len),
    })
}
