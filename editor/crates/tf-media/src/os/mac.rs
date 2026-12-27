// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! AVFoundation, VideoToolbox and ImageIO. Decoding and encoding run on the media engine of the chip,
//! and pictures stay in memory that the graphics processor can read directly.

use super::*;
use crate::frames::FrameIndex;
use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_av_foundation::*;
use objc2_avf_audio::*;
use objc2_core_audio_types::*;
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use objc2_core_media::*;
use objc2_core_video::*;
use objc2_foundation::*;
use objc2_image_io::*;
use objc2_metal::*;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};
use std::time::{Duration, Instant};
use tf_core::time::TICKS_PER_SAMPLE;
use tf_core::{Result, TICKS_PER_SECOND};

/// Apple documents these objects as usable from any thread, one at a time.
#[derive(Debug)]
struct Shared<T>(T);
unsafe impl<T> Send for Shared<T> {}
unsafe impl<T> Sync for Shared<T> {}

type Settings = Retained<NSDictionary<NSString, AnyObject>>;

fn settings(pairs: &[(&NSString, &AnyObject)]) -> Settings {
    let (keys, values): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}
fn ns(s: &CFString) -> &NSString {
    // SAFETY: the two string types are the same object.
    unsafe { &*(s as *const CFString as *const NSString) }
}
fn cf(d: &Settings) -> &CFDictionary {
    // SAFETY: the two dictionary types are the same object.
    unsafe { &*(Retained::as_ptr(d) as *const CFDictionary) }
}
fn number(v: u32) -> Retained<NSNumber> {
    NSNumber::new_u32(v)
}
fn url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}
/// The system reports some problems by throwing, which would end the whole program. Every step with
/// its media classes runs in here and leaves an ordinary error instead.
fn guarded<T>(code: &'static str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    objc2::exception::catch(AssertUnwindSafe(|| autoreleasepool(|_| f())))
        .unwrap_or_else(|e| Err(CoreError::new(code, format!("macOS refused: {}", e.map_or("no reason given".into(), |e| e.to_string())))))
}

fn reason(e: Option<Retained<NSError>>) -> String {
    let Some(e) = e else { return String::new() };
    let why = e.localizedFailureReason().map(|r| format!(" {r}")).unwrap_or_default();
    format!("{}{why} ({} {})", e.localizedDescription(), e.domain(), e.code())
}
fn code(v: u32) -> String {
    v.to_be_bytes().iter().map(|b| *b as char).collect::<String>().trim().to_string()
}

/// Rounded up, so that asking for the time of a frame never lands on the one before.
fn ticks(t: CMTime) -> Ticks {
    if t.timescale <= 0 { 0 } else { (t.value as i128 * TICKS_PER_SECOND as i128 + t.timescale as i128 - 1).div_euclid(t.timescale as i128) as i64 }
}
fn time(t: Ticks) -> CMTime {
    // SAFETY: plain arithmetic.
    unsafe { CMTime::new(t, TICKS_PER_SECOND as i32) }
}

#[allow(deprecated)] // The replacement needs a run loop, and a local file loads at once.
fn open(path: &Path) -> Result<Retained<AVURLAsset>> {
    unsafe {
        let yes = NSNumber::new_bool(true);
        let asset = AVURLAsset::URLAssetWithURL_options(&url(path), Some(&settings(&[(AVURLAssetPreferPreciseDurationAndTimingKey, &yes)])));
        // A film can name another file as the place of its pictures. Nobody allowed reading that one.
        if asset.tracks().iter().any(|t| !t.isSelfContained()) {
            return Err(CoreError::new("unreadable_media", "The film keeps its picture or sound in another file. Import that file instead"));
        }
        Ok(asset)
    }
}

#[allow(deprecated)] // The replacement needs a run loop, and a local file loads at once.
fn track(asset: &AVURLAsset, sound: bool) -> Option<Retained<AVAssetTrack>> {
    unsafe { asset.tracksWithMediaType(if sound { AVMediaTypeAudio } else { AVMediaTypeVideo }?).firstObject() }
}

fn description(track: &AVAssetTrack) -> Option<Retained<CMFormatDescription>> {
    unsafe {
        let d = track.formatDescriptions().firstObject()?;
        // SAFETY: Apple guarantees the element type of this array.
        Some(Retained::cast_unchecked(d))
    }
}

/// Text or number stored under a key of the format.
fn extension(d: &CMFormatDescription, key: &CFString) -> Option<CFRetained<CFPropertyList>> {
    unsafe { d.extension(key) }
}
fn is(d: &CMFormatDescription, key: &CFString, value: &CFString) -> bool {
    extension(d, key).is_some_and(|v| v.downcast_ref::<CFString>().is_some_and(|v| v == value))
}

fn transfer(d: &CMFormatDescription) -> Transfer {
    unsafe {
        let key = kCMFormatDescriptionExtension_TransferFunction;
        match () {
            _ if is(d, key, kCMFormatDescriptionTransferFunction_ITU_R_2100_HLG) => Transfer::Hlg,
            _ if is(d, key, kCMFormatDescriptionTransferFunction_SMPTE_ST_2084_PQ) => Transfer::Pq,
            _ => Transfer::Sdr,
        }
    }
}

fn matrix(d: &CMFormatDescription, height: f64) -> Matrix {
    unsafe {
        let key = kCMFormatDescriptionExtension_YCbCrMatrix;
        match () {
            _ if is(d, key, kCVImageBufferYCbCrMatrix_ITU_R_601_4) => Matrix::Bt601,
            _ if is(d, key, kCVImageBufferYCbCrMatrix_ITU_R_2020) => Matrix::Bt2020,
            // Untagged files follow the usual convention: HD is BT.709, smaller pictures BT.601.
            _ if extension(d, key).is_none() && height < 720.0 => Matrix::Bt601,
            _ => Matrix::Bt709,
        }
    }
}

fn codec_name(v: u32) -> String {
    match code(v).as_str() {
        "avc1" | "avc3" => "h264",
        "hvc1" | "hev1" | "dvh1" | "dvhe" | "muxa" => "hevc",
        "apco" | "apcs" | "apcn" | "apch" => "prores",
        "ap4h" | "ap4x" => "prores4444",
        "vp09" => "vp9",
        "av01" => "av1",
        "jpeg" | "mjpg" => "mjpeg",
        "aac" | "mp4a" => "aac",
        "lpcm" => "pcm",
        ".mp3" => "mp3",
        other => return other.to_lowercase(),
    }
    .into()
}

