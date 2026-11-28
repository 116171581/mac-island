//! Application and document icons, through the workspace's icon lookup.

use objc2::encode::Encoding;
use objc2::Encode as _;
use objc2::runtime::AnyObject;

use super::ffi::{self, CGImageRef, CGRect};
use super::objc;

/// An icon's pixels, ready to be encoded as a PNG.
pub(crate) struct IconPixels {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

/// Where [`shell_icon`] takes an icon from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellIconSource {
    /// The file or folder itself: its own icon (an application's, a document's).
    Item,
    /// Only the name's file type, as if a file of that name existed.
    FileType,
    /// The plain folder icon.
    Folder,
}

/// The icon every program of this kind shares, at the size the lists use.
const ICON_SIZE: u32 = 64;

fn icon_for(path: &str) -> Option<IconPixels> {
    let _pool = objc::AutoreleasePool::new();
    let workspace_class = objc::class("NSWorkspace")?;
    // SAFETY: `sharedWorkspace` returns the live singleton.
    let workspace: *mut AnyObject = unsafe { objc2::msg_send![workspace_class, sharedWorkspace] };
    if workspace.is_null() {
        return None;
    }
    let name = ffi::cf_string(path)?;
    // SAFETY: `name` is a live CFString (bridged to NSString) and the call returns an
    // autoreleased NSImage or nil.
    let image: *mut AnyObject = unsafe { objc2::msg_send![workspace, iconForFile: name] };
    // SAFETY: the string is no longer needed once the lookup copied it.
    unsafe { ffi::CFRelease(name) };
    if image.is_null() {
        return None;
    }
    // SAFETY: the call returns an autoreleased image that `image` owns; a null proposed rect
    // lets the image answer with its own best representation.
    let bitmap: CGImageRef = unsafe {
        objc2::msg_send![
            image,
            CGImageForProposedRect: std::ptr::null_mut::<CGRect>(),
            context: std::ptr::null_mut::<AnyObject>(),
            hints: std::ptr::null_mut::<AnyObject>()
        ]
    };
    if bitmap.is_null() {
        return None;
    }
    scaled(bitmap)
}

/// `bitmap` drawn at [`ICON_SIZE`], as RGBA rows.
fn scaled(bitmap: CGImageRef) -> Option<IconPixels> {
    let size = ICON_SIZE as usize;
    let mut bgra = vec![0u8; size * size * 4];
    // SAFETY: the colour space and the context are created for this buffer and both are
    // released below; the image stays alive for the caller's autorelease pool.
    unsafe {
        let space = ffi::CGColorSpaceCreateDeviceRGB();
        if space.is_null() {
            return None;
        }
        let context = ffi::CGBitmapContextCreate(
            bgra.as_mut_ptr().cast(),
            size,
            size,
            8,
            size * 4,
            space,
            ffi::BITMAP_BGRA,
        );
        ffi::CGColorSpaceRelease(space);
        if context.is_null() {
            return None;
        }
        ffi::CGContextDrawImage(context, CGRect::new(0.0, 0.0, ICON_SIZE as f64, ICON_SIZE as f64), bitmap);
        ffi::CGContextRelease(context);
    }
    let mut rgba = Vec::with_capacity(bgra.len());
    for pixel in bgra.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    Some(IconPixels { width: ICON_SIZE, height: ICON_SIZE, rgba })
}

// SAFETY: `CGRect` has the layout of the Objective-C struct of the same name, which is what
// `CGImageForProposedRect:` takes a pointer to.
unsafe impl objc2::Encode for CGRect {
    const ENCODING: Encoding = Encoding::Struct(
        "CGRect",
        &[
            Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]),
            Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]),
        ],
    );
}

// SAFETY: a pointer to that struct is encoded as a pointer to it.
unsafe impl objc2::RefEncode for CGRect {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

/// The extra-large icon a program file carries, or `None` when there is none.
pub(crate) fn exe_icon(path: &str) -> Option<IconPixels> {
    icon_for(path)
}

/// 路径能不能带图标：应用包，或可执行文件。Host labels ask for the program an agent
/// session runs in, and only a real program has an icon worth reading.
pub(crate) fn is_icon_source_shape(path: &str) -> bool {
    if !crate::path_text::is_absolute(path) {
        return false;
    }
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if metadata.is_dir() {
        return crate::path_text::extension(path).is_some_and(|extension| extension.eq_ignore_ascii_case("app"));
    }
    use std::os::unix::fs::PermissionsExt as _;
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
}

/// The icon for a file, a folder, or just a file type.
pub(crate) fn shell_icon(path: &str, source: ShellIconSource) -> Option<IconPixels> {
    match source {
        // The caller passes a real path for files, applications and shortcuts.
        ShellIconSource::Item => icon_for(path),
        // `file.<extension>` and `folder` are the Windows spellings; the macOS build
        // asks for the real path instead (see file_icons.rs), and falls back to the
        // generic document icon here.
        ShellIconSource::FileType => icon_for("/System/Library/CoreServices/Finder.app/Contents/Resources/GenericDocumentIcon.icns"),
        ShellIconSource::Folder => icon_for("/System/Library/CoreServices/Finder.app"),
    }
}
