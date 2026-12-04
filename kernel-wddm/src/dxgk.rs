//! WDDM display miniport DDI skeleton (`DxgkInitialize` + `DxgkDdi*` callbacks).
//!
//! Phase 1 Bootstrap: provides the pure-Rust WDDM adapter lifecycle, BAR0 probing, and
//! `DxgkDdiEscape` bridge into `nv-win-core`. Exact WDDM 3.2 `DRIVER_INITIALIZATION_DATA`
//! field offsets and `displib` IOCTL contract will be verified bit-for-bit against `621.47`
//! `nvlddmkm.sys` via REA before live VM driver load.

use crate::nt::{
    CmResourceList, DeviceObject, DriverObject, ExAllocatePool2, ExFreePoolWithTag, FileObject,
    IoBuildDeviceIoControlRequest, IoGetDeviceObjectPointer, IoStatusBlock, IofCallDriver, KEvent,
    KeInitializeEvent, KeWaitForSingleObject, NtStatusRaw, ObfDereferenceObject, Pvoid,
    RtlInitUnicodeString, UnicodeString, NVWIN_POOL_TAG, POOL_FLAG_NON_PAGED,
};
use crate::pci::{extract_bars_from_cm_resource_list, MappedBar0};
use core::ffi::c_void;
use nv_win_abi::wddm::DXGKDDI_INTERFACE_VERSION_WDDM3_2;
use nv_win_abi::NtStatus;
use nv_win_core::gpu::GpuAdapter;
use nv_win_core::rmapi::dispatch_native_escape;

/// `IOCTL_VIDEO_DDI_INITIALIZE` internal control code sent by `displib` to `\Device\DxgKrnl`.
/// Placeholder value — verify exact code via REA on `621.47` `nvlddmkm.sys` before live load.
const IOCTL_DXGK_INITIALIZE_MINIPORT: u32 = 0x0023_003F;

/// Per-adapter kernel context allocated in NonPagedPool during `DxgkDdiAddDevice`.
#[repr(C)]
pub struct WddmAdapterContext {
    pub physical_device_object: *mut DeviceObject,
    pub bar0_map: MappedBar0,
    pub adapter: GpuAdapter,
}

/// Subset of WDDM `DXGK_START_INFO` handed to `DxgkDdiStartDevice`.
#[repr(C)]
pub struct DxgkStartInfo {
    pub required_dma_queue_entry: u32,
    pub adapter_guid: [u8; 16],
    pub adapter_luid: u64,
    pub flags: u32,
}

/// Subset of WDDM `DXGKARG_ESCAPE` handed to `DxgkDdiEscape`.
#[repr(C)]
pub struct DxgkArgEscape {
    pub h_device: Pvoid,
    pub flags: u32,
    pub private_driver_data: Pvoid,
    pub private_driver_data_size: u32,
    pub h_context: Pvoid,
}

/// Subset of WDDM `DXGKARG_QUERYADAPTERINFO`.
#[repr(C)]
pub struct DxgkArgQueryAdapterInfo {
    pub r#type: u32,
    pub input_data: Pvoid,
    pub input_data_size: u32,
    pub output_data: Pvoid,
    pub output_data_size: u32,
    pub flags: u32,
    pub h_kmd_process_handle: Pvoid,
}

/// Bootstrap WDDM `DRIVER_INITIALIZATION_DATA` callback table.
#[repr(C)]
pub struct DriverInitializationData {
    pub version: u32,
    pub _pad: u32,
    pub dxgk_ddi_add_device:
        unsafe extern "system" fn(*mut DeviceObject, *mut Pvoid) -> NtStatusRaw,
    pub dxgk_ddi_start_device: unsafe extern "system" fn(
        Pvoid,
        *const DxgkStartInfo,
        *const CmResourceList,
        *mut u32,
        *mut u32,
    ) -> NtStatusRaw,
    pub dxgk_ddi_stop_device: unsafe extern "system" fn(Pvoid) -> NtStatusRaw,
    pub dxgk_ddi_remove_device: unsafe extern "system" fn(Pvoid) -> NtStatusRaw,
    pub dxgk_ddi_unload: unsafe extern "system" fn(),
    pub dxgk_ddi_query_adapter_info:
        unsafe extern "system" fn(Pvoid, *mut DxgkArgQueryAdapterInfo) -> NtStatusRaw,
    pub dxgk_ddi_escape: unsafe extern "system" fn(Pvoid, *const DxgkArgEscape) -> NtStatusRaw,
    pub dxgk_ddi_interrupt_routine: unsafe extern "system" fn(Pvoid, u32) -> u8,
    pub dxgk_ddi_dpc_routine: unsafe extern "system" fn(Pvoid),
    pub dxgk_ddi_reset_from_timeout: unsafe extern "system" fn(Pvoid) -> NtStatusRaw,
    pub dxgk_ddi_restart_from_timeout: unsafe extern "system" fn(Pvoid) -> NtStatusRaw,
}

