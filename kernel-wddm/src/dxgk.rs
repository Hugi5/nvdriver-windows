//! WDDM display miniport DDI (`displib!DxgkInitialize` + `DRIVER_INITIALIZATION_DATA` + `DxgkDdi*`).
//!
//! Layout and `DxgkInitialize` IOCTL handshake verified via REA (`[A]`) against `621.47`
//! `nvlddmkm.sys` (`DriverEntry` `0x1461f00b0`, `0x1461f2e10`, `displib!DxgkInitialize` `0x1400e2b1c`).

use crate::admin::{create_admin_device_and_hook, destroy_admin_device};
use crate::nt::{
    CmResourceList, DeviceObject, DriverObject, ExAllocatePool2, ExFreePoolWithTag, FileObject,
    IoBuildDeviceIoControlRequest, IoGetDeviceObjectPointer, IoStatusBlock, IofCallDriver, KEvent,
    KeInitializeEvent, KeWaitForSingleObject, NtStatusRaw, ObfDereferenceObject, Pvoid,
    RtlInitUnicodeString, UnicodeString, NVWIN_POOL_TAG, POOL_FLAG_NON_PAGED,
};
use crate::pci::{extract_bars_from_cm_resource_list, MappedBar0};
use core::ffi::c_void;
use core::mem::{offset_of, size_of};
use nv_win_abi::wddm::{
    is_supported_dxgk_interface_version, QueryAdapterInfoType,
    DRIVER_INITIALIZATION_DATA_SIZE_WDDM3_3, DXGKDDI_INTERFACE_VERSION_WDDM3_3,
    IOCTL_DXGK_INITIALIZE_V1, IOCTL_DXGK_INITIALIZE_V2, UMDRIVERPRIVATE_SIZE_621,
};
use nv_win_abi::NtStatus;
use nv_win_core::gpu::GpuAdapter;
use nv_win_core::rmapi::{
    dispatch_escape, fill_driver_caps_baseline, fill_query_segment4_header, fill_umdriver_private,
    RmServer,
};

/// Kernel `dxgkrnl!DxgkInitialize` entry function returned by `\Device\DxgKrnl`
/// internal IOCTL `0x00230047` (or fallback `0x0023003F`).
type DxgkInitializeFn = unsafe extern "system" fn(
    *mut DriverObject,
    *const UnicodeString,
    *mut DriverInitializationData,
) -> NtStatusRaw;

/// Per-adapter kernel context allocated in NonPagedPool during `DxgkDdiAddDevice`.
#[repr(C)]
pub struct WddmAdapterContext {
    pub physical_device_object: *mut DeviceObject,
    pub bar0_map: MappedBar0,
    pub adapter: GpuAdapter,
    pub rm_server: RmServer,
}

/// Subset of WDDM `DXGK_START_INFO` handed to `DxgkDdiStartDevice`.
#[repr(C)]
pub struct DxgkStartInfo {
    pub required_dma_queue_entry: u32,
    pub adapter_guid: [u8; 16],
    pub adapter_luid: u64,
    pub flags: u32,
}

/// Exact WDDM `DXGKARG_ESCAPE` layout verified against `nvlddmkm.sys` (`0x140e4d14d..0x140e4d170`).
#[repr(C)]
pub struct DxgkArgEscape {
    pub h_device: Pvoid,
    pub flags: u32,
    pub _pad0: u32,
    pub private_driver_data: Pvoid,
    pub private_driver_data_size: u32,
    pub _pad1: u32,
    pub h_context: Pvoid,
}

/// Exact WDDM `DXGKARG_QUERYADAPTERINFO` layout verified against `nvlddmkm.sys` (`0x141890de8..0x141890f85`).
#[repr(C)]
pub struct DxgkArgQueryAdapterInfo {
    pub r#type: u32,
    pub _pad0: u32,
    pub input_data: Pvoid,
    pub input_data_size: u32,
    pub _pad1: u32,
    pub output_data: Pvoid,
    pub output_data_size: u32,
    pub flags: u32,
    pub h_kmd_process_handle: Pvoid,
}

