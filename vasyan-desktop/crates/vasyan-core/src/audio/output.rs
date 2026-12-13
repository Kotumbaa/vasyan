use crate::logger;
use rodio::cpal;
use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::Sample as CpalSample;
use rodio::dynamic_mixer::{self, DynamicMixer, DynamicMixerController};
use rodio::Sink;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Once};
const TARGET_AUDIO_BUFFER_MS: u32 = 150;

pub(super) const BOOST_DONE: u8 = 1 << 0;
pub(super) const BOOST_TIME_CRITICAL_OK: u8 = 1 << 1;
const BOOST_MMCSS_AUDIO: u8 = 1 << 2;
const BOOST_MMCSS_PRO_AUDIO: u8 = 1 << 3;
const BOOST_MMCSS_PRIO_OK: u8 = 1 << 4;

pub(super) fn choose_buffer_size(sample_rate: u32, supported: &cpal::SupportedBufferSize) -> cpal::BufferSize {
    if sample_rate == 0 {
        return cpal::BufferSize::Default;
    }
    let desired = ((sample_rate as u64) * (TARGET_AUDIO_BUFFER_MS as u64) / 1000)
        .clamp(1, u32::MAX as u64) as u32;
    match *supported {
        cpal::SupportedBufferSize::Range { min, max } if max > 0 && min <= max => {
            cpal::BufferSize::Fixed(desired.clamp(min.max(1), max))
        }
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Fixed(desired),
        _ => cpal::BufferSize::Default,
    }
}

/// Raises the OS audio render thread priority inside the first callback.
///
/// cpal 0.15.3 passes `GetCurrentThreadId()` instead of `GetCurrentThread()` to
/// `SetThreadPriority`, which silently fails with `ERROR_INVALID_HANDLE` and leaves the WASAPI
/// render thread at Normal priority without MMCSS scheduling.
#[cfg(windows)]
fn boost_audio_render_thread() -> u8 {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
        fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, proc_name: *const u8) -> *const c_void;
    }

    const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
    const AVRT_PRIORITY_HIGH: i32 = 1;

    let mut flags = BOOST_DONE;

    unsafe {
        if SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) != 0 {
            flags |= BOOST_TIME_CRITICAL_OK;
        }

        let avrt = LoadLibraryA(b"avrt.dll\0".as_ptr());
        if !avrt.is_null() {
            let set_chars_ptr = GetProcAddress(avrt, b"AvSetMmThreadCharacteristicsW\0".as_ptr());
            let set_prio_ptr = GetProcAddress(avrt, b"AvSetMmThreadPriority\0".as_ptr());
            if !set_chars_ptr.is_null() {
                type SetCharsFn = unsafe extern "system" fn(*const u16, *mut u32) -> *mut c_void;
                let set_chars: SetCharsFn = std::mem::transmute(set_chars_ptr);

                const PRO_AUDIO: [u16; 10] = [
                    b'P' as u16, b'r' as u16, b'o' as u16, b' ' as u16, b'A' as u16, b'u' as u16,
                    b'd' as u16, b'i' as u16, b'o' as u16, 0,
                ];
                const AUDIO: [u16; 6] = [
                    b'A' as u16, b'u' as u16, b'd' as u16, b'i' as u16, b'o' as u16, 0,
                ];

                let mut task_index: u32 = 0;
                let mut mmcss_handle = set_chars(PRO_AUDIO.as_ptr(), &mut task_index);
                if !mmcss_handle.is_null() {
                    flags |= BOOST_MMCSS_PRO_AUDIO;
                } else {
                    task_index = 0;
                    mmcss_handle = set_chars(AUDIO.as_ptr(), &mut task_index);
                    if !mmcss_handle.is_null() {
                        flags |= BOOST_MMCSS_AUDIO;
                    }
                }

                if !mmcss_handle.is_null() && !set_prio_ptr.is_null() {
                    type SetPrioFn = unsafe extern "system" fn(*mut c_void, i32) -> i32;
                    let set_prio: SetPrioFn = std::mem::transmute(set_prio_ptr);
                    if set_prio(mmcss_handle, AVRT_PRIORITY_HIGH) != 0 {
                        flags |= BOOST_MMCSS_PRIO_OK;
                    }
                }
                // Intentionally keep mmcss_handle registered for the lifetime of the WASAPI thread.
            }
        }
    }

    flags
}

#[cfg(not(windows))]
fn boost_audio_render_thread() -> u8 {
    BOOST_DONE
}

pub(super) fn format_boost_flags(flags: u8) -> String {
    let time_critical = (flags & BOOST_TIME_CRITICAL_OK) != 0;
    let mmcss = if (flags & BOOST_MMCSS_PRO_AUDIO) != 0 {
        "Pro Audio"
    } else if (flags & BOOST_MMCSS_AUDIO) != 0 {
        "Audio"
    } else {
        "none"
    };
    let mmcss_prio = (flags & BOOST_MMCSS_PRIO_OK) != 0;
    format!("time_critical={time_critical} mmcss={mmcss} mmcss_prio={mmcss_prio}")
}