impl DriverInitializationData {
    pub const fn bootstrap() -> Self {
        Self {
            version: DXGKDDI_INTERFACE_VERSION_WDDM3_2,
            _pad: 0,
            dxgk_ddi_add_device,
            dxgk_ddi_start_device,
            dxgk_ddi_stop_device,
            dxgk_ddi_remove_device,
            dxgk_ddi_unload,
            dxgk_ddi_query_adapter_info,
            dxgk_ddi_escape,
            dxgk_ddi_interrupt_routine,
            dxgk_ddi_dpc_routine,
            dxgk_ddi_reset_from_timeout,
            dxgk_ddi_restart_from_timeout,
        }
    }
}

/// Connects to `\Device\DxgKrnl` and submits the WDDM miniport registration packet.
pub unsafe fn dxgk_initialize(
    driver_object: *mut DriverObject,
    registry_path: *const UnicodeString,
    init_data: &DriverInitializationData,
) -> NtStatus {
    if driver_object.is_null() || registry_path.is_null() {
        return NtStatus::INVALID_PARAMETER;
    }

    // UTF-16LE NUL-terminated "\Device\DxgKrnl"
    const DXGKRNL_NAME: [u16; 16] = [
        b'\\' as u16,
        b'D' as u16,
        b'e' as u16,
        b'v' as u16,
        b'i' as u16,
        b'c' as u16,
        b'e' as u16,
        b'\\' as u16,
        b'D' as u16,
        b'x' as u16,
        b'g' as u16,
        b'K' as u16,
        b'r' as u16,
        b'n' as u16,
        b'l' as u16,
        0,
    ];

    let mut dev_name = UnicodeString::empty();
    unsafe { RtlInitUnicodeString(&mut dev_name, DXGKRNL_NAME.as_ptr()) };

    let mut file_obj: *mut FileObject = core::ptr::null_mut();
    let mut dev_obj: *mut DeviceObject = core::ptr::null_mut();
    let st = unsafe {
        IoGetDeviceObjectPointer(
            &dev_name,
            0x001F_01FF, // FILE_ALL_ACCESS
            &mut file_obj,
            &mut dev_obj,
        )
    };
    if st < 0 || dev_obj.is_null() {
        return NtStatus(st);
    }

    #[repr(C)]
    struct DxgkInitPacket {
        driver_object: *mut DriverObject,
        registry_path: *const UnicodeString,
        init_data: *const DriverInitializationData,
    }

    let mut packet = DxgkInitPacket {
        driver_object,
        registry_path,
        init_data: init_data as *const DriverInitializationData,
    };
    let mut event = KEvent::zeroed();
    let mut iosb = IoStatusBlock::default();
    unsafe { KeInitializeEvent(&mut event, 0, 0) };

    let irp = unsafe {
        IoBuildDeviceIoControlRequest(
            IOCTL_DXGK_INITIALIZE_MINIPORT,
            dev_obj,
            (&mut packet as *mut DxgkInitPacket).cast::<c_void>(),
            core::mem::size_of::<DxgkInitPacket>() as u32,
            core::ptr::null_mut(),
            0,
            1, // InternalDeviceIoControl
            &mut event,
            &mut iosb,
        )
    };
    if irp.is_null() {
        unsafe { ObfDereferenceObject(file_obj.cast()) };
        return NtStatus::INSUFFICIENT_RESOURCES;
    }

    let call_st = unsafe { IofCallDriver(dev_obj, irp) };
    let final_st = if call_st == 0x0000_0103 {
        // STATUS_PENDING
        unsafe {
            KeWaitForSingleObject(
                (&mut event as *mut KEvent).cast(),
                0,
                0,
                0,
                core::ptr::null(),
            )
        };
        iosb.status
    } else {
        call_st
    };

    unsafe { ObfDereferenceObject(file_obj.cast()) };
    NtStatus(final_st)
}

unsafe extern "system" fn dxgk_ddi_add_device(
    physical_device_object: *mut DeviceObject,
    miniport_device_context: *mut Pvoid,
) -> NtStatusRaw {
    if physical_device_object.is_null() || miniport_device_context.is_null() {
        return NtStatus::INVALID_PARAMETER.raw();
    }

    let raw = unsafe {
        ExAllocatePool2(
            POOL_FLAG_NON_PAGED,
            core::mem::size_of::<WddmAdapterContext>(),
            NVWIN_POOL_TAG,
        )
    };
    if raw.is_null() {
        return NtStatus::INSUFFICIENT_RESOURCES.raw();
    }

    let ctx = raw.cast::<WddmAdapterContext>();
    unsafe {
        ctx.write(WddmAdapterContext {
            physical_device_object,
            bar0_map: MappedBar0::unmapped(),
            adapter: GpuAdapter::new_added(),
        });
        *miniport_device_context = raw;
    }
    NtStatus::SUCCESS.raw()
}

