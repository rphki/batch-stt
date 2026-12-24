//! Reads recordings with macOS, which brings the decoders and their licenses.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::{NonNull, null_mut};

use objc2_audio_toolbox::{
    ExtAudioFileDispose, ExtAudioFileGetProperty, ExtAudioFileOpenURL, ExtAudioFileRead, ExtAudioFileRef,
    ExtAudioFileSetProperty, kExtAudioFileProperty_ClientDataFormat, kExtAudioFileProperty_FileDataFormat,
};
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, kAudioFormatFlagsNativeFloatPacked,
    kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFURL;

use crate::audio::mix;
use crate::{Error, Result};

/// Samples per channel read at a time.
const FRAMES: u32 = 8192;
const FORMAT_SIZE: u32 = size_of::<AudioStreamBasicDescription>() as u32;

struct Open(ExtAudioFileRef);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by `decode` and disposed of only here.
        unsafe { ExtAudioFileDispose(self.0) };
    }
}

/// Passes mono samples and their rate to `sink`, piece by piece.
pub fn decode(path: &Path, sink: &mut dyn FnMut(&[f32], u32) -> Result<()>) -> Result<()> {
    let known = |status: i32| match status {
        0 => Ok(()),
        s => Err(Error::Unreadable(format!("macOS error {s}"))),
    };
    let url = CFURL::from_file_path(path).ok_or_else(|| Error::Unreadable("bad path".into()))?;
    let mut file: ExtAudioFileRef = null_mut();
    // SAFETY: `file` outlives the call and is only used if it succeeds.
    known(unsafe { ExtAudioFileOpenURL(&url, NonNull::from(&mut file)) })?;
    let file = Open(file);

    let mut format = AudioStreamBasicDescription {
        mSampleRate: 0.0,
        mFormatID: 0,
        mFormatFlags: 0,
        mBytesPerPacket: 0,
        mFramesPerPacket: 0,
        mBytesPerFrame: 0,
        mChannelsPerFrame: 0,
        mBitsPerChannel: 0,
        mReserved: 0,
    };
    let mut size = FORMAT_SIZE;
    // SAFETY: the property is one AudioStreamBasicDescription, and `size` says so.
    known(unsafe {
        ExtAudioFileGetProperty(
            file.0,
            kExtAudioFileProperty_FileDataFormat,
            NonNull::from(&mut size),
            NonNull::from(&mut format).cast(),
        )
    })?;
    let (rate, channels) = (format.mSampleRate as u32, format.mChannelsPerFrame);
    if rate == 0 || channels == 0 {
        return Err(Error::Unreadable("no audio track".into()));
    }

    // Ask for interleaved 32-bit floats at the recording's own rate.
    let frame = channels * size_of::<f32>() as u32;
    format.mFormatID = kAudioFormatLinearPCM;
    format.mFormatFlags = kAudioFormatFlagsNativeFloatPacked;
    format.mBytesPerPacket = frame;
    format.mFramesPerPacket = 1;
    format.mBytesPerFrame = frame;
    format.mBitsPerChannel = 32;
    // SAFETY: as above; macOS copies the description.
    known(unsafe {
        ExtAudioFileSetProperty(
            file.0,
            kExtAudioFileProperty_ClientDataFormat,
            FORMAT_SIZE,
            NonNull::from(&mut format).cast(),
        )
    })?;

    let mut samples = vec![0f32; (FRAMES * channels) as usize];
    let mut mono = Vec::new();
    let mut any = false;
    loop {
        let mut frames = FRAMES;
        let mut buffers = AudioBufferList {
            mNumberBuffers: 1,
            mBuffers: [AudioBuffer {
                mNumberChannels: channels,
                mDataByteSize: FRAMES * frame,
                mData: samples.as_mut_ptr().cast::<c_void>(),
            }],
        };
        // SAFETY: the one buffer points to `samples`, which holds FRAMES frames.
        let status = unsafe {
            ExtAudioFileRead(file.0, NonNull::from(&mut frames), NonNull::from(&mut buffers))
        };
        if status != 0 {
            return Err(Error::Audio(format!("macOS error {status}")));
        }
        if frames == 0 {
            break;
        }
        mix(&samples[..(frames * channels) as usize], channels as usize, &mut mono);
        any = true;
        sink(&mono, rate)?;
    }
    if any { Ok(()) } else { Err(Error::Audio("no audio".into())) }
}