fn has_alpha(d: &CMFormatDescription) -> bool {
    let marked = unsafe { extension(d, kCMFormatDescriptionExtension_ContainsAlphaChannel) };
    marked.is_some_and(|v| v.downcast_ref::<CFBoolean>().is_some_and(|b| b.value())) || matches!(code(unsafe { d.media_sub_type() }).as_str(), "ap4h" | "ap4x" | "muxa")
}

fn bits(d: &CMFormatDescription) -> i64 {
    let stated = unsafe { extension(d, kCMFormatDescriptionExtension_BitsPerComponent) };
    let stated = stated.and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_i64()));
    stated.unwrap_or(if codec_name(unsafe { d.media_sub_type() }).starts_with("prores") { 10 } else { 8 })
}

pub fn probe(path: &Path) -> Result<Facts> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    autoreleasepool(|_| {
        let asset = open(path)?;
        let picture = track(&asset, false).and_then(|t| description(&t).map(|d| (t, d)));
        let sound = track(&asset, true).and_then(|t| description(&t));
        let video = match picture {
            None => None,
            Some((t, d)) => {
                if !unsafe { t.isDecodable() } {
                    return Err(CoreError::new("unreadable_media", format!("This Mac has no decoder for {} in {name}", codec_name(unsafe { d.media_sub_type() }))));
                }
                let index = index(&t)?;
                let (size, turn) = unsafe { (t.naturalSize(), t.preferredTransform()) };
                let (w, h) = ((turn.a * size.width + turn.c * size.height).abs(), (turn.b * size.width + turn.d * size.height).abs());
                let measured = index.rate();
                let snapped = measured.snap_to_standard();
                let close = (snapped.as_f64() - measured.as_f64()).abs() / measured.as_f64() < 0.002;
                Some(VideoInfo {
                    width: w.round() as u32,
                    height: h.round() as u32,
                    rate: if close { snapped } else { measured },
                    vfr: index.uneven(),
                    codec: codec_name(unsafe { d.media_sub_type() }),
                    pix_fmt: format!("{} bit", bits(&d)),
                    alpha: has_alpha(&d),
                    hdr: transfer(&d) != Transfer::Sdr,
                })
            }
        };
        let audio = sound.map(|d| {
            // SAFETY: the system hands out a pointer into the description, or null.
            let f = unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(&d).as_ref() };
            AudioInfo {
                sample_rate: f.map_or(48000, |f| f.mSampleRate as u32),
                channels: f.map_or(2, |f| f.mChannelsPerFrame),
                codec: f.map_or(String::new(), |f| codec_name(f.mFormatID)),
            }
        });
        let kind = match (&video, &audio) {
            (Some(_), _) => AssetKind::Video,
            (None, Some(_)) => AssetKind::Audio,
            _ => return Err(unreadable(&name)),
        };
        let duration = ticks(unsafe { asset.duration() });
        if duration <= 0 {
            return Err(CoreError::new("unreadable_media", format!("{name} does not say how long it is")));
        }
        Ok(Facts { kind, duration, video, audio })
    })
}

/// Times of all frames on the time line of the track, where edits made by the camera already apply.
fn index(t: &AVAssetTrack) -> Result<FrameIndex> {
    let mut found: Vec<(Ticks, bool)> = vec![];
    unsafe {
        let cursor = if t.canProvideSampleCursors() { t.makeSampleCursorAtFirstSampleInDecodeOrder() } else { None };
        let Some(cursor) = cursor else { return slow_index(t) };
        loop {
            found.push((ticks(cursor.presentationTimeStamp()), cursor.currentSampleSyncInfo().sampleIsFullSync.as_bool()));
            if cursor.stepInDecodeOrderByCount(1) != 1 {
                break;
            }
        }
        found.sort_unstable();
        let parts: Vec<_> = t.segments().iter().filter(|s| !s.isEmpty()).map(|s| s.timeMapping()).collect();
        if !parts.is_empty() {
            let raw = std::mem::take(&mut found);
            for p in parts {
                let (from, len) = (ticks(p.source.start), ticks(p.source.duration));
                let (to, shown) = (ticks(p.target.start), ticks(p.target.duration));
                for (i, (at, key)) in raw.iter().enumerate() {
                    let next = raw.get(i + 1).map_or(i64::MAX, |n| n.0);
                    // A frame that begins before the edit but lasts into it is on screen from its start.
                    if next > from + TICKS_PER_SECOND / 10_000 && *at < from + len {
                        let into = (at - from).max(0);
                        let into = if shown == len { into } else { (into as i128 * shown as i128 / len.max(1) as i128) as i64 };
                        found.push((to + into, *key));
                    }
                }
            }
        }
    }
    FrameIndex::new(found)
}

/// Reads through the file for the few containers without a table of samples.
fn slow_index(t: &AVAssetTrack) -> Result<FrameIndex> {
    let mut found = vec![];
    unsafe {
        let asset = t.asset().ok_or_else(|| CoreError::new("unreadable_media", "The file was closed"))?;
        let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(t, None);
        let reader = start(&asset, &output, None)?;
        while let Some(s) = autoreleasepool(|_| output.copyNextSampleBuffer().map(|s| (s.num_samples(), s.output_presentation_time_stamp(), is_sync(&s)))) {
            if s.0 > 0 {
                found.push((ticks(s.1), s.2));
            }
        }
        reader.cancelReading();
    }
    FrameIndex::new(found)
}

fn is_sync(s: &CMSampleBuffer) -> bool {
    unsafe {
        let Some(list) = s.sample_attachments_array(false) else { return true };
        if list.count() == 0 {
            return true;
        }
        let d = &*(list.value_at_index(0) as *const CFDictionary);
        !d.contains_ptr_key(kCMSampleAttachmentKey_NotSync as *const CFString as *const c_void)
    }
}

