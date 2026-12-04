//! 图片文字识别：用系统自带的 Vision 框架（`VNRecognizeTextRequest`）。
//!
//! 它是 Windows 侧 `Windows.Media.Ocr` 的对位实现：模型随系统分发、离线运行、不用
//! 额外下载。框架本身在进程里没有别的引用，所以按路径 `dlopen` 一次，让运行时把
//! 它的类注册进 Objective-C 运行时；系统没有这个框架时只损失 OCR，不影响启动。

use std::ffi::{c_char, c_void, CString};
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;

use super::objc::{self, AutoreleasePool};

/// 框架的二进制路径。系统未安装时 `dlopen` 失败，调用方拿到错误。
const VISION_LIBRARY: &str = "/System/Library/Frameworks/Vision.framework/Vision";
/// `RTLD_LAZY | RTLD_GLOBAL`：全局加载，ObjC 运行时才能按名字找到类。
const RTLD_LAZY_GLOBAL: i32 = 0x1 | 0x8;
/// 优先请求的语言。系统缺哪个就用剩下的；一个都没有时交给系统的默认语言。
const PREFERRED_LANGUAGES: [&str; 3] = ["zh-Hans", "zh-Hant", "en-US"];
/// `VNRequestTextRecognitionLevelAccurate`：系统默认的精确档（0 是精确，1 是快速）。
const RECOGNITION_ACCURATE: isize = 0;
/// 小于这个边的截图先放大再识别，细笔画的小字命中率明显更高。
const SMALL_EDGE: u32 = 160;
/// 放大后的边长上限，避免超长条状选区把耗时拉高。
const MAX_EDGE: u32 = 4000;

extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
}

fn framework() -> Result<(), String> {
    static LOADED: OnceLock<Result<(), String>> = OnceLock::new();
    LOADED
        .get_or_init(|| {
            let path = CString::new(VISION_LIBRARY).map_err(|error| error.to_string())?;
            // SAFETY: the path is NUL-terminated and lives for the call; the flags are the
            // documented `dlopen` modes. The loader keeps the image for the whole process.
            let handle = unsafe { dlopen(path.as_ptr(), RTLD_LAZY_GLOBAL) };
            if handle.is_null() {
                Err("系统的 Vision 框架不可用".to_string())
            } else {
                Ok(())
            }
        })
        .clone()
}

/// 一行识别结果：文字 + 在原图里的像素矩形。
pub(crate) struct OcrLine {
    pub(crate) text: String,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

/// 交给 Vision 的那张图：像素尺寸 + 相对调用方图片的放大倍数。
#[derive(Clone, Copy)]
struct Frame {
    width: f64,
    height: f64,
    scale: f64,
}

/// 识别 PNG 里的文字，按行返回（换行分隔）。
pub(crate) fn recognize(png: &[u8]) -> Result<String, String> {
    Ok(recognize_lines(png)?
        .into_iter()
        .map(|line| line.text)
        .collect::<Vec<_>>()
        .join("\n"))
}

/// 按行识别，带回每行的位置（划词翻译要把译文画在原文下面）。
pub(crate) fn recognize_lines(png: &[u8]) -> Result<Vec<OcrLine>, String> {
    let _pool = AutoreleasePool::new();
    framework()?;
    let (bytes, frame) = prepared(png)?;
    let request = request()?;
    let data = data(&bytes)?;
    let handler = handler(data)?;
    let requests = request_array(&request)?;
    perform(&handler, requests)?;
    lines(&request, frame)
}

/// 按需放大后重新编码，返回 PNG 字节与对应的 [`Frame`]。
fn prepared(png: &[u8]) -> Result<(Vec<u8>, Frame), String> {
    let image = image::load_from_memory(png)
        .map_err(|error| format!("无法解析图片：{error}"))?
        .to_rgba8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err("图片尺寸为 0".into());
    }
    let longest = width.max(height);
    let scale = if longest < SMALL_EDGE && longest.saturating_mul(2) <= MAX_EDGE { 2 } else { 1 };
    if scale == 1 {
        return Ok((png.to_vec(), Frame { width: f64::from(width), height: f64::from(height), scale: 1.0 }));
    }
    let (scaled_width, scaled_height) = (width * scale, height * scale);
    let resized = image::imageops::resize(&image, scaled_width, scaled_height, image::imageops::FilterType::CatmullRom);
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(resized)
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .map_err(|error| format!("无法编码放大后的图片：{error}"))?;
    Ok((
        bytes,
        Frame { width: f64::from(scaled_width), height: f64::from(scaled_height), scale: f64::from(scale) },
    ))
}

