//! COM apartments do not exist on macOS; the media and OCR workers still ask for
//! them, so both are no-ops that always succeed.

/// Stand-in for `CoInitializeEx`'s multithreaded apartment.
pub(crate) struct ComApartment {
    _private: (),
}

impl ComApartment {
    pub(crate) fn multithreaded() -> Result<Self, String> {
        Ok(Self { _private: () })
    }
}

/// Stand-in for WinRT's `RoInitialize`.
pub(crate) struct WinRtApartment {
    _private: (),
}

impl WinRtApartment {
    pub(crate) fn multithreaded() -> Result<Self, String> {
        Ok(Self { _private: () })
    }
}