fn start(asset: &AVAsset, output: &AVAssetReaderOutput, from: Option<Ticks>) -> Result<Retained<AVAssetReader>> {
    guarded("decode_failed", || unsafe {
        let failed = |e: Option<Retained<NSError>>| CoreError::new("decode_failed", format!("Cannot read the file: {}", reason(e)));
        let reader = AVAssetReader::assetReaderWithAsset_error(asset).map_err(|e| failed(Some(e)))?;
        output.setAlwaysCopiesSampleData(false);
        if !reader.canAddOutput(output) {
            return Err(failed(None));
        }
        reader.addOutput(output);
        if let Some(from) = from.filter(|f| *f > 0) {
            reader.setTimeRange(CMTimeRange { start: time(from), duration: kCMTimePositiveInfinity });
        }
        if reader.startReading() { Ok(reader) } else { Err(failed(reader.error())) }
    })
}

/// The film track of a file.
#[derive(Debug)]
pub struct Stream {
    asset: Shared<Retained<AVURLAsset>>,
    track: Shared<Retained<AVAssetTrack>>,
    pub index: FrameIndex,
    pub pixel: Pixel,
    pub matrix: Matrix,
    pub transfer: Transfer,
    /// Size as stored, before the camera's rotation.
    pub size: (usize, usize),
    /// Turns display directions into stored ones.
    pub orient: [f32; 4],
}

impl Stream {
    pub fn open(path: &Path) -> Result<Self> {
        autoreleasepool(|_| {
            let asset = open(path)?;
            let track = track(&asset, false).ok_or_else(|| CoreError::new("unreadable_media", "The file has no picture"))?;
            let d = description(&track).ok_or_else(|| CoreError::new("unreadable_media", "The picture has no description"))?;
            let (size, t) = unsafe { (track.naturalSize(), track.preferredTransform()) };
            let transfer = transfer(&d);
            let pixel = if has_alpha(&d) { Pixel::Bgra } else if bits(&d) > 8 || transfer != Transfer::Sdr { Pixel::P010 } else { Pixel::Nv12 };
            Ok(Self {
                index: index(&track)?,
                pixel,
                matrix: matrix(&d, size.height),
                transfer,
                size: (size.width.round() as usize, size.height.round() as usize),
                orient: [t.a as f32, t.b as f32, t.c as f32, t.d as f32],
                asset: Shared(asset),
                track: Shared(track),
            })
        })
    }

    /// Starts reading at a frame. `size` asks the media engine for smaller pictures.
    pub fn read(&self, frame: usize, size: Option<(usize, usize)>) -> Result<Reader> {
        autoreleasepool(|_| {
            let (w, h) = size.unwrap_or(self.size);
            let format = attributes(self.pixel, size.map(|_| (w, h)));
            let output = unsafe { AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(&self.track.0, Some(&format)) };
            let reader = start(&self.asset.0, &output, Some(self.index.pts[frame]))?;
            Ok(Reader { reader: Shared(reader), output: Shared(output), pixel: self.pixel })
        })
    }
}

fn format_code(p: Pixel) -> u32 {
    match p {
        Pixel::Nv12 => kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
        Pixel::P010 => kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
        Pixel::Bgra => kCVPixelFormatType_32BGRA,
        Pixel::Half => kCVPixelFormatType_64RGBAHalf,
    }
}

/// Pictures that both the media engine and the graphics processor can reach.
fn attributes(p: Pixel, size: Option<(usize, usize)>) -> Settings {
    unsafe {
        let none: Settings = NSDictionary::new();
        let (format, yes) = (number(format_code(p)), NSNumber::new_bool(true));
        let mut pairs: Vec<(&NSString, &AnyObject)> =
            vec![(ns(kCVPixelBufferPixelFormatTypeKey), &format), (ns(kCVPixelBufferIOSurfacePropertiesKey), &none), (ns(kCVPixelBufferMetalCompatibilityKey), &yes)];
        let (w, h) = size.unwrap_or_default();
        let (w, h) = (number(w as u32), number(h as u32));
        if size.is_some() {
            pairs.extend([(ns(kCVPixelBufferWidthKey), &**w as &AnyObject), (ns(kCVPixelBufferHeightKey), &**h as &AnyObject)]);
        }
        settings(&pairs)
    }
}

pub struct Reader {
    reader: Shared<Retained<AVAssetReader>>,
    output: Shared<Retained<AVAssetReaderTrackOutput>>,
    pixel: Pixel,
}

impl Reader {
    /// Next frame in order of time, `None` at the end.
    pub fn read_next(&mut self) -> Result<Option<(Ticks, Surface)>> {
        guarded("decode_failed", || unsafe {
            loop {
                let Some(s) = self.output.0.copyNextSampleBuffer() else {
                    if self.reader.0.status() == AVAssetReaderStatus::Failed {
                        return Err(CoreError::new("decode_failed", format!("The file is damaged: {}", reason(self.reader.0.error()))));
                    }
                    return Ok(None);
                };
                if let Some(image) = s.image_buffer() {
                    return Ok(Some((ticks(s.presentation_time_stamp()), Surface::from_buffer(image, self.pixel))));
                }
            }
        })
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        unsafe { self.reader.0.cancelReading() }
    }
}

/// A picture in memory shared by the media engine, the graphics processor and the program.
#[derive(Debug)]
pub struct Surface {
    buffer: Shared<CFRetained<CVPixelBuffer>>,
    pub w: usize,
    pub h: usize,
    pub pixel: Pixel,
    /// Colours are already multiplied by alpha.
    pub premultiplied: bool,
    planes: std::sync::OnceLock<Vec<wgpu::Texture>>,
}

impl Surface {
    fn from_buffer(buffer: CFRetained<CVPixelBuffer>, pixel: Pixel) -> Self {
        let mode = unsafe { buffer.attachment(kCVImageBufferAlphaChannelModeKey, null_mut()) };
        let straight = mode.is_some_and(|m| m.downcast_ref::<CFString>().is_some_and(|m| m == unsafe { kCVImageBufferAlphaChannelMode_StraightAlpha }));
        Self { w: CVPixelBufferGetWidth(&buffer), h: CVPixelBufferGetHeight(&buffer), buffer: Shared(buffer), pixel, premultiplied: !straight, planes: Default::default() }
    }

