//! `\Device\NvAdminDevice` / `\DosDevices\NvAdminDevice` control device and
//! `DriverObject->MajorFunction` hook-and-chain IRP dispatcher.
//!
//! REA `[A]`: `621.47` `nvlddmkm.sys` (`0x1461f05bd..0x1461f0a15`, `0x141996c70`, `0x141997ed0`):
//! - Creates `\Device\NvAdminDevice` (`DeviceType = 0x90DE`) and `\DosDevices\NvAdminDevice`.
//! - Saves `dxgkrnl`'s 28 `MajorFunction` pointers after `DxgkInitialize` and installs a
//!   multiplexer that inspects `DeviceObject->DeviceType` (`+0x48`):
//!   - `0x90DE` -> handles `IRP_MJ_CREATE`, `IRP_MJ_CLOSE`, and `IRP_MJ_DEVICE_CONTROL(0x08DE0008)`.
//!   - All other devices -> chains directly to `dxgkrnl`'s saved `MajorFunction[mj]`.

use crate::dxgk::WddmAdapterContext;
use crate::klog::{self, IOCTL_NV_ADMIN_READ_KLOG};
use crate::nt::{
    DeviceObject, DriverDispatchFn, DriverObject, ExAllocatePool2, ExFreePoolWithTag,
    IoCreateDevice, IoCreateSymbolicLink, IoDeleteDevice, IoDeleteSymbolicLink, IofCompleteRequest,
    Irp, NtStatusRaw, RtlInitUnicodeString, UnicodeString, DO_DEVICE_INITIALIZING, IO_NO_INCREMENT,
    IRP_MJ_CLOSE, IRP_MJ_COUNT, IRP_MJ_CREATE, IRP_MJ_DEVICE_CONTROL, NVWIN_POOL_TAG,
    POOL_FLAG_NON_PAGED,
};
use crate::sync::SpinLock;
use core::mem::size_of;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use nv_win_abi::wddm::{IOCTL_NV_ADMIN_ENUM_ADAPTERS, IOCTL_NV_ADMIN_ESCAPE};
use nv_win_abi::NtStatus;
use nv_win_core::rmapi::RmServer;

/// Verified `DeviceType` passed to `IoCreateDeviceSecure` in `nvlddmkm.sys` (`0x141996a55`).
pub const NV_ADMIN_DEVICE_TYPE: u32 = 0x90DE;
pub const FILE_DEVICE_SECURE_OPEN: u32 = 0x0000_0100;

static ADMIN_DEVICE_OBJ: AtomicPtr<DeviceObject> = AtomicPtr::new(core::ptr::null_mut());
static ADMIN_RM_SERVER: AtomicPtr<RmServer> = AtomicPtr::new(core::ptr::null_mut());
static ADMIN_DRIVER_OBJ: AtomicPtr<DriverObject> = AtomicPtr::new(core::ptr::null_mut());
static ADMIN_USE_FALLBACK_NAME: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
static ACTIVE_ADAPTER_CTX: AtomicPtr<WddmAdapterContext> = AtomicPtr::new(core::ptr::null_mut());
static ADMIN_LOCK: SpinLock = SpinLock::uninit();
static SAVED_DXGK_MAJOR: [AtomicUsize; IRP_MJ_COUNT] =
    [const { AtomicUsize::new(0) }; IRP_MJ_COUNT];

/// Publishes the active started `WddmAdapterContext` so `\\.\NvAdminDevice` reports live silicon identity.
pub fn set_active_adapter_ctx(ctx: *mut WddmAdapterContext) {
    ACTIVE_ADAPTER_CTX.store(ctx, Ordering::Release);
}

/// Clears the active `WddmAdapterContext` if it matches `ctx` (called during `StopDevice`/`RemoveDevice`).
pub fn clear_active_adapter_ctx(ctx: *mut WddmAdapterContext) {
    let _ = ACTIVE_ADAPTER_CTX.compare_exchange(
        ctx,
        core::ptr::null_mut(),
        Ordering::AcqRel,
        Ordering::Acquire,
    );
}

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

// Fallback UTF-16LE "\Device\NvAdminDeviceDiag" when another loaded driver holds "\Device\NvAdminDevice"
const FALLBACK_DEV_NAME_UTF16: [u16; 26] = [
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
    b'D' as u16,
    b'i' as u16,
    b'a' as u16,
    b'g' as u16,
    0,
];

// Fallback UTF-16LE "\DosDevices\NvAdminDeviceDiag"
const FALLBACK_LINK_NAME_UTF16: [u16; 30] = [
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
    b'D' as u16,
    b'i' as u16,
    b'a' as u16,
    b'g' as u16,
    0,
];

unsafe fn complete_irp(irp: *mut Irp, status: NtStatus, info: usize) -> NtStatusRaw {
    unsafe {
        (*irp).io_status.status = status.raw();
        (*irp).io_status.information = info;
        IofCompleteRequest(irp, IO_NO_INCREMENT);
    }
    status.raw()
}