/// 一个配置好的精确识别请求；所有权在调用方（`Retained` 在 drop 时释放）。
fn request() -> Result<Retained<AnyObject>, String> {
    let class = objc::class("VNRecognizeTextRequest").ok_or_else(|| "系统的 Vision 框架不可用".to_string())?;
    // SAFETY: `alloc` returns a freshly owned instance that `init` initializes in place.
    let allocated: *mut AnyObject = unsafe { objc2::msg_send![class, alloc] };
    if allocated.is_null() {
        return Err("无法创建文字识别请求".to_string());
    }
    // SAFETY: `init` on a freshly allocated instance returns an owned object.
    let initialized: *mut AnyObject = unsafe { objc2::msg_send![allocated, init] };
    // SAFETY: the object came from `alloc`+`init`, so handing its +1 ownership to `Retained` is correct.
    let request = unsafe { Retained::from_raw(initialized) }.ok_or_else(|| "无法创建文字识别请求".to_string())?;
    // SAFETY: both setters exist on `VNRecognizeTextRequest` and take plain scalars.
    unsafe {
        let _: () = objc2::msg_send![&request, setRecognitionLevel: RECOGNITION_ACCURATE];
        let _: () = objc2::msg_send![&request, setUsesLanguageCorrection: true];
    }
    if let Some(languages) = languages(&request) {
        // SAFETY: the setter keeps the array of language identifiers it is given.
        let _: () = unsafe { objc2::msg_send![&request, setRecognitionLanguages: languages] };
    }
    Ok(request)
}

/// 本请求支持的语言里挑出 [`PREFERRED_LANGUAGES`]；空集合时返回 `None`（保持系统默认）。
fn languages(request: &AnyObject) -> Option<*mut AnyObject> {
    let mut error: *mut AnyObject = std::ptr::null_mut();
    // SAFETY: the getter answers with an autoreleased array and only writes to `error` on failure.
    let supported: *mut AnyObject =
        unsafe { objc2::msg_send![request, supportedRecognitionLanguagesAndReturnError: &mut error] };
    if supported.is_null() {
        return None;
    }
    // SAFETY: the getter returned an NSArray of NSString.
    let count: usize = unsafe { objc2::msg_send![supported, count] };
    let mut chosen = Vec::new();
    for index in 0..count {
        // SAFETY: `index` stays inside the array's bounds.
        let item: *mut AnyObject = unsafe { objc2::msg_send![supported, objectAtIndex: index] };
        if let Some(name) = objc::string_from(item) {
            if PREFERRED_LANGUAGES.contains(&name.as_str()) {
                chosen.push(item);
            }
        }
    }
    if chosen.is_empty() {
        return None;
    }
    // SAFETY: `array` builds an empty autoreleased mutable array.
    let array: *mut AnyObject = unsafe { objc2::msg_send![objc::class("NSMutableArray")?, array] };
    if array.is_null() {
        return None;
    }
    for item in chosen {
        // SAFETY: `array` is a live mutable array and `item` is retained by `supported`.
        let _: () = unsafe { objc2::msg_send![array, addObject: item] };
    }
    Some(array)
}

/// 图片字节包成 `NSData`（拷贝一份，随自动释放池回收）。
fn data(bytes: &[u8]) -> Result<*mut AnyObject, String> {
    let class = objc::class("NSData").ok_or_else(|| "Foundation 不可用".to_string())?;
    // SAFETY: `dataWithBytes:length:` copies `bytes`, which outlives the call, and returns
    // an autoreleased object.
    let value: *mut AnyObject =
        unsafe { objc2::msg_send![class, dataWithBytes: bytes.as_ptr(), length: bytes.len()] };
    if value.is_null() {
        Err("无法创建图片数据".to_string())
    } else {
        Ok(value)
    }
}

/// `VNImageRequestHandler` 直接吃 PNG 字节，省掉在 Rust 侧再解码成位图缓冲。
fn handler(data: *mut AnyObject) -> Result<Retained<AnyObject>, String> {
    let class = objc::class("VNImageRequestHandler").ok_or_else(|| "系统的 Vision 框架不可用".to_string())?;
    // SAFETY: `alloc` returns a freshly owned instance that `initWithData:options:` initializes.
    let allocated: *mut AnyObject = unsafe { objc2::msg_send![class, alloc] };
    if allocated.is_null() {
        return Err("无法创建图片请求处理器".to_string());
    }
    // SAFETY: `data` is a live NSData and a null options dictionary means "no options".
    let initialized: *mut AnyObject =
        unsafe { objc2::msg_send![allocated, initWithData: data, options: std::ptr::null_mut::<AnyObject>()] };
    // SAFETY: the object came from `alloc`+`initWithData:options:`, so it owns a +1 reference.
    unsafe { Retained::from_raw(initialized) }.ok_or_else(|| "图片数据无法用于识别".to_string())
}

/// 请求数组；`VNImageRequestHandler` 一次可以跑多个请求。
fn request_array(request: &AnyObject) -> Result<*mut AnyObject, String> {
    let class = objc::class("NSArray").ok_or_else(|| "Foundation 不可用".to_string())?;
    // SAFETY: the class method returns an autoreleased array holding `request`, which lives
    // until the end of this call.
    let array: *mut AnyObject = unsafe { objc2::msg_send![class, arrayWithObject: request] };
    if array.is_null() {
        Err("无法创建识别请求数组".to_string())
    } else {
        Ok(array)
    }
}

