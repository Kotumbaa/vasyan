use std::path::{Path, PathBuf};

pub const STANDARD_SAMPLE_RATES: &[u32] = &[
    44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uac2AltSetting {
    pub alt_setting: u8,
    pub subslot_size: u8,
    pub bit_resolution: u8,
    pub channels: u8,
    pub out_ep: u8,
    pub max_packet_size: u16,
    pub interval: u8,
    pub is_async: bool,
    pub feedback_ep: Option<u8>,
    pub feedback_max_packet: u16,
    pub feedback_interval: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uac2FeatureUnit {
    pub unit_id: u8,
    pub has_master_volume: bool,
    pub has_channel_volume: bool,
    pub has_mute: bool,
}

impl Uac2FeatureUnit {
    pub fn has_volume(&self) -> bool {
        self.has_master_volume || self.has_channel_volume
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uac2Topology {
    pub control_iface: u8,
    pub streaming_iface: u8,
    pub clock_id: u8,
    pub feature_unit: Option<Uac2FeatureUnit>,
    pub alt_settings: Vec<Uac2AltSetting>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbUac2DeviceInfo {
    pub control_iface: u8,
    pub streaming_iface: u8,
    pub clock_id: u8,
    pub has_hardware_volume: bool,
    pub supported_rates: Vec<u32>,
    pub max_bit_depth: u8,
}

#[derive(Debug, Clone)]
pub struct UsbUac2Status {
    pub is_open: bool,
    pub is_playing: bool,
    pub is_paused: bool,
    pub is_ended: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub bit_depth: u8,
    pub subslot_size: u8,
    pub has_hardware_volume: bool,
    pub volume: f32,
    pub error: Option<String>,
}

impl Default for UsbUac2Status {
    fn default() -> Self {
        Self {
            is_open: false,
            is_playing: false,
            is_paused: false,
            is_ended: false,
            position_ms: 0,
            duration_ms: 0,
            sample_rate: 0,
            bit_depth: 0,
            subslot_size: 0,
            has_hardware_volume: false,
            volume: 1.0,
            error: None,
        }
    }
}

#[derive(Default)]
struct AltBuilder {
    iface_num: u8,
    alt_setting: u8,
    is_pcm_type1: bool,
    channels: u8,
    subslot_size: u8,
    bit_resolution: u8,
    out_ep: Option<u8>,
    max_packet_size: u16,
    interval: u8,
    is_async: bool,
    feedback_ep: Option<u8>,
    feedback_max_packet: u16,
    feedback_interval: u8,
}

impl AltBuilder {
    fn finish(self) -> Option<(u8, Uac2AltSetting)> {
        if !self.is_pcm_type1 || self.alt_setting == 0 || self.channels < 2 {
            return None;
        }
        let subslot_size = self.subslot_size;
        if !matches!(subslot_size, 2 | 3 | 4) {
            return None;
        }
        let bit_resolution = self.bit_resolution.clamp(8, subslot_size * 8);
        let out_ep = self.out_ep?;
        if self.max_packet_size == 0 {
            return None;
        }
        Some((
            self.iface_num,
            Uac2AltSetting {
                alt_setting: self.alt_setting,
                subslot_size,
                bit_resolution,
                channels: self.channels,
                out_ep,
                max_packet_size: self.max_packet_size,
                interval: self.interval.max(1),
                is_async: self.is_async,
                feedback_ep: self.feedback_ep,
                feedback_max_packet: self.feedback_max_packet,
                feedback_interval: self.feedback_interval.max(1),
            },
        ))
    }
}

pub fn parse_uac2_descriptors(raw: &[u8]) -> Result<Uac2Topology, String> {
    let mut i = 0usize;
    let mut cur_iface: Option<(u8, u8, u8, u8, u8)> = None;
    let mut control_iface: Option<u8> = None;
    let mut streaming_iface: Option<u8> = None;
    let mut fallback_clock_id: Option<u8> = None;
    let mut terminal_clock_id: Option<u8> = None;
    let mut feature_unit: Option<Uac2FeatureUnit> = None;
    let mut current_alt: Option<AltBuilder> = None;
    let mut alt_settings: Vec<Uac2AltSetting> = Vec::new();

    let flush_alt = |builder: &mut Option<AltBuilder>,
                     stream_iface: &mut Option<u8>,
                     alts: &mut Vec<Uac2AltSetting>| {
        if let Some(b) = builder.take() {
            if let Some((iface_num, alt)) = b.finish() {
                if stream_iface.is_none() || *stream_iface == Some(iface_num) {
                    *stream_iface = Some(iface_num);
                    alts.push(alt);
                }
            }
        }
    };

    while i + 2 <= raw.len() {
        let len = raw[i] as usize;
        let dtype = raw[i + 1];
        if len < 2 || i + len > raw.len() {
            break;
        }
        let desc = &raw[i..i + len];
        i += len;

        if dtype == 0x04 && len >= 9 {
            // Interface descriptor
            flush_alt(&mut current_alt, &mut streaming_iface, &mut alt_settings);
            let iface_num = desc[2];
            let alt_setting = desc[3];
            let class = desc[5];
            let subclass = desc[6];
            let protocol = desc[7];
            cur_iface = Some((iface_num, alt_setting, class, subclass, protocol));
            if class == 1 && subclass == 1 && protocol == 0x20 && control_iface.is_none() {
                control_iface = Some(iface_num);
            } else if class == 1 && subclass == 2 && protocol == 0x20 && alt_setting > 0 {
                current_alt = Some(AltBuilder {
                    iface_num,
                    alt_setting,
                    ..AltBuilder::default()
                });
            }
            continue;
        }

        let Some((iface_num, alt_setting, class, subclass, protocol)) = cur_iface else {
            continue;
        };

        if class == 1 && subclass == 1 && protocol == 0x20 && dtype == 0x24 && len >= 4 {
            // Audio Control CS_INTERFACE
            if control_iface == Some(iface_num) {
                match desc[2] {
                    0x0A => {
                        // CLOCK_SOURCE
                        if fallback_clock_id.is_none() && desc[3] != 0 {
                            fallback_clock_id = Some(desc[3]);
                        }
                    }
                    0x02 if len >= 8 => {
                        // INPUT_TERMINAL — prefer USB Streaming (0x0101) clock source
                        let term_type = u16::from_le_bytes([desc[4], desc[5]]);
                        if term_type == 0x0101 && desc[7] != 0 {
                            terminal_clock_id = Some(desc[7]);
                        }
                    }
                    0x06 if len >= 9 => {
                        // FEATURE_UNIT
                        let unit_id = desc[3];
                        let c0 = u32::from_le_bytes([desc[5], desc[6], desc[7], desc[8]]);
                        let has_mute = (c0 & 0x03) != 0;
                        let has_master_volume = ((c0 >> 2) & 0x03) != 0;
                        let has_channel_volume = if len >= 17 {
                            let c1 = u32::from_le_bytes([desc[9], desc[10], desc[11], desc[12]]);
                            let c2 = u32::from_le_bytes([desc[13], desc[14], desc[15], desc[16]]);
                            ((c1 >> 2) & 0x03) != 0 && ((c2 >> 2) & 0x03) != 0
                        } else {
                            false
                        };
                        let candidate = Uac2FeatureUnit {
                            unit_id,
                            has_master_volume,
                            has_channel_volume,
                            has_mute,
                        };
                        if feature_unit.is_none()
                            || (candidate.has_volume()
                                && !feature_unit.as_ref().is_some_and(|fu| fu.has_volume()))
                        {
                            feature_unit = Some(candidate);
                        }
                    }
                    _ => {}
                }
            }
        } else if class == 1 && subclass == 2 && protocol == 0x20 && alt_setting > 0 {
            let Some(ref mut builder) = current_alt else {
                continue;
            };
            match dtype {
                0x24 if len >= 6 => match desc[2] {
                    0x01 if len >= 10 => {
                        // AS_GENERAL
                        let format_type = desc[5];
                        let bm_formats =
                            u32::from_le_bytes([desc[6], desc[7], desc[8], desc[9]]);
                        if format_type == 1 && (bm_formats & 1) != 0 {
                            builder.is_pcm_type1 = true;
                            builder.channels = if len >= 11 && desc[10] > 0 {
                                desc[10]
                            } else {
                                2
                            };
                        }
                    }
                    0x02 => {
                        // FORMAT_TYPE
                        if desc[3] == 1 {
                            builder.subslot_size = desc[4];
                            builder.bit_resolution = desc[5];
                        }
                    }
                    _ => {}
                },
                0x05 if len >= 7 => {
                    // ENDPOINT
                    let addr = desc[2];
                    let attrs = desc[3];
                    let max_packet = u16::from_le_bytes([desc[4], desc[5]]) & 0x07FF;
                    let interval = desc[6];
                    let is_iso = (attrs & 0x03) == 1;
                    if is_iso && (addr & 0x80) == 0 {
                        builder.out_ep = Some(addr);
                        builder.max_packet_size = max_packet;
                        builder.interval = interval;
                        builder.is_async = ((attrs >> 2) & 0x03) == 1;
                    } else if is_iso && (addr & 0x80) != 0 && ((attrs >> 4) & 0x03) == 1 {
                        builder.feedback_ep = Some(addr);
                        builder.feedback_max_packet = max_packet;
                        builder.feedback_interval = interval;
                    }
                }
                _ => {}
            }
        }
    }

    flush_alt(&mut current_alt, &mut streaming_iface, &mut alt_settings);

    let control_iface =
        control_iface.ok_or_else(|| "Не найден интерфейс управления UAC2 (class 1/1/0x20)".to_string())?;
    let streaming_iface = streaming_iface
        .ok_or_else(|| "Не найден PCM-интерфейс вывода UAC2 (class 1/2/0x20)".to_string())?;
    let clock_id = terminal_clock_id
        .or(fallback_clock_id)
        .ok_or_else(|| "Не найден источник тактирования UAC2 (Clock Source)".to_string())?;
    if alt_settings.is_empty() {
        return Err("USB-ЦАП не предоставляет подходящих стерео PCM-профилей UAC2".to_string());
    }

    Ok(Uac2Topology {
        control_iface,
        streaming_iface,
        clock_id,
        feature_unit,
        alt_settings,
    })
}

pub fn pick_alt_setting(alts: &[Uac2AltSetting], target_bits: u8) -> Option<&Uac2AltSetting> {
    let want = target_bits.clamp(16, 32);
    alts.iter().max_by_key(|alt| {
        let covers = u8::from(alt.bit_resolution >= want);
        let exact = u8::from(alt.bit_resolution == want);
        (covers, exact, alt.bit_resolution, alt.subslot_size)
    })
}

pub fn parse_uac2_sample_rate_ranges(buf: &[u8]) -> Vec<u32> {
    if buf.len() < 2 {
        return Vec::new();
    }
    let count = u16::from_le_bytes([buf[0], buf[1]]) as usize;
    let mut rates = Vec::new();
    for idx in 0..count {
        let off = 2 + idx * 12;
        if off + 12 > buf.len() {
            break;
        }
        let d_min = u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
        let d_max = u32::from_le_bytes([buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]]);
        let d_res = u32::from_le_bytes([buf[off + 8], buf[off + 9], buf[off + 10], buf[off + 11]]);
        if d_min == d_max && d_min > 0 {
            rates.push(d_min);
        } else if d_max > d_min {
            for &std_rate in STANDARD_SAMPLE_RATES {
                if std_rate >= d_min && std_rate <= d_max {
                    if d_res == 0 || (std_rate - d_min) % d_res == 0 {
                        rates.push(std_rate);
                    }
                }
            }
            if rates.is_empty() && d_min > 0 {
                rates.push(d_min);
            }
        }
    }
    rates.sort_unstable();
    rates.dedup();
    rates
}

pub fn parse_uac2_volume_range(buf: &[u8]) -> Option<(i16, i16, i16)> {
    if buf.len() < 8 {
        return None;
    }
    let count = u16::from_le_bytes([buf[0], buf[1]]);
    if count == 0 {
        return None;
    }
    let min_db = i16::from_le_bytes([buf[2], buf[3]]);
    let max_db = i16::from_le_bytes([buf[4], buf[5]]);
    let res_db = i16::from_le_bytes([buf[6], buf[7]]);
    if max_db <= min_db {
        return None;
    }
    Some((min_db, max_db, res_db.max(1)))
}

pub fn volume_linear_to_uac2_db256(vol: f32, min_db256: i16, max_db256: i16, res_db256: i16) -> i16 {
    let clamped = vol.clamp(0.0, 1.0);
    if clamped <= 0.0001 {
        return min_db256;
    }
    if clamped >= 0.9999 {
        return max_db256;
    }
    let db = 20.0 * clamped.log10();
    let raw = (db * 256.0).round();
    let min_f = min_db256 as f32;
    let max_f = max_db256 as f32;
    let bounded = raw.clamp(min_f, max_f) as i32;
    let step = (res_db256.max(1)) as i32;
    let offset = bounded - (min_db256 as i32);
    let snapped = (min_db256 as i32) + ((offset + step / 2) / step) * step;
    snapped.clamp(min_db256 as i32, max_db256 as i32) as i16
}

pub fn pick_sample_rate(supported: &[u32], target: u32) -> u32 {
    if supported.is_empty() {
        return target.max(44_100);
    }
    if supported.contains(&target) {
        return target;
    }
    supported
        .iter()
        .copied()
        .find(|&r| r >= target)
        .unwrap_or_else(|| *supported.last().unwrap_or(&48_000))
}

pub fn pack_pcm_i32_to_usb(samples: &[i32], subslot_size: u8, sw_gain: f32, out: &mut Vec<u8>) {
    let apply_gain = sw_gain < 0.9999;
    let gain_f64 = sw_gain.clamp(0.0, 1.0) as f64;
    out.reserve(samples.len() * (subslot_size as usize));
    for &raw in samples {
        let s = if apply_gain {
            ((raw as f64) * gain_f64)
                .round()
                .clamp(i32::MIN as f64, i32::MAX as f64) as i32
        } else {
            raw
        };
        let bytes = s.to_le_bytes();
        match subslot_size {
            4 => out.extend_from_slice(&bytes),
            3 => out.extend_from_slice(&bytes[1..4]),
            2 => out.extend_from_slice(&bytes[2..4]),
            _ => out.extend_from_slice(&bytes[2..4]),
        }
    }
}

pub fn build_pcm_wav_header(
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
    data_bytes: u32,
) -> [u8; 44] {
    let bytes_per_sample = bits_per_sample / 8;
    let block_align = channels.saturating_mul(bytes_per_sample);
    let byte_rate = sample_rate.saturating_mul(block_align as u32);
    let chunk_size = 36u32.saturating_add(data_bytes);

    let mut hdr = [0u8; 44];
    hdr[0..4].copy_from_slice(b"RIFF");
    hdr[4..8].copy_from_slice(&chunk_size.to_le_bytes());
    hdr[8..12].copy_from_slice(b"WAVE");
    hdr[12..16].copy_from_slice(b"fmt ");
    hdr[16..20].copy_from_slice(&16u32.to_le_bytes());
    hdr[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    hdr[22..24].copy_from_slice(&channels.to_le_bytes());
    hdr[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    hdr[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    hdr[32..34].copy_from_slice(&block_align.to_le_bytes());
    hdr[34..36].copy_from_slice(&bits_per_sample.to_le_bytes());
    hdr[36..40].copy_from_slice(b"data");
    hdr[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    hdr
}

#[cfg(target_os = "android")]
mod android_driver {
    use super::*;
    use crate::logger;
    use std::collections::VecDeque;
    use std::ffi::c_int;
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::{BufWriter, Seek, SeekFrom, Write};
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};
    use symphonia::core::audio::{AudioBufferRef, Signal};
    use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::errors::Error as SymphoniaError;
    use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    use symphonia::core::units::Time;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct UsbdevfsCtrlTransfer {
        bm_request_type: u8,
        b_request: u8,
        w_value: u16,
        w_index: u16,
        w_length: u16,
        timeout: u32,
        data: *mut c_void,
    }
    const _: () = assert!(std::mem::size_of::<UsbdevfsCtrlTransfer>() == 24);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct UsbdevfsSetInterface {
        interface: u32,
        altsetting: u32,
    }
    const _: () = assert!(std::mem::size_of::<UsbdevfsSetInterface>() == 8);

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct UsbdevfsIsoPacketDesc {
        length: u32,
        actual_length: u32,
        status: u32,
    }
    const _: () = assert!(std::mem::size_of::<UsbdevfsIsoPacketDesc>() == 12);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct UsbdevfsUrbHeader {
        urb_type: u8,
        endpoint: u8,
        status: c_int,
        flags: u32,
        buffer: *mut u8,
        buffer_length: c_int,
        actual_length: c_int,
        start_frame: c_int,
        number_of_packets: c_int,
        error_count: c_int,
        signr: u32,
        usercontext: *mut c_void,
    }
    const _: () = assert!(std::mem::size_of::<UsbdevfsUrbHeader>() == 56);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PollFd {
        fd: c_int,
        events: i16,
        revents: i16,
    }

    const USBDEVFS_CONTROL: c_int = 0xC018_5500u32 as c_int;
    const USBDEVFS_SETINTERFACE: c_int = 0x8008_5504u32 as c_int;
    const USBDEVFS_SUBMITURB: c_int = 0x8038_550Au32 as c_int;
    const USBDEVFS_DISCARDURB: c_int = 0x0000_550Bu32 as c_int;
    const USBDEVFS_REAPURB: c_int = 0x4008_550Cu32 as c_int;
    const USBDEVFS_REAPURBNDELAY: c_int = 0x4008_550Du32 as c_int;
    const USBDEVFS_GET_SPEED: c_int = 0x0000_551Fu32 as c_int;

    const USBDEVFS_URB_ISO_ASAP: u32 = 0x02;
    const USBDEVFS_URB_TYPE_ISO: u8 = 0;

    const POLLOUT: i16 = 0x0004;
    const POLLERR: i16 = 0x0008;
    const POLLHUP: i16 = 0x0010;

    const EAGAIN: c_int = 11;
    const EINTR: c_int = 4;
    const ENODEV: c_int = 19;

    const UAC2_CUR: u8 = 0x01;
    const UAC2_RANGE: u8 = 0x02;
    const UAC2_CS_SAM_FREQ_CONTROL: u8 = 0x01;
    const UAC2_FU_MUTE_CONTROL: u8 = 0x01;
    const UAC2_FU_VOLUME_CONTROL: u8 = 0x02;

    const PRIO_PROCESS: c_int = 0;

    extern "C" {
        fn ioctl(fd: c_int, request: c_int, ...) -> c_int;
        fn poll(fds: *mut PollFd, nfds: usize, timeout: c_int) -> c_int;
        fn __errno() -> *mut c_int;
        fn setpriority(which: c_int, who: u32, prio: c_int) -> c_int;
    }

    fn last_errno() -> c_int {
        unsafe { *__errno() }
    }

    fn usb_ctrl_transfer(
        fd: c_int,
        bm_request_type: u8,
        b_request: u8,
        w_value: u16,
        w_index: u16,
        data: &mut [u8],
    ) -> Result<usize, c_int> {
        let mut req = UsbdevfsCtrlTransfer {
            bm_request_type,
            b_request,
            w_value,
            w_index,
            w_length: data.len() as u16,
            timeout: 1_000,
            data: if data.is_empty() {
                ptr::null_mut()
            } else {
                data.as_mut_ptr() as *mut c_void
            },
        };
        let rc = unsafe { ioctl(fd, USBDEVFS_CONTROL, &mut req) };
        if rc < 0 {
            Err(last_errno())
        } else {
            Ok(rc as usize)
        }
    }

    fn usb_set_interface(fd: c_int, iface: u8, alt: u8) -> Result<(), c_int> {
        let req = UsbdevfsSetInterface {
            interface: iface as u32,
            altsetting: alt as u32,
        };
        let rc = unsafe { ioctl(fd, USBDEVFS_SETINTERFACE, &req) };
        if rc < 0 {
            Err(last_errno())
        } else {
            Ok(())
        }
    }

    fn usb_get_speed(fd: c_int) -> c_int {
        unsafe { ioctl(fd, USBDEVFS_GET_SPEED) }
    }

    fn query_sample_rates(fd: c_int, control_iface: u8, clock_id: u8) -> Vec<u32> {
        let w_index = ((clock_id as u16) << 8) | (control_iface as u16);
        let w_value = (UAC2_CS_SAM_FREQ_CONTROL as u16) << 8;
        let mut buf = vec![0u8; 2 + 12 * 16];
        if let Ok(n) = usb_ctrl_transfer(fd, 0xA1, UAC2_RANGE, w_value, w_index, &mut buf) {
            let parsed = parse_uac2_sample_rate_ranges(&buf[..n]);
            if !parsed.is_empty() {
                return parsed;
            }
        }
        let mut cur = [0u8; 4];
        if let Ok(4) = usb_ctrl_transfer(fd, 0xA1, UAC2_CUR, w_value, w_index, &mut cur) {
            let rate = u32::from_le_bytes(cur);
            if rate > 0 {
                return vec![rate];
            }
        }
        Vec::new()
    }

    fn set_sample_rate(fd: c_int, control_iface: u8, clock_id: u8, rate: u32) -> Result<(), String> {
        let w_index = ((clock_id as u16) << 8) | (control_iface as u16);
        let w_value = (UAC2_CS_SAM_FREQ_CONTROL as u16) << 8;
        let mut data = rate.to_le_bytes();
        usb_ctrl_transfer(fd, 0x21, UAC2_CUR, w_value, w_index, &mut data)
            .map(|_| ())
            .map_err(|e| format!("Не удалось задать частоту {rate} Гц (errno={e})"))
    }

    fn query_volume_range(fd: c_int, control_iface: u8, fu: &Uac2FeatureUnit) -> Option<(i16, i16, i16)> {
        let ch = if fu.has_master_volume { 0u16 } else { 1u16 };
        let w_index = ((fu.unit_id as u16) << 8) | (control_iface as u16);
        let w_value = ((UAC2_FU_VOLUME_CONTROL as u16) << 8) | ch;
        let mut buf = [0u8; 64];
        let n = usb_ctrl_transfer(fd, 0xA1, UAC2_RANGE, w_value, w_index, &mut buf).ok()?;
        parse_uac2_volume_range(&buf[..n])
    }

    fn apply_hardware_volume(
        fd: c_int,
        control_iface: u8,
        fu: &Uac2FeatureUnit,
        range: (i16, i16, i16),
        vol: f32,
    ) {
        let db256 = volume_linear_to_uac2_db256(vol, range.0, range.1, range.2);
        let w_index = ((fu.unit_id as u16) << 8) | (control_iface as u16);
        let mut data = db256.to_le_bytes();
        if fu.has_master_volume {
            let _ = usb_ctrl_transfer(fd, 0x21, UAC2_CUR, (UAC2_FU_VOLUME_CONTROL as u16) << 8, w_index, &mut data);
            if fu.has_mute {
                let mut m = [u8::from(vol <= 0.0001)];
                let _ = usb_ctrl_transfer(fd, 0x21, UAC2_CUR, (UAC2_FU_MUTE_CONTROL as u16) << 8, w_index, &mut m);
            }
        } else if fu.has_channel_volume {
            for ch in 1u16..=2u16 {
                let _ = usb_ctrl_transfer(
                    fd,
                    0x21,
                    UAC2_CUR,
                    ((UAC2_FU_VOLUME_CONTROL as u16) << 8) | ch,
                    w_index,
                    &mut data,
                );
            }
            if fu.has_mute {
                let mut m = [u8::from(vol <= 0.0001)];
                for ch in 1u16..=2u16 {
                    let _ = usb_ctrl_transfer(
                        fd,
                        0x21,
                        UAC2_CUR,
                        ((UAC2_FU_MUTE_CONTROL as u16) << 8) | ch,
                        w_index,
                        &mut m,
                    );
                }
            }
        }
    }

    fn set_hardware_mute(
        fd: c_int,
        control_iface: u8,
        fu: &Uac2FeatureUnit,
        range: (i16, i16, i16),
        muted: bool,
        vol: f32,
    ) {
        if !muted {
            apply_hardware_volume(fd, control_iface, fu, range, vol);
            return;
        }
        let w_index = ((fu.unit_id as u16) << 8) | (control_iface as u16);
        if fu.has_mute {
            let mut m = [1u8];
            if fu.has_master_volume {
                let _ = usb_ctrl_transfer(
                    fd,
                    0x21,
                    UAC2_CUR,
                    (UAC2_FU_MUTE_CONTROL as u16) << 8,
                    w_index,
                    &mut m,
                );
            } else {
                for ch in 1u16..=2u16 {
                    let _ = usb_ctrl_transfer(
                        fd,
                        0x21,
                        UAC2_CUR,
                        ((UAC2_FU_MUTE_CONTROL as u16) << 8) | ch,
                        w_index,
                        &mut m,
                    );
                }
            }
        } else {
            let mut min_data = range.0.to_le_bytes();
            if fu.has_master_volume {
                let _ = usb_ctrl_transfer(
                    fd,
                    0x21,
                    UAC2_CUR,
                    (UAC2_FU_VOLUME_CONTROL as u16) << 8,
                    w_index,
                    &mut min_data,
                );
            } else if fu.has_channel_volume {
                for ch in 1u16..=2u16 {
                    let _ = usb_ctrl_transfer(
                        fd,
                        0x21,
                        UAC2_CUR,
                        ((UAC2_FU_VOLUME_CONTROL as u16) << 8) | ch,
                        w_index,
                        &mut min_data,
                    );
                }
            }
        }
    }

    struct SymphoniaPcmReader {
        format: Box<dyn FormatReader>,
        decoder: Box<dyn Decoder>,
        track_id: u32,
        pub sample_rate: u32,
        pub bits_per_sample: u8,
        pub duration_ms: u64,
        pending: VecDeque<i32>,
        eof: bool,
    }

    impl SymphoniaPcmReader {
        fn open(path: &Path, start_ms: u64) -> Result<Self, String> {
            let file = File::open(path).map_err(|e| format!("Не удалось открыть аудиофайл: {e}"))?;
            let mss = MediaSourceStream::new(Box::new(file), Default::default());
            let mut hint = Hint::new();
            if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                hint.with_extension(ext);
            }
            let probed = symphonia::default::get_probe()
                .format(
                    &hint,
                    mss,
                    &FormatOptions::default(),
                    &MetadataOptions::default(),
                )
                .map_err(|e| format!("Ошибка распознавания формата аудио: {e}"))?;
            let format = probed.format;
            let track = format
                .tracks()
                .iter()
                .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
                .ok_or_else(|| "Аудиодорожка не найдена".to_string())?;
            let track_id = track.id;
            let sample_rate = track
                .codec_params
                .sample_rate
                .ok_or_else(|| "Неизвестная частота дискретизации".to_string())?;
            let bits_per_sample = track
                .codec_params
                .bits_per_sample
                .unwrap_or(16)
                .clamp(16, 32) as u8;
            let duration_ms = track
                .codec_params
                .n_frames
                .zip(track.codec_params.time_base)
                .map(|(n, tb)| {
                    let t = tb.calc_time(n);
                    t.seconds * 1000 + (t.frac * 1000.0).round() as u64
                })
                .or_else(|| {
                    track
                        .codec_params
                        .n_frames
                        .map(|n| n.saturating_mul(1000) / (sample_rate as u64))
                })
                .unwrap_or(0);
            let decoder = symphonia::default::get_codecs()
                .make(&track.codec_params, &DecoderOptions::default())
                .map_err(|e| format!("Ошибка инициализации декодера: {e}"))?;

            let mut reader = Self {
                format,
                decoder,
                track_id,
                sample_rate,
                bits_per_sample,
                duration_ms,
                pending: VecDeque::with_capacity(16_384),
                eof: false,
            };
            if start_ms > 0 {
                let _ = reader.seek_ms(start_ms);
            }
            Ok(reader)
        }

        fn seek_ms(&mut self, ms: u64) -> Result<(), String> {
            let secs = ms / 1000;
            let frac = (ms % 1000) as f64 / 1000.0;
            self.format
                .seek(
                    SeekMode::Accurate,
                    SeekTo::Time {
                        time: Time::new(secs, frac),
                        track_id: Some(self.track_id),
                    },
                )
                .map_err(|e| format!("Ошибка перемотки UAC2: {e}"))?;
            self.decoder.reset();
            self.pending.clear();
            self.eof = false;
            Ok(())
        }

        fn read_stereo_i32(&mut self, frames: usize, out: &mut Vec<i32>) -> usize {
            out.clear();
            let needed = frames * 2;
            while self.pending.len() < needed && !self.eof {
                if !self.decode_next_packet() {
                    break;
                }
            }
            let take = needed.min(self.pending.len());
            out.extend(self.pending.drain(..take));
            let got_frames = out.len() / 2;
            if got_frames < frames {
                out.resize(needed, 0);
            }
            got_frames
        }

        fn decode_next_packet(&mut self) -> bool {
            loop {
                let packet = match self.format.next_packet() {
                    Ok(p) => p,
                    Err(SymphoniaError::IoError(ref e))
                        if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                    {
                        self.eof = true;
                        return false;
                    }
                    Err(_) => {
                        self.eof = true;
                        return false;
                    }
                };
                if packet.track_id() != self.track_id {
                    continue;
                }
                match self.decoder.decode(&packet) {
                    Ok(decoded) => {
                        push_decoded_stereo_i32(decoded, &mut self.pending);
                        return true;
                    }
                    Err(SymphoniaError::DecodeError(_)) => continue,
                    Err(_) => {
                        self.eof = true;
                        return false;
                    }
                }
            }
        }
    }

    #[inline]
    fn f32_to_i32_msb(x: f32) -> i32 {
        ((x.clamp(-1.0, 1.0) as f64) * 2_147_483_647.0).round() as i32
    }

    #[inline]
    fn f64_to_i32_msb(x: f64) -> i32 {
        (x.clamp(-1.0, 1.0) * 2_147_483_647.0).round() as i32
    }

    fn push_decoded_stereo_i32(buf: AudioBufferRef<'_>, dst: &mut VecDeque<i32>) {
        macro_rules! push_planes {
            ($b:expr, $conv:expr) => {{
                let spec = $b.spec();
                let chs = spec.channels.count();
                let frames = $b.frames();
                if chs == 0 || frames == 0 {
                    return;
                }
                let p0 = $b.chan(0);
                let p1 = if chs >= 2 { $b.chan(1) } else { p0 };
                for i in 0..frames {
                    dst.push_back(($conv)(p0[i]));
                    dst.push_back(($conv)(p1[i]));
                }
            }};
        }

        match buf {
            AudioBufferRef::S8(b) => push_planes!(b, |s: i8| (s as i32) << 24),
            AudioBufferRef::S16(b) => push_planes!(b, |s: i16| (s as i32) << 16),
            AudioBufferRef::S24(b) => push_planes!(b, |s: symphonia::core::sample::i24| s.inner() << 8),
            AudioBufferRef::S32(b) => push_planes!(b, |s: i32| s),
            AudioBufferRef::U8(b) => push_planes!(b, |s: u8| ((s as i32) - 128) << 24),
            AudioBufferRef::U16(b) => push_planes!(b, |s: u16| ((s as i32) - 32_768) << 16),
            AudioBufferRef::U24(b) => push_planes!(b, |s: symphonia::core::sample::u24| (s.inner().wrapping_sub(8_388_608) as i32) << 8),
            AudioBufferRef::U32(b) => push_planes!(b, |s: u32| (s as i32) ^ i32::MIN),
            AudioBufferRef::F32(b) => push_planes!(b, f32_to_i32_msb),
            AudioBufferRef::F64(b) => push_planes!(b, f64_to_i32_msb),
        }
    }

    struct IsoUrb {
        mem: Vec<u8>, // UsbdevfsUrbHeader + N * UsbdevfsIsoPacketDesc
        buf: Vec<u8>,
        submitted: bool,
        max_packets: usize,
    }

    impl IsoUrb {
        fn new(max_packets: usize, buf_size: usize) -> Self {
            let hdr_size = std::mem::size_of::<UsbdevfsUrbHeader>();
            let pkt_size = std::mem::size_of::<UsbdevfsIsoPacketDesc>();
            Self {
                mem: vec![0u8; hdr_size + pkt_size * max_packets],
                buf: vec![0u8; buf_size],
                submitted: false,
                max_packets,
            }
        }

        fn header_mut(&mut self) -> &mut UsbdevfsUrbHeader {
            unsafe { &mut *(self.mem.as_mut_ptr() as *mut UsbdevfsUrbHeader) }
        }

        fn packets_mut(&mut self) -> &mut [UsbdevfsIsoPacketDesc] {
            let hdr_size = std::mem::size_of::<UsbdevfsUrbHeader>();
            unsafe {
                std::slice::from_raw_parts_mut(
                    self.mem.as_mut_ptr().add(hdr_size) as *mut UsbdevfsIsoPacketDesc,
                    self.max_packets,
                )
            }
        }

        fn as_ptr(&mut self) -> *mut UsbdevfsUrbHeader {
            self.mem.as_mut_ptr() as *mut UsbdevfsUrbHeader
        }
    }

    static DOWNLOAD_SEQ: AtomicU64 = AtomicU64::new(1);

    struct HotSwapTrack {
        reader: SymphoniaPcmReader,
        start_ms: u64,
    }

    struct StreamControl {
        stop: AtomicBool,
        alive: AtomicBool,
        paused: AtomicBool,
        ended: AtomicBool,
        in_preroll: AtomicBool,
        position_ms: AtomicU64,
        seek_request_ms: AtomicU64, // u64::MAX = no pending seek
        sw_gain_bits: AtomicU32,    // f32 bits
        hw_vol_bits: AtomicU32,     // f32 bits
        pending_swap: Mutex<Option<HotSwapTrack>>,
    }

    impl StreamControl {
        fn new(start_ms: u64, sw_gain: f32, hw_vol: f32, in_preroll: bool) -> Self {
            Self {
                stop: AtomicBool::new(false),
                alive: AtomicBool::new(true),
                paused: AtomicBool::new(false),
                ended: AtomicBool::new(false),
                in_preroll: AtomicBool::new(in_preroll),
                position_ms: AtomicU64::new(start_ms),
                seek_request_ms: AtomicU64::new(u64::MAX),
                sw_gain_bits: AtomicU32::new(sw_gain.to_bits()),
                hw_vol_bits: AtomicU32::new(hw_vol.to_bits()),
                pending_swap: Mutex::new(None),
            }
        }
    }

    struct OpenDevice {
        fd: c_int,
        topology: Uac2Topology,
        supported_rates: Vec<u32>,
        volume_range: Option<(i16, i16, i16)>,
        is_high_speed: bool,
        active_alt: Option<u8>,
        active_rate: Option<u32>,
    }

    struct ActiveSession {
        control: Arc<StreamControl>,
        join: Option<JoinHandle<()>>,
        duration_ms: u64,
        sample_rate: u32,
        bit_depth: u8,
        subslot_size: u8,
        alt_setting: u8,
        error: Arc<Mutex<Option<String>>>,
    }

    struct WavTapMeta {
        sample_rate: u32,
        source_bit_depth: u8,
        usb_subslot_size: u8,
        alt_setting: u8,
        has_hardware_volume: bool,
        sw_gain: f32,
        source_path: String,
    }

    struct WavTapHandle {
        tx: Option<SyncSender<Vec<u8>>>,
        dropped_urbs: Arc<AtomicU64>,
        join: Option<JoinHandle<()>>,
    }

    impl WavTapHandle {
        fn start(path: PathBuf, meta: WavTapMeta) -> Result<Self, String> {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut file = File::create(&path)
                .map_err(|e| format!("Не удалось создать USB WAV-дамп: {e}"))?;
            let usb_bits = (meta.usb_subslot_size as u16) * 8;
            let init_hdr = build_pcm_wav_header(meta.sample_rate, 2, usb_bits, 0);
            file.write_all(&init_hdr)
                .map_err(|e| format!("Не удалось записать заголовок WAV-дампа: {e}"))?;

            let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(64);
            let dropped_urbs = Arc::new(AtomicU64::new(0));
            let dropped_bg = Arc::clone(&dropped_urbs);
            let meta_path = path.with_extension("txt");
            let sample_rate = meta.sample_rate;

            let flush_meta = move |written_bytes: u64, dropped: u64| {
                let body = format!(
                    "sample_rate={}\nsource_bit_depth={}\nusb_subslot_size={}\nusb_bits={}\nalt_setting={}\nhas_hardware_volume={}\nsw_gain={:.6}\ntap_bytes_written={}\ntap_dropped_urbs={}\nsource_path={}\n",
                    meta.sample_rate,
                    meta.source_bit_depth,
                    meta.usb_subslot_size,
                    usb_bits,
                    meta.alt_setting,
                    meta.has_hardware_volume,
                    meta.sw_gain,
                    written_bytes,
                    dropped,
                    meta.source_path,
                );
                let _ = std::fs::write(&meta_path, body);
            };
            flush_meta(0, 0);

            let join = std::thread::Builder::new()
                .name("vasyan-uac2-tap".to_string())
                .spawn(move || {
                    let mut writer = BufWriter::with_capacity(64 * 1024, file);
                    let mut written_bytes: u64 = 0;
                    let mut last_flush = Instant::now();
                    let mut dirty = false;

                    let rewrite_header = |w: &mut BufWriter<File>, total: u64| {
                        let _ = w.flush();
                        let data_len = u32::try_from(total).unwrap_or(u32::MAX);
                        let hdr = build_pcm_wav_header(sample_rate, 2, usb_bits, data_len);
                        if w.seek(SeekFrom::Start(0)).is_ok() {
                            let _ = w.write_all(&hdr);
                            let _ = w.flush();
                            let _ = w.seek(SeekFrom::End(0));
                        }
                    };

                    loop {
                        match rx.recv_timeout(Duration::from_millis(250)) {
                            Ok(chunk) => {
                                if writer.write_all(&chunk).is_ok() {
                                    written_bytes = written_bytes.saturating_add(chunk.len() as u64);
                                    dirty = true;
                                }
                                if dirty && last_flush.elapsed() >= Duration::from_millis(1500) {
                                    rewrite_header(&mut writer, written_bytes);
                                    flush_meta(written_bytes, dropped_bg.load(Ordering::Acquire));
                                    dirty = false;
                                    last_flush = Instant::now();
                                }
                            }
                            Err(RecvTimeoutError::Timeout) => {
                                if dirty && last_flush.elapsed() >= Duration::from_millis(1500) {
                                    rewrite_header(&mut writer, written_bytes);
                                    flush_meta(written_bytes, dropped_bg.load(Ordering::Acquire));
                                    dirty = false;
                                    last_flush = Instant::now();
                                }
                            }
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }

                    rewrite_header(&mut writer, written_bytes);
                    let dropped = dropped_bg.load(Ordering::Acquire);
                    flush_meta(written_bytes, dropped);
                    logger::log(
                        "uac2",
                        format!(
                            "WAV tap finalized: {} bytes ({}Hz / {}bit), dropped={}",
                            written_bytes, sample_rate, usb_bits, dropped
                        ),
                    );
                })
                .map_err(|e| format!("Не удалось запустить поток записи WAV-дампа: {e}"))?;

            Ok(Self {
                tx: Some(tx),
                dropped_urbs,
                join: Some(join),
            })
        }

        #[inline]
        fn try_push(&self, bytes: &[u8]) {
            if let Some(ref tx) = self.tx {
                match tx.try_send(bytes.to_vec()) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                        self.dropped_urbs.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }

        fn finish(mut self) {
            drop(self.tx.take());
            if let Some(handle) = self.join.take() {
                let _ = handle.join();
            }
        }
    }

    #[derive(Default)]
    struct InnerState {
        device: Option<OpenDevice>,
        session: Option<ActiveSession>,
        volume: f32,
        capture_wav_path: Option<PathBuf>,
    }

    pub struct UsbUac2Engine {
        inner: Mutex<InnerState>,
    }

    impl Default for UsbUac2Engine {
        fn default() -> Self {
            Self {
                inner: Mutex::new(InnerState {
                    device: None,
                    session: None,
                    volume: 0.70,
                    capture_wav_path: None,
                }),
            }
        }
    }

    impl UsbUac2Engine {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn open(&self, fd: i32, raw_descriptors: &[u8]) -> Result<UsbUac2DeviceInfo, String> {
            self.close();
            let topology = parse_uac2_descriptors(raw_descriptors)?;
            let speed = usb_get_speed(fd);
            let is_high_speed = speed >= 3;
            let supported_rates = query_sample_rates(fd, topology.control_iface, topology.clock_id);
            let volume_range = topology
                .feature_unit
                .as_ref()
                .filter(|fu| fu.has_volume())
                .and_then(|fu| query_volume_range(fd, topology.control_iface, fu));
            let max_bit_depth = topology
                .alt_settings
                .iter()
                .map(|a| a.bit_resolution)
                .max()
                .unwrap_or(16);

            let info = UsbUac2DeviceInfo {
                control_iface: topology.control_iface,
                streaming_iface: topology.streaming_iface,
                clock_id: topology.clock_id,
                has_hardware_volume: volume_range.is_some(),
                supported_rates: supported_rates.clone(),
                max_bit_depth,
            };

            logger::log(
                "uac2",
                format!(
                    "Opened UAC2 DAC ctrl={} stream={} clock={} speed={} hwVol={} rates={:?} alts={}",
                    topology.control_iface,
                    topology.streaming_iface,
                    topology.clock_id,
                    if is_high_speed { "HS" } else { "FS" },
                    volume_range.is_some(),
                    supported_rates,
                    topology.alt_settings.len(),
                ),
            );

            let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            guard.device = Some(OpenDevice {
                fd,
                topology,
                supported_rates,
                volume_range,
                is_high_speed,
                active_alt: None,
                active_rate: None,
            });
            Ok(info)
        }

        pub fn play_file(
            &self,
            file_path: &str,
            start_ms: u64,
            volume: f32,
        ) -> Result<UsbUac2Status, String> {
            let clean_path = file_path.strip_prefix("file://").unwrap_or(file_path);
            let path = Path::new(clean_path);
            let reader = SymphoniaPcmReader::open(path, start_ms)?;
            match self.try_hot_swap_reader(reader, start_ms, volume) {
                Ok(status) => Ok(status),
                Err(reader) => {
                    self.stop_internal(false);
                    self.play_file_stopped_with_reader(reader, clean_path, start_ms, volume)
                }
            }
        }

        fn try_hot_swap_reader(
            &self,
            reader: SymphoniaPcmReader,
            start_ms: u64,
            volume: f32,
        ) -> Result<UsbUac2Status, SymphoniaPcmReader> {
            let Ok(mut guard) = self.inner.lock() else {
                return Err(reader);
            };
            // When diagnostic WAV tap is enabled, use full stop/start so each track finalizes cleanly.
            if guard.capture_wav_path.is_some() {
                return Err(reader);
            }
            let vol = volume.clamp(0.0, 1.0);
            let (fd, control_iface, hw_vol_cfg, same_format) = {
                let (Some(ref dev), Some(ref session)) = (&guard.device, &guard.session) else {
                    return Err(reader);
                };
                if !session.control.alive.load(Ordering::Acquire)
                    || session.control.stop.load(Ordering::Acquire)
                    || session.control.ended.load(Ordering::Acquire)
                {
                    return Err(reader);
                }
                let no_err = session.error.lock().ok().is_some_and(|e| e.is_none());
                if !no_err {
                    return Err(reader);
                }
                let Some(alt) = pick_alt_setting(&dev.topology.alt_settings, reader.bits_per_sample) else {
                    return Err(reader);
                };
                let active_rate = pick_sample_rate(&dev.supported_rates, reader.sample_rate);
                let ok = active_rate == reader.sample_rate
                    && reader.sample_rate == session.sample_rate
                    && alt.alt_setting == session.alt_setting;
                let hw_cfg = dev.topology.feature_unit.clone().zip(dev.volume_range);
                (dev.fd, dev.topology.control_iface, hw_cfg, ok)
            };
            if !same_format {
                return Err(reader);
            }

            let has_hw_vol = hw_vol_cfg.is_some();
            guard.volume = vol;
            let status = {
                let Some(ref mut session) = guard.session else {
                    return Err(reader);
                };
                let duration_ms = reader.duration_ms;
                let bit_depth = reader.bits_per_sample;
                let subslot_size = session.subslot_size;
                let sample_rate = session.sample_rate;
                let alt_setting = session.alt_setting;

                session.duration_ms = duration_ms;
                session.bit_depth = bit_depth;
                session.control.position_ms.store(start_ms, Ordering::Release);
                session.control.seek_request_ms.store(u64::MAX, Ordering::Release);
                session.control.hw_vol_bits.store(vol.to_bits(), Ordering::Release);
                let sw_gain = if has_hw_vol { 1.0 } else { vol };
                session.control.sw_gain_bits.store(sw_gain.to_bits(), Ordering::Release);
                let was_paused = session.control.paused.swap(false, Ordering::AcqRel);
                if was_paused && !session.control.in_preroll.load(Ordering::Acquire) {
                    if let Some((ref fu, range)) = hw_vol_cfg {
                        apply_hardware_volume(fd, control_iface, fu, range, vol);
                    }
                }
                match session.control.pending_swap.lock() {
                    Ok(mut slot) => {
                        *slot = Some(HotSwapTrack { reader, start_ms });
                    }
                    Err(mut poisoned) => {
                        **poisoned.get_mut() = Some(HotSwapTrack { reader, start_ms });
                    }
                }

                logger::log(
                    "uac2",
                    format!(
                        "Hot-swapped UAC2 stream: {sample_rate}Hz / {bit_depth}bit (alt={alt_setting}, no SET_INTERFACE)"
                    ),
                );

                UsbUac2Status {
                    is_open: true,
                    is_playing: true,
                    is_paused: false,
                    is_ended: false,
                    position_ms: start_ms,
                    duration_ms,
                    sample_rate,
                    bit_depth,
                    subslot_size,
                    has_hardware_volume: has_hw_vol,
                    volume: vol,
                    error: None,
                }
            };
            Ok(status)
        }

        fn play_file_stopped_with_reader(
            &self,
            reader: SymphoniaPcmReader,
            clean_path: &str,
            start_ms: u64,
            volume: f32,
        ) -> Result<UsbUac2Status, String> {

            let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            let vol = volume.clamp(0.0, 1.0);
            guard.volume = vol;
            let dev = guard
                .device
                .as_mut()
                .ok_or_else(|| "USB-ЦАП не открыт".to_string())?;

            let alt = pick_alt_setting(&dev.topology.alt_settings, reader.bits_per_sample)
                .ok_or_else(|| "Нет подходящего UAC2 alt-setting".to_string())?
                .clone();
            let active_rate = pick_sample_rate(&dev.supported_rates, reader.sample_rate);
            if active_rate != reader.sample_rate {
                return Err(format!(
                    "ЦАП не поддерживает частоту трека {} Гц (поддерживаются: {:?})",
                    reader.sample_rate, dev.supported_rates
                ));
            }

            let fd = dev.fd;
            let control_iface = dev.topology.control_iface;
            let streaming_iface = dev.topology.streaming_iface;
            let clock_id = dev.topology.clock_id;
            let is_high_speed = dev.is_high_speed;
            let hw_vol_cfg = dev
                .topology
                .feature_unit
                .clone()
                .zip(dev.volume_range);
            let has_hw_vol = hw_vol_cfg.is_some();
            let rate_changed = dev.active_rate != Some(active_rate);
            let alt_changed = dev.active_alt != Some(alt.alt_setting);

            // Keep DAC muted during interface/clock reconfiguration and silence pre-roll.
            if let Some((ref fu, range)) = hw_vol_cfg {
                set_hardware_mute(fd, control_iface, fu, range, true, vol);
            }

            // Reset USB ISO FIFO cleanly while muted.
            let _ = usb_set_interface(fd, streaming_iface, 0);
            usb_set_interface(fd, streaming_iface, alt.alt_setting)
                .map_err(|e| format!("USB SET_INTERFACE alt={} failed (errno={e})", alt.alt_setting))?;
            if rate_changed || alt_changed {
                set_sample_rate(fd, control_iface, clock_id, active_rate)?;
            }
            dev.active_alt = Some(alt.alt_setting);
            dev.active_rate = Some(active_rate);

            let preroll_ms: u64 = if rate_changed || alt_changed { 110 } else { 55 };
            let unmute_at_ms: u64 = if rate_changed || alt_changed { 75 } else { 30 };
            let preroll_frames = (active_rate as u64) * preroll_ms / 1000;
            let unmute_at_frames = (active_rate as u64) * unmute_at_ms / 1000;
            let hw_unmute_info = hw_vol_cfg.map(|(fu, range)| (control_iface, fu, range));

            let sw_gain = if has_hw_vol { 1.0 } else { vol };
            let control = Arc::new(StreamControl::new(start_ms, sw_gain, vol, hw_unmute_info.is_some()));
            let err_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
            let thread_ctrl = Arc::clone(&control);
            let thread_err = Arc::clone(&err_slot);
            let duration_ms = reader.duration_ms;
            let bit_depth = reader.bits_per_sample;
            let subslot_size = alt.subslot_size;
            let alt_setting = alt.alt_setting;
            let tap = match guard.capture_wav_path.clone() {
                Some(tap_path) => {
                    match WavTapHandle::start(
                        tap_path,
                        WavTapMeta {
                            sample_rate: active_rate,
                            source_bit_depth: bit_depth,
                            usb_subslot_size: subslot_size,
                            alt_setting: alt.alt_setting,
                            has_hardware_volume: has_hw_vol,
                            sw_gain,
                            source_path: clean_path.to_string(),
                        },
                    ) {
                        Ok(handle) => Some(handle),
                        Err(e) => {
                            logger::log("uac2", format!("WAV tap init failed: {e}"));
                            None
                        }
                    }
                }
                None => None,
            };

            logger::log(
                "uac2",
                format!(
                    "Start UAC2 stream: {active_rate}Hz / {bit_depth}bit (subslot={subslot_size}, alt={}, ep=0x{:02x}, fb={:?}, hwVol={has_hw_vol}, rateChanged={rate_changed}, altChanged={alt_changed}, preroll={preroll_ms}ms, tap={})",
                    alt.alt_setting, alt.out_ep, alt.feedback_ep, tap.is_some()
                ),
            );

            let join = std::thread::Builder::new()
                .name("vasyan-uac2".to_string())
                .spawn(move || {
                    run_isochronous_loop(
                        fd,
                        alt,
                        active_rate,
                        is_high_speed,
                        reader,
                        thread_ctrl,
                        thread_err,
                        tap,
                        preroll_frames,
                        unmute_at_frames,
                        hw_unmute_info,
                    );
                })
                .map_err(|e| format!("Не удалось запустить поток UAC2: {e}"))?;

            guard.session = Some(ActiveSession {
                control,
                join: Some(join),
                duration_ms,
                sample_rate: active_rate,
                bit_depth,
                subslot_size,
                alt_setting,
                error: err_slot,
            });

            Ok(UsbUac2Status {
                is_open: true,
                is_playing: true,
                is_paused: false,
                is_ended: false,
                position_ms: start_ms,
                duration_ms,
                sample_rate: active_rate,
                bit_depth,
                subslot_size,
                has_hardware_volume: has_hw_vol,
                volume: vol,
                error: None,
            })
        }

        pub fn play_url(
            &self,
            client: &reqwest::Client,
            url: &str,
            is_hls: bool,
            cache_dir: &Path,
            start_ms: u64,
            volume: f32,
        ) -> Result<UsbUac2Status, String> {
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return self.play_file(url, start_ms, volume);
            }
            let _ = std::fs::create_dir_all(cache_dir);
            let seq = DOWNLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
            let staging_path = cache_dir.join(format!("uac2_staging_{seq}.audio"));
            let active_path = cache_dir.join("uac2_active.audio");
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("Ошибка runtime UAC2: {e}"))?;
            if let Err(err) = rt.block_on(crate::download::download_url_to_file(
                client,
                url,
                is_hls,
                &staging_path,
            )) {
                let _ = std::fs::remove_file(&staging_path);
                return Err(err);
            }

            // POSIX rename atomically swaps the directory entry while any open File inode stays valid.
            let play_path = match std::fs::rename(&staging_path, &active_path) {
                Ok(()) => active_path,
                Err(_) => staging_path,
            };
            if let Ok(entries) = std::fs::read_dir(cache_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p == play_path {
                        continue;
                    }
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.starts_with("uac2_staging_") && name.ends_with(".audio") {
                            let _ = std::fs::remove_file(&p);
                        }
                    }
                }
            }

            let reader = SymphoniaPcmReader::open(&play_path, start_ms)?;
            match self.try_hot_swap_reader(reader, start_ms, volume) {
                Ok(status) => Ok(status),
                Err(reader) => {
                    self.stop_internal(false);
                    self.play_file_stopped_with_reader(
                        reader,
                        &play_path.to_string_lossy(),
                        start_ms,
                        volume,
                    )
                }
            }
        }

        pub fn set_capture_wav_path(&self, path: Option<PathBuf>) {
            if let Ok(mut guard) = self.inner.lock() {
                guard.capture_wav_path = path;
            }
        }

        pub fn pause(&self) {
            if let Ok(guard) = self.inner.lock() {
                if let (Some(ref d), Some(ref s)) = (&guard.device, &guard.session) {
                    if let (Some(ref fu), Some(range)) = (&d.topology.feature_unit, d.volume_range) {
                        set_hardware_mute(d.fd, d.topology.control_iface, fu, range, true, guard.volume);
                    }
                    s.control.paused.store(true, Ordering::Release);
                } else if let Some(ref s) = guard.session {
                    s.control.paused.store(true, Ordering::Release);
                }
            }
        }

        pub fn resume(&self) -> Result<(), String> {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            let Some(ref s) = guard.session else {
                return Err("Нет активной сессии UAC2".to_string());
            };
            s.control.paused.store(false, Ordering::Release);
            if !s.control.in_preroll.load(Ordering::Acquire) {
                if let Some(ref d) = guard.device {
                    if let (Some(ref fu), Some(range)) = (&d.topology.feature_unit, d.volume_range) {
                        let vol = f32::from_bits(s.control.hw_vol_bits.load(Ordering::Acquire));
                        set_hardware_mute(d.fd, d.topology.control_iface, fu, range, false, vol);
                    }
                }
            }
            Ok(())
        }

        pub fn seek_ms(&self, ms: u64) -> Result<(), String> {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            let Some(ref s) = guard.session else {
                return Err("Нет активной сессии UAC2".to_string());
            };
            s.control.seek_request_ms.store(ms, Ordering::Release);
            s.control.position_ms.store(ms, Ordering::Release);
            Ok(())
        }

        pub fn set_volume(&self, volume: f32) {
            let vol = volume.clamp(0.0, 1.0);
            if let Ok(mut guard) = self.inner.lock() {
                guard.volume = vol;
                let has_hw = guard.device.as_ref().is_some_and(|d| d.volume_range.is_some());
                let defer_hw = guard.session.as_ref().is_some_and(|s| {
                    s.control.in_preroll.load(Ordering::Acquire)
                        || s.control.paused.load(Ordering::Acquire)
                });
                if let Some(ref s) = guard.session {
                    s.control.hw_vol_bits.store(vol.to_bits(), Ordering::Release);
                    let sw_gain = if has_hw { 1.0 } else { vol };
                    s.control.sw_gain_bits.store(sw_gain.to_bits(), Ordering::Release);
                }
                if !defer_hw {
                    if let Some(ref d) = guard.device {
                        if let (Some(ref fu), Some(range)) = (&d.topology.feature_unit, d.volume_range) {
                            apply_hardware_volume(d.fd, d.topology.control_iface, fu, range, vol);
                        }
                    }
                }
            }
        }

        fn stop_internal(&self, release_interface: bool) {
            let muted_active = {
                let Ok(guard) = self.inner.lock() else {
                    return;
                };
                if guard.session.is_some() {
                    if let Some(ref d) = guard.device {
                        if let (Some(ref fu), Some(range)) = (&d.topology.feature_unit, d.volume_range) {
                            set_hardware_mute(
                                d.fd,
                                d.topology.control_iface,
                                fu,
                                range,
                                true,
                                guard.volume,
                            );
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            if muted_active {
                std::thread::sleep(Duration::from_millis(15));
            }

            let mut join = {
                let Ok(mut guard) = self.inner.lock() else {
                    return;
                };
                guard.session.take().and_then(|mut s| {
                    s.control.stop.store(true, Ordering::Release);
                    s.join.take()
                })
            };
            if let Some(handle) = join.take() {
                let _ = handle.join();
            }
            if release_interface {
                if let Ok(mut guard) = self.inner.lock() {
                    if let Some(ref mut d) = guard.device {
                        let _ = usb_set_interface(d.fd, d.topology.streaming_iface, 0);
                        d.active_alt = None;
                        d.active_rate = None;
                    }
                }
            }
        }

        pub fn stop(&self) {
            self.stop_internal(true);
        }

        pub fn close(&self) {
            self.stop();
            // Do NOT close(fd): Android UsbDeviceConnection owns the file descriptor.
            if let Ok(mut guard) = self.inner.lock() {
                guard.device = None;
            }
        }

        pub fn status(&self) -> UsbUac2Status {
            let Ok(guard) = self.inner.lock() else {
                return UsbUac2Status::default();
            };
            let is_open = guard.device.is_some();
            let has_hardware_volume = guard
                .device
                .as_ref()
                .is_some_and(|d| d.volume_range.is_some());
            let volume = guard.volume;
            let Some(ref s) = guard.session else {
                return UsbUac2Status {
                    is_open,
                    has_hardware_volume,
                    volume,
                    ..UsbUac2Status::default()
                };
            };
            let paused = s.control.paused.load(Ordering::Acquire);
            let ended = s.control.ended.load(Ordering::Acquire);
            let stopped = s.control.stop.load(Ordering::Acquire);
            let error = s.error.lock().ok().and_then(|g| g.clone());
            UsbUac2Status {
                is_open,
                is_playing: !paused && !ended && !stopped && error.is_none(),
                is_paused: paused,
                is_ended: ended,
                position_ms: s.control.position_ms.load(Ordering::Acquire),
                duration_ms: s.duration_ms,
                sample_rate: s.sample_rate,
                bit_depth: s.bit_depth,
                subslot_size: s.subslot_size,
                has_hardware_volume,
                volume,
                error,
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_isochronous_loop(
        fd: c_int,
        alt: Uac2AltSetting,
        sample_rate: u32,
        is_high_speed: bool,
        mut reader: SymphoniaPcmReader,
        ctrl: Arc<StreamControl>,
        err_slot: Arc<Mutex<Option<String>>>,
        tap: Option<WavTapHandle>,
        preroll_frames: u64,
        unmute_at_frames: u64,
        hw_unmute_info: Option<(u8, Uac2FeatureUnit, (i16, i16, i16))>,
    ) {
        unsafe {
            setpriority(PRIO_PROCESS, 0, -16);
        }

        let pkts_per_sec = if is_high_speed {
            let mult = 1u32 << (alt.interval.saturating_sub(1).min(4));
            8_000 / mult.max(1)
        } else {
            let mult = 1u32 << (alt.interval.saturating_sub(1).min(4));
            1_000 / mult.max(1)
        };
        let packets_per_urb: usize = if is_high_speed { 16 } else { 8 };
        let frame_bytes = (alt.subslot_size as usize) * 2;
        let max_pkt_bytes = (alt.max_packet_size as usize).max(frame_bytes * 64);
        let nominal_fp16 = ((sample_rate as u64) << 16) / (pkts_per_sec.max(1) as u64);
        let min_fp16 = nominal_fp16 * 99 / 100;
        let max_fp16 = nominal_fp16 * 101 / 100;
        let mut frames_per_pkt_fp16 = nominal_fp16;
        let mut frac_acc: u64 = 0;

        const NUM_OUT_URBS: usize = 8;
        let mut out_urbs: Vec<IsoUrb> = (0..NUM_OUT_URBS)
            .map(|_| IsoUrb::new(packets_per_urb, max_pkt_bytes * packets_per_urb))
            .collect();

        let mut fb_urbs: Vec<IsoUrb> = if alt.feedback_ep.is_some() {
            let fb_len = (alt.feedback_max_packet as usize).clamp(3, 4);
            (0..2).map(|_| IsoUrb::new(1, fb_len)).collect()
        } else {
            Vec::new()
        };

        let mut pcm_i32 = Vec::with_capacity(4096);
        let mut packed_bytes = Vec::with_capacity(max_pkt_bytes * packets_per_urb);
        let mut total_frames_played: u64 = ctrl.position_ms.load(Ordering::Acquire) * (sample_rate as u64) / 1000;
        let mut last_pos_update = Instant::now();
        let mut preroll_sent_frames: u64 = 0;
        let mut preroll_reaped_frames: u64 = 0;
        let mut urb_preroll_frames: [u64; NUM_OUT_URBS] = [0; NUM_OUT_URBS];
        let mut unmuted: bool = hw_unmute_info.is_none();
        let mut last_out_l: i32 = 0;
        let mut last_out_r: i32 = 0;

        let fill_and_submit_out = |urb: &mut IsoUrb,
                                   idx: usize,
                                   reader: &mut SymphoniaPcmReader,
                                   frac_acc: &mut u64,
                                   frames_per_pkt_fp16: u64,
                                   pcm_i32: &mut Vec<i32>,
                                   packed_bytes: &mut Vec<u8>,
                                   total_frames: &mut u64,
                                   preroll_sent: &mut u64,
                                   urb_preroll: &mut [u64; NUM_OUT_URBS],
                                   last_l: &mut i32,
                                   last_r: &mut i32|
         -> Result<(bool, bool), c_int> {
            let paused = ctrl.paused.load(Ordering::Acquire);
            let sw_gain = f32::from_bits(ctrl.sw_gain_bits.load(Ordering::Acquire));
            packed_bytes.clear();
            let mut offset = 0usize;
            let mut saw_eof = false;
            let mut did_swap = false;
            let mut total_urb_frames = 0usize;
            let mut pkt_lengths = [0u32; 16];

            for p in 0..packets_per_urb {
                let acc = *frac_acc + frames_per_pkt_fp16;
                let pkt_frames = (acc >> 16) as usize;
                *frac_acc = acc & 0xFFFF;
                let max_frames_in_pkt = max_pkt_bytes / frame_bytes;
                let clamped_frames = pkt_frames.min(max_frames_in_pkt).max(1);
                let byte_len = clamped_frames * frame_bytes;
                pkt_lengths[p] = byte_len as u32;
                total_urb_frames += clamped_frames;
            }

            let pending_track = ctrl.pending_swap.try_lock().ok().and_then(|mut s| s.take());
            let valid_audio_bytes = if let Some(swap) = pending_track {
                // Swap reader inside the live isochronous loop; ramp outgoing tail to 0 over ~1ms.
                *reader = swap.reader;
                *total_frames = swap.start_ms.saturating_mul(sample_rate as u64) / 1000;
                ctrl.ended.store(false, Ordering::Release);
                did_swap = true;
                urb_preroll[idx] = 0;

                pcm_i32.clear();
                pcm_i32.reserve(total_urb_frames * 2);
                let ramp_frames = (total_urb_frames / 2).max(1);
                let start_l = *last_l as f64;
                let start_r = *last_r as f64;
                for f in 0..total_urb_frames {
                    if f < ramp_frames {
                        let k = 1.0 - ((f + 1) as f64 / ramp_frames as f64);
                        pcm_i32.push((start_l * k).round() as i32);
                        pcm_i32.push((start_r * k).round() as i32);
                    } else {
                        pcm_i32.push(0);
                        pcm_i32.push(0);
                    }
                }
                *last_l = 0;
                *last_r = 0;
                pack_pcm_i32_to_usb(pcm_i32, alt.subslot_size, sw_gain, packed_bytes);
                0usize
            } else if *preroll_sent < preroll_frames {
                packed_bytes.resize(total_urb_frames * frame_bytes, 0);
                urb_preroll[idx] = total_urb_frames as u64;
                *preroll_sent = preroll_sent.saturating_add(total_urb_frames as u64);
                *last_l = 0;
                *last_r = 0;
                0usize
            } else if paused || reader.eof {
                urb_preroll[idx] = 0;
                packed_bytes.resize(total_urb_frames * frame_bytes, 0);
                *last_l = 0;
                *last_r = 0;
                if reader.eof && !paused {
                    saw_eof = true;
                }
                0usize
            } else {
                urb_preroll[idx] = 0;
                let got = reader.read_stereo_i32(total_urb_frames, pcm_i32);
                if pcm_i32.len() >= 2 {
                    *last_l = pcm_i32[pcm_i32.len() - 2];
                    *last_r = pcm_i32[pcm_i32.len() - 1];
                }
                pack_pcm_i32_to_usb(pcm_i32, alt.subslot_size, sw_gain, packed_bytes);
                *total_frames += got as u64;
                if reader.eof && reader.pending.is_empty() {
                    saw_eof = true;
                }
                got * frame_bytes
            };

            let copy_len = packed_bytes.len().min(urb.buf.len());
            urb.buf[..copy_len].copy_from_slice(&packed_bytes[..copy_len]);
            let tap_len = valid_audio_bytes.min(copy_len);
            let buf_ptr = urb.buf.as_mut_ptr();
            let buf_len = urb.buf.len();
            {
                let pkts = urb.packets_mut();
                for p in 0..packets_per_urb {
                    pkts[p].length = pkt_lengths[p];
                    pkts[p].actual_length = 0;
                    pkts[p].status = 0;
                    offset += pkt_lengths[p] as usize;
                }
            }
            {
                let hdr = urb.header_mut();
                hdr.urb_type = USBDEVFS_URB_TYPE_ISO;
                hdr.endpoint = alt.out_ep;
                hdr.status = 0;
                hdr.flags = USBDEVFS_URB_ISO_ASAP;
                hdr.buffer = buf_ptr;
                hdr.buffer_length = offset.min(buf_len) as c_int;
                hdr.actual_length = 0;
                hdr.start_frame = 0;
                hdr.number_of_packets = packets_per_urb as c_int;
                hdr.error_count = 0;
                hdr.signr = 0;
                hdr.usercontext = idx as *mut c_void;
            }

            let rc = unsafe { ioctl(fd, USBDEVFS_SUBMITURB, urb.as_ptr()) };
            if rc < 0 {
                Err(last_errno())
            } else {
                urb.submitted = true;
                if tap_len > 0 {
                    if let Some(ref t) = tap {
                        t.try_push(&urb.buf[..tap_len]);
                    }
                }
                Ok((saw_eof, did_swap))
            }
        };

        let submit_fb = |urb: &mut IsoUrb, idx: usize, fb_ep: u8| -> Result<(), c_int> {
            let len = urb.buf.len();
            let buf_ptr = urb.buf.as_mut_ptr();
            {
                let pkts = urb.packets_mut();
                pkts[0].length = len as u32;
                pkts[0].actual_length = 0;
                pkts[0].status = 0;
            }
            {
                let hdr = urb.header_mut();
                hdr.urb_type = USBDEVFS_URB_TYPE_ISO;
                hdr.endpoint = fb_ep;
                hdr.status = 0;
                hdr.flags = USBDEVFS_URB_ISO_ASAP;
                hdr.buffer = buf_ptr;
                hdr.buffer_length = len as c_int;
                hdr.actual_length = 0;
                hdr.start_frame = 0;
                hdr.number_of_packets = 1;
                hdr.error_count = 0;
                hdr.signr = 0;
                hdr.usercontext = (1000 + idx) as *mut c_void;
            }
            let rc = unsafe { ioctl(fd, USBDEVFS_SUBMITURB, urb.as_ptr()) };
            if rc < 0 {
                Err(last_errno())
            } else {
                urb.submitted = true;
                Ok(())
            }
        };

        let mut loop_error: Option<String> = None;

        // Prime OUT URBs.
        for idx in 0..out_urbs.len() {
            if let Err(errno) = fill_and_submit_out(
                &mut out_urbs[idx],
                idx,
                &mut reader,
                &mut frac_acc,
                frames_per_pkt_fp16,
                &mut pcm_i32,
                &mut packed_bytes,
                &mut total_frames_played,
                &mut preroll_sent_frames,
                &mut urb_preroll_frames,
                &mut last_out_l,
                &mut last_out_r,
            ) {
                loop_error = Some(format!("USB SUBMITURB OUT failed (errno={errno})"));
                break;
            }
        }
        // Prime feedback IN URBs.
        if loop_error.is_none() {
            if let Some(fb_ep) = alt.feedback_ep {
                for idx in 0..fb_urbs.len() {
                    let _ = submit_fb(&mut fb_urbs[idx], idx, fb_ep);
                }
            }
        }

        let mut drain_urfs_remaining: Option<usize> = None;

        while loop_error.is_none() && !ctrl.stop.load(Ordering::Acquire) {
            let seek_req = ctrl.seek_request_ms.swap(u64::MAX, Ordering::AcqRel);
            if seek_req != u64::MAX {
                if reader.seek_ms(seek_req).is_ok() {
                    total_frames_played = seek_req * (sample_rate as u64) / 1000;
                    drain_urfs_remaining = None;
                    ctrl.ended.store(false, Ordering::Release);
                }
            }

            let mut pfd = PollFd {
                fd,
                events: POLLOUT,
                revents: 0,
            };
            let prc = unsafe { poll(&mut pfd, 1, 20) };
            if prc < 0 {
                let err = last_errno();
                if err == EINTR {
                    continue;
                }
                loop_error = Some(format!("USB poll failed (errno={err})"));
                break;
            }
            if (pfd.revents & (POLLERR | POLLHUP)) != 0 {
                loop_error = Some("USB-ЦАП отключён".to_string());
                break;
            }

            loop {
                let mut completed: *mut UsbdevfsUrbHeader = ptr::null_mut();
                let rc = unsafe { ioctl(fd, USBDEVFS_REAPURBNDELAY, &mut completed) };
                if rc < 0 {
                    let err = last_errno();
                    if err == EAGAIN || err == EINTR {
                        break;
                    }
                    if err == ENODEV {
                        loop_error = Some("USB-ЦАП отключён".to_string());
                    } else {
                        loop_error = Some(format!("USB REAPURB failed (errno={err})"));
                    }
                    break;
                }
                if completed.is_null() {
                    break;
                }
                let tag = unsafe { (*completed).usercontext as usize };
                if tag >= 1000 {
                    let fb_idx = tag - 1000;
                    if fb_idx < fb_urbs.len() {
                        fb_urbs[fb_idx].submitted = false;
                        if let Some(fb_ep) = alt.feedback_ep {
                            let actual = fb_urbs[fb_idx].packets_mut()[0].actual_length as usize;
                            let fb_fp16 = if is_high_speed && actual >= 4 {
                                let raw = u32::from_le_bytes([
                                    fb_urbs[fb_idx].buf[0],
                                    fb_urbs[fb_idx].buf[1],
                                    fb_urbs[fb_idx].buf[2],
                                    fb_urbs[fb_idx].buf[3],
                                ]) as u64;
                                // High-speed feedback is 16.16 samples per microframe (or 12.13 in older UAC2).
                                if raw >= min_fp16 && raw <= max_fp16 {
                                    Some(raw)
                                } else {
                                    let shifted = raw << 3;
                                    (shifted >= min_fp16 && shifted <= max_fp16).then_some(shifted)
                                }
                            } else if !is_high_speed && actual >= 3 {
                                let raw = u32::from_le_bytes([
                                    fb_urbs[fb_idx].buf[0],
                                    fb_urbs[fb_idx].buf[1],
                                    fb_urbs[fb_idx].buf[2],
                                    0,
                                ]) as u64;
                                let shifted = raw << 2;
                                (shifted >= min_fp16 && shifted <= max_fp16).then_some(shifted)
                            } else {
                                None
                            };
                            if let Some(v) = fb_fp16 {
                                frames_per_pkt_fp16 = v;
                            }
                            if !ctrl.stop.load(Ordering::Acquire) {
                                let _ = submit_fb(&mut fb_urbs[fb_idx], fb_idx, fb_ep);
                            }
                        }
                    }
                } else if tag < out_urbs.len() {
                    out_urbs[tag].submitted = false;
                    if urb_preroll_frames[tag] > 0 {
                        preroll_reaped_frames = preroll_reaped_frames.saturating_add(urb_preroll_frames[tag]);
                        urb_preroll_frames[tag] = 0;
                        if !unmuted && preroll_reaped_frames >= unmute_at_frames && !ctrl.stop.load(Ordering::Acquire) {
                            if !ctrl.paused.load(Ordering::Acquire) {
                                if let Some((ctrl_iface, ref fu, range)) = hw_unmute_info {
                                    let vol = f32::from_bits(ctrl.hw_vol_bits.load(Ordering::Acquire));
                                    apply_hardware_volume(fd, ctrl_iface, fu, range, vol);
                                }
                            }
                            ctrl.in_preroll.store(false, Ordering::Release);
                            unmuted = true;
                        }
                    }
                    if let Some(left) = drain_urfs_remaining.as_mut() {
                        if *left <= 1 {
                            ctrl.ended.store(true, Ordering::Release);
                            break;
                        }
                        *left -= 1;
                    }
                    match fill_and_submit_out(
                        &mut out_urbs[tag],
                        tag,
                        &mut reader,
                        &mut frac_acc,
                        frames_per_pkt_fp16,
                        &mut pcm_i32,
                        &mut packed_bytes,
                        &mut total_frames_played,
                        &mut preroll_sent_frames,
                        &mut urb_preroll_frames,
                        &mut last_out_l,
                        &mut last_out_r,
                    ) {
                        Ok((saw_eof, did_swap)) => {
                            if did_swap {
                                drain_urfs_remaining = None;
                                ctrl.ended.store(false, Ordering::Release);
                                let pos_ms = total_frames_played.saturating_mul(1000) / (sample_rate.max(1) as u64);
                                ctrl.position_ms.store(pos_ms, Ordering::Release);
                            } else if saw_eof && drain_urfs_remaining.is_none() {
                                drain_urfs_remaining = Some(out_urbs.len());
                            }
                        }
                        Err(errno) => {
                            loop_error = Some(if errno == ENODEV {
                                "USB-ЦАП отключён".to_string()
                            } else {
                                format!("USB SUBMITURB failed (errno={errno})")
                            });
                            break;
                        }
                    }
                }
            }

            if last_pos_update.elapsed() >= Duration::from_millis(100) {
                let pos_ms = total_frames_played.saturating_mul(1000) / (sample_rate.max(1) as u64);
                ctrl.position_ms.store(pos_ms, Ordering::Release);
                last_pos_update = Instant::now();
            }

            if ctrl.ended.load(Ordering::Acquire) {
                break;
            }
        }

        ctrl.alive.store(false, Ordering::Release);

        // Discard and reap any remaining in-flight URBs before exiting.
        for urb in out_urbs.iter_mut().chain(fb_urbs.iter_mut()) {
            if urb.submitted {
                unsafe {
                    let _ = ioctl(fd, USBDEVFS_DISCARDURB, urb.as_ptr());
                }
            }
        }
        let deadline = Instant::now() + Duration::from_millis(200);
        while Instant::now() < deadline
            && out_urbs.iter().chain(fb_urbs.iter()).any(|u| u.submitted)
        {
            let mut completed: *mut UsbdevfsUrbHeader = ptr::null_mut();
            let rc = unsafe { ioctl(fd, USBDEVFS_REAPURB, &mut completed) };
            if rc < 0 || completed.is_null() {
                break;
            }
            let tag = unsafe { (*completed).usercontext as usize };
            if tag >= 1000 {
                let fb_idx = tag - 1000;
                if fb_idx < fb_urbs.len() {
                    fb_urbs[fb_idx].submitted = false;
                }
            } else if tag < out_urbs.len() {
                out_urbs[tag].submitted = false;
            }
        }

        if let Some(t) = tap {
            t.finish();
        }

        if let Some(err) = loop_error {
            logger::log("uac2", format!("Stream loop ended with error: {err}"));
            if let Ok(mut g) = err_slot.lock() {
                *g = Some(err);
            }
        } else {
            logger::log("uac2", "Stream loop stopped cleanly");
        }
    }
}

#[cfg(not(target_os = "android"))]
mod stub_driver {
    use super::*;

    pub struct UsbUac2Engine;

    impl Default for UsbUac2Engine {
        fn default() -> Self {
            Self
        }
    }

    impl UsbUac2Engine {
        pub fn new() -> Self {
            Self
        }

        pub fn open(&self, _fd: i32, _raw_descriptors: &[u8]) -> Result<UsbUac2DeviceInfo, String> {
            Err("Прямой UAC2 USB-вывод доступен только на Android".to_string())
        }

        pub fn play_file(
            &self,
            _file_path: &str,
            _start_ms: u64,
            _volume: f32,
        ) -> Result<UsbUac2Status, String> {
            Err("Прямой UAC2 USB-вывод доступен только на Android".to_string())
        }

        pub fn play_url(
            &self,
            _client: &reqwest::Client,
            _url: &str,
            _is_hls: bool,
            _cache_dir: &Path,
            _start_ms: u64,
            _volume: f32,
        ) -> Result<UsbUac2Status, String> {
            Err("Прямой UAC2 USB-вывод доступен только на Android".to_string())
        }

        pub fn set_capture_wav_path(&self, _path: Option<PathBuf>) {}

        pub fn pause(&self) {}

        pub fn resume(&self) -> Result<(), String> {
            Err("Прямой UAC2 USB-вывод доступен только на Android".to_string())
        }

        pub fn seek_ms(&self, _ms: u64) -> Result<(), String> {
            Err("Прямой UAC2 USB-вывод доступен только на Android".to_string())
        }

        pub fn set_volume(&self, _volume: f32) {}

        pub fn stop(&self) {}

        pub fn close(&self) {}

        pub fn status(&self) -> UsbUac2Status {
            UsbUac2Status::default()
        }
    }
}

#[cfg(target_os = "android")]
pub use android_driver::UsbUac2Engine;
#[cfg(not(target_os = "android"))]
pub use stub_driver::UsbUac2Engine;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fiio_ka3_style_uac2_descriptors() {
        let mut raw = Vec::new();
        // Interface 0: Audio Control UAC2 (class=1, subclass=1, protocol=0x20)
        raw.extend_from_slice(&[9, 0x04, 0, 0, 0, 1, 1, 0x20, 0]);
        // Clock Source ID 41
        raw.extend_from_slice(&[8, 0x24, 0x0A, 41, 0x03, 0x07, 0, 0]);
        // Input Terminal (USB Streaming 0x0101) linked to clock 41
        raw.extend_from_slice(&[17, 0x24, 0x02, 1, 0x01, 0x01, 0, 41, 2, 3, 0, 0, 0, 0, 0, 0, 0]);
        // Feature Unit ID 9 with master mute + volume (0x0F)
        raw.extend_from_slice(&[
            18, 0x24, 0x06, 9, 1, 0x0F, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]);
        // Interface 1, alt 0 (idle)
        raw.extend_from_slice(&[9, 0x04, 1, 0, 0, 1, 2, 0x20, 0]);
        // Interface 1, alt 1 (16-bit PCM, Async ISO OUT 0x01 + Feedback IN 0x81)
        raw.extend_from_slice(&[9, 0x04, 1, 1, 2, 1, 2, 0x20, 0]);
        raw.extend_from_slice(&[16, 0x24, 0x01, 1, 0, 1, 1, 0, 0, 0, 2, 3, 0, 0, 0, 0]);
        raw.extend_from_slice(&[6, 0x24, 0x02, 1, 2, 16]);
        raw.extend_from_slice(&[7, 0x05, 0x01, 0x05, 0x08, 0x03, 1]);
        raw.extend_from_slice(&[7, 0x05, 0x81, 0x11, 0x04, 0x00, 4]);
        // Interface 1, alt 2 (24-bit in 3-byte subslot)
        raw.extend_from_slice(&[9, 0x04, 1, 2, 2, 1, 2, 0x20, 0]);
        raw.extend_from_slice(&[16, 0x24, 0x01, 1, 0, 1, 1, 0, 0, 0, 2, 3, 0, 0, 0, 0]);
        raw.extend_from_slice(&[6, 0x24, 0x02, 1, 3, 24]);
        raw.extend_from_slice(&[7, 0x05, 0x01, 0x05, 0x08, 0x03, 1]);
        raw.extend_from_slice(&[7, 0x05, 0x81, 0x11, 0x04, 0x00, 4]);
        // Interface 1, alt 3 (32-bit in 4-byte subslot)
        raw.extend_from_slice(&[9, 0x04, 1, 3, 2, 1, 2, 0x20, 0]);
        raw.extend_from_slice(&[16, 0x24, 0x01, 1, 0, 1, 1, 0, 0, 0, 2, 3, 0, 0, 0, 0]);
        raw.extend_from_slice(&[6, 0x24, 0x02, 1, 4, 32]);
        raw.extend_from_slice(&[7, 0x05, 0x01, 0x05, 0x08, 0x03, 1]);
        raw.extend_from_slice(&[7, 0x05, 0x81, 0x11, 0x04, 0x00, 4]);

        let topo = parse_uac2_descriptors(&raw).unwrap();
        assert_eq!(topo.control_iface, 0);
        assert_eq!(topo.streaming_iface, 1);
        assert_eq!(topo.clock_id, 41);
        let fu = topo.feature_unit.unwrap();
        assert_eq!(fu.unit_id, 9);
        assert!(fu.has_master_volume);
        assert!(fu.has_mute);
        assert_eq!(topo.alt_settings.len(), 3);
        assert_eq!(topo.alt_settings[0].out_ep, 0x01);
        assert!(topo.alt_settings[0].is_async);
        assert_eq!(topo.alt_settings[0].feedback_ep, Some(0x81));
        assert_eq!(pick_alt_setting(&topo.alt_settings, 16).unwrap().alt_setting, 1);
        assert_eq!(pick_alt_setting(&topo.alt_settings, 24).unwrap().alt_setting, 2);
        assert_eq!(pick_alt_setting(&topo.alt_settings, 32).unwrap().alt_setting, 3);
    }

    #[test]
    fn parses_uac2_sample_rate_and_volume_ranges() {
        let mut rates_buf = Vec::new();
        rates_buf.extend_from_slice(&2u16.to_le_bytes());
        rates_buf.extend_from_slice(&44_100u32.to_le_bytes());
        rates_buf.extend_from_slice(&44_100u32.to_le_bytes());
        rates_buf.extend_from_slice(&0u32.to_le_bytes());
        rates_buf.extend_from_slice(&48_000u32.to_le_bytes());
        rates_buf.extend_from_slice(&192_000u32.to_le_bytes());
        rates_buf.extend_from_slice(&0u32.to_le_bytes());
        let rates = parse_uac2_sample_rate_ranges(&rates_buf);
        assert_eq!(rates, vec![44_100, 48_000, 88_200, 96_000, 176_400, 192_000]);

        let mut vol_buf = Vec::new();
        vol_buf.extend_from_slice(&1u16.to_le_bytes());
        vol_buf.extend_from_slice(&(-15360i16).to_le_bytes()); // -60 dB
        vol_buf.extend_from_slice(&0i16.to_le_bytes()); // 0 dB
        vol_buf.extend_from_slice(&256i16.to_le_bytes()); // 1 dB step
        assert_eq!(parse_uac2_volume_range(&vol_buf), Some((-15360, 0, 256)));
    }

    #[test]
    fn packs_16_24_32_bit_pcm_bit_perfect_at_unity_gain() {
        let s: i32 = 0x1234_5678;
        let mut out = Vec::new();
        pack_pcm_i32_to_usb(&[s], 4, 1.0, &mut out);
        assert_eq!(out, vec![0x78, 0x56, 0x34, 0x12]);

        out.clear();
        pack_pcm_i32_to_usb(&[s], 3, 1.0, &mut out);
        assert_eq!(out, vec![0x56, 0x34, 0x12]);

        out.clear();
        pack_pcm_i32_to_usb(&[s], 2, 1.0, &mut out);
        assert_eq!(out, vec![0x34, 0x12]);
    }

    #[test]
    fn maps_volume_linear_to_db256_clamped_and_snapped() {
        assert_eq!(volume_linear_to_uac2_db256(0.0, -15360, 0, 256), -15360);
        assert_eq!(volume_linear_to_uac2_db256(1.0, -15360, 0, 256), 0);
        let half = volume_linear_to_uac2_db256(0.5, -15360, 0, 256);
        assert!(half <= -1280 && half >= -1792, "half={half}");
        assert_eq!(half % 256, 0);
    }

    #[test]
    fn builds_valid_pcm_wav_header() {
        for bits in [16u16, 24u16, 32u16] {
            let sr = 44_100u32;
            let ch = 2u16;
            let bytes_per_sample = bits / 8;
            let block_align = ch * bytes_per_sample;
            let byte_rate = sr * (block_align as u32);
            let data_bytes = 44_100u32 * (block_align as u32);
            let hdr = build_pcm_wav_header(sr, ch, bits, data_bytes);
            assert_eq!(&hdr[0..4], b"RIFF");
            assert_eq!(u32::from_le_bytes(hdr[4..8].try_into().unwrap()), 36 + data_bytes);
            assert_eq!(&hdr[8..12], b"WAVE");
            assert_eq!(&hdr[12..16], b"fmt ");
            assert_eq!(u32::from_le_bytes(hdr[16..20].try_into().unwrap()), 16);
            assert_eq!(u16::from_le_bytes(hdr[20..22].try_into().unwrap()), 1);
            assert_eq!(u16::from_le_bytes(hdr[22..24].try_into().unwrap()), ch);
            assert_eq!(u32::from_le_bytes(hdr[24..28].try_into().unwrap()), sr);
            assert_eq!(u32::from_le_bytes(hdr[28..32].try_into().unwrap()), byte_rate);
            assert_eq!(u16::from_le_bytes(hdr[32..34].try_into().unwrap()), block_align);
            assert_eq!(u16::from_le_bytes(hdr[34..36].try_into().unwrap()), bits);
            assert_eq!(&hdr[36..40], b"data");
            assert_eq!(u32::from_le_bytes(hdr[40..44].try_into().unwrap()), data_bytes);
        }
    }
}
