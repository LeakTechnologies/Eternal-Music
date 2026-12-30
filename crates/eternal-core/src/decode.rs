//! Audio decoding, behind a backend trait.
//!
//! Mirrors [`crate::probe`]: the trait keeps `eternal-core` free of any hard
//! dependency on libAV so the Windows shell and a future Android build can supply
//! different implementations. The native libAV decoder is the default on Windows.

use std::path::Path;

use crate::probe::AudioFormat;
use anyhow::{anyhow, Result};

/// A block of decoded, interleaved 32-bit float samples.
///
/// f32 is the interchange format: the decoder converts once (via swresample) so the
/// output device and any resampler have one canonical representation. Bit-perfect
/// output will re-read the original format from [`Decoder::source_format`].
#[derive(Debug, Clone, Default)]
pub struct PcmBlock {
    pub samples: Vec<f32>,
    /// Frames delivered; `samples.len()` is always `frames * channels`.
    pub frames: usize,
    /// Presentation timestamp in seconds from the start of the stream.
    pub pts_seconds: f64,
}

/// Turns a media file into PCM.
pub trait Decoder: Send {
    /// Format of the PCM this decoder emits.
    fn output_format(&self) -> AudioFormat;

    /// Format of the source material, before conversion.
    fn source_format(&self) -> AudioFormat;

    /// Next block of audio, or `None` at end of stream.
    fn next_block(&mut self) -> Result<Option<PcmBlock>>;

    /// Total duration in seconds, if the container reports it.
    fn duration_seconds(&self) -> Option<f64> {
        None
    }

    /// Reposition to `seconds` from the start of the stream.
    ///
    /// Backends that cannot seek must return an error rather than silently
    /// continuing from the current position; the player treats that as a
    /// rejected seek instead of a successful one.
    fn seek(&mut self, seconds: f64) -> Result<()> {
        let _ = seconds;
        Err(anyhow!("seek not supported by this decoder"))
    }
}

/// Direct CD-DA playback. The decoder reads sectors from the drive on demand;
/// no WAV file or temporary copy is created.
pub struct CddaDecoder {
    reader: Box<dyn crate::cdda::CddaReader + Send>,
    track: crate::cdda::CdTrack,
    next_lba: u32,
    end_lba: u32,
    output_format: AudioFormat,
    source_format: AudioFormat,
}

impl CddaDecoder {
    pub fn new(
        reader: Box<dyn crate::cdda::CddaReader + Send>,
        track: crate::cdda::CdTrack,
    ) -> Result<Self> {
        if !track.audio {
            return Err(anyhow!("track {} is not an audio track", track.number));
        }
        if track.length_lba == 0 {
            return Err(anyhow!("track {} has no length", track.number));
        }
        Ok(Self {
            reader,
            end_lba: track.start_lba.saturating_add(track.length_lba),
            next_lba: track.start_lba,
            output_format: AudioFormat {
                sample_rate_hz: crate::cdda::SAMPLE_RATE,
                channels: crate::cdda::CHANNELS,
                bit_depth: Some(32),
            },
            source_format: AudioFormat {
                sample_rate_hz: crate::cdda::SAMPLE_RATE,
                channels: crate::cdda::CHANNELS,
                bit_depth: Some(crate::cdda::BITS_PER_SAMPLE),
            },
            track,
        })
    }
}

impl Decoder for CddaDecoder {
    fn output_format(&self) -> AudioFormat {
        self.output_format
    }

    fn source_format(&self) -> AudioFormat {
        self.source_format
    }