unsafe fn handle_admin_device_control(irp: *mut Irp) -> NtStatusRaw {
    let stack = unsafe { (*irp).current_stack_location };
    if stack.is_null() {
        return unsafe { complete_irp(irp, NtStatus::INVALID_PARAMETER, 0) };
    }
    let ioctl = unsafe { (*stack).io_control_code };
    // Enforce METHOD_BUFFERED (low 2 bits == 0) matching nvlddmkm.sys 0x141997f28.
    let supported_ioctl = ioctl == IOCTL_NV_ADMIN_ESCAPE
        || ioctl == IOCTL_NV_ADMIN_ENUM_ADAPTERS
        || ioctl == IOCTL_NV_ADMIN_READ_KLOG;
    if (ioctl & 0x3) != 0 || !supported_ioctl {
        return unsafe { complete_irp(irp, NtStatus::INVALID_DEVICE_REQUEST, 0) };
    }

    let in_len = unsafe { (*stack).input_buffer_length } as usize;
    let out_len = unsafe { (*stack).output_buffer_length } as usize;
    let sys_buf = unsafe { (*irp).system_buffer };
    if ioctl == IOCTL_NV_ADMIN_READ_KLOG {
        if sys_buf.is_null() || out_len == 0 {
            return unsafe { complete_irp(irp, NtStatus::INVALID_PARAMETER, 0) };
        }
        let out = unsafe { core::slice::from_raw_parts_mut(sys_buf.cast::<u8>(), out_len) };
        let written = klog::read_into(out);
        return unsafe { complete_irp(irp, NtStatus::SUCCESS, written) };
    }
    let buf_len = in_len.min(out_len);
    if sys_buf.is_null() || buf_len == 0 {
        return unsafe { complete_irp(irp, NtStatus::INVALID_PARAMETER, 0) };
    }

    let srv_ptr = ADMIN_RM_SERVER.load(Ordering::Acquire);
    if srv_ptr.is_null() {
        return unsafe { complete_irp(irp, NtStatus::NO_SUCH_DEVICE, 0) };
    }

    let buf = unsafe { core::slice::from_raw_parts_mut(sys_buf.cast::<u8>(), buf_len) };
    let identity = {
        let ctx_ptr = ACTIVE_ADAPTER_CTX.load(Ordering::Acquire);
        if ctx_ptr.is_null() {
            None
        } else {
            unsafe { (*ctx_ptr).adapter.identity }
        }
    };
    let srv = unsafe { &mut *srv_ptr };
    let res = {
        let _guard = unsafe { ADMIN_LOCK.lock_raise_to_dpc() };
        if ioctl == IOCTL_NV_ADMIN_ENUM_ADAPTERS {
            srv.dispatch_admin_enum_adapters(buf)
        } else {
            srv.dispatch_admin_ioctl(identity, buf)
        }
    };
    match res {
        Ok(written) => unsafe { complete_irp(irp, NtStatus::SUCCESS, written) },
        Err(nv_err) => unsafe { complete_irp(irp, NtStatus::from_nv_status(nv_err), 0) },
    }
}

/// Multiplexer matching `nvlddmkm.sys` `0x141996c70`: intercepts `0x90DE` (`NvAdminDevice`)
/// IRPs and forwards all WDDM device IRPs directly to `dxgkrnl`'s saved `MajorFunction[mj]`.
unsafe extern "system" fn nvwin_major_dispatch(
    device_object: *mut DeviceObject,
    irp: *mut Irp,
) -> NtStatusRaw {
    if device_object.is_null() || irp.is_null() {
        return NtStatus::INVALID_PARAMETER.raw();
    }
    let stack = unsafe { (*irp).current_stack_location };
    if stack.is_null() {
        return unsafe { complete_irp(irp, NtStatus::INVALID_PARAMETER, 0) };
    }
    let mj = unsafe { (*stack).major_function } as usize;
    let dev_type = unsafe { (*device_object).device_type };

    if dev_type == NV_ADMIN_DEVICE_TYPE {
        return match mj as u8 {
            IRP_MJ_CREATE | IRP_MJ_CLOSE => unsafe { complete_irp(irp, NtStatus::SUCCESS, 0) },
            IRP_MJ_DEVICE_CONTROL => unsafe { handle_admin_device_control(irp) },
            _ => unsafe { complete_irp(irp, NtStatus::INVALID_DEVICE_REQUEST, 0) },
        };
    }

    if mj < IRP_MJ_COUNT {
        let saved = SAVED_DXGK_MAJOR[mj].load(Ordering::Acquire);
        if saved != 0 {
            let orig: DriverDispatchFn = unsafe { core::mem::transmute(saved) };
            return unsafe { orig(device_object, irp) };
        }
    }
    unsafe { complete_irp(irp, NtStatus::INVALID_DEVICE_REQUEST, 0) }
}

