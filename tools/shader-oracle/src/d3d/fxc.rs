//! d3dcompiler_47 (the compiler behind fxc.exe, shipped with Windows): HLSL -> DXBC for the
//! self-test, and DXBC -> disassembly for the layout checks.

use crate::assets::Res;
use windows::Win32::Graphics::Direct3D::Fxc::{
    D3DCOMPILE_IEEE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile, D3DDisassemble,
};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::core::PCSTR;

fn blob_bytes(b: &ID3DBlob) -> Vec<u8> {
    // SAFETY: the blob owns GetBufferSize() bytes at GetBufferPointer() for its lifetime.
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }
        .to_vec()
}

/// Compiles `source`'s `entry` for `target` (`vs_5_0`, `ps_5_0`).
pub fn compile(source: &str, entry: &str, target: &str) -> Res<Vec<u8>> {
    let entry = std::ffi::CString::new(entry)?;
    let target = std::ffi::CString::new(target)?;
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: every pointer is valid for the call; outputs are written to the two Options.
    let r = unsafe {
        D3DCompile(
            source.as_ptr() as *const _,
            source.len(),
            PCSTR::null(),
            None,
            None,
            PCSTR(entry.as_ptr() as *const u8),
            PCSTR(target.as_ptr() as *const u8),
            D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_IEEE_STRICTNESS,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(e) = r {
        let msg = errors
            .map(|b| String::from_utf8_lossy(&blob_bytes(&b)).into_owned())
            .unwrap_or_default();
        return Err(format!("D3DCompile: {e} {msg}").into());
    }
    Ok(blob_bytes(&code.ok_or("D3DCompile returned no code")?))
}

/// `fxc /dumpbin`-style disassembly.
pub fn disassemble(dxbc: &[u8]) -> Res<String> {
    // SAFETY: `dxbc` is valid for its length; the result blob is owned by the returned COM object.
    let b = unsafe { D3DDisassemble(dxbc.as_ptr() as *const _, dxbc.len(), 0, PCSTR::null())? };
    Ok(String::from_utf8_lossy(&blob_bytes(&b))
        .trim_end_matches('\0')
        .to_string())
}
