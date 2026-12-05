//! Subtitles inside the video file ("soft" subtitles): a text track viewers
//! can turn on or off in their player, instead of words drawn on the picture.

use crate::{init, MediaResult};
use ff::{codec, encoder, media, Dictionary, Packet, Rational};
use ffmpeg_next as ff;
use qassa_timeline::Time;
use std::path::Path;

/// The standard 3GPP timed-text sample description: centred at the bottom,
/// white text, the player's own font. Same as FFmpeg writes by default.
const TX3G_ENTRY: [u8; 48] = [
    0, 0, 0, 0, // display flags
    1, 0xFF, // centred, bottom
    0, 0, 0, 0, // no background
    0, 0, 0, 0, 0, 0, 0, 0, // text box: whole picture
    0, 0, 0, 0, 0, 1, 0, 0x12, 0xFF, 0xFF, 0xFF, 0xFF, // style: font 1, size 18, white
    0, 0, 0, 0x12, b'f', b't', b'a', b'b', 0, 1, 0, 1, 5, b'S', b'e', b'r', b'i', b'f', // font table
];

/// ISO 639-2 code an MP4 wants, from the app's two-letter code.
fn mp4_language(code: &str) -> &'static str {
    match code {
        "ar" => "ara",
        "en" => "eng",
        "fa" => "fas",
        "fr" => "fra",
        "es" => "spa",
        "de" => "deu",
        "tr" => "tur",
        "ur" => "urd",
        "hi" => "hin",
        "id" => "ind",
        _ => "und",
    }
}

fn sample(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let len = bytes.len().min(u16::MAX as usize);
    let mut out = Vec::with_capacity(len + 2);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(&bytes[..len]);
    out
}

/// Adds `cues` (start, end, text) as a subtitle track to the MP4 at `path`.
/// Pictures and sound are copied as they are, so this takes about as long
/// as copying the file. `language` is a two-letter code such as "ar".
pub fn add_soft_subtitles(path: impl AsRef<Path>, cues: &[(Time, Time, String)], language: &str) -> MediaResult<()> {
    init();
    let path = path.as_ref();
    if cues.is_empty() {
        return Ok(());
    }
    let part = path.with_extension("subs.part");
    let result = (|| -> MediaResult<()> {
        let mut input = ff::format::input(&path)?;
        let mut output = ff::format::output_as(&part, "mp4")?;
        let mut map: Vec<Option<(usize, Rational)>> = Vec::new();
        for ist in input.streams() {
            let kind = ist.parameters().medium();
            if kind != media::Type::Video && kind != media::Type::Audio {
                map.push(None);
                continue;
            }
            let mut ost = output.add_stream(encoder::find(codec::Id::None))?;
            ost.set_parameters(ist.parameters());
            // SAFETY: the stream's parameters belong to `output`; a zero tag
            // lets the muxer choose the right one for MP4.
            unsafe { (*ost.parameters().as_mut_ptr()).codec_tag = 0 };
            ost.set_metadata(ist.metadata().to_owned());
            map.push(Some((ost.index(), ist.time_base())));
        }
        let ms = Rational::new(1, 1000);
        let sub = {
            let mut ost = output.add_stream(encoder::find(codec::Id::None))?;
            // SAFETY: fills the new stream's own parameters; the extradata is
            // allocated with FFmpeg's allocator (with padding) and freed by it.
            unsafe {
                let par = ost.parameters().as_mut_ptr();
                (*par).codec_type = ff::ffi::AVMediaType::AVMEDIA_TYPE_SUBTITLE;
                (*par).codec_id = ff::ffi::AVCodecID::AV_CODEC_ID_MOV_TEXT;
                let pad = ff::ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize;
                let data = ff::ffi::av_mallocz(TX3G_ENTRY.len() + pad) as *mut u8;
                if data.is_null() {
                    return Err(ff::Error::Other { errno: ff::ffi::ENOMEM }.into());
                }
                std::ptr::copy_nonoverlapping(TX3G_ENTRY.as_ptr(), data, TX3G_ENTRY.len());
                (*par).extradata = data;
                (*par).extradata_size = TX3G_ENTRY.len() as i32;
            }
            ost.set_time_base(ms);
            let mut meta = Dictionary::new();
            meta.set("language", mp4_language(language));
            ost.set_metadata(meta);
            ost.index()
        };
        let mut mux = Dictionary::new();
        mux.set("movflags", "+faststart");
        output.write_header_with(mux)?;
        let sub_tb = output.stream(sub).map(|s| s.time_base()).unwrap_or(ms);

        // Subtitle samples, with empty ones in the gaps so players clear the text.
        let to_ms = |t: Time| (t.as_seconds() * 1000.0).round().max(0.0) as i64;
        let mut at = 0i64;
        let mut samples: Vec<(i64, i64, Vec<u8>)> = Vec::new();
        for (start, end, text) in cues {
            let (s, e) = (to_ms(*start).max(at), to_ms(*end));
            if e <= s {
                continue;
            }
            if s > at {
                samples.push((at, s - at, sample("")));
            }
            samples.push((s, e - s, sample(text.trim())));
            at = e;
        }
        for (pts, duration, data) in samples {
            let mut p = Packet::copy(&data);
            p.set_stream(sub);
            p.set_pts(Some(pts));
            p.set_dts(Some(pts));
            p.set_duration(duration);
            p.set_flags(ff::packet::Flags::KEY);
            p.rescale_ts(ms, sub_tb);
            p.write_interleaved(&mut output)?;
        }

        for (ist, mut packet) in input.packets() {
            let Some((index, from)) = map.get(ist.index()).copied().flatten() else { continue };
            let to = output.stream(index).map(|s| s.time_base()).unwrap_or(from);
            packet.rescale_ts(from, to);
            packet.set_position(-1);
            packet.set_stream(index);
            packet.write_interleaved(&mut output)?;
        }
        output.write_trailer()?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            std::fs::rename(&part, path)?;
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}