    pub fn new(pixel: Pixel, w: usize, h: usize) -> Result<Self> {
        autoreleasepool(|_| unsafe {
            let mut out = null_mut();
            let status = CVPixelBufferCreate(None, w, h, format_code(pixel), Some(cf(&attributes(pixel, None))), NonNull::from(&mut out));
            let buffer = NonNull::new(out).filter(|_| status == 0).ok_or_else(|| CoreError::new("out_of_memory", format!("No memory for a {w}x{h} picture")))?;
            Ok(Self::from_buffer(CFRetained::from_raw(buffer), pixel))
        })
    }

    pub fn bytes(&self) -> usize {
        CVPixelBufferGetDataSize(&self.buffer.0)
    }

    /// One texture per plane over the same memory. `write` makes them render targets.
    pub fn textures(&self, device: &wgpu::Device, write: bool) -> &[wgpu::Texture] {
        self.planes.get_or_init(|| {
            let list: &[(MTLPixelFormat, wgpu::TextureFormat)] = match self.pixel {
                Pixel::Nv12 => &[(MTLPixelFormat::R8Unorm, wgpu::TextureFormat::R8Unorm), (MTLPixelFormat::RG8Unorm, wgpu::TextureFormat::Rg8Unorm)],
                Pixel::P010 => &[(MTLPixelFormat::R16Unorm, wgpu::TextureFormat::R16Unorm), (MTLPixelFormat::RG16Unorm, wgpu::TextureFormat::Rg16Unorm)],
                Pixel::Bgra => &[(MTLPixelFormat::BGRA8Unorm, wgpu::TextureFormat::Bgra8Unorm)],
                Pixel::Half => &[(MTLPixelFormat::RGBA16Float, wgpu::TextureFormat::Rgba16Float)],
            };
            list.iter().enumerate().map(|(i, (metal, format))| unsafe { self.plane(device, i, *metal, *format, write) }).collect()
        })
    }

    unsafe fn plane(&self, device: &wgpu::Device, i: usize, metal: MTLPixelFormat, format: wgpu::TextureFormat, write: bool) -> wgpu::Texture {
        let b = &self.buffer.0;
        let (w, h) = if CVPixelBufferGetPlaneCount(b) > 0 { (CVPixelBufferGetWidthOfPlane(b, i), CVPixelBufferGetHeightOfPlane(b, i)) } else { (self.w, self.h) };
        unsafe {
            let d = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(metal, w, h, false);
            d.setUsage(MTLTextureUsage::ShaderRead | if write { MTLTextureUsage::RenderTarget } else { MTLTextureUsage(0) });
            d.setStorageMode(MTLStorageMode::Shared);
            let surface = CVPixelBufferGetIOSurface(Some(b)).expect("picture memory is shared");
            let raw = device.as_hal::<wgpu::hal::api::Metal>().expect("Metal").raw_device().newTextureWithDescriptor_iosurface_plane(&d, &surface, i).expect("texture over a picture");
            // The buffer goes back to its pool when the last user is done, so the texture holds on to it.
            let keep = Shared(b.clone());
            let size = wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 };
            let copy = wgpu::hal::CopyExtent { width: size.width, height: size.height, depth: 1 };
            let hal = wgpu::hal::metal::Device::texture_from_raw(raw, format, MTLTextureType::Type2D, 1, 1, copy, Some(Box::new(move || drop(keep))));
            let usage = if write { wgpu::TextureUsages::RENDER_ATTACHMENT } else { wgpu::TextureUsages::TEXTURE_BINDING };
            let d = wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[], texture_binding_view_dimension: None };
            let state = if write { wgpu::wgt::TextureUses::COLOR_TARGET } else { wgpu::wgt::TextureUses::RESOURCE };
            device.create_texture_from_hal::<wgpu::hal::api::Metal>(hal, &d, state, true)
        }
    }

    /// Reads or writes the memory: rows of every plane as `(bytes, stride)`.
    pub fn with_bytes<T>(&self, use_them: impl FnOnce(&mut [(&mut [u8], usize)]) -> T) -> T {
        let b = &self.buffer.0;
        unsafe {
            CVPixelBufferLockBaseAddress(b, CVPixelBufferLockFlags(0));
            let n = CVPixelBufferGetPlaneCount(b);
            let mut planes: Vec<(&mut [u8], usize)> = if n == 0 {
                let stride = CVPixelBufferGetBytesPerRow(b);
                vec![(std::slice::from_raw_parts_mut(CVPixelBufferGetBaseAddress(b) as *mut u8, stride * self.h), stride)]
            } else {
                (0..n).map(|i| {
                    let (stride, rows) = (CVPixelBufferGetBytesPerRowOfPlane(b, i), CVPixelBufferGetHeightOfPlane(b, i));
                    (std::slice::from_raw_parts_mut(CVPixelBufferGetBaseAddressOfPlane(b, i) as *mut u8, stride * rows), stride)
                })
                .collect()
            };
            let out = use_them(&mut planes);
            CVPixelBufferUnlockBaseAddress(b, CVPixelBufferLockFlags(0));
            out
        }
    }
}

/// The sound track of a file, decoded to 48 kHz stereo from any point.
#[derive(Debug)]
pub struct SoundTrack {
    asset: Shared<Retained<AVURLAsset>>,
    track: Shared<Retained<AVAssetTrack>>,
}

impl SoundTrack {
    pub fn open(path: &Path) -> Result<Self> {
        autoreleasepool(|_| {
            let asset = open(path)?;
            let track = track(&asset, true).ok_or_else(|| CoreError::new("unreadable_media", "The file has no sound"))?;
            Ok(Self { asset: Shared(asset), track: Shared(track) })
        })
    }
    pub fn read(&self, from: i64) -> Result<SoundReader> {
        autoreleasepool(|_| unsafe {
            let (pcm, rate, two, depth) = (number(kAudioFormatLinearPCM), number(48_000), number(2), number(32));
            let (yes, no) = (NSNumber::new_bool(true), NSNumber::new_bool(false));
            let format = settings(&[
                (AVFormatIDKey.unwrap(), &pcm),
                (AVSampleRateKey.unwrap(), &rate),
                (AVNumberOfChannelsKey.unwrap(), &two),
                (AVLinearPCMBitDepthKey.unwrap(), &depth),
                (AVLinearPCMIsFloatKey.unwrap(), &yes),
                (AVLinearPCMIsBigEndianKey.unwrap(), &no),
                (AVLinearPCMIsNonInterleaved.unwrap(), &no),
            ]);
            let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(&self.track.0, Some(&format));
            let reader = start(&self.asset.0, &output, Some(from * TICKS_PER_SAMPLE))?;
            Ok(SoundReader { reader: Shared(reader), output: Shared(output) })
        })
    }
}