    fn next_block(&mut self) -> Result<Option<PcmBlock>> {
        if self.next_lba >= self.end_lba {
            return Ok(None);
        }
        // Keep each read small enough that seeking and track changes do not
        // wait for a large drive transfer, and below the output's buffer
        // capacity so a block can always be accepted.
        let wanted = (self.end_lba - self.next_lba).min(8);
        let mut bytes = vec![0u8; wanted as usize * crate::cdda::RAW_SECTOR_BYTES];
        let sectors = self
            .reader
            .read_sectors(self.next_lba, wanted, &mut bytes)?;
        if sectors == 0 {
            return Ok(None);
        }
        if sectors > wanted as usize {
            return Err(anyhow!(
                "CD track {} returned {sectors} of {wanted} sectors at LBA {}",
                self.track.number,
                self.next_lba
            ));
        }
        let bytes = &bytes[..sectors * crate::cdda::RAW_SECTOR_BYTES];
        let frames = sectors * crate::cdda::FRAMES_PER_SECTOR as usize;
        let mut samples = Vec::with_capacity(frames * usize::from(crate::cdda::CHANNELS));
        for sample in bytes.chunks_exact(2) {
            samples.push(i16::from_le_bytes([sample[0], sample[1]]) as f32 / 32768.0);
        }
        let pts_seconds = f64::from(self.next_lba - self.track.start_lba)
            / f64::from(crate::cdda::FRAMES_PER_SECOND);
        self.next_lba += sectors as u32;
        Ok(Some(PcmBlock {
            samples,
            frames,
            pts_seconds,
        }))
    }

    fn duration_seconds(&self) -> Option<f64> {
        Some(self.track.duration_seconds())
    }

    fn seek(&mut self, seconds: f64) -> Result<()> {
        if !seconds.is_finite() {
            return Err(anyhow!("invalid CD seek position"));
        }
        let offset = (seconds.max(0.0) * f64::from(crate::cdda::FRAMES_PER_SECOND)) as u32;
        self.next_lba = self
            .track
            .start_lba
            .saturating_add(offset)
            .min(self.end_lba);
        Ok(())
    }
}

/// Open a decoder for `path` using whichever backend is compiled in.
pub fn open_decoder(path: &Path) -> Result<Box<dyn Decoder>> {
    // Self-heal a missing FLAC seek table before the decoder opens the file.
    // The check is a metadata-header read when the table is already present, so
    // this stays on the normal playback path without a separate maintenance step.
    if path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("flac"))
    {
        if let Err(error) = crate::encode::ensure_flac_seektable(path) {
            eprintln!(
                "[decode] could not add a FLAC seek table to {}: {error:#}",
                path.display()
            );
        }
    }
    #[cfg(feature = "native-ffmpeg")]
    {
        Ok(Box::new(native::FfmpegDecoder::open(path)?))
    }
    #[cfg(not(feature = "native-ffmpeg"))]
    {
        let _ = path;
        Err(anyhow!(
            "no decoder backend compiled in; build with --features native-ffmpeg"
        ))
    }
}

// ---------------------------------------------------------------------------
// Native libAV implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "native-ffmpeg")]
pub mod native {
    use super::*;
    // Only the native backend adds file-path context; importing at the crate root
    // would warn in builds without this feature.
    use anyhow::Context;
    use ffmpeg_next as ff;