/// Exact `0x608`-byte (1,544-byte) WDDM 3.3 `DRIVER_INITIALIZATION_DATA` verified from
/// `621.47` `nvlddmkm.sys` (`0x1461f0563`, `0x1461f2e10`).
///
/// Allocated in NonPagedPool during `DriverEntry` to keep kernel stack frames well below 1,024 bytes.
#[repr(C)]
pub struct DriverInitializationData {
    /// `+0x00`: `DXGKDDI_INTERFACE_VERSION` (`0x11007` for WDDM 3.3 / `621.47`).
    pub version: u32,
    pub _pad0: u32,
    /// `+0x08`: `DxgkDdiAddDevice`
    pub dxgk_ddi_add_device:
        Option<unsafe extern "system" fn(*mut DeviceObject, *mut Pvoid) -> NtStatusRaw>,
    /// `+0x10`: `DxgkDdiStartDevice`
    pub dxgk_ddi_start_device: Option<
        unsafe extern "system" fn(
            Pvoid,
            *const DxgkStartInfo,
            *const CmResourceList,
            *mut u32,
            *mut u32,
        ) -> NtStatusRaw,
    >,
    /// `+0x18`: `DxgkDdiStopDevice`
    pub dxgk_ddi_stop_device: Option<unsafe extern "system" fn(Pvoid) -> NtStatusRaw>,
    /// `+0x20`: `DxgkDdiRemoveDevice`
    pub dxgk_ddi_remove_device: Option<unsafe extern "system" fn(Pvoid) -> NtStatusRaw>,
    /// `+0x28`: `DxgkDdiDispatchIoRequest`
    pub dxgk_ddi_dispatch_io_request:
        Option<unsafe extern "system" fn(Pvoid, u32, Pvoid) -> NtStatusRaw>,
    /// `+0x30`: `DxgkDdiInterruptRoutine` (non-paged)
    pub dxgk_ddi_interrupt_routine: Option<unsafe extern "system" fn(Pvoid, u32) -> u8>,
    /// `+0x38`: `DxgkDdiDpcRoutine` (non-paged)
    pub dxgk_ddi_dpc_routine: Option<unsafe extern "system" fn(Pvoid)>,
    /// `+0x40..+0x60`: `QueryChildRelations`, `QueryChildStatus`, `QueryDeviceDescriptor`,
    /// `SetPowerState`, `NotifyAcpiEvent` (5 slots)
    pub _reserved_40_68: [Pvoid; 5],
    /// `+0x68`: `DxgkDdiResetDevice` (non-paged)
    pub dxgk_ddi_reset_device: Option<unsafe extern "system" fn(Pvoid)>,
    /// `+0x70`: `DxgkDdiUnload`
    pub dxgk_ddi_unload: Option<unsafe extern "system" fn()>,
    /// `+0x78..+0x80`: `QueryInterface`, `ControlEtwLogging` (2 slots)
    pub _reserved_78_88: [Pvoid; 2],
    /// `+0x88`: `DxgkDdiQueryAdapterInfo`
    pub dxgk_ddi_query_adapter_info:
        Option<unsafe extern "system" fn(Pvoid, *mut DxgkArgQueryAdapterInfo) -> NtStatusRaw>,
    /// `+0x90..+0xf8`: Device/Allocation/Paging/Submit/Preempt/Pointer slots (14 slots)
    pub _reserved_90_100: [Pvoid; 14],
    /// `+0x100`: `DxgkDdiResetFromTimeout`
    pub dxgk_ddi_reset_from_timeout: Option<unsafe extern "system" fn(Pvoid) -> NtStatusRaw>,
    /// `+0x108`: `DxgkDdiRestartFromTimeout`
    pub dxgk_ddi_restart_from_timeout: Option<unsafe extern "system" fn(Pvoid) -> NtStatusRaw>,
    /// `+0x110`: `DxgkDdiEscape`
    pub dxgk_ddi_escape:
        Option<unsafe extern "system" fn(Pvoid, *const DxgkArgEscape) -> NtStatusRaw>,
    /// `+0x118..+0x608`: Remaining WDDM 1.0–3.3 DDI slots (`(0x608 - 0x118) / 8 = 158` slots)
    pub _reserved_118_608: [Pvoid; 158],
}