#[derive(Debug)]
pub struct SoundReader {
    reader: Shared<Retained<AVAssetReader>>,
    output: Shared<Retained<AVAssetReaderTrackOutput>>,
}

impl SoundReader {
    /// Position of the first sample and interleaved stereo samples, `None` at the end.
    pub fn read_next(&mut self) -> Result<Option<(i64, Vec<f32>)>> {
        guarded("decode_failed", || unsafe {
            loop {
                let Some(s) = self.output.0.copyNextSampleBuffer() else {
                    if self.reader.0.status() == AVAssetReaderStatus::Failed {
                        return Err(CoreError::new("decode_failed", format!("The sound is damaged: {}", reason(self.reader.0.error()))));
                    }
                    return Ok(None);
                };
                let Some(data) = s.data_buffer() else { continue };
                let mut out = vec![0f32; data.data_length() / 4];
                if out.is_empty() || data.copy_data_bytes(0, out.len() * 4, NonNull::new(out.as_mut_ptr() as *mut c_void).unwrap()) != 0 {
                    continue;
                }
                let at = s.presentation_time_stamp();
                let at = (at.value as f64 * 48_000.0 / at.timescale.max(1) as f64).round() as i64;
                return Ok(Some((at, out)));
            }
        })
    }
}

impl Drop for SoundReader {
    fn drop(&mut self) {
        unsafe { self.reader.0.cancelReading() }
    }
}

/// Decodes a still picture upright, at most `max` pixels on its longer side.
pub fn still(path: &Path, max: usize) -> Result<Still> {
    let bad = || unreadable(&path.file_name().unwrap_or_default().to_string_lossy());
    autoreleasepool(|_| unsafe {
        let file = CFURL::from_file_path(path).ok_or_else(bad)?;
        let source = CGImageSource::with_url(&file, None).ok_or_else(bad)?;
        let (yes, size) = (NSNumber::new_bool(true), number(max as u32));
        // The camera's rotation applies on the way.
        let how = settings(&[
            (ns(kCGImageSourceCreateThumbnailFromImageAlways), &yes),
            (ns(kCGImageSourceCreateThumbnailWithTransform), &yes),
            (ns(kCGImageSourceThumbnailMaxPixelSize), &size),
        ]);
        let image = source.thumbnail_at_index(0, Some(cf(&how))).ok_or_else(bad)?;
        let (w, h) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        let mut data = vec![0u8; w * h * 4];
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).ok_or_else(bad)?;
        let context = CGBitmapContextCreate(data.as_mut_ptr() as *mut c_void, w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0).ok_or_else(bad)?;
        CGContext::draw_image(Some(&context), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(&image));
        drop(context);
        Ok(Still { w, h, data })
    })
}

/// Upright size of a still picture and whether it can be transparent.
pub fn still_size(path: &Path) -> Result<(u32, u32, bool)> {
    let bad = || unreadable(&path.file_name().unwrap_or_default().to_string_lossy());
    autoreleasepool(|_| unsafe {
        let file = CFURL::from_file_path(path).ok_or_else(bad)?;
        let source = CGImageSource::with_url(&file, None).ok_or_else(bad)?;
        let facts = source.properties_at_index(0, None).ok_or_else(bad)?;
        let facts = &*(CFRetained::as_ptr(&facts).as_ptr() as *const NSDictionary<NSString, AnyObject>);
        let value = |key: &CFString| facts.objectForKey(ns(key)).and_then(|v| v.downcast::<NSNumber>().ok()).map(|n| n.as_i64());
        let (w, h) = (value(kCGImagePropertyPixelWidth).ok_or_else(bad)?, value(kCGImagePropertyPixelHeight).ok_or_else(bad)?);
        let alpha = value(kCGImagePropertyHasAlpha).unwrap_or(0) != 0;
        // Orientations 5 to 8 lie on their side.
        let side = value(kCGImagePropertyOrientation).unwrap_or(1) > 4;
        Ok(if side { (h as u32, w as u32, alpha) } else { (w as u32, h as u32, alpha) })
    })
}

/// JPEG with small pictures from all over a film.
pub fn contact_sheet(path: &Path, sheet: &crate::library::ThumbSheet) -> Result<Vec<u8>> {
    let failed = || CoreError::new("encode_failed", "The thumbnails could not be made");
    let (cell, rows) = ((sheet.width as usize, sheet.height as usize), sheet.rows as usize);
    let (w, h) = (cell.0 * sheet.columns as usize, cell.1 * rows);
    let mut data = vec![0u8; w * h * 4];
    autoreleasepool(|_| unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).ok_or_else(failed)?;
        let context = CGBitmapContextCreate(data.as_mut_ptr() as *mut c_void, w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0).ok_or_else(failed)?;
        let asset = open(path)?;
        let maker = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        maker.setAppliesPreferredTrackTransform(true);
        maker.setMaximumSize(CGSize::new(cell.0 as f64 * 2.0, cell.1 as f64 * 2.0));
        // A keyframe close to the wanted moment is quicker to get than the moment itself.
        let near = time(sheet.interval / 2);
        maker.setRequestedTimeToleranceBefore(near);
        maker.setRequestedTimeToleranceAfter(near);
        for i in 0..sheet.count as usize {
            let at = time(sheet.interval * i as i64 + sheet.interval / 4);
            #[allow(deprecated)] // The replacement hands pictures to a queue. This runs on a worker already.
            let Ok(image) = maker.copyCGImageAtTime_actualTime_error(at, null_mut()) else { continue };
            let (column, row) = (i % sheet.columns as usize, i / sheet.columns as usize);
            let place = CGPoint::new((column * cell.0) as f64, ((rows - 1 - row) * cell.1) as f64);
            CGContext::draw_image(Some(&context), CGRect::new(place, CGSize::new(cell.0 as f64, cell.1 as f64)), Some(&image));
        }
        Ok::<_, CoreError>(())
    })?;
    picture_file(w, h, &data, Some(0.7))
}

