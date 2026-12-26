//! Reads recordings with Media Foundation, which brings the decoders and their licenses.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFMediaType, IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
    MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
    MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION, MFAudioFormat_Float,
    MFMediaType_Audio, MFSTARTUP_LITE,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HRESULT, Interface, PCSTR, PCWSTR, s, w};

use crate::audio::mix;
use crate::{Error, Result};

const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
type CreateMediaType = unsafe extern "system" fn(*mut Option<IMFMediaType>) -> HRESULT;
type CreateReader =
    unsafe extern "system" fn(PCWSTR, Option<&IMFAttributes>, *mut Option<IMFSourceReader>) -> HRESULT;

/// The entry points. Looked up while running, because the N editions of Windows come without
/// Media Foundation, and the program should start there too.
struct Media {
    startup: Startup,
    create_media_type: CreateMediaType,
    create_reader: CreateReader,
}

impl Media {
    fn find() -> windows::core::Result<Self> {
        // SAFETY: both libraries belong to Windows and are never unloaded, and the types are
        // those of the documented functions.
        unsafe {
            let platform = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
            let reading = LoadLibraryExW(w!("mfreadwrite.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
            let entry = |library: HMODULE, name: PCSTR| {
                GetProcAddress(library, name).ok_or_else(windows::core::Error::from_thread)
            };
            Ok(Self {
                startup: std::mem::transmute::<unsafe extern "system" fn() -> isize, Startup>(entry(platform, s!("MFStartup"))?),
                create_media_type: std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateMediaType>(entry(platform, s!("MFCreateMediaType"))?),
                create_reader: std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateReader>(entry(reading, s!("MFCreateSourceReaderFromURL"))?),
            })
        }
    }
}

struct Com(bool);

impl Com {
    fn new() -> Self {
        // SAFETY: ended below, on the same thread. If the thread already uses COM in another way, that is fine too.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: belongs to the successful call in `new`.
            unsafe { CoUninitialize() };
        }
    }
}

/// Passes mono samples and their rate to `sink`, piece by piece.
pub fn decode(path: &Path, sink: &mut dyn FnMut(&[f32], u32) -> Result<()>) -> Result<()> {
    let _com = Com::new(); // dropped last
    let reader = open(path).map_err(|e| Error::Unreadable(format!("Windows: {e}")))?;
    let broken = |e: windows::core::Error| Error::Audio(format!("Windows: {e}"));
    let (mut rate, mut channels) = format(&reader).map_err(broken)?;
    let (mut samples, mut mono) = (Vec::<f32>::new(), Vec::new());
    let mut any = false;
    loop {
        let flags = read(&reader, &mut samples).map_err(broken)?;
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            (rate, channels) = format(&reader).map_err(broken)?;
        }
        if rate == 0 || channels == 0 {
            return Err(Error::Audio("no audio track".into()));
        }
        if !samples.is_empty() {
            mix(&samples, channels, &mut mono);
            any = true;
            sink(&mono, rate)?;
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
    }
    if any { Ok(()) } else { Err(Error::Audio("no audio".into())) }
}

/// Opens the file and asks for 32-bit floats. Fails if Windows does not know the format.
fn open(path: &Path) -> windows::core::Result<IMFSourceReader> {
    let media = Media::find()?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut reader, mut wanted) = (None, None);
    // SAFETY: `name` ends with zero and, like the places for the results, outlives the calls.
    // Media Foundation stays started until the program ends.
    unsafe {
        (media.startup)(MF_VERSION, MFSTARTUP_LITE).ok()?;
        (media.create_reader)(PCWSTR(name.as_ptr()), None, &mut reader).ok()?;
        (media.create_media_type)(&mut wanted).ok()?;
        let missing = || windows::core::Error::from(windows::Win32::Foundation::E_POINTER);
        let reader: IMFSourceReader = reader.ok_or_else(missing)?;
        let wanted: IMFMediaType = wanted.ok_or_else(missing)?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(AUDIO, true)?;
        wanted.cast::<IMFAttributes>()?.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        reader.SetCurrentMediaType(AUDIO, None, &wanted)?;
        Ok(reader)
    }
}

fn format(reader: &IMFSourceReader) -> windows::core::Result<(u32, usize)> {
    // SAFETY: plain calls on a valid object.
    unsafe {
        let now = reader.GetCurrentMediaType(AUDIO)?;
        Ok((now.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, now.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize))
    }
}

/// Replaces `samples` with the next piece, which can be empty, and returns the reader's flags.
fn read(reader: &IMFSourceReader, samples: &mut Vec<f32>) -> windows::core::Result<u32> {
    samples.clear();
    let (mut flags, mut sample) = (0, None);
    // SAFETY: the buffer holds `len` bytes at `data` between Lock and Unlock.
    unsafe {
        reader.ReadSample(AUDIO, 0, None, Some(&mut flags), None, Some(&mut sample))?;
        if let Some(sample) = sample {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut len))?;
            let bytes = std::slice::from_raw_parts(data, len as usize);
            samples.extend(bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
            buffer.Unlock()?;
        }
    }
    Ok(flags)
}