// Compile-time layout proofs matching REA offsets from 621.47 nvlddmkm.sys (0x1461f2e10).
const _: () = {
    assert!(size_of::<DriverInitializationData>() == DRIVER_INITIALIZATION_DATA_SIZE_WDDM3_3);
    assert!(offset_of!(DriverInitializationData, version) == 0x00);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_add_device) == 0x08);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_start_device) == 0x10);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_stop_device) == 0x18);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_remove_device) == 0x20);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_dispatch_io_request) == 0x28);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_interrupt_routine) == 0x30);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_dpc_routine) == 0x38);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_reset_device) == 0x68);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_unload) == 0x70);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_query_adapter_info) == 0x88);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_reset_from_timeout) == 0x100);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_restart_from_timeout) == 0x108);
    assert!(offset_of!(DriverInitializationData, dxgk_ddi_escape) == 0x110);

    assert!(offset_of!(DxgkArgEscape, h_device) == 0x00);
    assert!(offset_of!(DxgkArgEscape, flags) == 0x08);
    assert!(offset_of!(DxgkArgEscape, private_driver_data) == 0x10);
    assert!(offset_of!(DxgkArgEscape, private_driver_data_size) == 0x18);
    assert!(offset_of!(DxgkArgEscape, h_context) == 0x20);

    assert!(offset_of!(DxgkArgQueryAdapterInfo, r#type) == 0x00);
    assert!(offset_of!(DxgkArgQueryAdapterInfo, input_data) == 0x08);
    assert!(offset_of!(DxgkArgQueryAdapterInfo, input_data_size) == 0x10);
    assert!(offset_of!(DxgkArgQueryAdapterInfo, output_data) == 0x18);
    assert!(offset_of!(DxgkArgQueryAdapterInfo, output_data_size) == 0x20);
};

impl DriverInitializationData {
    /// Initializes a zeroed NonPagedPool `DriverInitializationData` in-place (zero stack footprint).
    pub unsafe fn init_in_place(dst: *mut Self) {
        unsafe {
            core::ptr::write_bytes(dst, 0, 1);
            let table = &mut *dst;
            table.version = DXGKDDI_INTERFACE_VERSION_WDDM3_3;
            table.dxgk_ddi_add_device = Some(dxgk_ddi_add_device);
            table.dxgk_ddi_start_device = Some(dxgk_ddi_start_device);
            table.dxgk_ddi_stop_device = Some(dxgk_ddi_stop_device);
            table.dxgk_ddi_remove_device = Some(dxgk_ddi_remove_device);
            table.dxgk_ddi_dispatch_io_request = Some(dxgk_ddi_dispatch_io_request);
            table.dxgk_ddi_interrupt_routine = Some(dxgk_ddi_interrupt_routine);
            table.dxgk_ddi_dpc_routine = Some(dxgk_ddi_dpc_routine);
            table.dxgk_ddi_reset_device = Some(dxgk_ddi_reset_device);
            table.dxgk_ddi_unload = Some(dxgk_ddi_unload);
            table.dxgk_ddi_query_adapter_info = Some(dxgk_ddi_query_adapter_info);
            table.dxgk_ddi_reset_from_timeout = Some(dxgk_ddi_reset_from_timeout);
            table.dxgk_ddi_restart_from_timeout = Some(dxgk_ddi_restart_from_timeout);
            table.dxgk_ddi_escape = Some(dxgk_ddi_escape);
        }
    }
}

/// Sends an internal IOCTL to `\Device\DxgKrnl` requesting the 8-byte `pfnDxgkInitialize` pointer.
unsafe fn query_dxgkrnl_init_fn(
    dev_obj: *mut DeviceObject,
    ioctl_code: u32,
) -> Result<DxgkInitializeFn, NtStatus> {
    let mut pfn_raw: usize = 0;
    let mut event = KEvent::zeroed();
    let mut iosb = IoStatusBlock::default();
    unsafe { KeInitializeEvent(&mut event, 0, 0) };

    let irp = unsafe {
        IoBuildDeviceIoControlRequest(
            ioctl_code,
            dev_obj,
            core::ptr::null_mut(),
            0,
            (&mut pfn_raw as *mut usize).cast::<c_void>(),
            size_of::<usize>() as u32,
            1, // InternalDeviceIoControl
            &mut event,
            &mut iosb,
        )
    };
    if irp.is_null() {
        return Err(NtStatus::INSUFFICIENT_RESOURCES);
    }

    let call_st = unsafe { IofCallDriver(dev_obj, irp) };
    let final_st = if call_st == NtStatus::PENDING.raw() {
        unsafe {
            KeWaitForSingleObject(
                (&mut event as *mut KEvent).cast(),
                0,
                0,
                0,
                core::ptr::null(),
            );
        }
        NtStatus(iosb.status)
    } else {
        NtStatus(call_st)
    };

    if !final_st.is_success() {
        return Err(final_st);
    }
    if pfn_raw == 0 {
        return Err(NtStatus::UNSUCCESSFUL);
    }
    Ok(unsafe { core::mem::transmute::<usize, DxgkInitializeFn>(pfn_raw) })
}

/// Exact REA-verified `displib!DxgkInitialize` sequence (`0x1400e2b1c`):
/// 1. Validates `init_data.version` against WDDM whitelist (`STATUS_REVISION_MISMATCH` if invalid).
/// 2. Opens `\Device\DxgKrnl`.
/// 3. Queries `pfnDxgkInitialize` via internal IOCTL `0x00230047` (fallback `0x0023003F` on
///    `STATUS_INVALID_DEVICE_REQUEST`).
/// 4. Calls `pfnDxgkInitialize(driver_object, registry_path, init_data)`.
pub unsafe fn dxgk_initialize(
    driver_object: *mut DriverObject,
    registry_path: *const UnicodeString,
    init_data: *mut DriverInitializationData,
) -> NtStatus {
    if driver_object.is_null() || registry_path.is_null() || init_data.is_null() {
        return NtStatus::INVALID_PARAMETER;
    }
    let version = unsafe { (*init_data).version };
    if !is_supported_dxgk_interface_version(version) {
        return NtStatus::REVISION_MISMATCH;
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
            0xC000_0000, // GENERIC_READ | GENERIC_WRITE (verified at 0x1400e2a4b)
            &mut file_obj,
            &mut dev_obj,
        )
    };
    if st < 0 || dev_obj.is_null() {
        return NtStatus(st);
    }

    let pfn_res = match unsafe { query_dxgkrnl_init_fn(dev_obj, IOCTL_DXGK_INITIALIZE_V2) } {
        Err(NtStatus::INVALID_DEVICE_REQUEST) => unsafe {
            query_dxgkrnl_init_fn(dev_obj, IOCTL_DXGK_INITIALIZE_V1)
        },
        other => other,
    };

    unsafe { ObfDereferenceObject(file_obj.cast()) };

    match pfn_res {
        Ok(pfn) => NtStatus(unsafe { pfn(driver_object, registry_path, init_data) }),
        Err(err) => err,
    }
}