/// Writes opaque RGBA as JPEG, or as PNG when `quality` is `None`.
pub fn picture_file(w: usize, h: usize, rgba: &[u8], quality: Option<f64>) -> Result<Vec<u8>> {
    let failed = || CoreError::new("encode_failed", "The picture could not be written");
    assert_eq!(rgba.len(), w * h * 4);
    autoreleasepool(|_| unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).ok_or_else(failed)?;
        // The context only reads the pixels here.
        let context = CGBitmapContextCreate(rgba.as_ptr() as *mut c_void, w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::NoneSkipLast.0).ok_or_else(failed)?;
        let image = CGBitmapContextCreateImage(Some(&context)).ok_or_else(failed)?;
        let out = CFMutableData::new(None, 0).ok_or_else(failed)?;
        let kind = CFString::from_str(if quality.is_some() { "public.jpeg" } else { "public.png" });
        let to = CGImageDestination::with_data(&out, &kind, 1, None).ok_or_else(failed)?;
        let level = NSNumber::new_f64(quality.unwrap_or(1.0));
        to.add_image(&image, Some(cf(&settings(&[(ns(kCGImageDestinationLossyCompressionQuality), &level)]))));
        if to.finalize() { Ok(out.to_vec()) } else { Err(failed()) }
    })
}

/// Writes one film file.
/// Empty pictures for the encoder. The system recycles them. One thread may draw while another encodes.
pub struct Surfaces {
    adaptor: Shared<Retained<AVAssetWriterInputPixelBufferAdaptor>>,
    spec: Spec,
}

impl Surfaces {
    #[allow(clippy::should_implement_trait)]
    pub fn next(&self) -> Result<Surface> {
        autoreleasepool(|_| unsafe {
            let Some(pool) = self.adaptor.0.pixelBufferPool() else { return Surface::new(self.spec.codec.pixel(), self.spec.width, self.spec.height) };
            let mut out = null_mut();
            CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut out));
            let buffer = NonNull::new(out).ok_or_else(|| CoreError::new("out_of_memory", "No memory for the next picture"))?;
            let buffer = CFRetained::from_raw(buffer);
            for (key, value) in [
                (kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2),
                (kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_ITU_R_709_2),
                (kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2),
                (kCVImageBufferAlphaChannelModeKey, kCVImageBufferAlphaChannelMode_PremultipliedAlpha),
            ] {
                buffer.set_attachment(key, value, CVAttachmentMode::ShouldPropagate);
            }
            Ok(Surface::from_buffer(buffer, self.spec.codec.pixel()))
        })
    }
}

/// How soon the system lets this thread work when other programs want the processor too.
pub fn hurry(now: bool) {
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    // User interactive for playback, user initiated for work somebody waits for.
    unsafe { pthread_set_qos_class_self_np(if now { 0x21 } else { 0x19 }, 0) };
}