unsafe extern "system" fn dxgk_ddi_start_device(
    miniport_device_context: Pvoid,
    _dxgk_start_info: *const DxgkStartInfo,
    translated_resources: *const CmResourceList,
    number_of_video_present_sources: *mut u32,
    number_of_children: *mut u32,
) -> NtStatusRaw {
    if miniport_device_context.is_null() {
        return NtStatus::INVALID_PARAMETER.raw();
    }

    let ctx = unsafe { &mut *miniport_device_context.cast::<WddmAdapterContext>() };
    let (bar0, bar1) = unsafe { extract_bars_from_cm_resource_list(translated_resources) };
    let Some(mapped) = (unsafe { MappedBar0::map(bar0) }) else {
        return NtStatus::INSUFFICIENT_RESOURCES.raw();
    };
    ctx.bar0_map = mapped;

    if let Err(nv_err) = ctx.adapter.start_with_mmio(bar0, bar1, &ctx.bar0_map) {
        unsafe { ctx.bar0_map.unmap() };
        return NtStatus::from_nv_status(nv_err).raw();
    }

    if !number_of_video_present_sources.is_null() {
        unsafe { *number_of_video_present_sources = 1 };
    }
    if !number_of_children.is_null() {
        unsafe { *number_of_children = 1 };
    }
    NtStatus::SUCCESS.raw()
}

unsafe extern "system" fn dxgk_ddi_stop_device(miniport_device_context: Pvoid) -> NtStatusRaw {
    if miniport_device_context.is_null() {
        return NtStatus::INVALID_PARAMETER.raw();
    }
    let ctx = unsafe { &mut *miniport_device_context.cast::<WddmAdapterContext>() };
    ctx.adapter.stop();
    unsafe { ctx.bar0_map.unmap() };
    NtStatus::SUCCESS.raw()
}

unsafe extern "system" fn dxgk_ddi_remove_device(miniport_device_context: Pvoid) -> NtStatusRaw {
    if miniport_device_context.is_null() {
        return NtStatus::INVALID_PARAMETER.raw();
    }
    let ctx = unsafe { &mut *miniport_device_context.cast::<WddmAdapterContext>() };
    ctx.adapter.remove();
    unsafe { ctx.bar0_map.unmap() };
    unsafe { ExFreePoolWithTag(miniport_device_context, NVWIN_POOL_TAG) };
    NtStatus::SUCCESS.raw()
}

unsafe extern "system" fn dxgk_ddi_unload() {}

unsafe extern "system" fn dxgk_ddi_query_adapter_info(
    miniport_device_context: Pvoid,
    query: *mut DxgkArgQueryAdapterInfo,
) -> NtStatusRaw {
    if miniport_device_context.is_null() || query.is_null() {
        return NtStatus::INVALID_PARAMETER.raw();
    }
    NtStatus::NOT_SUPPORTED.raw()
}

unsafe extern "system" fn dxgk_ddi_escape(
    miniport_device_context: Pvoid,
    escape: *const DxgkArgEscape,
) -> NtStatusRaw {
    if miniport_device_context.is_null() || escape.is_null() {
        return NtStatus::INVALID_PARAMETER.raw();
    }
    let esc = unsafe { &*escape };
    if esc.private_driver_data.is_null() || esc.private_driver_data_size == 0 {
        return NtStatus::INVALID_PARAMETER.raw();
    }

    let ctx = unsafe { &*miniport_device_context.cast::<WddmAdapterContext>() };
    let buf = unsafe {
        core::slice::from_raw_parts_mut(
            esc.private_driver_data.cast::<u8>(),
            esc.private_driver_data_size as usize,
        )
    };
    match dispatch_native_escape(ctx.adapter.identity, buf) {
        Ok(_) => NtStatus::SUCCESS.raw(),
        Err(nv_err) => NtStatus::from_nv_status(nv_err).raw(),
    }
}

unsafe extern "system" fn dxgk_ddi_interrupt_routine(
    _miniport_device_context: Pvoid,
    _message_number: u32,
) -> u8 {
    0
}

unsafe extern "system" fn dxgk_ddi_dpc_routine(_miniport_device_context: Pvoid) {}

unsafe extern "system" fn dxgk_ddi_reset_from_timeout(
    _miniport_device_context: Pvoid,
) -> NtStatusRaw {
    NtStatus::SUCCESS.raw()
}

unsafe extern "system" fn dxgk_ddi_restart_from_timeout(
    _miniport_device_context: Pvoid,
) -> NtStatusRaw {
    NtStatus::SUCCESS.raw()
}