fn build_typed_output_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut mixer_rx: DynamicMixer<f32>,
    boost_flags: Arc<AtomicU8>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let boosted = Once::new();
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            boosted.call_once(|| {
                let flags = boost_audio_render_thread();
                boost_flags.store(flags, Ordering::Release);
            });
            for slot in data.iter_mut() {
                *slot = mixer_rx
                    .next()
                    .map(CpalSample::from_sample)
                    .unwrap_or(T::EQUILIBRIUM);
            }
        },
        |err| {
            logger::log("audio", format!("Output stream error: {err}"));
        },
        None,
    )
}

fn build_output_stream_for_format(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    boost_flags: Arc<AtomicU8>,
) -> Result<(Arc<DynamicMixerController<f32>>, cpal::Stream), cpal::BuildStreamError> {
    let (mixer_tx, mixer_rx) =
        dynamic_mixer::mixer::<f32>(config.channels, config.sample_rate.0);
    let stream = match sample_format {
        cpal::SampleFormat::F32 => {
            build_typed_output_stream::<f32>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::F64 => {
            build_typed_output_stream::<f64>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::I8 => {
            build_typed_output_stream::<i8>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::I16 => {
            build_typed_output_stream::<i16>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::I32 => {
            build_typed_output_stream::<i32>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::I64 => {
            build_typed_output_stream::<i64>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::U8 => {
            build_typed_output_stream::<u8>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::U16 => {
            build_typed_output_stream::<u16>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::U32 => {
            build_typed_output_stream::<u32>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::U64 => {
            build_typed_output_stream::<u64>(device, config, mixer_rx, boost_flags)?
        }
        _ => return Err(cpal::BuildStreamError::StreamConfigNotSupported),
    };
    Ok((mixer_tx, stream))
}

pub(super) struct AudioOutput {
    _stream: cpal::Stream,
    mixer: Arc<DynamicMixerController<f32>>,
    pub(super) boost_flags: Arc<AtomicU8>,
}

impl AudioOutput {
    pub(super) fn try_default() -> Result<Self, String> {
        let host = cpal::default_host();
        if let Some(default_device) = host.default_output_device() {
            match Self::try_from_device(&default_device) {
                Ok(out) => return Ok(out),
                Err(first_err) => {
                    logger::log(
                        "audio",
                        format!("Default output device failed ({first_err}), trying alternatives"),
                    );
                    if let Ok(devices) = host.output_devices() {
                        for dev in devices {
                            if let Ok(out) = Self::try_from_device(&dev) {
                                return Ok(out);
                            }
                        }
                    }
                    return Err(first_err);
                }
            }
        }

        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if let Ok(out) = Self::try_from_device(&dev) {
                    return Ok(out);
                }
            }
        }

        Err("Не найдено ни одного аудиоустройства вывода".to_string())
    }

    fn try_from_device(device: &cpal::Device) -> Result<Self, String> {
        let dev_name = device.name().unwrap_or_else(|_| "unknown".to_string());
        let supported = device
            .default_output_config()
            .map_err(|e| format!("default_output_config ({dev_name}): {e}"))?;
        let sample_format = supported.sample_format();
        let sample_rate = supported.sample_rate().0;
        let channels = supported.channels();
        let preferred_buf = choose_buffer_size(sample_rate, supported.buffer_size());

        let mut cfg = supported.config();
        cfg.buffer_size = preferred_buf;

        let boost_flags = Arc::new(AtomicU8::new(0));
        let (used_buf, mixer, stream) = match build_output_stream_for_format(
            device,
            &cfg,
            sample_format,
            Arc::clone(&boost_flags),
        ) {
            Ok((mixer, stream)) => (preferred_buf, mixer, stream),
            Err(first_err) if matches!(preferred_buf, cpal::BufferSize::Fixed(_)) => {
                logger::log(
                    "audio",
                    format!(
                        "Fixed buffer ({preferred_buf:?}) failed on \"{dev_name}\": {first_err}; falling back to Default"
                    ),
                );
                cfg.buffer_size = cpal::BufferSize::Default;
                let (mixer, stream) = build_output_stream_for_format(
                    device,
                    &cfg,
                    sample_format,
                    Arc::clone(&boost_flags),
                )
                .map_err(|e| format!("build_output_stream fallback ({dev_name}): {e}"))?;
                (cpal::BufferSize::Default, mixer, stream)
            }
            Err(e) => {
                return Err(format!("build_output_stream ({dev_name}): {e}"));
            }
        };

        stream
            .play()
            .map_err(|e| format!("stream.play ({dev_name}): {e}"))?;

        let buf_desc = match used_buf {
            cpal::BufferSize::Fixed(frames) => {
                let ms = if sample_rate > 0 {
                    (frames as u64 * 1000) / sample_rate as u64
                } else {
                    0
                };
                format!("Fixed({frames} frames ~{ms}ms)")
            }
            cpal::BufferSize::Default => "Default".to_string(),
        };

        logger::log(
            "audio",
            format!(
                "Audio OutputStream initialized OK: device=\"{dev_name}\" rate={sample_rate}Hz ch={channels} fmt={sample_format} buf={buf_desc}"
            ),
        );

        Ok(Self {
            _stream: stream,
            mixer,
            boost_flags,
        })
    }

    pub(super) fn new_sink(&self) -> Sink {
        let (sink, queue_rx) = Sink::new_idle();
        self.mixer.add(queue_rx);
        sink
    }
}