struct Notes(std::path::PathBuf);
impl Drop for Notes {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Encoder {
    writer: Shared<Retained<AVAssetWriter>>,
    video: Shared<Retained<AVAssetWriterInput>>,
    adaptor: Shared<Retained<AVAssetWriterInputPixelBufferAdaptor>>,
    audio: Option<Shared<Retained<AVAssetWriterInput>>>,
    sound_format: Shared<CFRetained<CMFormatDescription>>,
    waiting: VecDeque<Vec<f32>>,
    /// Samples handed over so far.
    samples: i64,
    /// No more sound will come.
    ended: bool,
    /// The look at the film that has just ended.
    pass: Option<Shared<Retained<AVAssetWriterInputPassDescription>>>,
    _notes: Option<Notes>,
    spec: Spec,
    done: bool,
}

fn video_settings(s: &Spec, constant: bool) -> Settings {
    unsafe {
        let codec: &NSString = match s.codec {
            Codec::H264 => AVVideoCodecTypeH264.unwrap(),
            Codec::Hevc | Codec::Hevc10 => AVVideoCodecTypeHEVC.unwrap(),
            Codec::HevcAlpha => AVVideoCodecTypeHEVCWithAlpha.unwrap(),
            Codec::ProRes422 => if s.quality == Quality::High { AVVideoCodecTypeAppleProRes422HQ.unwrap() } else { AVVideoCodecTypeAppleProRes422.unwrap() },
            Codec::ProRes4444 => AVVideoCodecTypeAppleProRes4444.unwrap(),
        };
        let (w, h) = (number(s.width as u32), number(s.height as u32));
        let colour = settings(&[
            (AVVideoColorPrimariesKey.unwrap(), AVVideoColorPrimaries_ITU_R_709_2.unwrap()),
            (AVVideoTransferFunctionKey.unwrap(), AVVideoTransferFunction_ITU_R_709_2.unwrap()),
            (AVVideoYCbCrMatrixKey.unwrap(), AVVideoYCbCrMatrix_ITU_R_709_2.unwrap()),
        ]);
        let mut all: Vec<(&NSString, &AnyObject)> =
            vec![(AVVideoCodecKey.unwrap(), codec), (AVVideoWidthKey.unwrap(), &w), (AVVideoHeightKey.unwrap(), &h), (AVVideoColorPropertiesKey.unwrap(), &colour)];
        let fps = s.rate.as_f64();
        let (gop, rate, bits) = (number((fps * 2.0).round() as u32), NSNumber::new_f64(fps), NSNumber::new_f64(s.bits()));
        let level = NSNumber::new_f64(match s.quality {
            Quality::Draft => 0.45,
            Quality::Standard => 0.65,
            Quality::High => 0.8,
        });
        let ten = NSString::from_str("HEVC_Main10_AutoLevel");
        let mut how: Vec<(&NSString, &AnyObject)> = vec![(AVVideoMaxKeyFrameIntervalKey.unwrap(), &gop), (AVVideoExpectedSourceFrameRateKey.unwrap(), &rate)];
        // Apple's own chips encode to a constant quality, which gives busy pictures the bits they need.
        if constant && s.bitrate.is_none() {
            how.push((AVVideoQualityKey.unwrap(), &level));
        } else {
            how.push((AVVideoAverageBitRateKey.unwrap(), &bits));
        }
        match s.codec {
            Codec::H264 => how.push((AVVideoProfileLevelKey.unwrap(), AVVideoProfileLevelH264HighAutoLevel.unwrap())),
            Codec::Hevc10 => how.push((AVVideoProfileLevelKey.unwrap(), &ten)),
            _ => {}
        }
        let how = settings(&how);
        if s.codec.pixel() != Pixel::Half {
            all.push((AVVideoCompressionPropertiesKey.unwrap(), &how));
        }
        settings(&all)
    }
}

fn sound_settings(s: &Spec) -> Settings {
    unsafe {
        let (rate, two) = (number(48_000), number(2));
        if s.codec.pixel() == Pixel::Half {
            let (pcm, depth, no) = (number(kAudioFormatLinearPCM), number(24), NSNumber::new_bool(false));
            return settings(&[
                (AVFormatIDKey.unwrap(), &pcm),
                (AVSampleRateKey.unwrap(), &rate),
                (AVNumberOfChannelsKey.unwrap(), &two),
                (AVLinearPCMBitDepthKey.unwrap(), &depth),
                (AVLinearPCMIsFloatKey.unwrap(), &no),
                (AVLinearPCMIsBigEndianKey.unwrap(), &no),
                (AVLinearPCMIsNonInterleaved.unwrap(), &no),
            ]);
        }
        let (aac, bits) = (number(kAudioFormatMPEG4AAC), number(s.sound_bits()));
        settings(&[(AVFormatIDKey.unwrap(), &aac), (AVSampleRateKey.unwrap(), &rate), (AVNumberOfChannelsKey.unwrap(), &two), (AVEncoderBitRateKey.unwrap(), &bits)])
    }
}

fn stereo_format() -> CFRetained<CMFormatDescription> {
    let flags = kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked;
    let mut d = AudioStreamBasicDescription {
        mSampleRate: 48_000.0,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: flags,
        mBytesPerPacket: 8,
        mFramesPerPacket: 1,
        mBytesPerFrame: 8,
        mChannelsPerFrame: 2,
        mBitsPerChannel: 32,
        mReserved: 0,
    };
    let mut out = null();
    unsafe {
        CMAudioFormatDescriptionCreate(None, NonNull::from(&mut d), 0, null(), 0, null(), None, NonNull::from(&mut out));
        CFRetained::from_raw(NonNull::new(out as *mut CMFormatDescription).expect("stereo is always possible"))
    }
}

impl Encoder {
    pub fn create(path: &Path, spec: Spec) -> Result<Self> {
        // Apple's own chips encode to a constant quality. When other programs hold all their encoders,
        // the processor steps in, and that one only keeps to a bit rate.
        let first = Self::begin(path, spec, true);
        if first.is_ok() || spec.bitrate.is_some() || spec.codec.pixel() == Pixel::Half {
            return first;
        }
        let _ = std::fs::remove_file(path);
        Self::begin(path, spec, false)
    }

    fn begin(path: &Path, spec: Spec, constant: bool) -> Result<Self> {
        let failed = |what: String| CoreError::new("encode_failed", what);
        guarded("encode_failed", || unsafe {
            let kind = if spec.codec.extension() == "mov" { AVFileTypeQuickTimeMovie } else { AVFileTypeMPEG4 };
            let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url(path), kind.unwrap()).map_err(|e| failed(reason(Some(e))))?;
            let picture = AVMediaTypeVideo.unwrap();
            let chosen = video_settings(&spec, constant);
            if !writer.canApplyOutputSettings_forMediaType(Some(&chosen), picture) {
                return Err(CoreError::new("no_encoder", format!("This Mac cannot write {} at {}x{}. Try HEVC", spec.codec.label(), spec.width, spec.height)));
            }
            let video = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(picture, Some(&chosen));
            video.setExpectsMediaDataInRealTime(false);
            // To a constant quality every picture gets what it needs the first time.
            video.setPerformsMultiPassEncodingIfSupported(spec.careful && spec.bitrate.is_some());
            // The usual 1/600 s cannot hold the frame times of 29.97 or 120 fps exactly.
            video.setMediaTimeScale(if spec.rate.num < 600 { spec.rate.num * 100 } else { spec.rate.num } as i32);
            let source = attributes(spec.codec.pixel(), Some((spec.width, spec.height)));
            let adaptor = AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(&video, Some(&source));
            if !writer.canAddInput(&video) {
                return Err(failed("The picture does not fit this file format".into()));
            }
            writer.addInput(&video);
            let audio = spec.sound.then(|| {
                let a = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(AVMediaTypeAudio.unwrap(), Some(&sound_settings(&spec)));
                a.setExpectsMediaDataInRealTime(false);
                writer.addInput(&a);
                Shared(a)
            });
            // Moving the table of contents to the front leaves a second copy of the film on the disk for a while.
            writer.setShouldOptimizeForNetworkUse(spec.careful);
            // It keeps notes between its looks at the film and leaves them behind, so they get a folder that goes away.
            let notes = spec.careful.then(|| Notes(path.with_extension("notes")));
            if let Some(n) = &notes {
                std::fs::create_dir_all(&n.0).map_err(crate::probe::io("Cannot write next to the film"))?;
                writer.setDirectoryForTemporaryFiles(Some(&url(&n.0)));
            }
            if !writer.startWriting() {
                return Err(failed(reason(writer.error())));
            }
            writer.startSessionAtSourceTime(time(0));
            Ok(Self {
                writer: Shared(writer),
                video: Shared(video),
                adaptor: Shared(adaptor),
                audio,
                sound_format: Shared(stereo_format()),
                waiting: VecDeque::new(),
                samples: 0,
                ended: false,
                pass: None,
                _notes: notes,
                spec,
                done: false,
            })
        })
    }

    pub fn surface(&self) -> Result<Surface> {
        self.surfaces().next()
    }
    pub fn surfaces(&self) -> Surfaces {
        Surfaces { adaptor: Shared(self.adaptor.0.clone()), spec: self.spec }
    }

