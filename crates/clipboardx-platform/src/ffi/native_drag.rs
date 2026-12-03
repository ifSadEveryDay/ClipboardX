//! Outbound OS drag-and-drop for history items (text and files), so an item can be dragged
//! from the panel straight into another application.

use std::path::PathBuf;

/// Content offered to the drop target of an outbound drag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeDragData {
    /// Plain Unicode text.
    Text(String),
    /// Real on-disk files or folders.
    Files(Vec<PathBuf>),
}

/// Result of an outbound drag session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeDragOutcome {
    /// A target accepted the data.
    Dropped,
    /// The user cancelled (Esc) or released over a target that refused it.
    Cancelled,
    /// Outbound drag is not available on this platform or the session could not start.
    Unsupported,
}

/// Runs a blocking OS drag session for `data` from the current pointer position.
/// Must be called on the UI thread while the left mouse button is held.
pub fn start_native_drag(data: &NativeDragData) -> NativeDragOutcome {
    #[cfg(target_os = "windows")]
    {
        windows_impl::start_native_drag(data)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = data;
        NativeDragOutcome::Unsupported
    }
}

/// Encodes `text` as NUL-terminated UTF-16 little-endian bytes (`CF_UNICODETEXT`).
pub fn encode_unicode_text(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity((text.len() + 1) * 2);
    for unit in text.encode_utf16().chain(std::iter::once(0)) {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

/// Size of the Win32 `DROPFILES` header that precedes the path list in `CF_HDROP`.
pub const DROPFILES_HEADER_LEN: usize = 20;

/// Encodes `paths` as a `CF_HDROP` block: a `DROPFILES` header with `fWide = TRUE`, followed by
/// NUL-separated UTF-16 paths and a final extra NUL.
pub fn encode_hdrop(paths: &[PathBuf]) -> Vec<u8> {
    let mut out = Vec::with_capacity(DROPFILES_HEADER_LEN + 64 * paths.len().max(1));
    out.extend_from_slice(&(DROPFILES_HEADER_LEN as u32).to_le_bytes()); // pFiles
    out.extend_from_slice(&0i32.to_le_bytes()); // pt.x
    out.extend_from_slice(&0i32.to_le_bytes()); // pt.y
    out.extend_from_slice(&0i32.to_le_bytes()); // fNC
    out.extend_from_slice(&1i32.to_le_bytes()); // fWide
    for path in paths {
        let text = path.to_string_lossy();
        for unit in text.encode_utf16().chain(std::iter::once(0)) {
            out.extend_from_slice(&unit.to_le_bytes());
        }
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(target_os = "windows")]
mod windows_impl {
    #![allow(unsafe_code)]

    use std::mem::ManuallyDrop;

    use windows::Win32::Foundation::{
        DATA_S_SAMEFORMATETC, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
        DV_E_FORMATETC, E_NOTIMPL, E_OUTOFMEMORY, GlobalFree, HGLOBAL, OLE_E_ADVISENOTSUPPORTED,
        S_OK,
    };
    use windows::Win32::System::Com::{
        DATADIR_GET, DVASPECT_CONTENT, FORMATETC, IAdviseSink, IDataObject, IDataObject_Impl,
        IEnumFORMATETC, IEnumSTATDATA, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::{
        CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource,
        IDropSource_Impl,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::Shell::SHCreateStdEnumFmtEtc;
    use windows::core::{BOOL, Error, HRESULT, Ref, Result, implement};

    use super::{NativeDragData, NativeDragOutcome, encode_hdrop, encode_unicode_text};

    #[implement(IDataObject)]
    struct DragDataObject {
        format: u16,
        bytes: Vec<u8>,
    }

    impl DragDataObject {
        fn formatetc(&self) -> FORMATETC {
            FORMATETC {
                cfFormat: self.format,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            }
        }

        fn matches(&self, fmt: *const FORMATETC) -> bool {
            // SAFETY: OLE passes either null or a valid `FORMATETC` for the duration of the call.
            let Some(fmt) = (unsafe { fmt.as_ref() }) else {
                return false;
            };
            fmt.cfFormat == self.format
                && (fmt.tymed & TYMED_HGLOBAL.0 as u32) != 0
                && fmt.dwAspect == DVASPECT_CONTENT.0
        }
    }

    fn copy_to_hglobal(bytes: &[u8]) -> Result<HGLOBAL> {
        // SAFETY: Allocates a movable global block of at least one byte; ownership passes to
        // the receiver of the returned `STGMEDIUM` (released via `ReleaseStgMedium`).
        let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }?;
        // SAFETY: `handle` was just allocated above and is a valid movable block.
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            // SAFETY: `handle` is owned here and never handed out on this path.
            let _ = unsafe { GlobalFree(Some(handle)) };
            return Err(Error::from(E_OUTOFMEMORY));
        }
        // SAFETY: `ptr` points to at least `bytes.len()` writable bytes of the locked block,
        // which cannot overlap the Rust-owned `bytes` slice.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
            // Unlocking reports an "error" once the lock count reaches zero; that is expected.
            let _ = GlobalUnlock(handle);
        }
        Ok(handle)
    }

    impl IDataObject_Impl for DragDataObject_Impl {
        fn GetData(&self, pformatetcin: *const FORMATETC) -> Result<STGMEDIUM> {
            if !self.matches(pformatetcin) {
                return Err(Error::from(DV_E_FORMATETC));
            }
            let handle = copy_to_hglobal(&self.bytes)?;
            Ok(STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: handle },
                pUnkForRelease: ManuallyDrop::new(None),
            })
        }

        fn GetDataHere(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *mut STGMEDIUM,
        ) -> Result<()> {
            Err(Error::from(E_NOTIMPL))
        }

        fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
            if self.matches(pformatetc) {
                S_OK
            } else {
                DV_E_FORMATETC
            }
        }

        fn GetCanonicalFormatEtc(
            &self,
            _pformatectin: *const FORMATETC,
            pformatetcout: *mut FORMATETC,
        ) -> HRESULT {
            // SAFETY: OLE passes either null or a writable `FORMATETC` out-parameter.
            if let Some(out) = unsafe { pformatetcout.as_mut() } {
                out.ptd = std::ptr::null_mut();
            }
            DATA_S_SAMEFORMATETC
        }

        fn SetData(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *const STGMEDIUM,
            _frelease: BOOL,
        ) -> Result<()> {
            Err(Error::from(E_NOTIMPL))
        }

        fn EnumFormatEtc(&self, dwdirection: u32) -> Result<IEnumFORMATETC> {
            if dwdirection != DATADIR_GET.0 as u32 {
                return Err(Error::from(E_NOTIMPL));
            }
            let formats = [self.formatetc()];
            // SAFETY: `formats` is a valid slice that the shell copies into a new enumerator.
            unsafe { SHCreateStdEnumFmtEtc(&formats) }
        }

        fn DAdvise(
            &self,
            _pformatetc: *const FORMATETC,
            _advf: u32,
            _padvsink: Ref<'_, IAdviseSink>,
        ) -> Result<u32> {
            Err(Error::from(OLE_E_ADVISENOTSUPPORTED))
        }

        fn DUnadvise(&self, _dwconnection: u32) -> Result<()> {
            Err(Error::from(OLE_E_ADVISENOTSUPPORTED))
        }

        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
            Err(Error::from(OLE_E_ADVISENOTSUPPORTED))
        }
    }

    #[implement(IDropSource)]
    struct DragSource {}

    impl IDropSource_Impl for DragSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: MODIFIERKEYS_FLAGS,
        ) -> HRESULT {
            if fescapepressed.as_bool() {
                DRAGDROP_S_CANCEL
            } else if grfkeystate.0 & MK_LBUTTON.0 == 0 {
                DRAGDROP_S_DROP
            } else {
                S_OK
            }
        }

        fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    pub fn start_native_drag(data: &NativeDragData) -> NativeDragOutcome {
        let (format, bytes) = match data {
            NativeDragData::Text(text) => (CF_UNICODETEXT.0, encode_unicode_text(text)),
            NativeDragData::Files(paths) if !paths.is_empty() => (CF_HDROP.0, encode_hdrop(paths)),
            NativeDragData::Files(_) => return NativeDragOutcome::Unsupported,
        };
        let data_object: IDataObject = DragDataObject { format, bytes }.into();
        let drop_source: IDropSource = DragSource {}.into();
        let mut effect = DROPEFFECT::default();
        // SAFETY: OLE is initialized on the UI thread by the windowing layer; both COM objects
        // live until `DoDragDrop` returns, and `effect` is a valid out-parameter.
        let hr = unsafe { DoDragDrop(&data_object, &drop_source, DROPEFFECT_COPY, &mut effect) };
        if hr == DRAGDROP_S_DROP && effect.0 & DROPEFFECT_COPY.0 != 0 {
            NativeDragOutcome::Dropped
        } else if hr == DRAGDROP_S_DROP || hr == DRAGDROP_S_CANCEL {
            NativeDragOutcome::Cancelled
        } else {
            tracing::warn!(hresult = hr.0, "outbound drag failed to start");
            NativeDragOutcome::Unsupported
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(bytes: &[u8], ix: usize) -> u16 {
        u16::from_le_bytes([bytes[ix], bytes[ix + 1]])
    }

    #[test]
    fn unicode_text_is_utf16le_with_trailing_nul() {
        let bytes = encode_unicode_text("A你");
        assert_eq!(bytes.len(), 6);
        assert_eq!(u16_at(&bytes, 0), u16::from(b'A'));
        assert_eq!(u16_at(&bytes, 2), 0x4F60);
        assert_eq!(u16_at(&bytes, 4), 0);
    }

    #[test]
    fn hdrop_has_wide_header_and_double_nul_terminated_list() {
        let paths = vec![PathBuf::from("C:\\a.txt"), PathBuf::from("D:\\b")];
        let bytes = encode_hdrop(&paths);
        assert_eq!(&bytes[0..4], &20u32.to_le_bytes());
        assert_eq!(&bytes[16..20], &1i32.to_le_bytes());
        let list: Vec<u16> = bytes[DROPFILES_HEADER_LEN..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let expected: Vec<u16> = "C:\\a.txt\0D:\\b\0\0".encode_utf16().collect();
        assert_eq!(list, expected);
    }
}