/// Allocates `DriverInitializationData` in NonPagedPool, populates it, runs `dxgk_initialize`,
/// and frees the table so `DriverEntry` keeps a tiny kernel stack frame.
pub unsafe fn initialize_miniport_driver(
    driver_object: *mut DriverObject,
    registry_path: *const UnicodeString,
) -> NtStatus {
    let raw = unsafe {
        ExAllocatePool2(
            POOL_FLAG_NON_PAGED,
            size_of::<DriverInitializationData>(),
            NVWIN_POOL_TAG,
        )
    };
    if raw.is_null() {
        return NtStatus::INSUFFICIENT_RESOURCES;
    }

    let init_data = raw.cast::<DriverInitializationData>();
    unsafe { DriverInitializationData::init_in_place(init_data) };
    let status = unsafe { dxgk_initialize(driver_object, registry_path, init_data) };
    unsafe { ExFreePoolWithTag(raw, NVWIN_POOL_TAG) };
    if status.is_success() {
        let admin_st = unsafe { create_admin_device_and_hook(driver_object) };
        if !admin_st.is_success() {
            return admin_st;
        }
    }
    status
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
            size_of::<WddmAdapterContext>(),
            NVWIN_POOL_TAG,
        )
    };
    if raw.is_null() {
        return NtStatus::INSUFFICIENT_RESOURCES.raw();
    }

    let ctx = raw.cast::<WddmAdapterContext>();
    unsafe {
        core::ptr::write_bytes(ctx, 0, 1);
        let c = &mut *ctx;
        c.physical_device_object = physical_device_object;
        c.bar0_map = MappedBar0::unmapped();
        c.adapter = GpuAdapter::new_added();
        c.rm_server.init_zeroed();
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

unsafe extern "system" fn dxgk_ddi_dispatch_io_request(
    _miniport_device_context: Pvoid,
    _vid_pn_source_id: u32,
    _video_request_packet: Pvoid,
) -> NtStatusRaw {
    NtStatus::NOT_SUPPORTED.raw()
}

unsafe extern "system" fn dxgk_ddi_reset_device(_miniport_device_context: Pvoid) {}

unsafe extern "system" fn dxgk_ddi_unload() {
    unsafe { destroy_admin_device() };
}

unsafe extern "system" fn dxgk_ddi_query_adapter_info(
    miniport_device_context: Pvoid,
    query: *mut DxgkArgQueryAdapterInfo,
) -> NtStatusRaw {
    if miniport_device_context.is_null() || query.is_null() {
        return NtStatus::INVALID_PARAMETER.raw();
    }
    let ctx = unsafe { &*miniport_device_context.cast::<WddmAdapterContext>() };
    let q = unsafe { &mut *query };
    match QueryAdapterInfoType::from_raw(q.r#type) {
        Some(QueryAdapterInfoType::UmDriverPrivate) => {
            if q.output_data.is_null() || (q.output_data_size as usize) != UMDRIVERPRIVATE_SIZE_621
            {
                return NtStatus::INVALID_PARAMETER.raw();
            }
            let out = unsafe {
                core::slice::from_raw_parts_mut(
                    q.output_data.cast::<u8>(),
                    q.output_data_size as usize,
                )
            };
            match fill_umdriver_private(ctx.adapter.identity, 1, 0x0100, out) {
                Ok(()) => NtStatus::SUCCESS.raw(),
                Err(nv_err) => NtStatus::from_nv_status(nv_err).raw(),
            }
        }
        Some(QueryAdapterInfoType::DriverCaps) => {
            if q.output_data.is_null() || q.output_data_size == 0 {
                return NtStatus::INVALID_PARAMETER.raw();
            }
            let out = unsafe {
                core::slice::from_raw_parts_mut(
                    q.output_data.cast::<u8>(),
                    q.output_data_size as usize,
                )
            };
            match fill_driver_caps_baseline(out) {
                Ok(()) => NtStatus::SUCCESS.raw(),
                Err(nv_err) => NtStatus::from_nv_status(nv_err).raw(),
            }
        }
        Some(QueryAdapterInfoType::QuerySegment4) => {
            if q.output_data.is_null() || q.output_data_size == 0 {
                return NtStatus::INVALID_PARAMETER.raw();
            }
            let out = unsafe {
                core::slice::from_raw_parts_mut(
                    q.output_data.cast::<u8>(),
                    q.output_data_size as usize,
                )
            };
            match fill_query_segment4_header(out) {
                Ok(()) => NtStatus::SUCCESS.raw(),
                Err(nv_err) => NtStatus::from_nv_status(nv_err).raw(),
            }
        }
        Some(QueryAdapterInfoType::DdiVersion) => {
            if q.output_data.is_null() || q.output_data_size < 4 {
                return NtStatus::INVALID_PARAMETER.raw();
            }
            // Negotiated WDDM 3.3 DDI version (0x3300) matching 621.47 nvlddmkm.sys (0x14195f175).
            unsafe { *q.output_data.cast::<u32>() = 0x3300 };
            NtStatus::SUCCESS.raw()
        }
        _ => NtStatus::NOT_SUPPORTED.raw(),
    }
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

    let ctx = unsafe { &mut *miniport_device_context.cast::<WddmAdapterContext>() };
    let buf = unsafe {
        core::slice::from_raw_parts_mut(
            esc.private_driver_data.cast::<u8>(),
            esc.private_driver_data_size as usize,
        )
    };
    match dispatch_escape(&mut ctx.rm_server, ctx.adapter.identity, buf) {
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
