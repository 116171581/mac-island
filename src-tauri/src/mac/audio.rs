//! The default output device's volume, through CoreAudio.

/// Which device role the caller wants; macOS has one default output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutputRole {
    Multimedia,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AudioObjectPropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

const fn fourcc(bytes: &[u8; 4]) -> u32 {
    ((bytes[0] as u32) << 24) | ((bytes[1] as u32) << 16) | ((bytes[2] as u32) << 8) | bytes[3] as u32
}

/// `kAudioObjectSystemObject`.
const SYSTEM_OBJECT: u32 = 1;
/// `kAudioHardwarePropertyDefaultOutputDevice`.
const DEFAULT_OUTPUT: u32 = fourcc(b"dOut");
/// `kAudioObjectPropertyScopeGlobal` / `kAudioObjectPropertyScopeOutput`.
const SCOPE_GLOBAL: u32 = fourcc(b"glob");
const SCOPE_OUTPUT: u32 = fourcc(b"outp");
/// `kAudioDevicePropertyVolumeScalar`.
const VOLUME_SCALAR: u32 = fourcc(b"volm");

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const AudioObjectPropertyAddress,
        qualifier_size: u32,
        qualifier: *const core::ffi::c_void,
        size: *mut u32,
        out: *mut core::ffi::c_void,
    ) -> i32;
    fn AudioObjectSetPropertyData(
        object: u32,
        address: *const AudioObjectPropertyAddress,
        qualifier_size: u32,
        qualifier: *const core::ffi::c_void,
        size: u32,
        data: *const core::ffi::c_void,
    ) -> i32;
    fn AudioObjectHasProperty(object: u32, address: *const AudioObjectPropertyAddress) -> u8;
}

fn address(selector: u32, scope: u32, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { selector, scope, element }
}

fn default_output_device() -> Result<u32, String> {
    let address = address(DEFAULT_OUTPUT, SCOPE_GLOBAL, 0);
    let mut device: u32 = 0;
    let mut size = u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4);
    // SAFETY: the address and out pointer are live locals of the size handed to the call.
    let status = unsafe {
        AudioObjectGetPropertyData(SYSTEM_OBJECT, &address, 0, std::ptr::null(), &mut size, (&raw mut device).cast())
    };
    if status != 0 || device == 0 {
        return Err(format!("没有可用的默认音频输出设备（错误 {status}）"));
    }
    Ok(device)
}

/// The device the system plays music through.
pub(crate) struct AudioDevices;

impl AudioDevices {
    pub(crate) fn open() -> Result<Self, String> {
        default_output_device().map(|_| Self)
    }

    pub(crate) fn default_output(&self, _role: OutputRole) -> Result<AudioOutput, String> {
        let device = default_output_device()?;
        Ok(AudioOutput { device })
    }
}

/// One output device.
pub(crate) struct AudioOutput {
    device: u32,
}

impl AudioOutput {
    pub(crate) fn id(&self) -> Result<String, String> {
        Ok(format!("coreaudio:{}", self.device))
    }

    pub(crate) fn volume(&self) -> Result<OutputVolume, String> {
        Ok(OutputVolume { device: self.device })
    }

    pub(crate) fn peak_meter(&self) -> Result<PeakMeter, String> {
        Ok(PeakMeter)
    }
}

/// The device's volume control.
pub(crate) struct OutputVolume {
    device: u32,
}

/// The element the device exposes its main volume on, 0 when it does not.
fn volume_element(device: u32) -> u32 {
    for element in [0u32, 1, 2] {
        let address = address(VOLUME_SCALAR, SCOPE_OUTPUT, element);
        // SAFETY: a plain property query.
        if unsafe { AudioObjectHasProperty(device, &address) } != 0 {
            return element;
        }
    }
    0
}

impl OutputVolume {
    pub(crate) fn level(&self) -> Result<f32, String> {
        let address = address(VOLUME_SCALAR, SCOPE_OUTPUT, volume_element(self.device));
        let mut level: f32 = 0.0;
        let mut size = u32::try_from(std::mem::size_of::<f32>()).unwrap_or(4);
        // SAFETY: the address and out pointer are live locals of the matching size.
        let status = unsafe {
            AudioObjectGetPropertyData(self.device, &address, 0, std::ptr::null(), &mut size, (&raw mut level).cast())
        };
        if status != 0 {
            return Err(format!("无法读取音量（错误 {status}）"));
        }
        Ok(level.clamp(0.0, 1.0))
    }

    pub(crate) fn set_level(&self, level: f32) -> Result<(), String> {
        let address = address(VOLUME_SCALAR, SCOPE_OUTPUT, volume_element(self.device));
        let value = level.clamp(0.0, 1.0);
        // SAFETY: the address and value pointer are live locals of the matching size.
        let status = unsafe {
            AudioObjectSetPropertyData(self.device, &address, 0, std::ptr::null(), 4, (&raw const value).cast())
        };
        if status != 0 {
            return Err(format!("无法设置音量（错误 {status}）"));
        }
        Ok(())
    }
}

/// The output's peak level.
///
/// A tap on the output is what measures this on Windows; macOS only exposes the
/// signal to audio units, so the visualiser stays quiet.
pub(crate) struct PeakMeter;

impl PeakMeter {
    pub(crate) fn peak(&self) -> Result<f32, String> {
        Ok(0.0)
    }
}