    fn check(&self) -> Result<()> {
        let status = unsafe { self.writer.0.status() };
        if status != AVAssetWriterStatus::Failed && status != AVAssetWriterStatus::Cancelled {
            return Ok(());
        }
        let error = unsafe { self.writer.0.error() };
        let full = error.as_ref().is_some_and(|e| {
            let mut e = Some(e.clone());
            while let Some(x) = e {
                if x.code() == 28 && x.domain().to_string() == "NSPOSIXErrorDomain" || x.code() == -11823 || x.code() == 640 {
                    return true;
                }
                e = x.underlyingErrors().firstObject();
            }
            false
        });
        Err(if full { CoreError::new("disk_full", "The disk filled up during the export") } else { CoreError::new("encode_failed", format!("The encoder stopped: {}", reason(error))) })
    }

    /// Queues interleaved stereo. It is written while the picture advances.
    pub fn sound(&mut self, samples: Vec<f32>) {
        if self.audio.is_some() && !samples.is_empty() {
            self.waiting.push_back(samples);
        }
    }

    /// Says that all sound is there. Without that word the encoder may hold pictures back and wait
    /// for the rest of its last packet.
    pub fn sound_ends(&mut self) {
        self.ended = true;
    }

    fn pump(&mut self) -> Result<()> {
        let Some(input) = &self.audio else { return self.check() };
        while !self.waiting.is_empty() && unsafe { input.0.isReadyForMoreMediaData() } {
            let samples = self.waiting.pop_front().unwrap();
            let (n, bytes) = (samples.len() / 2, samples.len() * 4);
            guarded("encode_failed", || unsafe {
                let mut block = null_mut();
                CMBlockBuffer::create_with_memory_block(None, null_mut(), bytes, None, null(), 0, bytes, 1, NonNull::from(&mut block));
                let block = CFRetained::from_raw(NonNull::new(block).ok_or_else(|| CoreError::new("out_of_memory", "No memory for sound"))?);
                CMBlockBuffer::replace_data_bytes(NonNull::new(samples.as_ptr() as *mut c_void).unwrap(), &block, 0, bytes);
                let mut out = null_mut();
                CMAudioSampleBufferCreateReadyWithPacketDescriptions(None, &block, &self.sound_format.0, n as isize, CMTime::new(self.samples, 48_000), null(), NonNull::from(&mut out));
                let buffer = CFRetained::from_raw(NonNull::new(out).ok_or_else(|| CoreError::new("encode_failed", "The sound could not be packed"))?);
                input.0.appendSampleBuffer(&buffer);
                Ok::<_, CoreError>(())
            })?;
            self.samples += n as i64;
        }
        if self.ended && self.waiting.is_empty() {
            unsafe { input.0.markAsFinished() };
            self.audio = None;
        }
        self.check()
    }

    /// Hands over the picture shown from `at` on. Waits while the encoder is busy, so pictures never
    /// pile up in memory.
    pub fn picture(&mut self, s: &Surface, at: Ticks) -> Result<()> {
        let since = Instant::now();
        loop {
            self.pump()?;
            if unsafe { self.video.0.isReadyForMoreMediaData() } {
                break;
            }
            if since.elapsed() > Duration::from_secs(60) {
                return Err(CoreError::new("encode_failed", "The encoder has not taken a picture for a minute"));
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        if guarded("encode_failed", || Ok(unsafe { self.adaptor.0.appendPixelBuffer_withPresentationTime(&s.buffer.0, time(at)) }))? {
            return Ok(());
        }
        self.check()?;
        Err(CoreError::new("encode_failed", format!("The encoder refused the picture at {}", tf_core::time::seconds_label(at))))
    }

    /// Whether the encoder will ask for pictures again.
    pub fn looks_again(&self) -> bool {
        unsafe { self.video.0.canPerformMultiplePasses() }
    }

    /// Says that all pictures it asked for have come. `asks` tells what is next.
    pub fn pass_ends(&mut self) -> Result<()> {
        guarded("encode_failed", || unsafe {
            self.pass = self.video.0.currentPassDescription().map(Shared);
            if self.pass.is_some() {
                self.video.0.markCurrentPassAsFinished();
            }
            Ok(())
        })
    }

    /// The times it wants to see again, nothing when it has seen enough. `None` while it is thinking
    /// or writing, for which it needs the sound.
    pub fn asks(&mut self) -> Result<Option<Vec<(Ticks, Ticks)>>> {
        self.pump()?;
        guarded("encode_failed", || unsafe {
            let Some(before) = &self.pass else { return Ok(Some(vec![])) };
            let Some(now) = self.video.0.currentPassDescription() else { return Ok(Some(vec![])) };
            if std::ptr::eq(&*now, &*before.0) {
                return Ok(None);
            }
            Ok(Some(now.sourceTimeRanges().iter().map(|v| v.CMTimeRangeValue()).map(|r| (ticks(r.start), ticks(r.start.add(r.duration)))).collect()))
        })
    }

    /// Sound that has not reached the file yet, in pieces.
    pub fn sound_waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Completes the file. The last picture lasts until `end`.
    pub fn finish(mut self, end: Ticks) -> Result<()> {
        guarded("encode_failed", || unsafe {
            self.video.0.markAsFinished();
            self.ended = true;
            let since = Instant::now();
            while self.audio.is_some() {
                self.pump()?;
                if since.elapsed() > Duration::from_secs(60) {
                    return Err(CoreError::new("encode_failed", "The encoder has not taken the sound for a minute"));
                }
                std::thread::sleep(Duration::from_micros(200));
            }
            self.writer.0.endSessionAtSourceTime(time(end));
            let (tx, rx) = std::sync::mpsc::channel();
            let block = RcBlock::new(move || {
                let _ = tx.send(());
            });
            self.writer.0.finishWritingWithCompletionHandler(&block);
            rx.recv().map_err(|_| CoreError::new("encode_failed", "The encoder went away"))?;
            self.done = true;
            self.check()
        })
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if !self.done {
            let _ = guarded("encode_failed", || {
                unsafe { self.writer.0.cancelWriting() };
                Ok(())
            });
        }
    }
}
