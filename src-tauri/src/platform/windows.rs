use crate::hardware::Gpu;
use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_FLAG, D3D11_FEATURE_D3D11_OPTIONS2,
    D3D11_FEATURE_DATA_D3D11_OPTIONS2, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

pub const ENGINE_BINARY: &str = "llama-server.exe";
pub const IMAGE_BINARY: &str = "image/sd-cli.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn detect_gpus() -> Vec<Gpu> {
    // The engine talks to GPUs through Vulkan. Without the loader it falls back to the CPU.
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let accelerated = std::path::Path::new(&system)
        .join("System32\\vulkan-1.dll")
        .exists();

    let mut gpus: Vec<Gpu> = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return gpus;
        };
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let len = desc.Description.iter().position(|c| *c == 0).unwrap_or(128);
            let name = String::from_utf16_lossy(&desc.Description[..len])
                .trim()
                .to_string();
            let gpu = Gpu {
                name,
                vram: desc.DedicatedVideoMemory as u64,
                shared: desc.SharedSystemMemory as u64,
                unified: is_unified(&adapter).unwrap_or(desc.DedicatedVideoMemory < 1 << 30),
                accelerated,
            };
            // Some drivers expose one card through several adapters.
            if !gpus
                .iter()
                .any(|g| g.name == gpu.name && g.vram == gpu.vram)
            {
                gpus.push(gpu);
            }
        }
    }
    gpus
}

/// True when the GPU shares system memory (integrated graphics).
unsafe fn is_unified(adapter: &IDXGIAdapter1) -> Option<bool> {
    let adapter: IDXGIAdapter = adapter.cast().ok()?;
    let mut device: Option<ID3D11Device> = None;
    D3D11CreateDevice(
        &adapter,
        D3D_DRIVER_TYPE_UNKNOWN,
        HMODULE::default(),
        D3D11_CREATE_DEVICE_FLAG(0),
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        None,
    )
    .ok()?;
    let mut options = D3D11_FEATURE_DATA_D3D11_OPTIONS2::default();
    device?
        .CheckFeatureSupport(
            D3D11_FEATURE_D3D11_OPTIONS2,
            &mut options as *mut _ as *mut _,
            std::mem::size_of_val(&options) as u32,
        )
        .ok()?;
    Some(options.UnifiedMemoryArchitecture.as_bool())
}

/// Keeps a console window from flashing up behind the app.
pub fn prepare_command(command: &mut tokio::process::Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Ties the engine's lifetime to ours: Windows ends it even if the app crashes.
pub struct ChildGuard(HANDLE);

unsafe impl Send for ChildGuard {}
unsafe impl Sync for ChildGuard {}

impl ChildGuard {
    pub fn attach(child: &tokio::process::Child) -> Option<Self> {
        unsafe {
            let job = Self(CreateJobObjectW(None, None).ok()?);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of_val(&info) as u32,
            )
            .ok()?;
            AssignProcessToJobObject(job.0, HANDLE(child.raw_handle()?)).ok()?;
            Some(job)
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