/// Hooks `DriverObject->MajorFunction` after `DxgkInitialize` (matching `0x1461f05bd..0x1461f0a15`)
/// and saves `driver_object` so `\Device\NvAdminDevice` can be created in `DxgkDdiAddDevice` and
/// deleted in `DxgkDdiRemoveDevice` for clean zero-reboot driver unloads.
pub unsafe fn hook_major_functions(driver_object: *mut DriverObject) -> NtStatus {
    if driver_object.is_null() {
        return NtStatus::INVALID_PARAMETER;
    }
    unsafe { ADMIN_LOCK.init() };
    ADMIN_DRIVER_OBJ.store(driver_object, Ordering::Release);

    // Save dxgkrnl's MajorFunction pointers and install our DeviceType multiplexer.
    let major_table = unsafe { &mut (*driver_object).major_function };
    for (i, slot) in major_table.iter_mut().enumerate() {
        let orig = slot.map_or(0usize, |f| f as usize);
        SAVED_DXGK_MAJOR[i].store(orig, Ordering::Release);
        *slot = Some(nvwin_major_dispatch);
    }
    NtStatus::SUCCESS
}

/// Ensures `\Device\NvAdminDevice` (or fallback `\Device\NvAdminDeviceDiag` on name collision)
/// and its NonPagedPool `RmServer` exist for active adapters.
pub unsafe fn ensure_admin_device_created() -> NtStatus {
    if !ADMIN_DEVICE_OBJ.load(Ordering::Acquire).is_null() {
        return NtStatus::SUCCESS;
    }
    let driver_object = ADMIN_DRIVER_OBJ.load(Ordering::Acquire);
    if driver_object.is_null() {
        return NtStatus::INVALID_PARAMETER;
    }

    let srv_raw =
        unsafe { ExAllocatePool2(POOL_FLAG_NON_PAGED, size_of::<RmServer>(), NVWIN_POOL_TAG) };
    if srv_raw.is_null() {
        return NtStatus::INSUFFICIENT_RESOURCES;
    }
    let srv_ptr = srv_raw.cast::<RmServer>();
    unsafe {
        core::ptr::write_bytes(srv_ptr, 0, 1);
        (*srv_ptr).init_zeroed();
    }

    let mut dev_name = UnicodeString::empty();
    let mut link_name = UnicodeString::empty();
    unsafe {
        RtlInitUnicodeString(&mut dev_name, DEV_NAME_UTF16.as_ptr());
        RtlInitUnicodeString(&mut link_name, LINK_NAME_UTF16.as_ptr());
    }

    let mut dev_obj: *mut DeviceObject = core::ptr::null_mut();
    let mut use_fallback = false;
    let mut st = unsafe {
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
        // Retry with diagnostic fallback name if another driver still holds \Device\NvAdminDevice.
        unsafe {
            RtlInitUnicodeString(&mut dev_name, FALLBACK_DEV_NAME_UTF16.as_ptr());
            RtlInitUnicodeString(&mut link_name, FALLBACK_LINK_NAME_UTF16.as_ptr());
        }
        dev_obj = core::ptr::null_mut();
        st = unsafe {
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
            unsafe { ExFreePoolWithTag(srv_raw, NVWIN_POOL_TAG) };
            return NtStatus(st);
        }
        use_fallback = true;
    }

    let link_st = unsafe { IoCreateSymbolicLink(&link_name, &dev_name) };
    if link_st < 0 {
        unsafe {
            IoDeleteDevice(dev_obj);
            ExFreePoolWithTag(srv_raw, NVWIN_POOL_TAG);
        }
        return NtStatus(link_st);
    }

    ADMIN_USE_FALLBACK_NAME.store(use_fallback, Ordering::Release);
    ADMIN_RM_SERVER.store(srv_ptr, Ordering::Release);
    ADMIN_DEVICE_OBJ.store(dev_obj, Ordering::Release);
    // Devices created outside `DriverEntry` (inside `DxgkDdiAddDevice`) MUST clear
    // `DO_DEVICE_INITIALIZING` (`0x80`) or `CreateFileW(\\.\NvAdminDevice)` fails with
    // `STATUS_NO_SUCH_DEVICE` (`ERROR_NO_SUCH_DEVICE = 433`).
    unsafe {
        (*dev_obj).flags &= !DO_DEVICE_INITIALIZING;
    }
    NtStatus::SUCCESS
}

/// Tears down `\DosDevices\NvAdminDevice`, `\Device\NvAdminDevice`, and the global `RmServer`.
/// Calling this when the last adapter is removed allows Windows to unload the `.sys` cleanly without reboot.
pub unsafe fn destroy_admin_device() {
    let dev_obj = ADMIN_DEVICE_OBJ.swap(core::ptr::null_mut(), Ordering::AcqRel);
    if !dev_obj.is_null() {
        let mut link_name = UnicodeString::empty();
        let ptr = if ADMIN_USE_FALLBACK_NAME.load(Ordering::Acquire) {
            FALLBACK_LINK_NAME_UTF16.as_ptr()
        } else {
            LINK_NAME_UTF16.as_ptr()
        };
        unsafe {
            RtlInitUnicodeString(&mut link_name, ptr);
            IoDeleteSymbolicLink(&link_name);
            IoDeleteDevice(dev_obj);
        }
    }
    let srv_ptr = ADMIN_RM_SERVER.swap(core::ptr::null_mut(), Ordering::AcqRel);
    if !srv_ptr.is_null() {
        unsafe { ExFreePoolWithTag(srv_ptr.cast(), NVWIN_POOL_TAG) };
    }
}