fn perform(handler: &AnyObject, requests: *mut AnyObject) -> Result<(), String> {
    let mut error: *mut AnyObject = std::ptr::null_mut();
    // SAFETY: the handler and the request array are live and the method runs synchronously.
    let succeeded: bool =
        unsafe { objc2::msg_send![handler, performRequests: requests, error: &mut error] };
    if succeeded {
        Ok(())
    } else {
        Err(failure(error))
    }
}

/// `NSError` 的本地化描述，用作界面上那行失败原因。
fn failure(error: *mut AnyObject) -> String {
    if error.is_null() {
        return "文字识别失败".to_string();
    }
    // SAFETY: `error` is the NSError the handler filled in; the getter returns an NSString.
    let message = objc::string_from(unsafe { objc2::msg_send![error, localizedDescription] });
    message.unwrap_or_else(|| "文字识别失败".to_string())
}

/// 读出每条观测的候选文字与包围盒，坐标换算回调用方图片的像素。
fn lines(request: &AnyObject, frame: Frame) -> Result<Vec<OcrLine>, String> {
    // SAFETY: the request has run, so `results` holds an NSArray of observations.
    let observations: *mut AnyObject = unsafe { objc2::msg_send![request, results] };
    if observations.is_null() {
        return Ok(Vec::new());
    }
    // SAFETY: `observations` is the NSArray just read from the request.
    let count: usize = unsafe { objc2::msg_send![observations, count] };
    let mut found = Vec::new();
    for index in 0..count {
        // SAFETY: `index` stays inside the array's bounds.
        let observation: *mut AnyObject = unsafe { objc2::msg_send![observations, objectAtIndex: index] };
        if observation.is_null() {
            continue;
        }
        let Some(text) = candidate(observation) else { continue };
        let Some(rect) = bounding_box(observation) else { continue };
        let scale = frame.scale;
        let x = (rect[0] * frame.width / scale).round() as i32;
        let y = ((1.0 - rect[1] - rect[3]) * frame.height / scale).round() as i32;
        let width = (rect[2] * frame.width / scale).round() as i32;
        let height = (rect[3] * frame.height / scale).round() as i32;
        if width <= 0 || height <= 0 {
            continue;
        }
        found.push(OcrLine { text, x, y, width, height });
    }
    Ok(found)
}

/// 观测里置信度最高的那条文字。
fn candidate(observation: *mut AnyObject) -> Option<String> {
    // SAFETY: the observation answers with an autoreleased array of candidates, best first.
    let candidates: *mut AnyObject = unsafe { objc2::msg_send![observation, topCandidates: 1usize] };
    if candidates.is_null() {
        return None;
    }
    // SAFETY: `candidates` is the NSArray just returned; the first element is a `VNRecognizedText`.
    let best: *mut AnyObject = unsafe { objc2::msg_send![candidates, firstObject] };
    if best.is_null() {
        return None;
    }
    // SAFETY: `VNRecognizedText` answers `string` with the recognized text as an NSString.
    let recognized: *mut AnyObject = unsafe { objc2::msg_send![best, string] };
    let text = crate::screenshot::ocr_text::normalize_ocr_line(objc::string_from(recognized)?.trim());
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// 观测的归一化包围盒 `[x, y, 宽, 高]`，原点在左下角。
fn bounding_box(observation: *mut AnyObject) -> Option<[f64; 4]> {
    let key = objc::nsstring("boundingBox")?;
    // SAFETY: key-value coding boxes the observation's `boundingBox` struct into an NSValue.
    let value: *mut AnyObject = unsafe { objc2::msg_send![observation, valueForKey: key] };
    if value.is_null() {
        return None;
    }
    let mut rect = [0f64; 4];
    // SAFETY: `NSValue` copies the four `CGFloat` fields of the stored `CGRect` into the
    // buffer it is handed, which is exactly the layout of `rect`.
    let _: () = unsafe { objc2::msg_send![value, getValue: rect.as_mut_ptr().cast::<c_void>()] };
    Some(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 手动验收用：`FLY_ISLAND_OCR_TEST_PNG=<png 路径> cargo test -- --ignored mac_ocr`。
    #[test]
    #[ignore = "需要外部 PNG 样例，手动运行"]
    fn mac_ocr_reads_a_sample_image() {
        let Ok(path) = std::env::var("FLY_ISLAND_OCR_TEST_PNG") else { return };
        let png = std::fs::read(path).unwrap();
        let text = recognize(&png).unwrap();
        eprintln!("=== OCR ===\n{text}\n===========");
        assert!(!text.trim().is_empty());
    }
}