    /// Interpret raw PCM bytes as native-endian f32 without `unsafe`.
    #[allow(dead_code)]
    fn bytes_to_f32(bytes: &[u8]) -> Vec<f32> {
        bytes
            .chunks_exact(4)
            .map(|c| f32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    }

    /// libavformat + libavcodec decoder producing interleaved f32.
    pub struct FfmpegDecoder {
        input: ff::format::context::Input,
        decoder: ff::decoder::Audio,
        audio_stream_index: usize,
        frame: ff::frame::Audio,
        output_format: AudioFormat,
        source_format: AudioFormat,
        pending: Vec<f32>,
        pending_frames: usize,
        pts_seconds: f64,
        time_base: (i32, i32),
        drained: bool,
        duration: Option<f64>,
    }

    impl FfmpegDecoder {
        pub fn open(path: &Path) -> Result<Self> {
            ff::init().map_err(|_| anyhow!("libav init failed"))?;

            let input =
                ff::format::input(path).with_context(|| format!("opening {}", path.display()))?;

            let stream = input
                .streams()
                .best(ff::media::Type::Audio)
                .ok_or_else(|| anyhow!("no audio stream in {}", path.display()))?;
            let audio_stream_index = stream.index();
            let tb = stream.time_base();
            let time_base = (tb.0, tb.1);

            let parameters = stream.parameters();

            let mut codec_ctx = ff::codec::context::Context::from_parameters(parameters.clone())
                .map_err(|e| anyhow!("codec context: {e}"))?;
            codec_ctx
                .set_parameters(parameters)
                .map_err(|e| anyhow!("set_parameters: {e}"))?;
            let mut decoder = codec_ctx
                .decoder()
                .audio()
                .map_err(|e| anyhow!("open decoder: {e}"))?;

            // Ask libavcodec to hand us packed f32 directly, so no separate
            // conversion graph is needed for the common case.
            decoder.request_format(ff::format::Sample::F32(ff::format::sample::Type::Packed));

            let channels = decoder.channels().max(1);
            let rate = decoder.rate();

            let source_format = AudioFormat {
                sample_rate_hz: rate as u32,
                channels,
                bit_depth: None,
            };
            let output_format = AudioFormat {
                sample_rate_hz: rate as u32,
                channels,
                bit_depth: Some(32),
            };

            // `AVFormatContext.duration` is in AV_TIME_BASE (microseconds),
            // independent of the stream time base. Scaling it by the stream time
            // base inflates it by 1/time_base (e.g. 156 s reported as 3545 s).
            let duration = if input.duration() > 0 {
                Some(input.duration() as f64 / 1_000_000.0)
            } else {
                None
            };

            Ok(Self {
                input,
                decoder,
                audio_stream_index,
                frame: ff::frame::Audio::empty(),
                output_format,
                source_format,
                pending: Vec::with_capacity(64 * 1024),
                pending_frames: 0,
                pts_seconds: 0.0,
                time_base,
                drained: false,
                duration,
            })
        }

        /// Move the freshly decoded frame into the pending f32 buffer.
        fn absorb_into(
            frame: &ff::frame::Audio,
            channels: usize,
            time_base: (i32, i32),
            pending: &mut Vec<f32>,
            pending_frames: &mut usize,
            pts_seconds: &mut f64,
        ) {
            if channels == 0 {
                return;
            }
            if let Some(pts) = frame.pts() {
                if time_base.1 != 0 {
                    *pts_seconds = pts as f64 * time_base.0 as f64 / time_base.1 as f64;
                }
            }
            let values = Self::frame_to_f32(frame, channels);
            *pending_frames += values.len() / channels;
            pending.extend_from_slice(&values);
        }

        /// Pull every decoded frame the decoder can give us right now.
        fn drain_decoder(&mut self) {
            let channels = self.output_format.channels as usize;
            while self.decoder.receive_frame(&mut self.frame).is_ok() {
                Self::absorb_into(
                    &self.frame,
                    channels,
                    self.time_base,
                    &mut self.pending,
                    &mut self.pending_frames,
                    &mut self.pts_seconds,
                );
            }
        }

        /// Pull the next demuxed packet for the audio stream.
        ///
        /// One packet per call keeps peak memory bounded: the decoded frames
        /// accumulate in `pending` and are handed out in slices, so a long track
        /// never decodes fully before playback begins. Rebuilding the iterator
        /// per packet is safe here because it reads on demand and resumes from
        /// the demuxer's position.
        fn next_audio_packet(&mut self) -> Option<ff::Packet> {
            for (stream, packet) in self.input.packets() {
                if stream.index() == self.audio_stream_index {
                    return Some(packet);
                }
            }
            None
        }

        /// Convert one decoded frame to interleaved f32, honouring the format the
        /// decoder actually produced.
        ///
        /// `Decoder::request_format` is only a hint: libavcodec is free to emit the
        /// codec's native format (FLAC yields S16/S32, not the requested F32), so the
        /// frame must be interpreted rather than assumed. Planar layouts are interleaved
        /// here so downstream code only ever sees packed stereo.
        fn frame_to_f32(frame: &ff::frame::Audio, channels: usize) -> Vec<f32> {
            if channels == 0 {
                return Vec::new();
            }
            let planar = frame.is_planar();
            let frames_per_channel = frame.samples();
            let n = frames_per_channel * channels;

            // A typed plane has `frame.samples()` elements, not samples times
            // channels. That is correct for planar audio only. Packed audio must
            // read every interleaved scalar from data(0), excluding alignment padding.
            macro_rules! convert {
                ($t:ty, $scale:expr, $zero:expr) => {{
                    let mut out = vec![0.0f32; n];
                    if planar {
                        for c in 0..channels {
                            let p = frame.plane::<$t>(c);
                            for (i, v) in p.iter().take(frames_per_channel).enumerate() {
                                out[i * channels + c] = (*v as f32) * $scale + $zero;
                            }
                        }
                    } else {
                        for (i, bytes) in frame
                            .data(0)
                            .chunks_exact(std::mem::size_of::<$t>())
                            .take(n)
                            .enumerate()
                        {
                            let value =
                                <$t>::from_ne_bytes(bytes.try_into().expect("scalar-sized chunk"));
                            out[i] = (value as f32) * $scale + $zero;
                        }
                    }
                    out
                }};
            }

            match frame.format() {
                ff::format::Sample::F32(_) => convert!(f32, 1.0, 0.0),
                ff::format::Sample::I32(_) => convert!(i32, 1.0 / 2_147_483_648.0, 0.0),
                ff::format::Sample::I16(_) => convert!(i16, 1.0 / 32_768.0, 0.0),
                ff::format::Sample::U8(_) => convert!(u8, 1.0 / 128.0, -1.0),
                // Unsupported PCM encoding: emit silence rather than garbage, so the
                // caller still makes progress and the anomaly is visible as level 0.
                _ => vec![0.0; n],
            }
        }
    }

    impl Decoder for FfmpegDecoder {
        fn output_format(&self) -> AudioFormat {
            self.output_format
        }

        fn source_format(&self) -> AudioFormat {
            self.source_format
        }

        fn duration_seconds(&self) -> Option<f64> {
            self.duration
        }

        fn seek(&mut self, seconds: f64) -> Result<()> {
            if !seconds.is_finite() || seconds < 0.0 {
                return Err(anyhow!("cannot seek to {seconds}"));
            }
            // `Input::seek` hardcodes stream index -1, which tells avformat_seek_file
            // that timestamps are in AV_TIME_BASE (microseconds), not the stream
            // time base. `..` leaves the accepted range unbounded.
            let ts = (seconds * 1_000_000.0) as i64;

            self.input
                .seek(ts, ..)
                .map_err(|e| anyhow!("seek failed: {e}"))?;
            // Drop everything buffered and restart the decode pipeline, otherwise
            // the next block would continue from the old position.
            self.decoder.flush();
            self.pending.clear();
            self.pending_frames = 0;
            self.drained = false;
            self.pts_seconds = seconds;
            Ok(())
        }

        fn next_block(&mut self) -> Result<Option<PcmBlock>> {
            const MAX_BLOCK_FRAMES: usize = 8192;

            loop {
                if self.pending_frames > 0 {
                    let channels = self.output_format.channels as usize;
                    let take_frames = self.pending_frames.min(MAX_BLOCK_FRAMES);
                    let take = take_frames * channels;
                    let block = PcmBlock {
                        samples: self.pending[..take].to_vec(),
                        frames: take_frames,
                        pts_seconds: self.pts_seconds,
                    };
                    self.pending.drain(..take);
                    self.pending_frames -= take_frames;
                    self.pts_seconds +=
                        take_frames as f64 / self.output_format.sample_rate_hz as f64;
                    return Ok(Some(block));
                }

                if self.drained {
                    return Ok(None);
                }

                // Drain whatever the decoder already holds.
                self.drain_decoder();
                if self.pending_frames > 0 {
                    continue;
                }
                if self.drained {
                    return Ok(None);
                }

                match self.next_audio_packet() {
                    Some(packet) => {
                        let _ = self.decoder.send_packet(&packet);
                    }
                    None => {
                        // Demuxer exhausted: flush the decoder's tail.
                        let _ = self.decoder.send_eof();
                        self.drained = true;
                        self.drain_decoder();
                        if self.pending_frames > 0 {
                            continue;
                        }
                        return Ok(None);
                    }
                }
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn planar_stereo_still_interleaves_independent_channels() {
            ff::init().unwrap();
            let mut frame = ff::frame::Audio::new(
                ff::format::Sample::F32(ff::format::sample::Type::Planar),
                3,
                ff::ChannelLayout::STEREO,
            );
            frame.plane_mut::<f32>(0).copy_from_slice(&[0.1, 0.2, 0.3]);
            frame
                .plane_mut::<f32>(1)
                .copy_from_slice(&[-0.4, -0.5, -0.6]);
            assert_eq!(
                FfmpegDecoder::frame_to_f32(&frame, 2),
                vec![0.1, -0.4, 0.2, -0.5, 0.3, -0.6]
            );
        }

        #[test]
        fn packed_stereo_reads_every_sample_instead_of_padding_half_with_silence() {
            ff::init().unwrap();
            let values = [1000i32, -2000, 3000, -4000, 5000, -6000, 7000, -8000];
            let mut frame = ff::frame::Audio::new(
                ff::format::Sample::I32(ff::format::sample::Type::Packed),
                4,
                ff::ChannelLayout::STEREO,
            );
            let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
            frame.data_mut(0)[..bytes.len()].copy_from_slice(&bytes);
            let actual = FfmpegDecoder::frame_to_f32(&frame, 2);
            let expected: Vec<f32> = values.iter().map(|v| *v as f32 / 2_147_483_648.0).collect();
            assert_eq!(actual, expected);
        }
    }
}

#[cfg(test)]
mod cdda_decoder_tests {
    use super::*;
    use crate::cdda::{CdToc, CdTrack, CddaReader, FRAMES_PER_SECTOR, RAW_SECTOR_BYTES};

    struct FakeDrive {
        reads: Vec<(u32, u32)>,
    }

    impl CddaReader for FakeDrive {
        fn toc(&self) -> Result<CdToc> {
            unreachable!("the decoder never asks for a TOC")
        }

        fn read_sectors(&mut self, start_lba: u32, count: u32, out: &mut [u8]) -> Result<usize> {
            assert_eq!(out.len(), count as usize * RAW_SECTOR_BYTES);
            self.reads.push((start_lba, count));
            for sector in 0..count {
                let lba = start_lba + sector;
                for frame in 0..FRAMES_PER_SECTOR {
                    let value = lba as i16;
                    let offset = sector as usize * RAW_SECTOR_BYTES + frame as usize * 4;
                    out[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
                    out[offset + 2..offset + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
            Ok(count as usize)
        }
    }

    #[test]
    fn a_direct_cdda_track_reads_sectors_and_seeks_without_a_file() {
        let track = CdTrack {
            number: 1,
            audio: true,
            start_lba: 10,
            length_lba: 150,
        };
        let drive = FakeDrive { reads: Vec::new() };
        let mut decoder = CddaDecoder::new(Box::new(drive), track.clone()).unwrap();

        assert_eq!(decoder.source_format().bit_depth, Some(16));
        assert_eq!(decoder.output_format().bit_depth, Some(32));
        assert_eq!(decoder.duration_seconds(), Some(2.0));

        let first = decoder.next_block().unwrap().unwrap();
        assert_eq!(first.frames, 8 * FRAMES_PER_SECTOR as usize);
        assert_eq!(first.samples.len(), first.frames * 2);
        assert!((first.samples[0] - 10.0 / 32768.0).abs() < f32::EPSILON);
        assert_eq!(first.pts_seconds, 0.0);

        decoder.seek(1.0).unwrap();
        let after_seek = decoder.next_block().unwrap().unwrap();
        assert_eq!(after_seek.pts_seconds, 1.0);
        assert!((after_seek.samples[0] - 85.0 / 32768.0).abs() < f32::EPSILON);

        let mut blocks_after = 1;
        while decoder.next_block().unwrap().is_some() {
            blocks_after += 1;
        }
        assert_eq!(blocks_after, 10);
    }

    #[test]
    fn a_data_track_is_rejected() {
        let track = CdTrack {
            number: 1,
            audio: false,
            start_lba: 0,
            length_lba: 75,
        };
        let drive = FakeDrive { reads: Vec::new() };
        assert!(CddaDecoder::new(Box::new(drive), track).is_err());
    }
}
