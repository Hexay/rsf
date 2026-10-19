//! A Direct3D 11 device on the hardware adapter or WARP.

use crate::assets::Res;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_FLAG, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::core::Interface;

pub struct Dx {
    pub device: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    /// Adapter description, e.g. "NVIDIA GeForce ..." or "Microsoft Basic Render Driver".
    pub adapter: String,
}

pub fn create(warp: bool) -> Res<Dx> {
    let mut device = None;
    let mut ctx = None;
    let kind = if warp {
        D3D_DRIVER_TYPE_WARP
    } else {
        D3D_DRIVER_TYPE_HARDWARE
    };
    // SAFETY: out-pointers are valid Options; no adapter is passed with a driver type.
    unsafe {
        D3D11CreateDevice(
            None,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut ctx),
        )?;
    }
    let device: ID3D11Device = device.ok_or("no D3D11 device")?;
    let ctx = ctx.ok_or("no D3D11 context")?;
    let dxgi: IDXGIDevice = device.cast()?;
    // SAFETY: plain COM getters on a live device.
    let desc = unsafe { dxgi.GetAdapter()?.GetDesc()? };
    let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(128);
    Ok(Dx {
        device,
        ctx,
        adapter: String::from_utf16_lossy(&desc.Description[..end]),
    })
}
